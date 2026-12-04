// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Multi-exchange live WebSocket wire normalizer (`Binance`, `Coinbase Exchange`,
//! `Bybit v5`, `Hyperliquid L1`, and `SyntheticPulse`) producing unified L1/trade
//! [`NormalizedTickDto`] records with signed CVD delta, Stoikov micro-price, and
//! top-of-book imbalance percentage.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Supported live WebSocket streaming venues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamVenue {
    Binance,
    Coinbase,
    Bybit,
    Hyperliquid,
    SyntheticPulse,
}

/// Canonical normalized trade/quote tick emitted across heterogeneous exchange WebSocket feeds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedTickDto {
    pub venue: StreamVenue,
    pub symbol: String,
    pub timestamp_ms: i64,
    pub price: f64,
    pub size: f64,
    pub is_buyer_maker: bool, // true = aggressive sell hit resting bid; false = aggressive buy lifted ask
    pub signed_cvd_delta: f64, // +size for aggressive buy, -size for aggressive sell
    pub best_bid: Option<f64>,
    pub best_ask: Option<f64>,
    pub micro_price: Option<f64>,
    pub book_imbalance_pct: Option<f64>, // [-100.0, +100.0]
}

/// Parses a raw exchange WebSocket JSON frame (`Binance`, `Coinbase Exchange`, `Bybit v5`,
/// `Hyperliquid L1`, or `SyntheticPulse`) into zero or more [`NormalizedTickDto`] events.
pub fn parse_exchange_ws_frame(raw_json: &str) -> Result<Vec<NormalizedTickDto>, String> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Err("Empty WebSocket frame payload.".to_string());
    }

    let root: Value = serde_json::from_str(trimmed)
        .map_err(|e| format!("Invalid WebSocket JSON payload: {e}"))?;

    let Some(obj) = root.as_object() else {
        return Err("Expected top-level JSON object in WebSocket frame.".to_string());
    };

    // Pass-through already-normalized SyntheticPulse / NormalizedTickDto payloads.
    if obj.contains_key("venue") && obj.contains_key("signed_cvd_delta") {
        let dto: NormalizedTickDto = serde_json::from_value(root)
            .map_err(|e| format!("Invalid NormalizedTickDto frame: {e}"))?;
        return Ok(vec![dto]);
    }

    // Benign subscription acknowledgments / ping-pong heartbeats return empty batch.
    if is_control_or_heartbeat_frame(obj) {
        return Ok(Vec::new());
    }

    // 1. Bybit Unified v5 (`"topic": "publicTrade..."` or `"topic": "orderbook..."`)
    if let Some(topic) = obj.get("topic").and_then(Value::as_str) {
        return parse_bybit_v5_frame(topic, obj);
    }

    // 2. Hyperliquid L1 (`"channel": "trades"` or `"channel": "l2Book"`)
    if let Some(channel) = obj.get("channel").and_then(Value::as_str) {
        return parse_hyperliquid_frame(channel, obj);
    }

    // 3. Coinbase Exchange (`"type": "ticker" | "match" | "last_match"`)
    if let Some(msg_type) = obj.get("type").and_then(Value::as_str) {
        if matches!(msg_type, "ticker" | "match" | "last_match") || obj.contains_key("product_id") {
            return parse_coinbase_frame(msg_type, obj);
        }
    }

    // 4. Binance (unwrap combined stream wrapper `{"stream": "...", "data": {...}}` if present)
    let (stream_name, payload) = if let (Some(stream), Some(inner)) = (
        obj.get("stream").and_then(Value::as_str),
        obj.get("data").and_then(Value::as_object),
    ) {
        (Some(stream), inner)
    } else {
        (None, obj)
    };

    parse_binance_frame(stream_name, payload)
}

fn is_control_or_heartbeat_frame(obj: &serde_json::Map<String, Value>) -> bool {
    if let Some(t) = obj.get("type").and_then(Value::as_str) {
        if matches!(t, "subscriptions" | "heartbeat" | "pong" | "subscribed") {
            return true;
        }
    }
    if let Some(op) = obj.get("op").and_then(Value::as_str) {
        if matches!(op, "subscribe" | "unsubscribe" | "ping" | "pong") {
            return true;
        }
    }
    if let Some(ch) = obj.get("channel").and_then(Value::as_str) {
        if matches!(ch, "subscriptionResponse" | "pong" | "heartbeat") {
            return true;
        }
    }
    obj.contains_key("result") && obj.contains_key("id") && obj.len() <= 3
}

