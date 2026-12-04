// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::{Candle, Price, Quantity, Symbol, Timeframe};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Packed 48-byte fixed-width binary record per candle (little-endian).
/// 1,000,000 candles = 48 MB on disk with zero schema overhead and minimal RPi 5 wear.
const RECORD_BYTES: usize = 48;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("corrupted candle file (length not a multiple of 48 bytes)")]
    CorruptedFile,
}

/// Ultra-lean, pure-Rust local time-series store for desktop & Raspberry Pi 5.
#[derive(Debug, Clone)]
pub struct LocalCandleStore {
    root: PathBuf,
}

impl LocalCandleStore {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn series_path(&self, symbol: &Symbol, timeframe: Timeframe) -> PathBuf {
        let safe_ex = sanitize_segment(&symbol.exchange);
        let safe_tk = sanitize_segment(&symbol.ticker);
        let safe_tf = sanitize_segment(&timeframe.label());
        self.root
            .join(format!("{safe_ex}_{safe_tk}_{safe_tf}.cndl"))
    }

    /// Merges, deduplicates by timestamp, sorts, and atomically writes candles to disk.
    pub fn upsert(
        &self,
        symbol: &Symbol,
        timeframe: Timeframe,
        incoming: &[Candle],
    ) -> Result<usize, StoreError> {
        let path = self.series_path(symbol, timeframe);
        let mut map: BTreeMap<i64, Candle> = BTreeMap::new();

        if path.exists() {
            for c in read_file(&path)? {
                map.insert(c.timestamp_ns, c);
            }
        }
        for c in incoming {
            map.insert(c.timestamp_ns, *c);
        }

        let tmp_path = path.with_extension("cndl.tmp");
        {
            let file = File::create(&tmp_path)?;
            let mut writer = BufWriter::new(file);
            for candle in map.values() {
                writer.write_all(&encode_candle(candle))?;
            }
            writer.flush()?;
        }
        fs::rename(&tmp_path, &path)?;
        Ok(map.len())
    }

    /// Loads up to `limit` most recent candles for `(symbol, timeframe)`.
    pub fn load_recent(
        &self,
        symbol: &Symbol,
        timeframe: Timeframe,
        limit: usize,
    ) -> Result<Vec<Candle>, StoreError> {
        let path = self.series_path(symbol, timeframe);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let mut all = read_file(&path)?;
        if limit > 0 && all.len() > limit {
            let start = all.len() - limit;
            all = all.split_off(start);
        }
        Ok(all)
    }
}

fn sanitize_segment(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn encode_candle(c: &Candle) -> [u8; RECORD_BYTES] {
    let mut buf = [0u8; RECORD_BYTES];
    buf[0..8].copy_from_slice(&c.timestamp_ns.to_le_bytes());
    buf[8..16].copy_from_slice(&c.open.raw().to_le_bytes());
    buf[16..24].copy_from_slice(&c.high.raw().to_le_bytes());
    buf[24..32].copy_from_slice(&c.low.raw().to_le_bytes());
    buf[32..40].copy_from_slice(&c.close.raw().to_le_bytes());
    buf[40..48].copy_from_slice(&c.volume.0.to_le_bytes());
    buf
}

fn decode_candle(buf: &[u8; RECORD_BYTES]) -> Candle {
    let ts = i64::from_le_bytes(buf[0..8].try_into().expect("8 bytes"));
    let open = i64::from_le_bytes(buf[8..16].try_into().expect("8 bytes"));
    let high = i64::from_le_bytes(buf[16..24].try_into().expect("8 bytes"));
    let low = i64::from_le_bytes(buf[24..32].try_into().expect("8 bytes"));
    let close = i64::from_le_bytes(buf[32..40].try_into().expect("8 bytes"));
    let volume = i64::from_le_bytes(buf[40..48].try_into().expect("8 bytes"));
    Candle {
        timestamp_ns: ts,
        open: Price(open),
        high: Price(high),
        low: Price(low),
        close: Price(close),
        volume: Quantity(volume),
    }
}

fn read_file(path: &Path) -> Result<Vec<Candle>, StoreError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len() as usize;
    if len.rem_euclid(RECORD_BYTES) != 0 {
        return Err(StoreError::CorruptedFile);
    }
    let count = len / RECORD_BYTES;
    let mut reader = BufReader::new(file);
    let mut out = Vec::with_capacity(count);
    let mut buf = [0u8; RECORD_BYTES];
    for _ in 0..count {
        reader.read_exact(&mut buf)?;
        out.push(decode_candle(&buf));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn round_trips_and_deduplicates_binary_candles() {
        let dir = std::env::temp_dir().join(format!("candel_store_test_{}", std::process::id()));
        let store = LocalCandleStore::new(&dir).unwrap();
        let sym = Symbol::new("BINANCE", "BTCUSDT");
        let tf = Timeframe::Minutes(1);

        let bars = generate_synthetic_candles(250, 95_000.0, 60);
        let total = store.upsert(&sym, tf, &bars).unwrap();
        assert_eq!(total, 250);

        // Re-upserting overlapping slice keeps exact count
        let total_again = store.upsert(&sym, tf, &bars[100..250]).unwrap();
        assert_eq!(total_again, 250);

        let recent = store.load_recent(&sym, tf, 50).unwrap();
        assert_eq!(recent.len(), 50);
        assert_eq!(recent[49], bars[249]);

        let _ = fs::remove_dir_all(&dir);
    }
}
