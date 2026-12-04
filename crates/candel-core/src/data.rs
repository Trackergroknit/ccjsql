// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::types::{Candle, Price, Quantity};
use std::io::BufRead;

/// Loads standard `timestamp_ms,open,high,low,close,volume` CSV data into canonical Candles.
pub fn load_ohlcv_csv<R: BufRead>(reader: R) -> Result<Vec<Candle>, String> {
    let mut candles = Vec::new();
    for (idx, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| format!("read error at line {}: {e}", idx + 1))?;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("timestamp") || trimmed.starts_with("time") {
            continue;
        }
        let cols: Vec<&str> = trimmed.split(',').collect();
        if cols.len() < 6 {
            return Err(format!("invalid CSV column count at line {}", idx + 1));
        }
        let ts_raw: i64 = cols[0]
            .trim()
            .parse()
            .map_err(|e| format!("bad timestamp at line {}: {e}", idx + 1))?;
        // Normalize seconds or milliseconds to nanoseconds
        let timestamp_ns = if ts_raw < 10_000_000_000 {
            ts_raw * 1_000_000_000
        } else if ts_raw < 10_000_000_000_000 {
            ts_raw * 1_000_000
        } else {
            ts_raw
        };
        let open: f64 = cols[1]
            .trim()
            .parse()
            .map_err(|e| format!("bad open: {e}"))?;
        let high: f64 = cols[2]
            .trim()
            .parse()
            .map_err(|e| format!("bad high: {e}"))?;
        let low: f64 = cols[3]
            .trim()
            .parse()
            .map_err(|e| format!("bad low: {e}"))?;
        let close: f64 = cols[4]
            .trim()
            .parse()
            .map_err(|e| format!("bad close: {e}"))?;
        let volume: f64 = cols[5]
            .trim()
            .parse()
            .map_err(|e| format!("bad volume: {e}"))?;

        candles.push(Candle {
            timestamp_ns,
            open: Price::from_f64(open),
            high: Price::from_f64(high),
            low: Price::from_f64(low),
            close: Price::from_f64(close),
            volume: Quantity::from_f64(volume),
        });
    }
    Ok(candles)
}

/// Generates deterministic, realistic OHLCV candles for 1M-candle GPU benchmarks and demos.
pub fn generate_synthetic_candles(count: usize, start_price: f64, step_secs: i64) -> Vec<Candle> {
    let mut candles = Vec::with_capacity(count);
    let mut price = start_price;
    let mut state: u64 = 0xC4AD_E100_0000_0001;
    let base_ts_ns: i64 = 1_760_000_000_000_000_000;

    for i in 0..count {
        // Fast deterministic xorshift64*
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let rand =
            ((state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64) / ((1u64 << 53) as f64);
        let delta_pct = (rand - 0.498) * 0.008;
        let open = price;
        let close = (open * (1.0 + delta_pct)).max(1.0);
        let wick_up = open.max(close) * (1.0 + (rand * 0.003));
        let wick_down = open.min(close) * (1.0 - ((1.0 - rand) * 0.003));
        let volume = 10.0 + (rand * 450.0);

        candles.push(Candle {
            timestamp_ns: base_ts_ns + (i as i64) * step_secs * 1_000_000_000,
            open: Price::from_f64(open),
            high: Price::from_f64(wick_up),
            low: Price::from_f64(wick_down),
            close: Price::from_f64(close),
            volume: Quantity::from_f64(volume),
        });
        price = close;
    }
    candles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_csv_and_generates_synthetic_bars() {
        let csv =
            "timestamp,open,high,low,close,volume\n1700000000,100.5,102.0,99.5,101.25,250.5\n";
        let loaded = load_ohlcv_csv(csv.as_bytes()).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].open, Price::from_f64(100.5));

        let synth = generate_synthetic_candles(10_000, 95_000.0, 60);
        assert_eq!(synth.len(), 10_000);
        assert!(synth.iter().all(|c| c.high >= c.low));
    }
}