fn parse_binance_frame(
    stream_name: Option<&str>,
    obj: &serde_json::Map<String, Value>,
) -> Result<Vec<NormalizedTickDto>, String> {
    let event_type = obj.get("e").and_then(Value::as_str);
    let inferred_symbol = obj
        .get("s")
        .and_then(Value::as_str)
        .map(str::to_ascii_uppercase)
        .or_else(|| {
            stream_name
                .and_then(|s| s.split('@').next())
                .filter(|prefix| !prefix.is_empty())
                .map(str::to_ascii_uppercase)
        });

    let ts_ms = obj
        .get("T")
        .and_then(val_to_i64)
        .or_else(|| obj.get("E").and_then(val_to_i64))
        .unwrap_or(0);

    // Binance `aggTrade` / `trade`
    if matches!(event_type, Some("aggTrade" | "trade")) {
        let symbol = inferred_symbol
            .ok_or_else(|| "Binance trade frame missing symbol field 's'.".to_string())?;
        let price = req_positive_f64(obj.get("p"), "Binance trade price 'p'")?;
        let size = req_nonneg_f64(obj.get("q"), "Binance trade size 'q'")?;
        let is_buyer_maker = obj.get("m").and_then(Value::as_bool).unwrap_or(false);
        let signed_cvd_delta = compute_signed_cvd(size, is_buyer_maker);

        return Ok(vec![NormalizedTickDto {
            venue: StreamVenue::Binance,
            symbol,
            timestamp_ms: ts_ms,
            price,
            size,
            is_buyer_maker,
            signed_cvd_delta,
            best_bid: None,
            best_ask: None,
            micro_price: None,
            book_imbalance_pct: None,
        }]);
    }

    // Binance `bookTicker` (`"b"`, `"B"`, `"a"`, `"A"` scalars, with or without `"e": "bookTicker"`)
    if event_type == Some("bookTicker")
        || (obj.get("b").is_some_and(|v| !v.is_array())
            && obj.get("a").is_some_and(|v| !v.is_array())
            && (obj.contains_key("B") || obj.contains_key("A")))
    {
        let symbol = inferred_symbol.unwrap_or_else(|| "UNKNOWN".to_string());
        let bid = req_positive_f64(obj.get("b"), "Binance bookTicker best bid 'b'")?;
        let bid_qty = opt_nonneg_f64(obj.get("B")).unwrap_or(0.0);
        let ask = req_positive_f64(obj.get("a"), "Binance bookTicker best ask 'a'")?;
        let ask_qty = opt_nonneg_f64(obj.get("A")).unwrap_or(0.0);

        let (micro, imb) = compute_l1_micro_and_imbalance(bid, bid_qty, ask, ask_qty);
        let price = micro.unwrap_or(0.5 * (bid + ask));
        let is_buyer_maker = imb.unwrap_or(0.0) < 0.0;

        return Ok(vec![NormalizedTickDto {
            venue: StreamVenue::Binance,
            symbol,
            timestamp_ms: ts_ms,
            price,
            size: 0.0,
            is_buyer_maker,
            signed_cvd_delta: 0.0,
            best_bid: Some(bid),
            best_ask: Some(ask),
            micro_price: micro,
            book_imbalance_pct: imb,
        }]);
    }

    // Binance partial depth (`"bids"` / `"asks"`) or diff depth (`"e": "depthUpdate"` with `"b"` / `"a"` arrays)
    let bids_val = obj.get("bids").or_else(|| obj.get("b"));
    let asks_val = obj.get("asks").or_else(|| obj.get("a"));
    if let (Some(Value::Array(bids_arr)), Some(Value::Array(asks_arr))) = (bids_val, asks_val) {
        let symbol = inferred_symbol.unwrap_or_else(|| "UNKNOWN".to_string());
        return build_book_tick(
            StreamVenue::Binance,
            symbol,
            ts_ms,
            extract_best_level(bids_arr, true),
            extract_best_level(asks_arr, false),
        );
    }

    Err("Unrecognized WebSocket frame schema.".to_string())
}

