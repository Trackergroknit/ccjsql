// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::Candle;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Primary public market-data endpoint (`data-api.binance.vision`) avoiding HTTP 451 geo-blocks,
/// with automatic fallback to `api.binance.com`.
pub const BINANCE_DEPTH_HOSTS: [&str; 2] =
    ["https://data-api.binance.vision", "https://api.binance.com"];

#[derive(Debug, Error)]
pub enum OrderBookError {
    #[error("sequence gap detected: local={local_seq}, incoming_first={incoming_first}")]
    SequenceGap { local_seq: u64, incoming_first: u64 },
    #[error("network/feed error: {0}")]
    Feed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomRung {
    pub price: f64,
    pub bid_size: f64,
    pub ask_size: f64,
    pub cum_bid: f64,
    pub cum_ask: f64,
    /// Normalized intensity [0.0, 1.0] relative to max rung size on ladder
    pub intensity: f64,
    /// True if resting liquidity exceeds 2.5x median rung size (whale wall)
    pub is_wall: bool,
    /// Recent size delta on this rung (negative = pulled liquidity, positive = stacked)
    pub size_velocity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicrostructureSignals {
    /// Orderbook imbalance across top N levels: `(bid - ask) / (bid + ask)` in `[-1.0, 1.0]`
    pub imbalance_ratio: f64,
    pub total_bid_liquidity: f64,
    pub total_ask_liquidity: f64,
    pub spread: f64,
    pub spread_bps: f64,
    pub mid_price: f64,
    /// Weighted micro-price skewed toward tighter/thicker top-of-book side
    pub micro_price: f64,
    pub strongest_bid_wall: Option<(f64, f64)>,
    pub strongest_ask_wall: Option<(f64, f64)>,
    /// Detected rapid liquidity pulls or absorption notes
    pub tape_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomLadderSnapshot {
    pub symbol: String,
    pub source: String,
    pub is_live_l2: bool,
    pub sequence_id: u64,
    pub tick_size: f64,
    pub rungs: Vec<DomRung>,
    pub signals: MicrostructureSignals,
}

/// Fixed-tick B-Tree L2 Orderbook supporting sequence-verified exchange snapshots,
/// incremental WebSocket diffs, and liquidity pull / wall velocity tracking.
#[derive(Debug, Clone)]
pub struct L2OrderBook {
    pub symbol: String,
    pub tick_size: f64,
    pub last_update_id: u64,
    /// Tick key -> resting bid quantity
    bids: BTreeMap<i64, f64>,
    /// Tick key -> resting ask quantity
    asks: BTreeMap<i64, f64>,
    /// Previous snapshot total size per tick for spoofing/pulling velocity detection
    prev_depth: BTreeMap<i64, f64>,
}

impl L2OrderBook {
    pub fn new(symbol: impl Into<String>, tick_size: f64) -> Self {
        Self {
            symbol: symbol.into(),
            tick_size: tick_size.max(1e-6),
            last_update_id: 0,
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            prev_depth: BTreeMap::new(),
        }
    }

    #[inline]
    pub fn price_to_tick(&self, price: f64) -> i64 {
        (price / self.tick_size).round() as i64
    }

    #[inline]
    pub fn tick_to_price(&self, tick: i64) -> f64 {
        (tick as f64) * self.tick_size
    }

    fn snapshot_prev_depth(&mut self) {
        self.prev_depth.clear();
        for (&t, &q) in &self.bids {
            *self.prev_depth.entry(t).or_insert(0.0) += q;
        }
        for (&t, &q) in &self.asks {
            *self.prev_depth.entry(t).or_insert(0.0) += q;
        }
    }

    /// Replaces the entire book from an authoritative REST snapshot.
    pub fn apply_snapshot(&mut self, update_id: u64, bids: &[(f64, f64)], asks: &[(f64, f64)]) {
        self.snapshot_prev_depth();
        self.bids.clear();
        self.asks.clear();
        self.last_update_id = update_id;

        for &(price, qty) in bids {
            if price > 0.0 && qty > 1e-12 {
                let tick = self.price_to_tick(price);
                *self.bids.entry(tick).or_insert(0.0) += qty;
            }
        }
        for &(price, qty) in asks {
            if price > 0.0 && qty > 1e-12 {
                let tick = self.price_to_tick(price);
                *self.asks.entry(tick).or_insert(0.0) += qty;
            }
        }
    }

    /// Applies a sequence-verified WebSocket diff batch (`first_update_id..=final_update_id`).
    pub fn apply_delta(
        &mut self,
        first_update_id: u64,
        final_update_id: u64,
        bid_updates: &[(f64, f64)],
        ask_updates: &[(f64, f64)],
    ) -> Result<bool, OrderBookError> {
        if final_update_id <= self.last_update_id {
            return Ok(false);
        }
        if self.last_update_id > 0 && first_update_id > self.last_update_id + 1 {
            return Err(OrderBookError::SequenceGap {
                local_seq: self.last_update_id,
                incoming_first: first_update_id,
            });
        }

        self.snapshot_prev_depth();

        for &(price, qty) in bid_updates {
            let tick = self.price_to_tick(price);
            if qty <= 1e-12 {
                self.bids.remove(&tick);
            } else {
                self.bids.insert(tick, qty);
            }
        }
        for &(price, qty) in ask_updates {
            let tick = self.price_to_tick(price);
            if qty <= 1e-12 {
                self.asks.remove(&tick);
            } else {
                self.asks.insert(tick, qty);
            }
        }

        self.last_update_id = final_update_id;
        Ok(true)
    }

    pub fn best_bid(&self) -> Option<(f64, f64)> {
        self.bids
            .iter()
            .next_back()
            .map(|(&t, &q)| (self.tick_to_price(t), q))
    }

    pub fn best_ask(&self) -> Option<(f64, f64)> {
        self.asks
            .iter()
            .next()
            .map(|(&t, &q)| (self.tick_to_price(t), q))
    }

    /// Builds a symmetric DOM execution ladder centered on mid-price with `levels_per_side` rungs.
    pub fn build_dom_ladder(
        &self,
        levels_per_side: usize,
        source: &str,
        is_live_l2: bool,
    ) -> DomLadderSnapshot {
        let levels = levels_per_side.clamp(5, 40);
        let best_bid = self.best_bid();
        let best_ask = self.best_ask();

        let (bb_p, bb_q) = best_bid.unwrap_or((100.0, 1.0));
        let (ba_p, ba_q) = best_ask.unwrap_or((bb_p + self.tick_size, 1.0));
        let mid = (bb_p + ba_p) * 0.5;
        let spread = (ba_p - bb_p).max(self.tick_size);
        let spread_bps = if mid > 1e-9 {
            (spread / mid) * 10_000.0
        } else {
            0.0
        };
        let micro_price = if (bb_q + ba_q) > 1e-12 {
            (bb_p * ba_q + ba_p * bb_q) / (bb_q + ba_q)
        } else {
            mid
        };

        // Collect top N asks ascending and top N bids descending
        let top_asks: Vec<(i64, f64)> = self
            .asks
            .iter()
            .take(levels)
            .map(|(&t, &q)| (t, q))
            .collect();
        let top_bids: Vec<(i64, f64)> = self
            .bids
            .iter()
            .rev()
            .take(levels)
            .map(|(&t, &q)| (t, q))
            .collect();

        let mut sizes: Vec<f64> = top_asks
            .iter()
            .chain(top_bids.iter())
            .map(|(_, q)| *q)
            .filter(|q| *q > 0.0)
            .collect();
        sizes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let median_size = if sizes.is_empty() {
            1.0
        } else {
            sizes[sizes.len() / 2].max(1e-9)
        };
        let max_size = sizes.last().copied().unwrap_or(1.0).max(1e-9);
        let wall_threshold = median_size * 2.4;

        let mut ask_rungs_asc = Vec::with_capacity(top_asks.len());
        let mut cum_ask = 0.0;
        let mut strongest_ask_wall: Option<(f64, f64)> = None;
        let mut tape_notes = Vec::new();

        for &(tick, qty) in &top_asks {
            cum_ask += qty;
            let price = self.tick_to_price(tick);
            let prev = self.prev_depth.get(&tick).copied().unwrap_or(qty);
            let vel = qty - prev;
            let is_wall = qty >= wall_threshold && sizes.len() >= 4;
            if is_wall && strongest_ask_wall.map(|(_, wq)| qty > wq).unwrap_or(true) {
                strongest_ask_wall = Some((price, qty));
            }
            if prev > wall_threshold && vel < -0.45 * prev {
                tape_notes.push(format!("Ask wall pulled @ {:.2} ({:.1})", price, vel));
            }
            ask_rungs_asc.push(DomRung {
                price,
                bid_size: 0.0,
                ask_size: qty,
                cum_bid: 0.0,
                cum_ask,
                intensity: (qty / max_size).clamp(0.0, 1.0),
                is_wall,
                size_velocity: vel,
            });
        }

        let mut bid_rungs_desc = Vec::with_capacity(top_bids.len());
        let mut cum_bid = 0.0;
        let mut strongest_bid_wall: Option<(f64, f64)> = None;

        for &(tick, qty) in &top_bids {
            cum_bid += qty;
            let price = self.tick_to_price(tick);
            let prev = self.prev_depth.get(&tick).copied().unwrap_or(qty);
            let vel = qty - prev;
            let is_wall = qty >= wall_threshold && sizes.len() >= 4;
            if is_wall && strongest_bid_wall.map(|(_, wq)| qty > wq).unwrap_or(true) {
                strongest_bid_wall = Some((price, qty));
            }
            if prev > wall_threshold && vel < -0.45 * prev {
                tape_notes.push(format!("Bid wall pulled @ {:.2} ({:.1})", price, vel));
            }
            bid_rungs_desc.push(DomRung {
                price,
                bid_size: qty,
                ask_size: 0.0,
                cum_bid,
                cum_ask: 0.0,
                intensity: (qty / max_size).clamp(0.0, 1.0),
                is_wall,
                size_velocity: vel,
            });
        }

        // Order ladder top-to-bottom (highest ask -> lowest ask -> highest bid -> lowest bid)
        ask_rungs_asc.reverse();
        let mut rungs = Vec::with_capacity(ask_rungs_asc.len() + bid_rungs_desc.len());
        rungs.extend(ask_rungs_asc);
        rungs.extend(bid_rungs_desc);

        let total_liq = cum_bid + cum_ask;
        let imbalance = if total_liq > 1e-12 {
            (cum_bid - cum_ask) / total_liq
        } else {
            0.0
        };

        if imbalance >= 0.28 {
            tape_notes.insert(
                0,
                format!(
                    "Bid-heavy book ({:+.0}% L2 buy pressure)",
                    imbalance * 100.0
                ),
            );
        } else if imbalance <= -0.28 {
            tape_notes.insert(
                0,
                format!(
                    "Offer-heavy book ({:+.0}% L2 sell pressure)",
                    imbalance * 100.0
                ),
            );
        }
        if let Some((wp, wq)) = strongest_ask_wall {
            tape_notes.push(format!("Resting Ask Wall @ {:.2} ({:.2})", wp, wq));
        }
        if let Some((wp, wq)) = strongest_bid_wall {
            tape_notes.push(format!("Resting Bid Wall @ {:.2} ({:.2})", wp, wq));
        }
        tape_notes.truncate(4);

        DomLadderSnapshot {
            symbol: self.symbol.clone(),
            source: source.to_string(),
            is_live_l2,
            sequence_id: self.last_update_id,
            tick_size: self.tick_size,
            rungs,
            signals: MicrostructureSignals {
                imbalance_ratio: imbalance,
                total_bid_liquidity: cum_bid,
                total_ask_liquidity: cum_ask,
                spread,
                spread_bps,
                mid_price: mid,
                micro_price,
                strongest_bid_wall,
                strongest_ask_wall,
                tape_notes,
            },
        }
    }
}

/// Computes an appropriate price ladder grouping tick size for a given market price.
pub fn auto_ladder_tick_size(price: f64) -> f64 {
    if price >= 25_000.0 {
        5.0
    } else if price >= 2_000.0 {
        1.0
    } else if price >= 200.0 {
        0.10
    } else if price >= 20.0 {
        0.05
    } else if price >= 1.0 {
        0.01
    } else {
        0.0005
    }
}

/// Fetches a live L2 orderbook snapshot from Binance Spot (`data-api.binance.vision` primary,
/// `api.binance.com` fallback) or Coinbase Exchange, falling back cleanly to candle-calibrated
/// microstructure depth for Equities/ETFs or offline sessions.
#[cfg(not(target_arch = "wasm32"))]
pub async fn fetch_or_synthesize_l2(
    client: &reqwest::Client,
    exchange: &str,
    ticker: &str,
    candles: &[Candle],
    levels_per_side: usize,
) -> DomLadderSnapshot {
    let last_price = candles.last().map(|c| c.close.to_f64()).unwrap_or(100.0);
    let tick = auto_ladder_tick_size(last_price);
    let sym_key = format!("{exchange}:{ticker}");
    let clean_ticker = ticker.replace(['-', '/'], "").to_uppercase();

    let is_crypto = matches!(
        exchange.to_uppercase().as_str(),
        "BINANCE" | "COINBASE" | "BYBIT" | "HYPERLIQUID" | "CRYPTO"
    ) || clean_ticker.ends_with("USDT")
        || clean_ticker.ends_with("USD");

    if is_crypto {
        // 1. Primary: Binance Vision (`data-api.binance.vision`) -> `api.binance.com` L2 depth REST snapshot
        let binance_sym = if clean_ticker.ends_with("USD") && !clean_ticker.ends_with("USDT") {
            format!("{clean_ticker}T")
        } else if !clean_ticker.ends_with("USDT") && !clean_ticker.ends_with("USDC") {
            format!("{clean_ticker}USDT")
        } else {
            clean_ticker.clone()
        };

        for host in BINANCE_DEPTH_HOSTS {
            let binance_url = format!("{host}/api/v3/depth?symbol={binance_sym}&limit=100");
            if let Ok(resp) = client.get(&binance_url).send().await {
                if resp.status().is_success() {
                    if let Ok(val) = resp.json::<serde_json::Value>().await {
                        let seq = val
                            .get("lastUpdateId")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(1);
                        let bids = parse_price_qty_pairs(val.get("bids"));
                        let asks = parse_price_qty_pairs(val.get("asks"));
                        if !bids.is_empty() && !asks.is_empty() {
                            let mut book = L2OrderBook::new(&sym_key, tick);
                            book.apply_snapshot(seq, &bids, &asks);
                            return book.build_dom_ladder(levels_per_side, "BINANCE L2", true);
                        }
                    }
                }
            }
        }

        // 2. Automatic geo-fallback: Coinbase Exchange Level-2 Orderbook
        let cb_product = if let Some(base) = clean_ticker.strip_suffix("USDT") {
            format!("{base}-USD")
        } else if let Some(base) = clean_ticker.strip_suffix("USD") {
            format!("{base}-USD")
        } else {
            format!("{clean_ticker}-USD")
        };
        let cb_url =
            format!("https://api.exchange.coinbase.com/products/{cb_product}/book?level=2");
        if let Ok(resp) = client.get(&cb_url).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    let seq = val.get("sequence").and_then(|v| v.as_u64()).unwrap_or(1);
                    let bids = parse_price_qty_pairs(val.get("bids"));
                    let asks = parse_price_qty_pairs(val.get("asks"));
                    if !bids.is_empty() && !asks.is_empty() {
                        let mut book = L2OrderBook::new(&sym_key, tick);
                        book.apply_snapshot(seq, &bids, &asks);
                        return book.build_dom_ladder(levels_per_side, "COINBASE L2", true);
                    }
                }
            }
        }
    }

