// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::event::FeedError;
use candel_core::{Candle, Price, Quantity, Tick, Timeframe};
use serde::Deserialize;
use std::time::Duration;

const COINBASE_REST_BASE: &str = "https://api.exchange.coinbase.com";

/// Coinbase Exchange REST & WebSocket market data adapter (pure-Rust TLS).
#[derive(Debug, Clone)]
pub struct CoinbaseFeed {
    client: reqwest::Client,
}

impl Default for CoinbaseFeed {
    fn default() -> Self {
        Self::new()
    }
}

impl CoinbaseFeed {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("Candel/0.2 (https://candel.app)")
            .build()
            .expect("reqwest client builds");
        Self { client }
    }

    pub fn granularity_secs(tf: Timeframe) -> Result<u32, FeedError> {
        match tf {
            Timeframe::Minutes(1) => Ok(60),
            Timeframe::Minutes(5) => Ok(300),
            Timeframe::Minutes(15) => Ok(900),
            Timeframe::Hours(1) => Ok(3600),
            Timeframe::Hours(6) => Ok(21600),
            Timeframe::Days(1) => Ok(86400),
            other => Err(FeedError::UnsupportedTimeframe(other.label())),
        }
    }

    /// Fetches historical candles from Coinbase Exchange (`[time, low, high, open, close, volume]`).
    pub async fn fetch_historical_candles(
        &self,
        product_id: &str,
        timeframe: Timeframe,
    ) -> Result<Vec<Candle>, FeedError> {
        let granularity = Self::granularity_secs(timeframe)?;
        let url =
            format!("{COINBASE_REST_BASE}/products/{product_id}/candles?granularity={granularity}");
        let body = self
            .client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        Self::parse_candles_json(&body)
    }

    /// Parses Coinbase `/candles` response and returns candles sorted oldest-to-newest.
    pub fn parse_candles_json(raw: &str) -> Result<Vec<Candle>, FeedError> {
        let rows: Vec<[f64; 6]> = serde_json::from_str(raw)?;
        let mut candles: Vec<Candle> = rows
            .into_iter()
            .map(|r| Candle {
                timestamp_ns: (r[0] as i64) * 1_000_000_000,
                low: Price::from_f64(r[1]),
                high: Price::from_f64(r[2]),
                open: Price::from_f64(r[3]),
                close: Price::from_f64(r[4]),
                volume: Quantity::from_f64(r[5]),
            })
            .collect();
        candles.sort_by_key(|c| c.timestamp_ns);
        Ok(candles)
    }

    /// Parses a Coinbase WebSocket `match` message into a canonical Tick.
    pub fn parse_match_json(raw: &str) -> Result<Option<Tick>, FeedError> {
        #[derive(Deserialize)]
        struct RawMatch {
            #[serde(rename = "type")]
            msg_type: String,
            price: Option<String>,
            size: Option<String>,
            side: Option<String>,
            #[serde(default)]
            sequence: u64,
        }
        let parsed: RawMatch = serde_json::from_str(raw)?;
        if parsed.msg_type != "match" && parsed.msg_type != "last_match" {
            return Ok(None);
        }
        let price: f64 = parsed
            .price
            .as_deref()
            .ok_or_else(|| FeedError::MalformedPayload("missing match price".into()))?
            .parse()
            .map_err(|_| FeedError::MalformedPayload("bad match price".into()))?;
        let size: f64 = parsed
            .size
            .as_deref()
            .ok_or_else(|| FeedError::MalformedPayload("missing match size".into()))?
            .parse()
            .map_err(|_| FeedError::MalformedPayload("bad match size".into()))?;
        let is_buyer_maker = parsed.side.as_deref() == Some("buy");

        Ok(Some(Tick {
            timestamp_ns: (parsed.sequence as i64) * 1_000_000,
            price: Price::from_f64(price),
            quantity: Quantity::from_f64(size),
            is_buyer_maker,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts_coinbase_candles() {
        // Coinbase returns newest-first: [time, low, high, open, close, volume]
        let raw = r#"[
            [1700000060, 94900.0, 95200.0, 95000.0, 95150.0, 12.5],
            [1700000000, 94800.0, 95050.0, 94850.0, 95000.0, 9.25]
        ]"#;
        let candles = CoinbaseFeed::parse_candles_json(raw).unwrap();
        assert_eq!(candles.len(), 2);
        assert!(candles[0].timestamp_ns < candles[1].timestamp_ns);
        assert_eq!(candles[0].open, Price::from_f64(94_850.0));
        assert_eq!(candles[1].close, Price::from_f64(95_150.0));
    }
}
