// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Institutional parent-to-child execution slicers (`TWAP`, `VWAP`, `POV`, `Iceberg`,
//! and **Almgren & Chriss (2000)** Optimal Implementation Shortfall trajectory) paired
//! with `FIFO` L1 queue-position simulation and `OFI` adverse-selection toxicity guards.

use candel_core::{Candle, Quantity};

use crate::{ExecAlgoKind, ExecSide};

/// Visible L2 peak fraction (`15%`) for synthetic Iceberg orders (`85%` hidden reserve).
pub const ICEBERG_VISIBLE_PEAK_RATIO: f64 = 0.15;

/// Planned target and achievable quantity for a single horizon slice together with its candle.
#[derive(Debug, Clone)]
pub struct PlannedSlice {
    pub slice_idx: usize,
    pub candle: Candle,
    pub target_slice_qty: f64,
    pub scheduled_fill_qty: f64,
    pub remaining_inventory_pct: f64,
}

/// Microstructure execution state for a single horizon slice.
#[derive(Debug, Clone, Copy)]
pub struct SliceMicrostructure {
    pub reference_mid: f64,
    pub benchmark_vwap: f64,
    pub bar_volume: f64,
    pub ofi_score: f64,
    pub queue_ahead_qty: f64,
    pub displayed_qty: f64,
    pub ofi_toxicity_repeg: bool,
    pub is_maker: bool,
}

/// Maps `horizon_slices` onto the trailing historical candle window (or resamples if shorter).
pub fn extract_horizon_candles(candles: &[Candle], horizon_slices: usize) -> Vec<Candle> {
    let n = horizon_slices.max(1);
    let m = candles.len();
    let mut out: Vec<Candle> = if m >= n {
        candles[m - n..].to_vec()
    } else {
        (0..n)
            .map(|idx| {
                let src_idx = (idx * m) / n;
                candles[src_idx.min(m - 1)]
            })
            .collect()
    };

    // Live exchange / Yahoo feeds frequently emit `volume == 0` on the trailing incomplete bar.
    // Impute zero-volume bars from the mean positive bar volume so single-slice impact never divides by 1e-6.
    let pos_vols: Vec<f64> = candles
        .iter()
        .map(|c| c.volume.to_f64())
        .filter(|v| *v > 0.0)
        .collect();
    if !pos_vols.is_empty() {
        let mean_pos_vol = pos_vols.iter().sum::<f64>() / pos_vols.len() as f64;
        for c in &mut out {
            if c.volume.to_f64() <= 0.0 {
                c.volume = Quantity::from_f64(mean_pos_vol);
            }
        }
    }
    out
}

/// Estimates per-bar log-return volatility `sigma` across the available candle series,
/// blending close-to-close return sample standard deviation with a Parkinson high-low floor.
pub fn estimate_bar_volatility(candles: &[Candle]) -> f64 {
    if candles.is_empty() {
        return 0.005;
    }

    let parkinson_sum: f64 = candles
        .iter()
        .map(|c| {
            let high = c.high.to_f64().max(1e-8);
            let low = c.low.to_f64().max(1e-8);
            if high > low {
                let hl = (high / low).ln();
                (hl * hl) / (4.0 * 2.0_f64.ln())
            } else {
                0.0
            }
        })
        .sum();
    let parkinson_vol = (parkinson_sum / candles.len() as f64).sqrt();

    if candles.len() < 2 {
        return parkinson_vol.clamp(0.0005, 0.25);
    }

    let mut returns = Vec::with_capacity(candles.len() - 1);
    for pair in candles.windows(2) {
        let prev = pair[0].close.to_f64();
        let curr = pair[1].close.to_f64();
        if prev > 0.0 && curr > 0.0 {
            returns.push((curr / prev).ln());
        }
    }

    if returns.len() < 2 {
        return parkinson_vol.clamp(0.0005, 0.25);
    }

    let mean = returns.iter().sum::<f64>() / returns.len() as f64;
    let var = returns
        .iter()
        .map(|r| {
            let d = *r - mean;
            d * d
        })
        .sum::<f64>()
        / (returns.len() - 1) as f64;

    let close_vol = var.sqrt();
    (0.7 * close_vol + 0.3 * parkinson_vol).clamp(0.0005, 0.25)
}