    synthesize_book_from_candles(&sym_key, candles, tick, levels_per_side)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_price_qty_pairs(node: Option<&serde_json::Value>) -> Vec<(f64, f64)> {
    let Some(arr) = node.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for entry in arr {
        if let Some(tuple) = entry.as_array() {
            if tuple.len() >= 2 {
                let p = tuple[0]
                    .as_str()
                    .and_then(|s| s.parse::<f64>().ok())
                    .or_else(|| tuple[0].as_f64())
                    .unwrap_or(0.0);
                let q = tuple[1]
                    .as_str()
                    .and_then(|s| s.parse::<f64>().ok())
                    .or_else(|| tuple[1].as_f64())
                    .unwrap_or(0.0);
                if p > 0.0 && q > 0.0 {
                    out.push((p, q));
                }
            }
        }
    }
    out
}

/// Synthesizes deterministic, microstructure-realistic L2 resting liquidity from recent swing highs/lows
/// and volume shelves when viewing delayed equity feeds or offline markets.
pub fn synthesize_book_from_candles(
    sym_key: &str,
    candles: &[Candle],
    tick: f64,
    levels_per_side: usize,
) -> DomLadderSnapshot {
    let last = candles.last().map(|c| c.close.to_f64()).unwrap_or(100.0);
    let recent = if candles.len() > 40 {
        &candles[candles.len() - 40..]
    } else {
        candles
    };
    let avg_vol = if recent.is_empty() {
        1_000.0
    } else {
        recent.iter().map(|c| c.volume.to_f64()).sum::<f64>() / (recent.len() as f64)
    }
    .max(50.0);

    let swing_hi = recent.iter().map(|c| c.high.to_f64()).fold(last, f64::max);
    let swing_lo = recent.iter().map(|c| c.low.to_f64()).fold(last, f64::min);
    let drift = recent
        .last()
        .zip(recent.first())
        .map(|(l, f)| l.close.to_f64() - f.open.to_f64())
        .unwrap_or(0.0);
    let bull_skew = if drift >= 0.0 { 1.18 } else { 0.85 };
    let bear_skew = if drift < 0.0 { 1.18 } else { 0.85 };

    let base_unit = (avg_vol * 0.012).clamp(5.0, 25_000.0);
    let mut bids = Vec::with_capacity(levels_per_side + 4);
    let mut asks = Vec::with_capacity(levels_per_side + 4);

    let center_tick = (last / tick).round() as i64;
    for i in 1..=(levels_per_side + 4) {
        let b_tick = center_tick - (i as i64) + 1;
        let a_tick = center_tick + (i as i64);
        let bp = (b_tick as f64) * tick;
        let ap = (a_tick as f64) * tick;

        let round_bid_boost = if b_tick.rem_euclid(5) == 0 { 2.75 } else { 1.0 };
        let round_ask_boost = if a_tick.rem_euclid(5) == 0 { 2.65 } else { 1.0 };
        let near_swing_lo = if (bp - swing_lo).abs() <= tick * 2.0 {
            2.4
        } else {
            1.0
        };
        let near_swing_hi = if (ap - swing_hi).abs() <= tick * 2.0 {
            2.4
        } else {
            1.0
        };

        let hash_b = (((b_tick.unsigned_abs().wrapping_mul(2654435761)) % 100) as f64) / 100.0;
        let hash_a = (((a_tick.unsigned_abs().wrapping_mul(2246822519)) % 100) as f64) / 100.0;

        let bq = base_unit * bull_skew * round_bid_boost * near_swing_lo * (0.55 + hash_b * 0.95);
        let aq = base_unit * bear_skew * round_ask_boost * near_swing_hi * (0.55 + hash_a * 0.95);

        if bp > 0.0 {
            bids.push((bp, (bq * 100.0).round() / 100.0));
        }
        asks.push((ap, (aq * 100.0).round() / 100.0));
    }

    let mut book = L2OrderBook::new(sym_key, tick);
    book.apply_snapshot(candles.len() as u64, &bids, &asks);
    book.build_dom_ladder(levels_per_side, "SYNTHETIC L2 DEPTH", false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_verified_l2_book_tracks_deltas_walls_and_gaps() {
        assert_eq!(BINANCE_DEPTH_HOSTS[0], "https://data-api.binance.vision");
        assert_eq!(BINANCE_DEPTH_HOSTS[1], "https://api.binance.com");

        let mut book = L2OrderBook::new("BINANCE:BTCUSDT", 0.5);
        book.apply_snapshot(
            100,
            &[
                (60000.0, 2.0),
                (59999.5, 1.8),
                (59999.0, 12.5), // Whale bid wall
                (59998.5, 1.5),
            ],
            &[
                (60000.5, 1.2),
                (60001.0, 1.4),
                (60001.5, 1.1),
                (60002.0, 1.3),
            ],
        );

        let applied = book
            .apply_delta(101, 102, &[(60000.0, 3.0)], &[(60000.5, 0.0)])
            .unwrap();
        assert!(applied);
        assert_eq!(book.best_bid(), Some((60000.0, 3.0)));
        assert_eq!(book.best_ask(), Some((60001.0, 1.4)));

        // Out-of-order sequence gap must be flagged for re-snapshot
        let gap = book.apply_delta(105, 106, &[], &[]);
        assert!(matches!(gap, Err(OrderBookError::SequenceGap { .. })));

        let dom = book.build_dom_ladder(5, "BINANCE L2", true);
        assert!(dom.signals.imbalance_ratio > 0.35);
        assert_eq!(dom.signals.strongest_bid_wall, Some((59999.0, 12.5)));
    }
}
