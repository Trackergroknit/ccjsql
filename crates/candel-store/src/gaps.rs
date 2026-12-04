// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::Candle;

/// Represents a missing interval between two stored candles for automatic backfill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeGap {
    pub start_ns: i64,
    pub end_ns: i64,
    pub missing_bars: usize,
}

/// Scans a chronologically sorted slice of candles and identifies missing bars
/// for a fixed bar duration `step_ns`.
pub fn detect_gaps(candles: &[Candle], step_ns: i64) -> Vec<TimeGap> {
    if candles.len() < 2 || step_ns <= 0 {
        return Vec::new();
    }
    let mut gaps = Vec::new();
    for pair in candles.windows(2) {
        let prev = pair[0].timestamp_ns;
        let next = pair[1].timestamp_ns;
        let delta = next - prev;
        if delta > step_ns {
            let missing = ((delta / step_ns) - 1) as usize;
            if missing > 0 {
                gaps.push(TimeGap {
                    start_ns: prev + step_ns,
                    end_ns: next - step_ns,
                    missing_bars: missing,
                });
            }
        }
    }
    gaps
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Price, Quantity};

    fn bar_at(ts: i64) -> Candle {
        Candle {
            timestamp_ns: ts,
            open: Price::from_f64(100.0),
            high: Price::from_f64(101.0),
            low: Price::from_f64(99.0),
            close: Price::from_f64(100.5),
            volume: Quantity::from_f64(10.0),
        }
    }

    #[test]
    fn detects_missing_bar_ranges() {
        let step = 60_000_000_000_i64;
        let bars = vec![bar_at(0), bar_at(step), bar_at(step * 5)];
        let gaps = detect_gaps(&bars, step);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].missing_bars, 3);
        assert_eq!(gaps[0].start_ns, step * 2);
        assert_eq!(gaps[0].end_ns, step * 4);
    }
}
