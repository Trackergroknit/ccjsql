// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::Candle;
use serde::{Deserialize, Serialize};

const TPO_LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TpoRow {
    pub price_low: f64,
    pub price_high: f64,
    pub price_mid: f64,
    /// Compact letter sequence (e.g. `"ABCFGH"`) visiting this price bracket
    pub letters: String,
    pub tpo_count: usize,
    pub is_poc: bool,
    pub in_value_area: bool,
    /// Visited by exactly 1 period strictly inside the session high/low extremes
    pub is_single_print: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TpoSessionProfile {
    pub session_start_ns: i64,
    pub session_end_ns: i64,
    pub high: f64,
    pub low: f64,
    pub poc_price: f64,
    pub vah_price: f64,
    pub val_price: f64,
    /// Initial Balance High/Low (first 2 30m periods `A` + `B`)
    pub ib_high: f64,
    pub ib_low: f64,
    /// True if extreme row has >= 2 TPOs (unfinished / poor structure)
    pub poor_high: bool,
    pub poor_low: bool,
    /// True if a historical session's POC has NOT yet been traded through by subsequent sessions
    pub naked_poc: bool,
    pub rows: Vec<TpoRow>,
}

/// Computes CME-style 30-minute lettered TPO Market Profiles across sessions in `candles`,
/// including Initial Balance (`IBH`/`IBL`), 70% TPO Value Area, Single Prints, Poor Highs/Lows,
/// and Naked POC rays extended until tested by future price action.
pub fn compute_tpo_profiles(candles: &[Candle], num_rows: usize) -> Vec<TpoSessionProfile> {
    if candles.len() < 4 {
        return Vec::new();
    }
    let rows_count = num_rows.clamp(14, 48);
    const DAY_NS: i64 = 86_400_000_000_000;
    const PERIOD_30M_NS: i64 = 1_800_000_000_000;

    // Group bars into UTC daily sessions (or 48-bar synthetic chunks on daily/weekly timeframes)
    let bar_dt = (candles[1].timestamp_ns - candles[0].timestamp_ns).abs();
    let mut sessions: Vec<&[Candle]> = Vec::new();

    if bar_dt >= DAY_NS {
        let chunk = 26;
        let start = candles.len().saturating_sub(chunk * 3);
        for slice in candles[start..].chunks(chunk) {
            if slice.len() >= 4 {
                sessions.push(slice);
            }
        }
    } else {
        let mut s_idx = 0usize;
        for i in 1..candles.len() {
            let prev_day = candles[i - 1].timestamp_ns.div_euclid(DAY_NS);
            let cur_day = candles[i].timestamp_ns.div_euclid(DAY_NS);
            if cur_day != prev_day {
                if i - s_idx >= 3 {
                    sessions.push(&candles[s_idx..i]);
                }
                s_idx = i;
            }
        }
        if candles.len() - s_idx >= 2 {
            sessions.push(&candles[s_idx..]);
        }
        if sessions.len() > 4 {
            sessions = sessions[sessions.len() - 4..].to_vec();
        }
    }

    let mut built = Vec::with_capacity(sessions.len());

    for slice in &sessions {
        let session_start_ns = slice.first().map(|c| c.timestamp_ns).unwrap_or(0);
        let session_end_ns = slice.last().map(|c| c.timestamp_ns).unwrap_or(0);
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for c in *slice {
            lo = lo.min(c.low.to_f64());
            hi = hi.max(c.high.to_f64());
        }
        if !lo.is_finite() || !hi.is_finite() {
            continue;
        }
        if (hi - lo).abs() < 1e-9 {
            hi = lo + 1.0;
        }
        let bin_h = (hi - lo) / (rows_count as f64);

        let mut row_letters: Vec<Vec<char>> = vec![Vec::new(); rows_count];
        let mut ib_high = f64::NEG_INFINITY;
        let mut ib_low = f64::INFINITY;

        for (b_idx, c) in slice.iter().enumerate() {
            let period_idx = if bar_dt < DAY_NS && bar_dt > 0 {
                (((c.timestamp_ns - session_start_ns).max(0)) / PERIOD_30M_NS) as usize
            } else {
                b_idx
            };
            let ch = TPO_LETTERS[period_idx.min(TPO_LETTERS.len() - 1)] as char;
            if period_idx <= 1 {
                ib_high = ib_high.max(c.high.to_f64());
                ib_low = ib_low.min(c.low.to_f64());
            }

            let c_lo = c.low.to_f64();
            let c_hi = c.high.to_f64();
            let start_bin =
                (((c_lo - lo) / bin_h).floor() as isize).clamp(0, rows_count as isize - 1) as usize;
            let end_bin =
                (((c_hi - lo) / bin_h).floor() as isize).clamp(0, rows_count as isize - 1) as usize;

            for slot in &mut row_letters[start_bin..=end_bin] {
                if slot.last().copied() != Some(ch) {
                    slot.push(ch);
                }
            }
        }

        if !ib_high.is_finite() {
            ib_high = hi;
            ib_low = lo;
        }

        let mut poc_idx = 0usize;
        let mut max_tpo = 0usize;
        let mut total_tpos = 0usize;
        for (idx, letters) in row_letters.iter().enumerate() {
            total_tpos += letters.len();
            if letters.len() > max_tpo {
                max_tpo = letters.len();
                poc_idx = idx;
            }
        }

        // Expand 70% TPO Value Area around POC
        let target_va = ((total_tpos as f64) * 0.70).ceil() as usize;
        let mut va_lo = poc_idx;
        let mut va_hi = poc_idx;
        let mut acc_tpo = row_letters[poc_idx].len();

        while acc_tpo < target_va && (va_lo > 0 || va_hi + 1 < rows_count) {
            let up_cnt = if va_hi + 1 < rows_count {
                row_letters[va_hi + 1].len()
            } else {
                0
            };
            let dn_cnt = if va_lo > 0 {
                row_letters[va_lo - 1].len()
            } else {
                0
            };
            if va_hi + 1 < rows_count && (up_cnt >= dn_cnt || va_lo == 0) {
                va_hi += 1;
                acc_tpo += up_cnt;
            } else if va_lo > 0 {
                va_lo -= 1;
                acc_tpo += dn_cnt;
            } else {
                break;
            }
        }

        let mut rows = Vec::with_capacity(rows_count);
        for (idx, letters) in row_letters.into_iter().enumerate() {
            let p_lo = lo + (idx as f64) * bin_h;
            let p_hi = p_lo + bin_h;
            let count = letters.len();
            let s: String = letters.into_iter().collect();
            let is_single_print = count == 1 && idx > 1 && idx + 2 < rows_count;
            rows.push(TpoRow {
                price_low: p_lo,
                price_high: p_hi,
                price_mid: (p_lo + p_hi) * 0.5,
                letters: s,
                tpo_count: count,
                is_poc: idx == poc_idx,
                in_value_area: idx >= va_lo && idx <= va_hi,
                is_single_print,
            });
        }

        let poor_low = rows.first().map(|r| r.tpo_count >= 2).unwrap_or(false);
        let poor_high = rows.last().map(|r| r.tpo_count >= 2).unwrap_or(false);
        let poc_price = rows[poc_idx].price_mid;
        let val_price = rows[va_lo].price_low;
        let vah_price = rows[va_hi].price_high;

        built.push(TpoSessionProfile {
            session_start_ns,
            session_end_ns,
            high: hi,
            low: lo,
            poc_price,
            vah_price,
            val_price,
            ib_high,
            ib_low,
            poor_high,
            poor_low,
            naked_poc: false,
            rows,
        });
    }

    // Mark historical Naked POCs (untested by any subsequent session's [low..=high])
    let n = built.len();
    for i in 0..n.saturating_sub(1) {
        let poc = built[i].poc_price;
        let tested = built[(i + 1)..]
            .iter()
            .any(|later| poc >= later.low && poc <= later.high);
        built[i].naked_poc = !tested;
    }

    built
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Price, Quantity};

    #[test]
    fn tpo_profile_builds_letters_ib_value_area_and_naked_poc() {
        let mut candles = Vec::new();
        let day_ns = 86_400_000_000_000_i64;
        let step_15m = 900_000_000_000_i64;
        // Session 1 around 100..106
        for i in 0..24 {
            let p = 100.0 + ((i % 8) as f64) * 0.75;
            candles.push(Candle {
                timestamp_ns: day_ns * 10 + (i as i64) * step_15m,
                open: Price::from_f64(p),
                high: Price::from_f64(p + 0.8),
                low: Price::from_f64(p - 0.5),
                close: Price::from_f64(p + 0.2),
                volume: Quantity::from_f64(500.0),
            });
        }
        // Session 2 gaps higher around 115..120 so Session 1's POC stays a Naked POC
        for i in 0..24 {
            let p = 115.0 + ((i % 6) as f64) * 0.8;
            candles.push(Candle {
                timestamp_ns: day_ns * 11 + (i as i64) * step_15m,
                open: Price::from_f64(p),
                high: Price::from_f64(p + 0.9),
                low: Price::from_f64(p - 0.4),
                close: Price::from_f64(p + 0.3),
                volume: Quantity::from_f64(650.0),
            });
        }

        let profiles = compute_tpo_profiles(&candles, 20);
        assert_eq!(profiles.len(), 2);
        assert!(profiles[0].naked_poc, "Session 1 POC should remain naked");
        assert!(profiles[0].vah_price >= profiles[0].poc_price);
        assert!(profiles[0].poc_price >= profiles[0].val_price);
        assert!(profiles[0].rows.iter().any(|r| r.letters.contains('A')));
    }
}