/// Computes Almgren & Chriss (2000) urgency decay rate `kappa = sqrt(lambda * sigma^2 / eta)`,
/// where risk aversion `lambda` scales linearly with `urgency` in `[0.1, 5.0]` and temporary
/// impact parameter `eta` reflects average bar liquidity depth.
pub fn compute_almgren_chriss_kappa(
    sigma: f64,
    urgency: f64,
    total_target_qty: f64,
    avg_bar_volume: f64,
) -> f64 {
    let clamped_urgency = if urgency.is_finite() {
        urgency.clamp(0.1, 5.0)
    } else {
        1.0
    };
    let clean_sigma = sigma.clamp(0.0005, 0.25);
    let participation_ratio = if avg_bar_volume > 1e-6 {
        (total_target_qty / (avg_bar_volume * 16.0)).clamp(0.01, 5.0)
    } else {
        0.1
    };

    // Dimensionless institutional calibration:
    // lambda =lambda_0 * urgency, eta = eta_0 * (1 + 0.25 * sqrt(participation_ratio)).
    // Note participation_ratio is constant for fixed order size & candles, so kappa is strictly
    // monotonic increasing in `urgency` and `sigma`: kappa = sqrt(lambda * sigma^2 / eta).
    let lambda = 0.42 * clamped_urgency;
    let eta = 0.0009 * (1.0 + 0.25 * participation_ratio.sqrt());
    ((lambda * clean_sigma * clean_sigma) / eta).sqrt()
}

/// Computes the exact Almgren & Chriss (2000) remaining inventory trajectory
/// `x_j = X * sinh(kappa * (T - t_j)) / sinh(kappa * T)` for `j = 0..=N` (`T = N`, `t_j = j`).
pub fn almgren_chriss_inventory_trajectory(
    total_qty: f64,
    horizon_slices: usize,
    kappa: f64,
) -> Vec<f64> {
    let n = horizon_slices.max(1);
    let t_total = n as f64;
    let kt = (kappa.max(0.0) * t_total).min(50.0);

    // L'Hopital TWAP limit when kappa * T -> 0
    if kt < 1e-6 {
        return (0..=n)
            .map(|j| total_qty * ((n - j) as f64 / t_total))
            .collect();
    }

    let effective_kappa = kt / t_total;
    let denom = kt.sinh();
    (0..=n)
        .map(|j| {
            if j == 0 {
                total_qty
            } else if j == n {
                0.0
            } else {
                let rem_t = (n - j) as f64;
                total_qty * ((effective_kappa * rem_t).sinh() / denom)
            }
        })
        .collect()
}

/// Splits an Iceberg slice quantity into `(visible_peak_qty, hidden_reserve_qty)` (`15% / 85%`).
#[inline]
pub fn iceberg_peak_and_reserve(slice_qty: f64) -> (f64, f64) {
    let peak = slice_qty * ICEBERG_VISIBLE_PEAK_RATIO;
    let reserve = (slice_qty - peak).max(0.0);
    (peak, reserve)
}