fn parse_coinbase_frame(
    msg_type: &str,
    obj: &serde_json::Map<String, Value>,
) -> Result<Vec<NormalizedTickDto>, String> {
    if !matches!(msg_type, "ticker" | "match" | "last_match") {
        return Err(format!("Unsupported Coinbase frame type '{msg_type}'."));
    }

    let symbol = obj
        .get("product_id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Coinbase frame missing 'product_id'.".to_string())?
        .to_string();

    let price = req_positive_f64(obj.get("price"), "Coinbase 'price'")?;
    let size = opt_nonneg_f64(obj.get("last_size"))
        .or_else(|| opt_nonneg_f64(obj.get("size")))
        .unwrap_or(0.0);

    // On Coinbase Exchange `match` & `ticker`, `"side"` denotes the resting maker side:
    // `"buy"` -> resting bid was hit by aggressive seller (`is_buyer_maker = true`);
    // `"sell"` -> resting ask was lifted by aggressive buyer (`is_buyer_maker = false`).
    let is_buyer_maker = obj
        .get("side")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("buy"));
    let signed_cvd_delta = compute_signed_cvd(size, is_buyer_maker);

    let timestamp_ms = obj
        .get("time")
        .and_then(|v| val_to_i64(v).or_else(|| v.as_str().and_then(parse_rfc3339_to_ms)))
        .or_else(|| obj.get("sequence").and_then(val_to_i64))
        .unwrap_or(0);

    let best_bid = opt_positive_f64(obj.get("best_bid"));
    let best_ask = opt_positive_f64(obj.get("best_ask"));
    let bid_sz = opt_nonneg_f64(obj.get("best_bid_size"));
    let ask_sz = opt_nonneg_f64(obj.get("best_ask_size"));

    let (micro_price, book_imbalance_pct) = match (best_bid, best_ask) {
        (Some(bid), Some(ask)) => match (bid_sz, ask_sz) {
            (Some(bs), Some(as_)) if bs + as_ > 1e-12 => {
                compute_l1_micro_and_imbalance(bid, bs, ask, as_)
            }
            _ => (Some(0.5 * (bid + ask)), None),
        },
        _ => (None, None),
    };

    Ok(vec![NormalizedTickDto {
        venue: StreamVenue::Coinbase,
        symbol,
        timestamp_ms,
        price,
        size,
        is_buyer_maker,
        signed_cvd_delta,
        best_bid,
        best_ask,
        micro_price,
        book_imbalance_pct,
    }])
}

