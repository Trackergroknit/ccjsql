// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! López de Prado Information-Driven Bars (`Volume Bars`, `Dollar Bars`, `Tick-Imbalance Bars`)
//! and Bulk-Volume-Classified **Volume-Synchronized Probability of Informed Trading (`VPIN`)**.

use candel_core::{Candle, Price, Quantity};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InfoBarKind {
    Volume,
    Dollar,
    TickImbalance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InformationBarReport {
    pub kind: InfoBarKind,
    pub threshold_used: f64,
    pub input_bars: usize,
    pub output_bars: usize,
    pub bars: Vec<Candle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpinBucket {
    pub bucket_idx: usize,
    pub timestamp_ns: i64,
    pub close_price: f64,
    pub buy_volume: f64,
    pub sell_volume: f64,
    pub abs_imbalance_pct: f64,
    pub vpin: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpinReport {
    pub bucket_volume: f64,
    pub current_vpin: f64,
    pub peak_vpin: f64,
    pub mean_vpin: f64,
    pub toxicity_regime: String,
    pub buckets: Vec<VpinBucket>,
}

/// Standard normal CDF $\Phi(x)$ via Abramowitz & Stegun 7.1.26 (`|err| < 1.5e-7`).
#[inline]
fn std_norm_cdf(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.3275911 * z);
    let poly = t
        * (0.254829592
            + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    let erf = 1.0 - poly * (-z * z).exp();
    0.5 * (1.0 + sign * erf)
}

/// Samples time-based OHLCV candles (or sub-bar trade slices) into information-driven
/// **Volume Bars**, **Dollar-Notional Bars**, or **EWMA Tick-Imbalance Bars (`TIB`)**.
pub fn build_information_bars(
    candles: &[Candle],
    kind: InfoBarKind,
    target_bar_count: Option<usize>,
) -> InformationBarReport {
    if candles.is_empty() {
        return InformationBarReport {
            kind,
            threshold_used: 0.0,
            input_bars: 0,
            output_bars: 0,
            bars: Vec::new(),
        };
    }

    let desired = target_bar_count
        .unwrap_or_else(|| (candles.len() * 3 / 4).max(24))
        .clamp(12, candles.len() * 2);

    // Sub-divide each input bar into 8 deterministic micro-prints so heavy-volume candles can
    // emit multiple information bars while quiet overnight bars coalesce naturally.
    let sub_slices = 8usize;
    let total_vol: f64 = candles.iter().map(|c| c.volume.to_f64().max(1.0)).sum();
    let total_dollar: f64 = candles
        .iter()
        .map(|c| c.volume.to_f64().max(1.0) * c.close.to_f64().max(0.01))
        .sum();

    let threshold = match kind {
        InfoBarKind::Volume => (total_vol / desired as f64).max(1.0),
        InfoBarKind::Dollar => (total_dollar / desired as f64).max(10.0),
        InfoBarKind::TickImbalance => {
            ((candles.len() * sub_slices) as f64 / desired as f64).max(3.0)
        }
    };

    let mut out = Vec::with_capacity(desired + 8);
    let mut cur_open = candles[0].open.to_f64();
    let mut cur_high = cur_open;
    let mut cur_low = cur_open;
    let mut cur_vol = 0.0f64;
    let mut cur_dollar = 0.0f64;
    let mut cur_ts = candles[0].timestamp_ns;
    let mut started = false;

    // Tick-imbalance EWMA state: E[T] * |2 P[b=1] - 1|
    let mut prev_px = cur_open;
    let mut prev_sign = 1.0f64;
    let mut theta = 0.0f64;
    let mut ticks_in_bar = 0usize;
    let mut ewma_t = (threshold * 0.85).max(3.0);
    let mut ewma_imbalance = 0.28f64;
    let alpha = 0.12f64;

    for (idx, c) in candles.iter().enumerate() {
        let next_ts = candles
            .get(idx + 1)
            .map(|n| n.timestamp_ns)
            .unwrap_or(c.timestamp_ns + 60_000_000_000);
        let dt = ((next_ts - c.timestamp_ns).max(8_000_000)) / (sub_slices as i64);

        let o = c.open.to_f64();
        let h = c.high.to_f64();
        let l = c.low.to_f64();
        let cl = c.close.to_f64();
        let bull = cl >= o;
        let slice_v = c.volume.to_f64().max(1.0) / (sub_slices as f64);

        for s in 0..sub_slices {
            let f = (s as f64 + 0.5) / (sub_slices as f64);
            let px = if f < 0.30 {
                o + ((if bull { l } else { h }) - o) * (f / 0.30)
            } else if f < 0.75 {
                let p0 = if bull { l } else { h };
                let p1 = if bull { h } else { l };
                p0 + (p1 - p0) * ((f - 0.30) / 0.45)
            } else {
                let p0 = if bull { h } else { l };
                p0 + (cl - p0) * ((f - 0.75) / 0.25)
            };
            let ts = c.timestamp_ns.saturating_add((s as i64) * dt);

            if !started {
                cur_open = px;
                cur_high = px;
                cur_low = px;
                cur_ts = ts;
                started = true;
            } else {
                cur_high = cur_high.max(px);
                cur_low = cur_low.min(px);
            }

            cur_vol += slice_v;
            cur_dollar += slice_v * px.max(0.01);

            let sign = if (px - prev_px).abs() > 1e-10 {
                if px > prev_px {
                    1.0
                } else {
                    -1.0
                }
            } else {
                prev_sign
            };
            prev_px = px;
            prev_sign = sign;
            theta += sign;
            ticks_in_bar += 1;

            let emit = match kind {
                InfoBarKind::Volume => cur_vol >= threshold,
                InfoBarKind::Dollar => cur_dollar >= threshold,
                InfoBarKind::TickImbalance => {
                    let dyn_thresh =
                        (ewma_t * ewma_imbalance).clamp(2.0, (threshold * 0.85).max(3.0));
                    theta.abs() >= dyn_thresh || ticks_in_bar >= (threshold as usize * 3).max(16)
                }
            };

            if emit {
                out.push(Candle {
                    timestamp_ns: cur_ts,
                    open: Price::from_f64(cur_open),
                    high: Price::from_f64(cur_high),
                    low: Price::from_f64(cur_low),
                    close: Price::from_f64(px),
                    volume: Quantity::from_f64(cur_vol),
                });

                if kind == InfoBarKind::TickImbalance && ticks_in_bar > 0 {
                    let obs_imb = (theta.abs() / ticks_in_bar as f64).clamp(0.12, 0.95);
                    ewma_t = ((1.0 - alpha) * ewma_t + alpha * (ticks_in_bar as f64))
                        .clamp(3.0, threshold * 2.0);
                    ewma_imbalance = (1.0 - alpha) * ewma_imbalance + alpha * obs_imb;
                }

                cur_vol = 0.0;
                cur_dollar = 0.0;
                theta = 0.0;
                ticks_in_bar = 0;
                started = false;
            }
        }
    }

    if started && cur_vol > 0.0 {
        let last_px = candles.last().map(|c| c.close.to_f64()).unwrap_or(cur_open);
        out.push(Candle {
            timestamp_ns: cur_ts,
            open: Price::from_f64(cur_open),
            high: Price::from_f64(cur_high.max(last_px)),
            low: Price::from_f64(cur_low.min(last_px)),
            close: Price::from_f64(last_px),
            volume: Quantity::from_f64(cur_vol),
        });
    }

    InformationBarReport {
        kind,
        threshold_used: threshold,
        input_bars: candles.len(),
        output_bars: out.len(),
        bars: out,
    }
}

/// Computes Easley, López de Prado & O'Hara (2012) **VPIN** (Volume-Synchronized Probability
/// of Informed Trading) using Bulk Volume Classification (`BVC`).
pub fn compute_vpin_series(candles: &[Candle], rolling_window: usize) -> VpinReport {
    if candles.len() < 4 {
        return VpinReport {
            bucket_volume: 0.0,
            current_vpin: 0.0,
            peak_vpin: 0.0,
            mean_vpin: 0.0,
            toxicity_regime: "Insufficient Data".to_string(),
            buckets: Vec::new(),
        };
    }

    let diffs: Vec<f64> = candles
        .windows(2)
        .map(|w| w[1].close.to_f64() - w[0].close.to_f64())
        .collect();
    let mean_dp = diffs.iter().sum::<f64>() / (diffs.len() as f64);
    let var_dp = diffs.iter().map(|d| (d - mean_dp).powi(2)).sum::<f64>() / (diffs.len() as f64);
    let sigma_dp = var_dp.sqrt().max(1e-6);

    let total_vol: f64 = candles.iter().map(|c| c.volume.to_f64().max(1.0)).sum();
    let target_buckets = candles.len().clamp(16, 80);
    let bucket_vol = (total_vol / target_buckets as f64).max(1.0);
    let win = rolling_window.clamp(4, 30);

    let mut raw_buckets: Vec<(i64, f64, f64, f64)> = Vec::with_capacity(target_buckets + 4);
    let mut acc_buy = 0.0f64;
    let mut acc_sell = 0.0f64;
    let mut rem_capacity = bucket_vol;

    for i in 0..candles.len() {
        let c = &candles[i];
        let dp = if i == 0 {
            c.close.to_f64() - c.open.to_f64()
        } else {
            c.close.to_f64() - candles[i - 1].close.to_f64()
        };
        let buy_frac = std_norm_cdf(dp / sigma_dp).clamp(0.01, 0.99);
        let mut bar_vol_left = c.volume.to_f64().max(1.0);

        while bar_vol_left > 1e-9 {
            let take = bar_vol_left.min(rem_capacity);
            acc_buy += take * buy_frac;
            acc_sell += take * (1.0 - buy_frac);
            bar_vol_left -= take;
            rem_capacity -= take;

            if rem_capacity <= 1e-6 {
                raw_buckets.push((c.timestamp_ns, c.close.to_f64(), acc_buy, acc_sell));
                acc_buy = 0.0;
                acc_sell = 0.0;
                rem_capacity = bucket_vol;
            }
        }
    }

    let mut buckets = Vec::with_capacity(raw_buckets.len());
    let mut sum_vpin = 0.0f64;
    let mut peak_vpin = 0.0f64;

    for (idx, &(ts, px, bv, sv)) in raw_buckets.iter().enumerate() {
        let start = idx.saturating_sub(win - 1);
        let slice = &raw_buckets[start..=idx];
        let imb_sum: f64 = slice.iter().map(|&(_, _, b, s)| (b - s).abs()).sum();
        let denom = (slice.len() as f64 * bucket_vol).max(1e-9);
        let vpin = (imb_sum / denom).clamp(0.0, 1.0);
        let abs_imb = (((bv - sv).abs() / bucket_vol) * 100.0).clamp(0.0, 100.0);

        peak_vpin = peak_vpin.max(vpin);
        sum_vpin += vpin;
        buckets.push(VpinBucket {
            bucket_idx: idx,
            timestamp_ns: ts,
            close_price: px,
            buy_volume: bv,
            sell_volume: sv,
            abs_imbalance_pct: abs_imb,
            vpin,
        });
    }

    let current_vpin = buckets.last().map(|b| b.vpin).unwrap_or(0.0);
    let mean_vpin = if buckets.is_empty() {
        0.0
    } else {
        sum_vpin / (buckets.len() as f64)
    };
    let toxicity_regime = if current_vpin >= 0.72 {
        "EXTREME TOXICITY — Adverse Selection Alert (Widen Spreads / Pull Passive Bids)"
    } else if current_vpin >= 0.52 {
        "ELEVATED INFORMED FLOW — Directional Sweep Risk"
    } else {
        "BALANCED TWO-SIDED FLOW — Safe Passive Liquidity Provision"
    }
    .to_string();

    VpinReport {
        bucket_volume: bucket_vol,
        current_vpin,
        peak_vpin,
        mean_vpin,
        toxicity_regime,
        buckets,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn builds_volume_dollar_and_tick_imbalance_bars_and_vpin() {
        let candles = generate_synthetic_candles(160, 185.0, 900);
        for kind in [
            InfoBarKind::Volume,
            InfoBarKind::Dollar,
            InfoBarKind::TickImbalance,
        ] {
            let rep = build_information_bars(&candles, kind, Some(80));
            assert!(
                rep.output_bars >= 15,
                "expected >= 15 bars for {kind:?}, got {}",
                rep.output_bars
            );
            assert!(rep
                .bars
                .iter()
                .all(|b| b.high >= b.low && b.volume.to_f64() > 0.0));
        }

        let vpin = compute_vpin_series(&candles, 12);
        assert!(!vpin.buckets.is_empty());
        assert!((0.0..=1.0).contains(&vpin.current_vpin));
        assert!(vpin.peak_vpin >= vpin.current_vpin);
    }
}
