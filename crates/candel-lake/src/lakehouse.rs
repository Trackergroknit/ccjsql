// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Columnar Delta-Varint Tick & L3 Market-By-Order (`MBO`) Lakehouse (`CLK1`) +
//! Cache-Line-Aligned (`#[repr(align(64))]`) Lock-Free SPSC Tick Ring Buffer.

use candel_core::Candle;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::UnsafeCell,
    mem::MaybeUninit,
    sync::atomic::{AtomicUsize, Ordering},
};

const MAGIC_CLK1: &[u8; 4] = b"CLK1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MboSide {
    Bid,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MboAction {
    Add,
    Modify,
    Cancel,
    Trade,
    Clear,
}

impl MboAction {
    fn to_code(self) -> u8 {
        match self {
            Self::Add => 0,
            Self::Modify => 1,
            Self::Cancel => 2,
            Self::Trade => 3,
            Self::Clear => 4,
        }
    }

    fn from_code(c: u8) -> Self {
        match c & 0x07 {
            0 => Self::Add,
            1 => Self::Modify,
            2 => Self::Cancel,
            3 => Self::Trade,
            _ => Self::Clear,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MboEvent {
    pub timestamp_ns: i64,
    pub order_id: u64,
    pub price_1e8: i64,
    pub qty_1e8: i64,
    pub side: MboSide,
    pub action: MboAction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeBlockStats {
    pub symbol: String,
    pub event_count: usize,
    pub trade_events: usize,
    pub book_mutation_events: usize,
    pub min_timestamp_ns: i64,
    pub max_timestamp_ns: i64,
    pub raw_struct_bytes: usize,
    pub columnar_compressed_bytes: usize,
    pub compression_ratio: f64,
    pub bytes_per_event: f64,
    pub sha256_manifest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MboReplaySummary {
    pub stats: LakeBlockStats,
    pub final_best_bid: f64,
    pub final_best_ask: f64,
    pub active_resting_orders: usize,
    pub aggressive_buy_volume: f64,
    pub aggressive_sell_volume: f64,
    pub net_order_flow_imbalance: f64,
    pub cancel_to_fill_ratio: f64,
}

/// Cache-line padded atomic cursor preventing false sharing between producer & consumer cores.
#[repr(align(64))]
struct CacheAlignedAtomic(AtomicUsize);

/// Lock-free Single-Producer Single-Consumer (`SPSC`) ring buffer for sub-microsecond tick ingestion.
pub struct LockFreeTickRing<T, const CAP: usize> {
    head: CacheAlignedAtomic,
    tail: CacheAlignedAtomic,
    slots: [UnsafeCell<MaybeUninit<T>>; CAP],
}

// SAFETY: SPSC synchronization guarantees disjoint slot access via Acquire/Release head & tail atomics.
unsafe impl<T: Send, const CAP: usize> Send for LockFreeTickRing<T, CAP> {}
unsafe impl<T: Send, const CAP: usize> Sync for LockFreeTickRing<T, CAP> {}

impl<T, const CAP: usize> Default for LockFreeTickRing<T, CAP> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const CAP: usize> LockFreeTickRing<T, CAP> {
    pub fn new() -> Self {
        assert!(CAP >= 2, "LockFreeTickRing capacity must be >= 2");
        let slots = std::array::from_fn(|_| UnsafeCell::new(MaybeUninit::uninit()));
        Self {
            head: CacheAlignedAtomic(AtomicUsize::new(0)),
            tail: CacheAlignedAtomic(AtomicUsize::new(0)),
            slots,
        }
    }

    #[inline]
    pub fn try_push(&self, item: T) -> Result<(), T> {
        let tail = self.tail.0.load(Ordering::Relaxed);
        let next_tail = (tail + 1) % CAP;
        if next_tail == self.head.0.load(Ordering::Acquire) {
            return Err(item);
        }
        // SAFETY: Producer exclusively owns `slots[tail]` until `tail` is published with Release ordering.
        unsafe {
            (*self.slots[tail].get()).write(item);
        }
        self.tail.0.store(next_tail, Ordering::Release);
        Ok(())
    }

    #[inline]
    pub fn try_pop(&self) -> Option<T> {
        let head = self.head.0.load(Ordering::Relaxed);
        if head == self.tail.0.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: Consumer exclusively owns `slots[head]` after Acquire check on `tail`.
        let val = unsafe { (*self.slots[head].get()).assume_init_read() };
        let next_head = (head + 1) % CAP;
        self.head.0.store(next_head, Ordering::Release);
        Some(val)
    }

    pub fn len(&self) -> usize {
        let head = self.head.0.load(Ordering::Acquire);
        let tail = self.tail.0.load(Ordering::Acquire);
        if tail >= head {
            tail - head
        } else {
            CAP - head + tail
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<T, const CAP: usize> Drop for LockFreeTickRing<T, CAP> {
    fn drop(&mut self) {
        while self.try_pop().is_some() {}
    }
}

#[inline]
fn zigzag_encode_i64(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

#[inline]
fn zigzag_decode_i64(z: u64) -> i64 {
    ((z >> 1) as i64) ^ (-((z & 1) as i64))
}

#[inline]
fn push_varint_u64(buf: &mut Vec<u8>, mut val: u64) {
    while val >= 0x80 {
        buf.push(((val as u8) & 0x7F) | 0x80);
        val >>= 7;
    }
    buf.push(val as u8);
}

#[inline]
fn read_varint_u64(bytes: &[u8], cursor: &mut usize) -> Result<u64, String> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *cursor >= bytes.len() {
            return Err("unexpected EOF in varint column".to_string());
        }
        let b = bytes[*cursor];
        *cursor += 1;
        result |= ((b & 0x7F) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            return Err("varint overflow".to_string());
        }
    }
}

#[inline]
fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Columnar `.clake` block storing Separate Structure-of-Arrays (`SoA`) delta-varint columns.
#[derive(Debug, Clone)]
pub struct ColumnarLakeBlock {
    pub symbol: String,
    pub payload: Vec<u8>,
    pub stats: LakeBlockStats,
}

impl ColumnarLakeBlock {
    pub fn encode(symbol: impl Into<String>, events: &[MboEvent]) -> Self {
        let sym = symbol.into();
        let n = events.len();

        let mut col_ts = Vec::with_capacity(n * 2);
        let mut col_oid = Vec::with_capacity(n * 2);
        let mut col_px = Vec::with_capacity(n * 2);
        let mut col_qty = Vec::with_capacity(n * 2);
        let mut col_op = Vec::with_capacity(n);

        // Compute lossless column GCD divisors for nanosecond timestamps, 1e-8 prices & 1e-8 quantities
        let mut ts_scale = 0u64;
        let mut px_scale = 0u64;
        let mut qty_scale = 0u64;
        for ev in events {
            ts_scale = gcd_u64(ts_scale, ev.timestamp_ns.unsigned_abs());
            px_scale = gcd_u64(px_scale, ev.price_1e8.unsigned_abs());
            qty_scale = gcd_u64(qty_scale, ev.qty_1e8.unsigned_abs());
        }
        let ts_div = ts_scale.max(1) as i64;
        let px_div = px_scale.max(1) as i64;
        let qty_div = qty_scale.max(1) as i64;

        let mut prev_ts = 0i64;
        let mut prev_oid = 0i64;
        let mut prev_px = 0i64;
        let mut prev_qty = 0i64;

        let mut min_ts = i64::MAX;
        let mut max_ts = i64::MIN;
        let mut trade_events = 0usize;

        for ev in events {
            min_ts = min_ts.min(ev.timestamp_ns);
            max_ts = max_ts.max(ev.timestamp_ns);
            if ev.action == MboAction::Trade {
                trade_events += 1;
            }

            let q_ts = ev.timestamp_ns / ts_div;
            push_varint_u64(&mut col_ts, zigzag_encode_i64(q_ts - prev_ts));
            prev_ts = q_ts;

            let oid_i64 = ev.order_id as i64;
            push_varint_u64(
                &mut col_oid,
                zigzag_encode_i64(oid_i64.wrapping_sub(prev_oid)),
            );
            prev_oid = oid_i64;

            let q_px = ev.price_1e8 / px_div;
            push_varint_u64(&mut col_px, zigzag_encode_i64(q_px - prev_px));
            prev_px = q_px;

            let q_qty = ev.qty_1e8 / qty_div;
            push_varint_u64(&mut col_qty, zigzag_encode_i64(q_qty - prev_qty));
            prev_qty = q_qty;

            let side_bit = match ev.side {
                MboSide::Bid => 0u8,
                MboSide::Ask => 0x08u8,
            };
            col_op.push(side_bit | ev.action.to_code());
        }

        if n == 0 {
            min_ts = 0;
            max_ts = 0;
        }

        let sym_bytes = sym.as_bytes();
        let mut out = Vec::with_capacity(
            32 + col_ts.len() + col_oid.len() + col_px.len() + col_qty.len() + col_op.len(),
        );
        out.extend_from_slice(MAGIC_CLK1);
        push_varint_u64(&mut out, sym_bytes.len() as u64);
        out.extend_from_slice(sym_bytes);
        push_varint_u64(&mut out, n as u64);
        push_varint_u64(&mut out, ts_div as u64);
        push_varint_u64(&mut out, px_div as u64);
        push_varint_u64(&mut out, qty_div as u64);

        for col in [&col_ts, &col_oid, &col_px, &col_qty, &col_op] {
            push_varint_u64(&mut out, col.len() as u64);
            out.extend_from_slice(col);
        }

        let digest = Sha256::digest(&out);
        let mut sha_hex = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut sha_hex, "{b:02x}");
        }

        let raw_bytes = std::mem::size_of_val(events).max(1);
        let comp_bytes = out.len().max(1);
        let stats = LakeBlockStats {
            symbol: sym.clone(),
            event_count: n,
            trade_events,
            book_mutation_events: n.saturating_sub(trade_events),
            min_timestamp_ns: min_ts,
            max_timestamp_ns: max_ts,
            raw_struct_bytes: if n == 0 { 0 } else { raw_bytes },
            columnar_compressed_bytes: out.len(),
            compression_ratio: if n == 0 {
                1.0
            } else {
                raw_bytes as f64 / comp_bytes as f64
            },
            bytes_per_event: if n == 0 {
                0.0
            } else {
                out.len() as f64 / n as f64
            },
            sha256_manifest: sha_hex,
        };

        Self {
            symbol: sym,
            payload: out,
            stats,
        }
    }

    pub fn decode_events(&self) -> Result<Vec<MboEvent>, String> {
        Self::decode_from_bytes(&self.payload).map(|(_, evs)| evs)
    }

    pub fn query_range_ns(&self, start_ns: i64, end_ns: i64) -> Result<Vec<MboEvent>, String> {
        let all = self.decode_events()?;
        Ok(all
            .into_iter()
            .filter(|e| e.timestamp_ns >= start_ns && e.timestamp_ns <= end_ns)
            .collect())
    }

    pub fn decode_from_bytes(bytes: &[u8]) -> Result<(String, Vec<MboEvent>), String> {
        if bytes.len() < 6 || &bytes[..4] != MAGIC_CLK1 {
            return Err("invalid CLK1 lakehouse header".to_string());
        }
        let mut cur = 4usize;
        let sym_len = read_varint_u64(bytes, &mut cur)? as usize;
        if cur + sym_len > bytes.len() {
            return Err("truncated symbol header".to_string());
        }
        let sym = std::str::from_utf8(&bytes[cur..cur + sym_len])
            .map_err(|e| e.to_string())?
            .to_string();
        cur += sym_len;
        let count = read_varint_u64(bytes, &mut cur)? as usize;
        let ts_div = (read_varint_u64(bytes, &mut cur)? as i64).max(1);
        let px_div = (read_varint_u64(bytes, &mut cur)? as i64).max(1);
        let qty_div = (read_varint_u64(bytes, &mut cur)? as i64).max(1);

        let mut slices: [&[u8]; 5] = [&[]; 5];
        for slot in &mut slices {
            let clen = read_varint_u64(bytes, &mut cur)? as usize;
            if cur + clen > bytes.len() {
                return Err("truncated lakehouse column".to_string());
            }
            *slot = &bytes[cur..cur + clen];
            cur += clen;
        }
        if slices[4].len() != count {
            return Err("opcode column length mismatch".to_string());
        }

        let (mut c_ts, mut c_oid, mut c_px, mut c_qty) = (0usize, 0usize, 0usize, 0usize);
        let (mut prev_ts, mut prev_oid, mut prev_px, mut prev_qty) = (0i64, 0i64, 0i64, 0i64);
        let mut out = Vec::with_capacity(count);

        for i in 0..count {
            let d_ts = zigzag_decode_i64(read_varint_u64(slices[0], &mut c_ts)?);
            let ts = prev_ts + d_ts;
            prev_ts = ts;

            let d_oid = zigzag_decode_i64(read_varint_u64(slices[1], &mut c_oid)?);
            let oid_i64 = prev_oid.wrapping_add(d_oid);
            prev_oid = oid_i64;

            let d_px = zigzag_decode_i64(read_varint_u64(slices[2], &mut c_px)?);
            let px = prev_px + d_px;
            prev_px = px;

            let d_qty = zigzag_decode_i64(read_varint_u64(slices[3], &mut c_qty)?);
            let qty = prev_qty + d_qty;
            prev_qty = qty;

            let op_byte = slices[4][i];
            let side = if (op_byte & 0x08) == 0 {
                MboSide::Bid
            } else {
                MboSide::Ask
            };
            let action = MboAction::from_code(op_byte);

            out.push(MboEvent {
                timestamp_ns: ts.saturating_mul(ts_div),
                order_id: oid_i64 as u64,
                price_1e8: px.saturating_mul(px_div),
                qty_1e8: qty.saturating_mul(qty_div),
                side,
                action,
            });
        }
        Ok((sym, out))
    }

    /// Replays all L3 Market-By-Order events through a deterministic order-ID book to compute
    /// best bid/ask, cancel-to-fill ratios, and aggressive order-flow imbalance (`OFI`).
    pub fn replay_l3_microstructure(&self) -> Result<MboReplaySummary, String> {
        let events = self.decode_events()?;
        let mut resting: std::collections::HashMap<u64, (MboSide, i64, i64)> =
            std::collections::HashMap::with_capacity(1024);

        let mut agg_buy = 0.0f64;
        let mut agg_sell = 0.0f64;
        let mut cancels = 0usize;
        let mut trades = 0usize;

        for ev in &events {
            match ev.action {
                MboAction::Add | MboAction::Modify => {
                    resting.insert(ev.order_id, (ev.side, ev.price_1e8, ev.qty_1e8));
                }
                MboAction::Cancel => {
                    cancels += 1;
                    resting.remove(&ev.order_id);
                }
                MboAction::Trade => {
                    trades += 1;
                    let q = (ev.qty_1e8 as f64) * 1e-8;
                    match ev.side {
                        MboSide::Bid => agg_buy += q,
                        MboSide::Ask => agg_sell += q,
                    }
                    if let Some(entry) = resting.get_mut(&ev.order_id) {
                        entry.2 -= ev.qty_1e8;
                        if entry.2 <= 0 {
                            resting.remove(&ev.order_id);
                        }
                    }
                }
                MboAction::Clear => resting.clear(),
            }
        }

        let mut best_bid = 0i64;
        let mut best_ask = i64::MAX;
        for &(side, px, qty) in resting.values() {
            if qty <= 0 {
                continue;
            }
            match side {
                MboSide::Bid => best_bid = best_bid.max(px),
                MboSide::Ask => best_ask = best_ask.min(px),
            }
        }
        if best_ask == i64::MAX {
            best_ask = best_bid;
        }

        Ok(MboReplaySummary {
            stats: self.stats.clone(),
            final_best_bid: (best_bid as f64) * 1e-8,
            final_best_ask: (best_ask as f64) * 1e-8,
            active_resting_orders: resting.len(),
            aggressive_buy_volume: agg_buy,
            aggressive_sell_volume: agg_sell,
            net_order_flow_imbalance: agg_buy - agg_sell,
            cancel_to_fill_ratio: if trades == 0 {
                0.0
            } else {
                cancels as f64 / trades as f64
            },
        })
    }
}

/// Synthesizes a realistic L3 Market-By-Order (`MBO`) event stream from historical OHLCV bars
/// for Lakehouse compression benchmarking and order-queue toxicity replay.
pub fn synthesize_mbo_session_from_candles(
    symbol: &str,
    candles: &[Candle],
    events_per_bar: usize,
) -> ColumnarLakeBlock {
    let per_bar = events_per_bar.clamp(8, 256);
    let mut events = Vec::with_capacity(candles.len() * per_bar);
    let mut next_order_id = 100_000u64;
    let mut live_ids: Vec<u64> = Vec::with_capacity(256);

    for (b_idx, c) in candles.iter().enumerate() {
        let o = c.open.to_f64();
        let h = c.high.to_f64();
        let l = c.low.to_f64();
        let cl = c.close.to_f64();
        let tick = (cl * 0.0002).max(0.01);
        let bull = cl >= o;
        let bar_vol = c.volume.to_f64().max(1.0);
        let step_qty = (bar_vol / (per_bar as f64)).max(0.01);

        for k in 0..per_bar {
            let frac = (k as f64) / (per_bar as f64);
            let mid = if frac < 0.35 {
                o + (if bull { l - o } else { h - o }) * (frac / 0.35)
            } else if frac < 0.75 {
                let p0 = if bull { l } else { h };
                let p1 = if bull { h } else { l };
                p0 + (p1 - p0) * ((frac - 0.35) / 0.40)
            } else {
                let p0 = if bull { h } else { l };
                p0 + (cl - p0) * ((frac - 0.75) / 0.25)
            };

            let quantized = ((mid / tick).round() * tick).max(tick);
            let ts_ns = c.timestamp_ns.saturating_add((k as i64) * 15_000_000);
            let selector = (b_idx * 31 + k * 17) % 10;

            match selector {
                0..=4 => {
                    next_order_id += 1;
                    let is_bid = (k % 2) == 0;
                    let px = if is_bid {
                        quantized - tick
                    } else {
                        quantized + tick
                    };
                    if live_ids.len() < 128 {
                        live_ids.push(next_order_id);
                    }
                    events.push(MboEvent {
                        timestamp_ns: ts_ns,
                        order_id: next_order_id,
                        price_1e8: (px * 1e8).round() as i64,
                        qty_1e8: (step_qty * 1.4 * 1e8).round() as i64,
                        side: if is_bid { MboSide::Bid } else { MboSide::Ask },
                        action: MboAction::Add,
                    });
                }
                5 | 6 if !live_ids.is_empty() => {
                    let idx = (b_idx + k) % live_ids.len();
                    let oid = live_ids.swap_remove(idx);
                    events.push(MboEvent {
                        timestamp_ns: ts_ns,
                        order_id: oid,
                        price_1e8: (quantized * 1e8).round() as i64,
                        qty_1e8: 0,
                        side: if (k % 2) == 0 {
                            MboSide::Bid
                        } else {
                            MboSide::Ask
                        },
                        action: MboAction::Cancel,
                    });
                }
                _ => {
                    let oid = live_ids.last().copied().unwrap_or(next_order_id);
                    let aggr_buy = if bull { k % 3 != 0 } else { k % 3 == 0 };
                    events.push(MboEvent {
                        timestamp_ns: ts_ns,
                        order_id: oid,
                        price_1e8: (quantized * 1e8).round() as i64,
                        qty_1e8: (step_qty * 1e8).round() as i64,
                        side: if aggr_buy { MboSide::Bid } else { MboSide::Ask },
                        action: MboAction::Trade,
                    });
                }
            }
        }
    }

    ColumnarLakeBlock::encode(symbol, &events)
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn columnar_lake_block_roundtrips_l3_mbo_with_over_3x_compression() {
        let candles = generate_synthetic_candles(120, 145.0, 900);
        let block = synthesize_mbo_session_from_candles("NASDAQ:NVDA", &candles, 32);
        assert_eq!(block.stats.event_count, 120 * 32);
        assert!(
            block.stats.compression_ratio > 3.0,
            "expected >3x compression, got {:.2}x",
            block.stats.compression_ratio
        );

        let decoded = block.decode_events().expect("decode CLK1");
        assert_eq!(decoded.len(), 120 * 32);

        let replay = block.replay_l3_microstructure().expect("L3 replay");
        assert!(replay.aggressive_buy_volume > 0.0);
        assert!(replay.cancel_to_fill_ratio > 0.1);
    }

    #[test]
    fn lock_free_spsc_ring_pushes_and_drains_without_loss() {
        let ring: LockFreeTickRing<u64, 16> = LockFreeTickRing::new();
        for i in 0..15 {
            assert!(ring.try_push(i * 10).is_ok());
        }
        assert!(ring.try_push(999).is_err());
        for i in 0..15 {
            assert_eq!(ring.try_pop(), Some(i * 10));
        }
        assert_eq!(ring.try_pop(), None);
    }
}