fn parse_bybit_v5_frame(
    topic: &str,
    obj: &serde_json::Map<String, Value>,
) -> Result<Vec<NormalizedTickDto>, String> {
    let fallback_ts = obj
        .get("ts")
        .and_then(val_to_i64)
        .or_else(|| obj.get("cts").and_then(val_to_i64))
        .unwrap_or(0);
    let topic_symbol = topic.rsplit('.').next().filter(|s| !s.is_empty());

    if topic.starts_with("publicTrade") {
        let trades = obj
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| "Bybit publicTrade frame missing 'data' array.".to_string())?;

        let mut out = Vec::with_capacity(trades.len());
        for entry in trades {
            let Some(t_obj) = entry.as_object() else {
                return Err("Bybit publicTrade item must be a JSON object.".to_string());
            };
            let symbol = t_obj
                .get("s")
                .and_then(Value::as_str)
                .or(topic_symbol)
                .ok_or_else(|| "Bybit publicTrade item missing symbol 's'.".to_string())?
                .to_string();
            let price = req_positive_f64(t_obj.get("p"), "Bybit trade price 'p'")?;
            let size = req_nonneg_f64(t_obj.get("v"), "Bybit trade size 'v'")?;
            // Bybit v5 `"S"` is taker aggressor side (`"Buy"` or `"Sell"`).
            let taker_side = t_obj.get("S").and_then(Value::as_str).unwrap_or("Buy");
            let is_buyer_maker = taker_side.eq_ignore_ascii_case("sell");
            let signed_cvd_delta = compute_signed_cvd(size, is_buyer_maker);
            let timestamp_ms = t_obj.get("T").and_then(val_to_i64).unwrap_or(fallback_ts);

            out.push(NormalizedTickDto {
                venue: StreamVenue::Bybit,
                symbol,
                timestamp_ms,
                price,
                size,
                is_buyer_maker,
                signed_cvd_delta,
                best_bid: None,
                best_ask: None,
                micro_price: None,
                book_imbalance_pct: None,
            });
        }
        return Ok(out);
    }

    if topic.starts_with("orderbook") {
        let data_obj = obj
            .get("data")
            .and_then(|d| {
                d.as_object()
                    .or_else(|| d.as_array().and_then(|arr| arr.first()?.as_object()))
            })
            .ok_or_else(|| "Bybit orderbook frame missing 'data' object.".to_string())?;

        let symbol = data_obj
            .get("s")
            .and_then(Value::as_str)
            .or(topic_symbol)
            .unwrap_or("UNKNOWN")
            .to_string();
        let bids = data_obj.get("b").and_then(Value::as_array);
        let asks = data_obj.get("a").and_then(Value::as_array);

        let best_bid = bids.and_then(|arr| extract_best_level(arr, true));
        let best_ask = asks.and_then(|arr| extract_best_level(arr, false));

        return build_book_tick(StreamVenue::Bybit, symbol, fallback_ts, best_bid, best_ask);
    }

    Err(format!("Unsupported Bybit v5 topic '{topic}'."))
}

fn parse_hyperliquid_frame(
    channel: &str,
    obj: &serde_json::Map<String, Value>,
) -> Result<Vec<NormalizedTickDto>, String> {
    if channel == "trades" {
        let trades = obj
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| "Hyperliquid trades frame missing 'data' array.".to_string())?;

        let mut out = Vec::with_capacity(trades.len());
        for entry in trades {
            let Some(t_obj) = entry.as_object() else {
                return Err("Hyperliquid trade entry must be a JSON object.".to_string());
            };
            let symbol = t_obj
                .get("coin")
                .and_then(Value::as_str)
                .ok_or_else(|| "Hyperliquid trade entry missing 'coin'.".to_string())?
                .to_string();
            let price = req_positive_f64(t_obj.get("px"), "Hyperliquid trade 'px'")?;
            let size = req_nonneg_f64(t_obj.get("sz"), "Hyperliquid trade 'sz'")?;
            // Hyperliquid `"side"`: `"B"` = aggressive buy lifting ask, `"A"` = aggressive sell hitting bid.
            let side_str = t_obj.get("side").and_then(Value::as_str).unwrap_or("B");
            let is_buyer_maker = side_str.eq_ignore_ascii_case("a")
                || side_str.eq_ignore_ascii_case("s")
                || side_str.eq_ignore_ascii_case("sell");
            let signed_cvd_delta = compute_signed_cvd(size, is_buyer_maker);
            let timestamp_ms = t_obj.get("time").and_then(val_to_i64).unwrap_or(0);

            out.push(NormalizedTickDto {
                venue: StreamVenue::Hyperliquid,
                symbol,
                timestamp_ms,
                price,
                size,
                is_buyer_maker,
                signed_cvd_delta,
                best_bid: None,
                best_ask: None,
                micro_price: None,
                book_imbalance_pct: None,
            });
        }
        return Ok(out);
    }

    if channel == "l2Book" {
        let data_obj = obj
            .get("data")
            .and_then(Value::as_object)
            .ok_or_else(|| "Hyperliquid l2Book frame missing 'data' object.".to_string())?;

        let symbol = data_obj
            .get("coin")
            .and_then(Value::as_str)
            .ok_or_else(|| "Hyperliquid l2Book missing 'coin'.".to_string())?
            .to_string();
        let timestamp_ms = data_obj.get("time").and_then(val_to_i64).unwrap_or(0);
        let levels = data_obj
            .get("levels")
            .and_then(Value::as_array)
            .ok_or_else(|| "Hyperliquid l2Book missing 'levels' array.".to_string())?;

        let best_bid = levels
            .first()
            .and_then(Value::as_array)
            .and_then(|arr| extract_best_level(arr, true));
        let best_ask = levels
            .get(1)
            .and_then(Value::as_array)
            .and_then(|arr| extract_best_level(arr, false));

        return build_book_tick(
            StreamVenue::Hyperliquid,
            symbol,
            timestamp_ms,
            best_bid,
            best_ask,
        );
    }

    Err(format!("Unsupported Hyperliquid channel '{channel}'."))
}