/// Generates the parent-to-child slice schedule across `window` candles for the selected algorithm.
pub fn build_execution_schedule(
    algo: ExecAlgoKind,
    total_qty: f64,
    window: &[Candle],
    kappa: f64,
    max_pov_pct: f64,
) -> Vec<PlannedSlice> {
    let n = window.len().max(1);
    let clean_max_pov = if max_pov_pct.is_finite() {
        max_pov_pct.clamp(0.5, 100.0)
    } else {
        12.0
    };

    match algo {
        ExecAlgoKind::Twap => {
            let uniform_qty = total_qty / n as f64;
            let mut remaining = total_qty;
            window
                .iter()
                .enumerate()
                .map(|(idx, &candle)| {
                    let qty = if idx + 1 == n {
                        remaining.max(0.0)
                    } else {
                        uniform_qty
                    };
                    remaining = (remaining - qty).max(0.0);
                    let rem_pct = if total_qty > 0.0 {
                        (remaining / total_qty) * 100.0
                    } else {
                        0.0
                    };
                    PlannedSlice {
                        slice_idx: idx,
                        candle,
                        target_slice_qty: qty,
                        scheduled_fill_qty: qty,
                        remaining_inventory_pct: rem_pct,
                    }
                })
                .collect()
        }
        ExecAlgoKind::Vwap => {
            // Blend institutional intraday U-shaped auction/midday/close volume profile
            // with realized historical candle volume weights.
            let raw_vols: Vec<f64> = window.iter().map(|c| c.volume.to_f64().max(1e-6)).collect();
            let total_hist_vol: f64 = raw_vols.iter().sum::<f64>().max(1e-6);

            let u_curve: Vec<f64> = (0..n)
                .map(|j| {
                    let u = (j as f64 + 0.5) / n as f64;
                    let centered = 2.0 * u - 1.0;
                    // Classic equity/crypto session U-curve with closing auction ramp
                    1.0 + 1.35 * centered * centered + 0.25 * u * u * u
                })
                .collect();
            let total_u: f64 = u_curve.iter().sum::<f64>().max(1e-6);

            let weights: Vec<f64> = (0..n)
                .map(|j| 0.50 * (u_curve[j] / total_u) + 0.50 * (raw_vols[j] / total_hist_vol))
                .collect();
            let weight_sum: f64 = weights.iter().sum::<f64>().max(1e-9);

            let mut remaining = total_qty;
            window
                .iter()
                .enumerate()
                .map(|(idx, &candle)| {
                    let qty = if idx + 1 == n {
                        remaining.max(0.0)
                    } else {
                        total_qty * (weights[idx] / weight_sum)
                    };
                    remaining = (remaining - qty).max(0.0);
                    let rem_pct = if total_qty > 0.0 {
                        (remaining / total_qty) * 100.0
                    } else {
                        0.0
                    };
                    PlannedSlice {
                        slice_idx: idx,
                        candle,
                        target_slice_qty: qty,
                        scheduled_fill_qty: qty,
                        remaining_inventory_pct: rem_pct,
                    }
                })
                .collect()
        }
        ExecAlgoKind::Pov => {
            // Strictly cap filled slice quantity at `max_pov_pct` of each bar's volume.
            let pov_rate = clean_max_pov / 100.0;
            let bar_vols: Vec<f64> = window.iter().map(|c| c.volume.to_f64().max(0.0)).collect();
            let sum_vol: f64 = bar_vols.iter().sum();

            let mut remaining = total_qty;
            window
                .iter()
                .enumerate()
                .map(|(idx, &candle)| {
                    let v = bar_vols[idx];
                    let desired_qty = if sum_vol > 1e-9 {
                        total_qty * (v / sum_vol)
                    } else {
                        total_qty / n as f64
                    };
                    let target_qty = desired_qty.min(remaining).max(0.0);
                    let pov_cap = pov_rate * v;
                    let fill_qty = target_qty.min(pov_cap).min(remaining).max(0.0);
                    remaining = (remaining - fill_qty).max(0.0);
                    let rem_pct = if total_qty > 0.0 {
                        (remaining / total_qty) * 100.0
                    } else {
                        0.0
                    };
                    PlannedSlice {
                        slice_idx: idx,
                        candle,
                        target_slice_qty: target_qty,
                        scheduled_fill_qty: fill_qty,
                        remaining_inventory_pct: rem_pct,
                    }
                })
                .collect()
        }
        ExecAlgoKind::Iceberg => {
            // Macro liquidity-aware pacing with 15% visible peak + 85% hidden reserve reload.
            let raw_vols: Vec<f64> = window.iter().map(|c| c.volume.to_f64().max(1e-6)).collect();
            let sum_vol: f64 = raw_vols.iter().sum::<f64>().max(1e-6);
            let uniform_w = 1.0 / n as f64;

            let weights: Vec<f64> = raw_vols
                .iter()
                .map(|v| 0.65 * uniform_w + 0.35 * (*v / sum_vol))
                .collect();
            let weight_sum: f64 = weights.iter().sum::<f64>().max(1e-9);

            let mut remaining = total_qty;
            window
                .iter()
                .enumerate()
                .map(|(idx, &candle)| {
                    let qty = if idx + 1 == n {
                        remaining.max(0.0)
                    } else {
                        total_qty * (weights[idx] / weight_sum)
                    };
                    remaining = (remaining - qty).max(0.0);
                    let rem_pct = if total_qty > 0.0 {
                        (remaining / total_qty) * 100.0
                    } else {
                        0.0
                    };
                    PlannedSlice {
                        slice_idx: idx,
                        candle,
                        target_slice_qty: qty,
                        scheduled_fill_qty: qty,
                        remaining_inventory_pct: rem_pct,
                    }
                })
                .collect()
        }
        ExecAlgoKind::AlmgrenChriss => {
            let inv = almgren_chriss_inventory_trajectory(total_qty, n, kappa);
            window
                .iter()
                .enumerate()
                .map(|(idx, &candle)| {
                    let qty = (inv[idx] - inv[idx + 1]).max(0.0);
                    let rem_pct = if total_qty > 0.0 {
                        (inv[idx + 1] / total_qty) * 100.0
                    } else {
                        0.0
                    };
                    PlannedSlice {
                        slice_idx: idx,
                        candle,
                        target_slice_qty: qty,
                        scheduled_fill_qty: qty,
                        remaining_inventory_pct: rem_pct,
                    }
                })
                .collect()
        }
    }
}

