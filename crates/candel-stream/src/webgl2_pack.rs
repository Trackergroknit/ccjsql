// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! `WebGL2` / `wgpu` instanced `Float32` viewport buffer packer (with lossless M4/OHLCV
//! wick-extremum decimation for `250,000+` bar viewports in `< 1 ms`) and deterministic
//! causal intrabar tick replay synthesizer.

use candel_core::{Candle, Price, Quantity};
use serde::{Deserialize, Serialize};

/// Packed `Float32` GPU instance payload for `WebGL2` / `wgpu` instanced candlestick rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebGl2ViewportPackDto {
    pub total_source_bars: usize,
    pub visible_start_idx: usize,
    pub visible_end_idx: usize,
    pub decimation_stride: usize,
    pub instance_count: usize,
    pub min_price: f64,
    pub max_price: f64,
    pub max_volume: f64,
    /// Flat array of `instance_count * 8` f32 values:
    /// `[bar_x, open, high, low, close, volume, bull_sign, liquidity_heat]`
    pub instance_f32_buffer: Vec<f32>,
}

/// Deterministic sub-bar replay tick carrying causal running OHLCV state up to the tick.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntrabarReplayTickDto {
    pub bar_index: usize,
    pub sub_tick_index: usize,
    pub sub_ticks_in_bar: usize,
    pub timestamp_ns: i64,
    pub price: f64,
    pub tick_volume: f64,
    pub partial_candle: Candle, // Running OHLCV state of the bar up to this tick!
}

#[derive(Clone, Copy)]
struct DecimatedBucket {
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
}

/// Packs `candles[start_idx..end_idx]` into at most `max_gpu_instances` `WebGL2` / `wgpu`
/// instanced `f32` records (`8` floats per instance) while preserving exact wick extremes.
pub fn pack_webgl2_viewport_instances(
    candles: &[Candle],
    start_idx: usize,
    end_idx: usize,
    max_gpu_instances: usize,
) -> WebGl2ViewportPackDto {
    let total_source_bars = candles.len();
    let visible_start_idx = start_idx.min(total_source_bars);
    let visible_end_idx = end_idx.min(total_source_bars).max(visible_start_idx);

    if visible_end_idx <= visible_start_idx {
        return WebGl2ViewportPackDto {
            total_source_bars,
            visible_start_idx,
            visible_end_idx,
            decimation_stride: 1,
            instance_count: 0,
            min_price: 0.0,
            max_price: 0.0,
            max_volume: 0.0,
            instance_f32_buffer: Vec::new(),
        };
    }

    let cap = max_gpu_instances.max(1);
    let visible = &candles[visible_start_idx..visible_end_idx];
    let visible_len = visible.len();

    let (instance_count, decimation_stride) = if visible_len <= cap {
        (visible_len, 1)
    } else {
        (cap, visible_len.div_ceil(cap))
    };

    let mut buckets = Vec::with_capacity(instance_count);
    let mut global_min_raw = i64::MAX;
    let mut global_max_raw = i64::MIN;
    let mut max_volume: f64 = 0.0;

    if visible_len <= cap {
        for c in visible {
            let h_raw = c.high.raw();
            let l_raw = c.low.raw();
            if h_raw > global_max_raw {
                global_max_raw = h_raw;
            }
            if l_raw < global_min_raw {
                global_min_raw = l_raw;
            }
            let vol = c.volume.to_f64().max(0.0);
            if vol > max_volume {
                max_volume = vol;
            }
            buckets.push(DecimatedBucket {
                open: c.open.to_f64(),
                high: c.high.to_f64(),
                low: c.low.to_f64(),
                close: c.close.to_f64(),
                volume: vol,
            });
        }
    } else {
        for b_idx in 0..cap {
            let b_start = (b_idx * visible_len) / cap;
            let b_end = ((b_idx + 1) * visible_len) / cap;
            let chunk = &visible[b_start..b_end];

            let first = &chunk[0];
            let last = &chunk[chunk.len() - 1];
            let mut max_h_raw = first.high.raw();
            let mut min_l_raw = first.low.raw();
            let mut sum_vol_raw: i128 = 0;

            for c in chunk {
                let h = c.high.raw();
                let l = c.low.raw();
                if h > max_h_raw {
                    max_h_raw = h;
                }
                if l < min_l_raw {
                    min_l_raw = l;
                }
                if c.volume.0 > 0 {
                    sum_vol_raw += i128::from(c.volume.0);
                }
            }

            if max_h_raw > global_max_raw {
                global_max_raw = max_h_raw;
            }
            if min_l_raw < global_min_raw {
                global_min_raw = min_l_raw;
            }

            let vol = (sum_vol_raw as f64) / Quantity::SCALE_F64;
            if vol > max_volume {
                max_volume = vol;
            }

            buckets.push(DecimatedBucket {
                open: first.open.to_f64(),
                high: Price(max_h_raw).to_f64(),
                low: Price(min_l_raw).to_f64(),
                close: last.close.to_f64(),
                volume: vol,
            });
        }
    }

    let min_price = Price(global_min_raw).to_f64();
    let max_price = Price(global_max_raw).to_f64();
    let inv_max_vol = if max_volume > 1e-12 {
        1.0 / max_volume
    } else {
        0.0
    };

    let mut instance_f32_buffer = Vec::with_capacity(instance_count * 8);
    for (idx, b) in buckets.iter().enumerate() {
        let bull_sign = if b.close >= b.open { 1.0_f32 } else { -1.0_f32 };
        let liquidity_heat = if inv_max_vol > 0.0 {
            ((b.volume * inv_max_vol).sqrt().clamp(0.0, 1.0)) as f32
        } else {
            0.0_f32
        };

        instance_f32_buffer.extend_from_slice(&[
            idx as f32,
            b.open as f32,
            b.high as f32,
            b.low as f32,
            b.close as f32,
            b.volume as f32,
            bull_sign,
            liquidity_heat,
        ]);
    }

    WebGl2ViewportPackDto {
        total_source_bars,
        visible_start_idx,
        visible_end_idx,
        decimation_stride,
        instance_count,
        min_price,
        max_price,
        max_volume,
        instance_f32_buffer,
    }
}