fn build_book_tick(
    venue: StreamVenue,
    symbol: String,
    timestamp_ms: i64,
    best_bid_lvl: Option<(f64, f64)>,
    best_ask_lvl: Option<(f64, f64)>,
) -> Result<Vec<NormalizedTickDto>, String> {
    match (best_bid_lvl, best_ask_lvl) {
        (Some((bid, bid_sz)), Some((ask, ask_sz))) => {
            let (micro_price, book_imbalance_pct) =
                compute_l1_micro_and_imbalance(bid, bid_sz, ask, ask_sz);
            let price = micro_price.unwrap_or(0.5 * (bid + ask));
            let is_buyer_maker = book_imbalance_pct.unwrap_or(0.0) < 0.0;
            Ok(vec![NormalizedTickDto {
                venue,
                symbol,
                timestamp_ms,
                price,
                size: 0.0,
                is_buyer_maker,
                signed_cvd_delta: 0.0,
                best_bid: Some(bid),
                best_ask: Some(ask),
                micro_price,
                book_imbalance_pct,
            }])
        }
        (Some((bid, _)), None) => Ok(vec![NormalizedTickDto {
            venue,
            symbol,
            timestamp_ms,
            price: bid,
            size: 0.0,
            is_buyer_maker: false,
            signed_cvd_delta: 0.0,
            best_bid: Some(bid),
            best_ask: None,
            micro_price: Some(bid),
            book_imbalance_pct: Some(100.0),
        }]),
        (None, Some((ask, _))) => Ok(vec![NormalizedTickDto {
            venue,
            symbol,
            timestamp_ms,
            price: ask,
            size: 0.0,
            is_buyer_maker: true,
            signed_cvd_delta: 0.0,
            best_bid: None,
            best_ask: Some(ask),
            micro_price: Some(ask),
            book_imbalance_pct: Some(-100.0),
        }]),
        (None, None) => Err("Orderbook frame contained neither active bid nor ask levels.".into()),
    }
}

/// Extracts the best `(price, size)` level from an array of `[px, sz]` tuples or `{"px", "sz"}` objects.
fn extract_best_level(levels: &[Value], is_bid: bool) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for item in levels {
        let parsed = if let Some(arr) = item.as_array() {
            match (opt_positive_f64(arr.first()), opt_nonneg_f64(arr.get(1))) {
                (Some(px), Some(sz)) => Some((px, sz)),
                _ => None,
            }
        } else if let Some(obj) = item.as_object() {
            let px = opt_positive_f64(obj.get("px").or_else(|| obj.get("price")));
            let sz = opt_nonneg_f64(obj.get("sz").or_else(|| obj.get("size")));
            match (px, sz) {
                (Some(p), Some(s)) => Some((p, s)),
                _ => None,
            }
        } else {
            None
        };

        if let Some((px, sz)) = parsed {
            if sz <= 0.0 {
                continue;
            }
            best = match best {
                None => Some((px, sz)),
                Some((cur_px, cur_sz)) => {
                    if (is_bid && px > cur_px) || (!is_bid && px < cur_px) {
                        Some((px, sz))
                    } else {
                        Some((cur_px, cur_sz))
                    }
                }
            };
        }
    }
    best
}

#[inline]
fn compute_signed_cvd(size: f64, is_buyer_maker: bool) -> f64 {
    if size <= 0.0 {
        0.0
    } else if is_buyer_maker {
        -size
    } else {
        size
    }
}

