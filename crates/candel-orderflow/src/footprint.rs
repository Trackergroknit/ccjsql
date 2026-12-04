// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::Candle;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootprintCell {
    pub price: f64,
    pub bid_vol: f64,
    pub ask_vol: f64,
    pub delta: f64,
    /// Diagonal Ask[i] >= imbalance_ratio * Bid[i - 1]
    pub buy_imbalance: bool,
    /// Diagonal Bid[i] >= imbalance_ratio * Ask[i + 1]
    pub sell_imbalance: bool,
    pub is_poc: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootprintBar {
    pub timestamp_ns: i64,
    pub bar_delta: f64,
    pub cumulative_delta: f64,
    pub total_volume: f64,
    pub poc_price: f64,
    /// True when 3+ consecutive price cells trigger directional diagonal imbalance
    pub stacked_buy_imbalance: bool,
    pub stacked_sell_imbalance: bool,
    /// True if high or low cell has non-zero volume on both bid & ask (unfinished auction)
    pub unfinished_high: bool,
    pub unfinished_low: bool,
    pub cells: Vec<FootprintCell>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootprintSeries {
    pub step_size: f64,
    pub imbalance_ratio: f64,
    pub cvd_series: Vec<f64>,
    pub bars: Vec<FootprintBar>,
}

/// Constructs Bid×Ask Footprint cluster matrices across a candle slice, computing
/// diagonal 300% imbalances, 3-level stacked imbalances, per-bar POC, unfinished auctions,
/// and running Cumulative Volume Delta (`CVD`).
pub fn compute_footprints(
    candles: &[Candle],
    max_recent_bars: usize,
    target_rows_per_bar: usize,
    imbalance_ratio: f64,
) -> Option<FootprintSeries> {
    if candles.is_empty() {
        return None;
    }

    let ratio = imbalance_ratio.max(1.5);
    let rows_target = target_rows_per_bar.clamp(4, 16) as f64;

    // Estimate uniform price cluster step from median bar range across recent bars
    let recent_start = candles.len().saturating_sub(max_recent_bars.max(1));
    let recent = &candles[recent_start..];
    let mut ranges: Vec<f64> = recent
        .iter()
        .map(|c| (c.high.to_f64() - c.low.to_f64()).max(1e-9))
        .collect();
    ranges.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_range = ranges[ranges.len() / 2];
    let raw_step = (median_range / rows_target).max(1e-6);
    let mag = 10.0_f64.powf(raw_step.log10().floor());
    let norm = raw_step / mag;
    let step_size = if norm <= 1.5 {
        mag
    } else if norm <= 3.5 {
        2.5 * mag
    } else if norm <= 7.5 {
        5.0 * mag
    } else {
        10.0 * mag
    };

    let mut cvd = 0.0;
    let mut cvd_series = Vec::with_capacity(candles.len());
    let mut footprint_bars = Vec::with_capacity(recent.len());

    for (idx, c) in candles.iter().enumerate() {
        let o = c.open.to_f64();
        let h = c.high.to_f64();
        let l = c.low.to_f64();
        let cl = c.close.to_f64();
        let v = c.volume.to_f64().max(0.0);
        let range = (h - l).max(step_size * 0.25);

        // Microstructure Intrabar Buy/Sell attribution model (close location + body impulse)
        let clv = ((cl - l) / (h - l).max(1e-9)).clamp(0.08, 0.92);
        let body_dir = if cl >= o { 1.0 } else { -1.0 };
        let body_ratio = ((cl - o).abs() / range).clamp(0.0, 1.0);
        let aggr_buy_share =
            (0.5 * clv + 0.5 * (0.5 + 0.42 * body_dir * body_ratio)).clamp(0.08, 0.92);
        let bar_buy_total = v * aggr_buy_share;
        let bar_sell_total = (v - bar_buy_total).max(0.0);
        let bar_delta = bar_buy_total - bar_sell_total;
        cvd += bar_delta;
        cvd_series.push(cvd);

        if idx < recent_start {
            continue;
        }

        let low_bin = (l / step_size).floor() as i64;
        let high_bin = (h / step_size).floor() as i64;
        let num_cells = ((high_bin - low_bin + 1) as usize).clamp(1, 22);

        let mut weights = Vec::with_capacity(num_cells);
        let body_mid = (o + cl) * 0.5;
        let sigma = (range * 0.34).max(step_size * 0.65);
        let mut weight_sum = 0.0;

        for r in 0..num_cells {
            let p = ((low_bin + r as i64) as f64 + 0.5) * step_size;
            let z = (p - body_mid) / sigma;
            let w = (-0.5 * z * z).exp() + 0.15;
            weights.push((p, w));
            weight_sum += w;
        }

        let mut cells = Vec::with_capacity(num_cells);
        let mut poc_idx = 0usize;
        let mut poc_vol = -1.0_f64;

        for (r, &(price, w)) in weights.iter().enumerate() {
            let cell_vol = if weight_sum > 1e-12 {
                v * (w / weight_sum)
            } else {
                v / (num_cells as f64)
            };
            let rel_pos = if num_cells > 1 {
                (r as f64) / ((num_cells - 1) as f64)
            } else {
                0.5
            };
            // Upper rungs skew more toward aggressive ask lifts; lower rungs toward aggressive bid hits
            let local_ask_share = (aggr_buy_share * (0.72 + 0.56 * rel_pos)).clamp(0.04, 0.96);
            let ask_vol = cell_vol * local_ask_share;
            let bid_vol = (cell_vol - ask_vol).max(0.0);
            if cell_vol > poc_vol {
                poc_vol = cell_vol;
                poc_idx = r;
            }
            cells.push(FootprintCell {
                price,
                bid_vol,
                ask_vol,
                delta: ask_vol - bid_vol,
                buy_imbalance: false,
                sell_imbalance: false,
                is_poc: false,
            });
        }

        if let Some(poc_cell) = cells.get_mut(poc_idx) {
            poc_cell.is_poc = true;
        }
        let poc_price = cells.get(poc_idx).map(|c| c.price).unwrap_or(cl);

        // Diagonal Bid x Ask Imbalance evaluation:
        // Ask[i] vs Bid[i - 1] for Buy Imbalance; Bid[i] vs Ask[i + 1] for Sell Imbalance
        for i in 0..cells.len() {
            if i > 0 {
                let diag_bid = cells[i - 1].bid_vol;
                if cells[i].ask_vol > 0.0 && cells[i].ask_vol >= ratio * diag_bid.max(1e-6) {
                    cells[i].buy_imbalance = true;
                }
            }
            if i + 1 < cells.len() {
                let diag_ask = cells[i + 1].ask_vol;
                if cells[i].bid_vol > 0.0 && cells[i].bid_vol >= ratio * diag_ask.max(1e-6) {
                    cells[i].sell_imbalance = true;
                }
            }
        }

        let mut max_buy_run = 0usize;
        let mut cur_buy_run = 0usize;
        let mut max_sell_run = 0usize;
        let mut cur_sell_run = 0usize;
        for cell in &cells {
            if cell.buy_imbalance {
                cur_buy_run += 1;
                max_buy_run = max_buy_run.max(cur_buy_run);
            } else {
                cur_buy_run = 0;
            }
            if cell.sell_imbalance {
                cur_sell_run += 1;
                max_sell_run = max_sell_run.max(cur_sell_run);
            } else {
                cur_sell_run = 0;
            }
        }

        let min_sig = v * 0.03;
        let unfinished_low = cells
            .first()
            .map(|c| c.bid_vol > min_sig && c.ask_vol > min_sig)
            .unwrap_or(false);
        let unfinished_high = cells
            .last()
            .map(|c| c.bid_vol > min_sig && c.ask_vol > min_sig)
            .unwrap_or(false);

        footprint_bars.push(FootprintBar {
            timestamp_ns: c.timestamp_ns,
            bar_delta,
            cumulative_delta: cvd,
            total_volume: v,
            poc_price,
            stacked_buy_imbalance: max_buy_run >= 3,
            stacked_sell_imbalance: max_sell_run >= 3,
            unfinished_high,
            unfinished_low,
            cells,
        });
    }

    Some(FootprintSeries {
        step_size,
        imbalance_ratio: ratio,
        cvd_series,
        bars: footprint_bars,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Price, Quantity};

    #[test]
    fn footprint_computes_diagonal_imbalances_poc_and_cvd() {
        let mut bars = Vec::new();
        for i in 0..30 {
            let base = 100.0 + (i as f64) * 0.8;
            bars.push(Candle {
                timestamp_ns: (i as i64) * 60_000_000_000,
                open: Price::from_f64(base),
                high: Price::from_f64(base + 2.2),
                low: Price::from_f64(base - 0.3),
                close: Price::from_f64(base + 2.0),
                volume: Quantity::from_f64(1500.0 + (i as f64) * 50.0),
            });
        }

        let fp = compute_footprints(&bars, 20, 6, 3.0).expect("footprint series");
        assert_eq!(fp.cvd_series.len(), 30);
        assert_eq!(fp.bars.len(), 20);
        assert!(fp.cvd_series.last().copied().unwrap_or(0.0) > 0.0);
        for b in &fp.bars {
            assert!(!b.cells.is_empty());
            assert!(b.cells.iter().any(|c| c.is_poc));
        }
    }
}
