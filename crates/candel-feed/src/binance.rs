// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::event::{FeedError, FeedEvent};
use candel_core::{Candle, Price, Quantity, Symbol, Tick, Timeframe};
use futures_util::StreamExt;
use serde::Deserialize;
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{info, warn};

/// Primary public market-data host (`data-api.binance.vision` avoids regional HTTP 451 geo-blocks),
/// with automatic fallback to `api.binance.com`.
pub const BINANCE_REST_BASES: [&str; 2] =
    ["https://data-api.binance.vision", "https://api.binance.com"];

/// Primary public WebSocket market-data endpoint (`data-stream.binance.vision`),
/// with automatic failover to `stream.binance.com:9443`.
pub const BINANCE_WS_BASES: [&str; 2] = [
    "wss://data-stream.binance.vision",
    "wss://stream.binance.com:9443",
];

/// Binance Spot REST & WebSocket market data adapter (pure-Rust TLS).
#[derive(Debug, Clone)]
pub struct BinanceFeed {
    client: reqwest::Client,
}

impl Default for BinanceFeed {
    fn default() -> Self {
        Self::new()
    }
}

impl BinanceFeed {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("Candel/6.1.0 (https://candel.app)")
            .build()
            .expect("reqwest client builds");
        Self { client }
    }

    pub fn interval_str(tf: Timeframe) -> Result<&'static str, FeedError> {
        match tf {
            Timeframe::Seconds(1) => Ok("1s"),
            Timeframe::Minutes(1) => Ok("1m"),
            Timeframe::Minutes(3) => Ok("3m"),
            Timeframe::Minutes(5) => Ok("5m"),
            Timeframe::Minutes(15) => Ok("15m"),
            Timeframe::Minutes(30) => Ok("30m"),
            Timeframe::Hours(1) => Ok("1h"),
            Timeframe::Hours(2) => Ok("2h"),
            Timeframe::Hours(4) => Ok("4h"),
            Timeframe::Hours(12) => Ok("12h"),
            Timeframe::Days(1) => Ok("1d"),
            Timeframe::Weeks(1) => Ok("1w"),
            Timeframe::Months(1) => Ok("1M"),
            other => Err(FeedError::UnsupportedTimeframe(other.label())),
        }
    }

    /// Fetches historical OHLCV candles via Binance public market-data REST API
    /// (`data-api.binance.vision` primary, `api.binance.com` fallback).
    pub async fn fetch_historical_klines(
        &self,
        ticker: &str,
        timeframe: Timeframe,
        limit: usize,
    ) -> Result<Vec<Candle>, FeedError> {
        let interval = Self::interval_str(timeframe)?;
        let clamped = limit.clamp(1, 1000);
        let sym = ticker.to_uppercase();
        let mut last_err: Option<FeedError> = None;

        for base in BINANCE_REST_BASES {
            let url =
                format!("{base}/api/v3/klines?symbol={sym}&interval={interval}&limit={clamped}");
            match self.client.get(&url).send().await {
                Ok(resp) => match resp.error_for_status() {
                    Ok(ok_resp) => match ok_resp.text().await {
                        Ok(body) => match Self::parse_klines_json(&body) {
                            Ok(candles) if !candles.is_empty() => return Ok(candles),
                            Ok(_) => {
                                last_err = Some(FeedError::MalformedPayload(
                                    "empty klines response".into(),
                                ));
                            }
                            Err(parse_err) => last_err = Some(parse_err),
                        },
                        Err(e) => last_err = Some(FeedError::Http(e)),
                    },
                    Err(e) => {
                        warn!("Binance klines status fallback on {base} for {sym}: {e}");
                        last_err = Some(FeedError::Http(e));
                    }
                },
                Err(e) => {
                    warn!("Binance klines network fallback on {base} for {sym}: {e}");
                    last_err = Some(FeedError::Http(e));
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            FeedError::MalformedPayload(format!("failed to fetch Binance klines for {sym}"))
        }))
    }

    /// Parses Binance `/api/v3/klines` JSON array into canonical fixed-point Candles.
    pub fn parse_klines_json(raw: &str) -> Result<Vec<Candle>, FeedError> {
        let rows: Vec<Vec<serde_json::Value>> = serde_json::from_str(raw)?;
        let mut candles = Vec::with_capacity(rows.len());
        for row in rows {
            if row.len() < 6 {
                return Err(FeedError::MalformedPayload(
                    "kline row has fewer than 6 columns".into(),
                ));
            }
            let open_ms = row[0]
                .as_i64()
                .ok_or_else(|| FeedError::MalformedPayload("missing kline open time".into()))?;
            let open = parse_json_f64(&row[1], "open")?;
            let high = parse_json_f64(&row[2], "high")?;
            let low = parse_json_f64(&row[3], "low")?;
            let close = parse_json_f64(&row[4], "close")?;
            let volume = parse_json_f64(&row[5], "volume")?;

            candles.push(Candle {
                timestamp_ns: open_ms * 1_000_000,
                open: Price::from_f64(open),
                high: Price::from_f64(high),
                low: Price::from_f64(low),
                close: Price::from_f64(close),
                volume: Quantity::from_f64(volume),
            });
        }
        Ok(candles)
    }

    /// Parses a single Binance `@trade` WebSocket JSON message (raw or combined `/stream?streams=` envelope)
    /// into a canonical Tick.
    pub fn parse_trade_json(raw: &str) -> Result<Tick, FeedError> {
        #[derive(Deserialize)]
        struct RawTrade {
            #[serde(rename = "T")]
            trade_time_ms: i64,
            #[serde(rename = "p")]
            price: String,
            #[serde(rename = "q")]
            qty: String,
            #[serde(rename = "m")]
            is_buyer_maker: bool,
        }

        #[derive(Deserialize)]
        struct CombinedEnvelope {
            data: RawTrade,
        }

        let parsed: RawTrade = match serde_json::from_str::<RawTrade>(raw) {
            Ok(direct) => direct,
            Err(_) => serde_json::from_str::<CombinedEnvelope>(raw)?.data,
        };
        let price: f64 = parsed
            .price
            .parse()
            .map_err(|_| FeedError::MalformedPayload("invalid trade price".into()))?;
        let qty: f64 = parsed
            .qty
            .parse()
            .map_err(|_| FeedError::MalformedPayload("invalid trade qty".into()))?;

        Ok(Tick {
            timestamp_ns: parsed.trade_time_ms * 1_000_000,
            price: Price::from_f64(price),
            quantity: Quantity::from_f64(qty),
            is_buyer_maker: parsed.is_buyer_maker,
        })
    }

    /// Resilient live trade stream loop with automatic `data-stream.binance.vision` -> `stream.binance.com`
    /// endpoint failover and exponential backoff reconnection.
    pub async fn stream_trades(ticker: String, tx: broadcast::Sender<FeedEvent>) {
        let symbol = Symbol::new("BINANCE", ticker.to_uppercase());
        let sym_lower = ticker.to_lowercase();
        let mut backoff_secs = 1_u64;
        let mut host_idx = 0_usize;

        loop {
            let ws_base = BINANCE_WS_BASES[host_idx % BINANCE_WS_BASES.len()];
            let url = format!("{ws_base}/stream?streams={sym_lower}@trade");

            match connect_async(&url).await {
                Ok((ws_stream, _)) => {
                    backoff_secs = 1;
                    info!("Binance WS connected ({ws_base}): {symbol}");
                    let _ = tx.send(FeedEvent::Status {
                        exchange: "BINANCE".into(),
                        connected: true,
                        message: format!("Connected to {symbol} via {ws_base}"),
                    });

                    let (_, mut read) = ws_stream.split();
                    while let Some(msg) = read.next().await {
                        match msg {
                            Ok(Message::Text(txt)) => {
                                if let Ok(tick) = Self::parse_trade_json(&txt) {
                                    let _ = tx.send(FeedEvent::Tick {
                                        symbol: symbol.clone(),
                                        tick,
                                    });
                                }
                            }
                            Ok(Message::Close(_)) => break,
                            Err(e) => {
                                warn!("Binance WS read error for {symbol} ({ws_base}): {e}");
                                break;
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) => {
                    warn!("Binance WS connect failed for {symbol} ({ws_base}): {e}");
                    host_idx = host_idx.wrapping_add(1);
                }
            }

            let _ = tx.send(FeedEvent::Status {
                exchange: "BINANCE".into(),
                connected: false,
                message: format!("Reconnecting {symbol} in {backoff_secs}s"),
            });
            tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
            backoff_secs = (backoff_secs * 2).min(30);
        }
    }
}

fn parse_json_f64(val: &serde_json::Value, field: &str) -> Result<f64, FeedError> {
    if let Some(s) = val.as_str() {
        s.parse::<f64>()
            .map_err(|_| FeedError::MalformedPayload(format!("invalid float string for {field}")))
    } else if let Some(n) = val.as_f64() {
        Ok(n)
    } else {
        Err(FeedError::MalformedPayload(format!(
            "unexpected JSON type for {field}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_binance_klines_and_trade_payloads() {
        assert_eq!(BINANCE_REST_BASES[0], "https://data-api.binance.vision");
        assert_eq!(BINANCE_WS_BASES[0], "wss://data-stream.binance.vision");

        let klines_json = r#"[
            [1700000000000, "95000.50", "95250.00", "94800.25", "95100.75", "124.5"]
        ]"#;
        let candles = BinanceFeed::parse_klines_json(klines_json).unwrap();
        assert_eq!(candles.len(), 1);
        assert_eq!(candles[0].open, Price::from_f64(95_000.50));
        assert_eq!(candles[0].close, Price::from_f64(95_100.75));
        assert_eq!(candles[0].volume, Quantity::from_f64(124.5));

        let trade_json = r#"{"e":"trade","E":1700000001000,"s":"BTCUSDT","T":1700000001000,"p":"95120.00","q":"0.25","m":false}"#;
        let tick = BinanceFeed::parse_trade_json(trade_json).unwrap();
        assert_eq!(tick.price, Price::from_f64(95_120.0));
        assert_eq!(tick.quantity, Quantity::from_f64(0.25));
        assert!(!tick.is_buyer_maker);

        let combined_json = r#"{"stream":"btcusdt@trade","data":{"e":"trade","E":1700000002000,"s":"BTCUSDT","T":1700000002000,"p":"95135.50","q":"0.40","m":true}}"#;
        let combined_tick = BinanceFeed::parse_trade_json(combined_json).unwrap();
        assert_eq!(combined_tick.price, Price::from_f64(95_135.5));
        assert_eq!(combined_tick.quantity, Quantity::from_f64(0.40));
        assert!(combined_tick.is_buyer_maker);
    }
}