#[inline]
fn compute_l1_micro_and_imbalance(
    bid: f64,
    bid_qty: f64,
    ask: f64,
    ask_qty: f64,
) -> (Option<f64>, Option<f64>) {
    let denom = bid_qty + ask_qty;
    if denom > 1e-12 {
        let micro = (bid * ask_qty + ask * bid_qty) / denom;
        let imb = (((bid_qty - ask_qty) / denom) * 100.0).clamp(-100.0, 100.0);
        (Some(micro), Some(imb))
    } else {
        (Some(0.5 * (bid + ask)), Some(0.0))
    }
}

fn val_to_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|x| x.is_finite())
}

fn val_to_i64(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
}

fn req_positive_f64(v: Option<&Value>, label: &str) -> Result<f64, String> {
    let x = v
        .and_then(val_to_f64)
        .ok_or_else(|| format!("Missing or non-numeric {label}."))?;
    if x <= 0.0 {
        return Err(format!("{label} must be strictly positive, got {x}."));
    }
    Ok(x)
}

fn req_nonneg_f64(v: Option<&Value>, label: &str) -> Result<f64, String> {
    let x = v
        .and_then(val_to_f64)
        .ok_or_else(|| format!("Missing or non-numeric {label}."))?;
    if x < 0.0 {
        return Err(format!("{label} must be non-negative, got {x}."));
    }
    Ok(x)
}

fn opt_positive_f64(v: Option<&Value>) -> Option<f64> {
    v.and_then(val_to_f64).filter(|x| *x > 0.0)
}

fn opt_nonneg_f64(v: Option<&Value>) -> Option<f64> {
    v.and_then(val_to_f64).filter(|x| *x >= 0.0)
}

/// Pure-Rust `wasm32`-safe RFC-3339 / ISO-8601 UTC timestamp parser returning Unix epoch milliseconds.
fn parse_rfc3339_to_ms(s: &str) -> Option<i64> {
    let b = s.trim().as_bytes();
    if b.len() < 19 {
        return None;
    }
    if b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b't' && b[10] != b' ') {
        return None;
    }
    if b[13] != b':' || b[16] != b':' {
        return None;
    }

    let year: i64 = std::str::from_utf8(&b[0..4]).ok()?.parse().ok()?;
    let month: i64 = std::str::from_utf8(&b[5..7]).ok()?.parse().ok()?;
    let day: i64 = std::str::from_utf8(&b[8..10]).ok()?.parse().ok()?;
    let hour: i64 = std::str::from_utf8(&b[11..13]).ok()?.parse().ok()?;
    let min: i64 = std::str::from_utf8(&b[14..16]).ok()?.parse().ok()?;
    let sec: i64 = std::str::from_utf8(&b[17..19]).ok()?.parse().ok()?;

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&min)
        || !(0..=60).contains(&sec)
    {
        return None;
    }

    let mut idx = 19;
    let mut millis: i64 = 0;
    if idx < b.len() && b[idx] == b'.' {
        idx += 1;
        let frac_start = idx;
        while idx < b.len() && b[idx].is_ascii_digit() {
            idx += 1;
        }
        let frac_len = idx - frac_start;
        if frac_len > 0 {
            let mut acc: i64 = 0;
            for i in 0..3 {
                acc *= 10;
                if i < frac_len {
                    acc += i64::from(b[frac_start + i] - b'0');
                }
            }
            millis = acc;
        }
    }

    let mut tz_offset_sec: i64 = 0;
    if idx < b.len() {
        match b[idx] {
            b'Z' | b'z' => {}
            b'+' | b'-' if idx + 6 <= b.len() && b[idx + 3] == b':' => {
                let sign = if b[idx] == b'+' { 1 } else { -1 };
                let off_h: i64 = std::str::from_utf8(&b[idx + 1..idx + 3])
                    .ok()?
                    .parse()
                    .ok()?;
                let off_m: i64 = std::str::from_utf8(&b[idx + 4..idx + 6])
                    .ok()?
                    .parse()
                    .ok()?;
                tz_offset_sec = sign * (off_h * 3_600 + off_m * 60);
            }
            _ => return None,
        }
    }

    // Howard Hinnant days-from-civil algorithm (exact across Gregorian leap years)
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;

    let epoch_sec = days * 86_400 + hour * 3_600 + min * 60 + sec - tz_offset_sec;
    Some(epoch_sec * 1_000 + millis)
}