/// Evaluates `FIFO` queue-ahead resting depth, bar `OFI` directional toxicity, and passive
/// maker clearability for a single execution slice.
pub fn analyze_slice_microstructure(
    algo: ExecAlgoKind,
    side: ExecSide,
    urgency: f64,
    candle: &Candle,
    filled_qty: f64,
) -> SliceMicrostructure {
    let open = candle.open.to_f64().max(1e-8);
    let high = candle.high.to_f64().max(open);
    let low = candle.low.to_f64().min(open).max(1e-8);
    let close = candle.close.to_f64().clamp(low, high);
    let bar_volume = candle.volume.to_f64().max(1e-6);

    let benchmark_vwap = (high + low + close) / 3.0;
    let reference_mid = 0.5 * (open + benchmark_vwap);

    // Order Flow Imbalance (OFI) estimate combining signed body ratio and Close Location Value (CLV)
    let raw_range = high - low;
    let ofi_score = if raw_range > open * 1e-7 {
        let body_ratio = (close - open) / raw_range;
        let clv = ((close - low) - (high - close)) / raw_range;
        (0.65 * body_ratio + 0.35 * clv).clamp(-1.0, 1.0)
    } else {
        0.0
    };

    // FIFO top-of-book queue-ahead depth shrinks when intrabar range widens
    let rel_range = raw_range / open;
    let l1_depth_frac = (0.10 / (1.0 + 45.0 * rel_range)).clamp(0.025, 0.14);
    let (displayed_qty, queue_multiplier) = if algo == ExecAlgoKind::Iceberg {
        let (peak, _reserve) = iceberg_peak_and_reserve(filled_qty);
        // Iceberg displays only 15% peak on L2, reducing impact signaling while paying
        // slightly deeper cumulative FIFO queue traversal across hidden reserve reloads.
        (peak, 1.30)
    } else {
        (filled_qty, 1.0)
    };
    let queue_ahead_qty = bar_volume * l1_depth_frac * queue_multiplier;

    let clean_urgency = if urgency.is_finite() {
        urgency.clamp(0.1, 5.0)
    } else {
        1.0
    };

    // OFI adverse-selection toxicity detection:
    // - Buy passive resting bid faces toxic sweep when sellers slam through bids (ofi < -thresh)
    //   or runaway momentum leaves passive bid stranded (ofi > runaway_thresh).
    // - Sell passive resting ask faces toxic sweep when buyers lift asks (ofi > +thresh)
    //   or runaway selloff leaves passive ask stranded (ofi < -runaway_thresh).
    let toxic_sweep_thresh = (0.35 - 0.02 * clean_urgency).clamp(0.24, 0.36);
    let runaway_thresh = (0.41 - 0.02 * clean_urgency).clamp(0.28, 0.42);

    let ofi_toxicity_repeg = match side {
        ExecSide::Buy => ofi_score < -toxic_sweep_thresh || ofi_score > runaway_thresh,
        ExecSide::Sell => ofi_score > toxic_sweep_thresh || ofi_score < -runaway_thresh,
    };

    // Passive Maker fill succeeds when:
    // 1. OFI adverse-selection guard does not force an emergency cancel/re-peg,
    // 2. Trader urgency is below aggressive sweep regime (< 3.8), and
    // 3. Available passive touch turnover clears FIFO `queue_ahead_qty + displayed_qty`.
    let passive_touch_capacity = 0.52 * bar_volume;
    let fifo_queue_clears = (queue_ahead_qty + displayed_qty) <= passive_touch_capacity;
    let is_maker = !ofi_toxicity_repeg && clean_urgency < 3.8 && fifo_queue_clears;

    SliceMicrostructure {
        reference_mid,
        benchmark_vwap,
        bar_volume,
        ofi_score,
        queue_ahead_qty,
        displayed_qty,
        ofi_toxicity_repeg,
        is_maker,
    }
}