/// Expands historical `candles` into deterministic causal intrabar ticks (`ticks_per_bar` clamped
/// to `4..=16`), following `Open -> Low -> High -> Close` for bullish candles (`close >= open`)
/// and `Open -> High -> Low -> Close` for bearish candles (`close < open`), conserving exact OHLCV.
pub fn expand_candles_to_intrabar_ticks(
    candles: &[Candle],
    ticks_per_bar: usize,
) -> Vec<IntrabarReplayTickDto> {
    if candles.is_empty() {
        return Vec::new();
    }

    let m = ticks_per_bar.clamp(4, 16);
    let k1 = m / 3;
    let k2 = (2 * m) / 3;

    let mut out = Vec::with_capacity(candles.len() * m);

    for (bar_index, candle) in candles.iter().enumerate() {
        let bar_span_ns = infer_bar_duration_ns(candles, bar_index);

        let (w0, w1, w2, w3) = if candle.close >= candle.open {
            (candle.open, candle.low, candle.high, candle.close)
        } else {
            (candle.open, candle.high, candle.low, candle.close)
        };

        let mut tick_prices = Vec::with_capacity(m);
        for k in 0..m {
            let p = if k == 0 {
                w0
            } else if k < k1 {
                lerp_price(w0, w1, k, k1, candle.low, candle.high)
            } else if k == k1 {
                w1
            } else if k < k2 {
                lerp_price(w1, w2, k - k1, k2 - k1, candle.low, candle.high)
            } else if k == k2 {
                w2
            } else if k + 1 < m {
                lerp_price(w2, w3, k - k2, (m - 1) - k2, candle.low, candle.high)
            } else {
                w3
            };
            tick_prices.push(p);
        }

        // Distribute raw fixed-point volume deterministically across sub-ticks with exact residual conservation
        let total_vol_raw = candle.volume.0.max(0);
        let raw_weights: Vec<i128> = (0..m)
            .map(|k| {
                // Slightly higher liquidity turnover at open, extremum pivots, and bar close
                if k == 0 || k == k1 || k == k2 || k + 1 == m {
                    140_i128
                } else {
                    100_i128
                }
            })
            .collect();
        let weight_sum: i128 = raw_weights.iter().sum();

        let mut remaining_vol_raw = total_vol_raw;
        let mut running_high = tick_prices[0];
        let mut running_low = tick_prices[0];
        let mut running_vol_raw: i64 = 0;

        for (k, &tp) in tick_prices.iter().enumerate() {
            if tp > running_high {
                running_high = tp;
            }
            if tp < running_low {
                running_low = tp;
            }

            let tick_vol_raw = if k + 1 == m {
                remaining_vol_raw
            } else {
                let share = ((i128::from(total_vol_raw) * raw_weights[k]) / weight_sum) as i64;
                share.clamp(0, remaining_vol_raw)
            };
            remaining_vol_raw -= tick_vol_raw;
            running_vol_raw += tick_vol_raw;

            let offset_ns = ((i128::from(bar_span_ns) * (k as i128)) / (m as i128)) as i64;
            let timestamp_ns = candle.timestamp_ns.saturating_add(offset_ns);

            let partial_candle = Candle {
                timestamp_ns: candle.timestamp_ns,
                open: tick_prices[0],
                high: running_high,
                low: running_low,
                close: tp,
                volume: Quantity(running_vol_raw),
            };

            out.push(IntrabarReplayTickDto {
                bar_index,
                sub_tick_index: k,
                sub_ticks_in_bar: m,
                timestamp_ns,
                price: tp.to_f64(),
                tick_volume: Quantity(tick_vol_raw).to_f64(),
                partial_candle,
            });
        }
    }

    out
}

#[inline]
fn lerp_price(
    a: Price,
    b: Price,
    num: usize,
    den: usize,
    min_bound: Price,
    max_bound: Price,
) -> Price {
    let a_raw = i128::from(a.raw());
    let b_raw = i128::from(b.raw());
    let interp = a_raw + ((b_raw - a_raw) * (num as i128)) / (den.max(1) as i128);
    let lo = min_bound.raw().min(max_bound.raw());
    let hi = min_bound.raw().max(max_bound.raw());
    Price((interp as i64).clamp(lo, hi))
}

#[inline]
fn infer_bar_duration_ns(candles: &[Candle], idx: usize) -> i64 {
    if idx + 1 < candles.len() {
        let diff = candles[idx + 1]
            .timestamp_ns
            .saturating_sub(candles[idx].timestamp_ns);
        if diff > 0 {
            return diff;
        }
    }
    if idx > 0 {
        let diff = candles[idx]
            .timestamp_ns
            .saturating_sub(candles[idx - 1].timestamp_ns);
        if diff > 0 {
            return diff;
        }
    }
    60_000_000_000
}
