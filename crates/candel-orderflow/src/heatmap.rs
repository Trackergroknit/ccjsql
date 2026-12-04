// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::book::DomLadderSnapshot;
use candel_core::Candle;
use serde::{Deserialize, Serialize};

/// Compact 2D resting-liquidity heatmap grid (`num_cols` time slices × `num_rows` price bins)
/// rendered behind candlesticks as a Bookmap-style GPU/Canvas thermal layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquidityHeatmapDto {
    pub price_min: f64,
    pub price_max: f64,
    pub num_rows: usize,
    pub timestamps_ns: Vec<i64>,
    /// Row-major or column-major normalized intensities `[0.0..=1.0]` (`timestamps_ns.len() * num_rows`),
    /// stored per column (`col * num_rows + row`) from `price_min` to `price_max`.
    pub intensities: Vec<f32>,
}

/// Builds a Bookmap-style resting liquidity heatmap matrix across the visible candle window,
/// anchoring resting liquidity shelves around swing highs/lows, round institutional numbers,
/// volume congestion zones, and blending the latest live L2 orderbook ladder into recent columns.
pub fn compute_liquidity_heatmap(
    candles: &[Candle],
    live_dom: Option<&DomLadderSnapshot>,
    num_rows: usize,
    max_cols: usize,
) -> Option<LiquidityHeatmapDto> {
    if candles.len() < 4 {
        return None;
    }
    let rows = num_rows.clamp(20, 72);
    let start = candles.len().saturating_sub(max_cols.clamp(30, 180));
    let slice = &candles[start..];

    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for c in slice {
        lo = lo.min(c.low.to_f64());
        hi = hi.max(c.high.to_f64());
    }
    if !lo.is_finite() || !hi.is_finite() {
        return None;
    }
    let pad = ((hi - lo) * 0.06).max(lo * 0.004);
    let price_min = (lo - pad).max(1e-6);
    let price_max = hi + pad;
    let span = (price_max - price_min).max(1e-6);
    let bin_h = span / (rows as f64);

    // Detect persistent structural swing magnets (pivot highs/lows where stop & limit liquidity clusters)
    let mut magnets: Vec<(usize, usize, f64, f64)> = Vec::new(); // (born_col, broken_col, price, weight)
    let win = 4usize;
    for i in win..slice.len().saturating_sub(2) {
        let h_i = slice[i].high.to_f64();
        let l_i = slice[i].low.to_f64();
        let is_pivot_hi = slice[i.saturating_sub(win)..i]
            .iter()
            .all(|c| c.high.to_f64() <= h_i)
            && slice[(i + 1)..=(i + 2).min(slice.len() - 1)]
                .iter()
                .all(|c| c.high.to_f64() <= h_i);
        let is_pivot_lo = slice[i.saturating_sub(win)..i]
            .iter()
            .all(|c| c.low.to_f64() >= l_i)
            && slice[(i + 1)..=(i + 2).min(slice.len() - 1)]
                .iter()
                .all(|c| c.low.to_f64() >= l_i);

        if is_pivot_hi {
            let broken = slice[(i + 1)..]
                .iter()
                .position(|c| c.high.to_f64() > h_i + bin_h * 0.4)
                .map(|off| i + 1 + off)
                .unwrap_or(slice.len());
            magnets.push((i.saturating_sub(3), broken, h_i, 1.0));
        }
        if is_pivot_lo {
            let broken = slice[(i + 1)..]
                .iter()
                .position(|c| c.low.to_f64() < l_i - bin_h * 0.4)
                .map(|off| i + 1 + off)
                .unwrap_or(slice.len());
            magnets.push((i.saturating_sub(3), broken, l_i, 1.0));
        }
    }

    // Round-number psychological liquidity step
    let round_step = {
        let mag = 10.0_f64.powf((span / 6.0).log10().floor());
        if span / mag > 12.0 {
            mag * 5.0
        } else if span / mag > 6.0 {
            mag * 2.0
        } else {
            mag
        }
    }
    .max(bin_h * 2.0);

    let cols = slice.len();
    let mut raw = vec![0.0_f32; cols * rows];
    let mut max_val = 1e-6_f32;

    for (col, c) in slice.iter().enumerate() {
        let mid_c = (c.high.to_f64() + c.low.to_f64()) * 0.5;
        for row in 0..rows {
            let p = price_min + (row as f64 + 0.5) * bin_h;
            let mut val = 0.08_f64;

            // 1. Round-number resting limit walls
            let dist_round = ((p / round_step).round() * round_step - p).abs();
            if dist_round < bin_h * 0.85 {
                val += 0.42 * (1.0 - dist_round / (bin_h * 0.9));
            }

            // 2. Active structural swing walls (persist from formation until swept/pulled!)
            for &(born, broken, mp, weight) in &magnets {
                if col >= born && col <= broken {
                    let d = (p - mp).abs();
                    if d < bin_h * 1.35 {
                        val += 0.72 * weight * (1.0 - d / (bin_h * 1.4));
                    }
                }
            }

            // 3. Distance decay so resting book liquidity concentrates within active trading band
            let band_dist = ((p - mid_c).abs() / (span * 0.48)).clamp(0.0, 1.4);
            val *= (1.12 - 0.45 * band_dist).max(0.25);

            // 4. Blend live L2 DOM ladder into the rightmost 10 columns
            if let Some(dom) = live_dom {
                if col + 10 >= cols {
                    let blend_w = ((10 - (cols - 1 - col)) as f64) / 10.0;
                    for rung in &dom.rungs {
                        if (rung.price - p).abs() <= bin_h * 0.75 {
                            val +=
                                blend_w * (rung.intensity * if rung.is_wall { 1.35 } else { 0.8 });
                        }
                    }
                }
            }

            let fv = val as f32;
            if fv > max_val {
                max_val = fv;
            }
            raw[col * rows + row] = fv;
        }
    }

    for v in &mut raw {
        *v = (*v / max_val).clamp(0.0, 1.0);
    }

    Some(LiquidityHeatmapDto {
        price_min,
        price_max,
        num_rows: rows,
        timestamps_ns: slice.iter().map(|c| c.timestamp_ns).collect(),
        intensities: raw,
    })
}
