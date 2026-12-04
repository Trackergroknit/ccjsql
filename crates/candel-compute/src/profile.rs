// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::Candle;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeProfileBin {
    pub price_low: f64,
    pub price_high: f64,
    pub price_mid: f64,
    pub buy_volume: f64,
    pub sell_volume: f64,
    pub total_volume: f64,
    pub in_value_area: bool,
    pub is_poc: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeProfileResult {
    pub bins: Vec<VolumeProfileBin>,
    pub poc_price: f64,
    pub vah_price: f64,
    pub val_price: f64,
    pub max_bin_volume: f64,
    pub total_volume: f64,
}

/// Computes institutional Volume Profile (VPVR / FRVP) across a slice of candles,
/// returning buy/sell delta volume per price row, Point of Control (POC), and
/// Value Area High / Low (VAH / VAL, typically 0.70 = 70% of total volume).
pub fn compute_volume_profile(
    candles: &[Candle],
    num_rows: usize,
    value_area_pct: f64,
) -> Option<VolumeProfileResult> {
    if candles.is_empty() {
        return None;
    }
    let rows = num_rows.clamp(8, 200);
    let va_ratio = value_area_pct.clamp(0.10, 0.99);

    let mut min_p = f64::INFINITY;
    let mut max_p = f64::NEG_INFINITY;
    for c in candles {
        let lo = c.low.to_f64();
        let hi = c.high.to_f64();
        if lo < min_p {
            min_p = lo;
        }
        if hi > max_p {
            max_p = hi;
        }
    }
    if !min_p.is_finite() || !max_p.is_finite() {
        return None;
    }
    if (max_p - min_p).abs() < 1e-9 {
        max_p = min_p + (min_p.abs() * 0.01).max(0.01);
    }

    let step = (max_p - min_p) / (rows as f64);
    let mut bins: Vec<VolumeProfileBin> = (0..rows)
        .map(|i| {
            let pl = min_p + (i as f64) * step;
            let ph = pl + step;
            VolumeProfileBin {
                price_low: pl,
                price_high: ph,
                price_mid: (pl + ph) * 0.5,
                buy_volume: 0.0,
                sell_volume: 0.0,
                total_volume: 0.0,
                in_value_area: false,
                is_poc: false,
            }
        })
        .collect();

    let mut total_volume = 0.0;

    for c in candles {
        let vol = c.volume.to_f64().max(0.0);
        if vol <= 0.0 {
            continue;
        }
        let lo = c.low.to_f64();
        let hi = c.high.to_f64();
        let cl = c.close.to_f64();
        let op = c.open.to_f64();

        // Buy/sell volume estimation via close-location value within bar range
        let buy_frac = if (hi - lo) > 1e-12 {
            ((cl - lo) / (hi - lo)).clamp(0.05, 0.95)
        } else if cl >= op {
            0.75
        } else {
            0.25
        };

        let start_bin =
            (((lo - min_p) / step).floor() as isize).clamp(0, (rows - 1) as isize) as usize;
        let end_bin =
            (((hi - min_p) / step).floor() as isize).clamp(0, (rows - 1) as isize) as usize;
        let span_bins = (end_bin.saturating_sub(start_bin) + 1) as f64;
        let per_bin = vol / span_bins;

        for bin in &mut bins[start_bin..=end_bin] {
            let bv = per_bin * buy_frac;
            let sv = per_bin * (1.0 - buy_frac);
            bin.buy_volume += bv;
            bin.sell_volume += sv;
            bin.total_volume += per_bin;
        }
        total_volume += vol;
    }

    // Locate Point of Control (POC)
    let mut poc_idx = 0usize;
    let mut max_bin_volume = 0.0;
    for (i, b) in bins.iter().enumerate() {
        if b.total_volume > max_bin_volume {
            max_bin_volume = b.total_volume;
            poc_idx = i;
        }
    }
    bins[poc_idx].is_poc = true;
    bins[poc_idx].in_value_area = true;

    // Expand Value Area outward from POC until va_ratio of total_volume is captured
    let target_va_vol = total_volume * va_ratio;
    let mut acc_vol = bins[poc_idx].total_volume;
    let mut low_idx = poc_idx;
    let mut high_idx = poc_idx;

    while acc_vol < target_va_vol && (low_idx > 0 || high_idx + 1 < rows) {
        let up_vol = if high_idx + 1 < rows {
            bins[high_idx + 1].total_volume
        } else {
            -1.0
        };
        let dn_vol = if low_idx > 0 {
            bins[low_idx - 1].total_volume
        } else {
            -1.0
        };

        if up_vol >= dn_vol && high_idx + 1 < rows {
            high_idx += 1;
            bins[high_idx].in_value_area = true;
            acc_vol += bins[high_idx].total_volume;
        } else if low_idx > 0 {
            low_idx -= 1;
            bins[low_idx].in_value_area = true;
            acc_vol += bins[low_idx].total_volume;
        } else {
            break;
        }
    }

    let poc_price = bins[poc_idx].price_mid;
    let vah_price = bins[high_idx].price_high;
    let val_price = bins[low_idx].price_low;

    Some(VolumeProfileResult {
        bins,
        poc_price,
        vah_price,
        val_price,
        max_bin_volume,
        total_volume,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn volume_profile_computes_valid_poc_and_value_area() {
        let candles = generate_synthetic_candles(240, 130.0, 900);
        let vp = compute_volume_profile(&candles, 32, 0.70).expect("valid profile");
        assert_eq!(vp.bins.len(), 32);
        assert!(vp.total_volume > 0.0);
        assert!(vp.max_bin_volume > 0.0);
        assert!(vp.val_price <= vp.poc_price && vp.poc_price <= vp.vah_price);

        let sum_bins: f64 = vp.bins.iter().map(|b| b.total_volume).sum();
        assert!((sum_bins - vp.total_volume).abs() / vp.total_volume < 1e-6);
    }
}
