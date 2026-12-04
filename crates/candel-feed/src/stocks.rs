// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::event::FeedError;
use candel_core::{Candle, Price, Quantity, Timeframe};
use serde::Deserialize;
use std::time::Duration;

const YAHOO_HOSTS: [&str; 2] = [
    "https://query1.finance.yahoo.com",
    "https://query2.finance.yahoo.com",
];

const BROWSER_COMPAT_UA: &str =
    "Mozilla/5.0 (compatible; Google-Agent; +https://developers.google.com/crawling/docs/crawlers-fetchers/google-agent)";

#[derive(Debug, Clone)]
pub struct StockQuoteMeta {
    pub symbol: String,
    pub exchange_name: String,
    pub currency: String,
    pub regular_market_price: Option<f64>,
    pub previous_close: Option<f64>,
}

/// Equities, ETFs & Indices market data adapter powered by Yahoo Finance v8 Chart API.
#[derive(Debug, Clone)]
pub struct YahooStocksFeed {
    client: reqwest::Client,
}

impl Default for YahooStocksFeed {
    fn default() -> Self {
        Self::new()
    }
}

impl YahooStocksFeed {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(BROWSER_COMPAT_UA)
            .build()
            .expect("reqwest client builds");
        Self { client }
    }

    /// Maps Candel timeframes to `(yahoo_interval, yahoo_range, aggregate_factor)`.
    pub fn interval_and_range(
        tf: Timeframe,
    ) -> Result<(&'static str, &'static str, usize), FeedError> {
        match tf {
            Timeframe::Minutes(1) => Ok(("1m", "5d", 1)),
            Timeframe::Minutes(5) => Ok(("5m", "30d", 1)),
            Timeframe::Minutes(15) => Ok(("15m", "60d", 1)),
            Timeframe::Minutes(30) => Ok(("30m", "60d", 1)),
            Timeframe::Hours(1) => Ok(("60m", "180d", 1)),
            Timeframe::Hours(4) => Ok(("60m", "365d", 4)),
            Timeframe::Days(1) => Ok(("1d", "5y", 1)),
            Timeframe::Weeks(1) => Ok(("1wk", "10y", 1)),
            Timeframe::Months(1) => Ok(("1mo", "10y", 1)),
            other => Err(FeedError::UnsupportedTimeframe(other.label())),
        }
    }

    /// Fetches historical & latest intraday OHLCV candles for a stock, ETF, or index ticker.
    pub async fn fetch_historical_candles(
        &self,
        ticker: &str,
        timeframe: Timeframe,
    ) -> Result<(Vec<Candle>, StockQuoteMeta), FeedError> {
        let (interval, range, agg) = Self::interval_and_range(timeframe)?;
        let clean_ticker = ticker.trim().to_uppercase();
        let mut last_err: Option<FeedError> = None;

        for host in YAHOO_HOSTS {
            let url = format!(
                "{host}/v8/finance/chart/{clean_ticker}?interval={interval}&range={range}&includePrePost=false"
            );
            match self.client.get(&url).send().await {
                Ok(resp) => match resp.error_for_status() {
                    Ok(ok_resp) => {
                        let body = ok_resp.text().await?;
                        let (mut candles, meta) = Self::parse_chart_json(&body)?;
                        if agg > 1 {
                            candles = aggregate_candles(&candles, agg);
                        }
                        if candles.is_empty() {
                            return Err(FeedError::MalformedPayload(format!(
                                "no OHLCV bars returned for {clean_ticker}"
                            )));
                        }
                        return Ok((candles, meta));
                    }
                    Err(e) => last_err = Some(FeedError::Http(e)),
                },
                Err(e) => last_err = Some(FeedError::Http(e)),
            }
        }

        Err(last_err.unwrap_or_else(|| {
            FeedError::MalformedPayload(format!("failed to fetch stock data for {clean_ticker}"))
        }))
    }

    /// Parses Yahoo Finance `/v8/finance/chart/{symbol}` JSON response into canonical `Candle`s.
    pub fn parse_chart_json(raw: &str) -> Result<(Vec<Candle>, StockQuoteMeta), FeedError> {
        #[derive(Deserialize)]
        struct Root {
            chart: ChartWrap,
        }
        #[derive(Deserialize)]
        struct ChartWrap {
            result: Option<Vec<ChartResult>>,
        }
        #[derive(Deserialize)]
        struct ChartResult {
            meta: RawMeta,
            #[serde(default)]
            timestamp: Vec<i64>,
            indicators: Indicators,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawMeta {
            #[serde(default)]
            symbol: String,
            #[serde(default)]
            exchange_name: String,
            #[serde(default)]
            currency: String,
            regular_market_price: Option<f64>,
            chart_previous_close: Option<f64>,
            previous_close: Option<f64>,
        }
        #[derive(Deserialize)]
        struct Indicators {
            #[serde(default)]
            quote: Vec<QuoteArrays>,
        }
        #[derive(Deserialize, Default)]
        struct QuoteArrays {
            #[serde(default)]
            open: Vec<Option<f64>>,
            #[serde(default)]
            high: Vec<Option<f64>>,
            #[serde(default)]
            low: Vec<Option<f64>>,
            #[serde(default)]
            close: Vec<Option<f64>>,
            #[serde(default)]
            volume: Vec<Option<f64>>,
        }

        let root: Root = serde_json::from_str(raw)?;
        let Some(mut results) = root.chart.result else {
            return Err(FeedError::MalformedPayload(
                "missing chart.result in stock payload".into(),
            ));
        };
        let Some(first) = results.drain(..).next() else {
            return Err(FeedError::MalformedPayload("empty chart.result".into()));
        };

        let meta = StockQuoteMeta {
            symbol: first.meta.symbol,
            exchange_name: first.meta.exchange_name,
            currency: if first.meta.currency.is_empty() {
                "USD".into()
            } else {
                first.meta.currency
            },
            regular_market_price: first.meta.regular_market_price,
            previous_close: first
                .meta
                .previous_close
                .or(first.meta.chart_previous_close),
        };

        let Some(q) = first.indicators.quote.first() else {
            return Ok((Vec::new(), meta));
        };

        let mut candles = Vec::with_capacity(first.timestamp.len());
        for (i, &ts_sec) in first.timestamp.iter().enumerate() {
            let (Some(o), Some(h), Some(l), Some(c)) = (
                q.open.get(i).copied().flatten(),
                q.high.get(i).copied().flatten(),
                q.low.get(i).copied().flatten(),
                q.close.get(i).copied().flatten(),
            ) else {
                continue;
            };
            if !o.is_finite() || !h.is_finite() || !l.is_finite() || !c.is_finite() || c <= 0.0 {
                continue;
            }
            let vol = q
                .volume
                .get(i)
                .copied()
                .flatten()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(0.0);

            candles.push(Candle {
                timestamp_ns: ts_sec * 1_000_000_000,
                open: Price::from_f64(o),
                high: Price::from_f64(h.max(o).max(c)),
                low: Price::from_f64(l.min(o).min(c)),
                close: Price::from_f64(c),
                volume: Quantity::from_f64(vol),
            });
        }
        candles.sort_by_key(|c| c.timestamp_ns);
        candles.dedup_by_key(|c| c.timestamp_ns);
        Ok((candles, meta))
    }
}

/// Aggregates contiguous bars by `group_size` (used to synthesize clean 4H stock/Coinbase bars from 1H).
pub fn aggregate_candles(candles: &[Candle], group_size: usize) -> Vec<Candle> {
    if group_size <= 1 || candles.is_empty() {
        return candles.to_vec();
    }
    candles
        .chunks(group_size)
        .map(|chunk| {
            let first = chunk[0];
            let last = chunk[chunk.len() - 1];
            let mut high = first.high;
            let mut low = first.low;
            let mut vol = 0.0_f64;
            for c in chunk {
                if c.high > high {
                    high = c.high;
                }
                if c.low < low {
                    low = c.low;
                }
                vol += c.volume.to_f64();
            }
            Candle {
                timestamp_ns: first.timestamp_ns,
                open: first.open,
                high,
                low,
                close: last.close,
                volume: Quantity::from_f64(vol),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yahoo_stock_chart_and_skips_null_bars() {
        let sample = r#"{
            "chart": {
                "result": [{
                    "meta": {
                        "currency": "USD",
                        "symbol": "NVDA",
                        "exchangeName": "NMS",
                        "regularMarketPrice": 128.50,
                        "chartPreviousClose": 125.00
                    },
                    "timestamp": [1700000000, 1700000900, 1700001800],
                    "indicators": {
                        "quote": [{
                            "open": [126.0, null, 127.5],
                            "high": [128.0, null, 129.0],
                            "low": [125.5, null, 127.0],
                            "close": [127.5, null, 128.5],
                            "volume": [1500000.0, null, 2100000.0]
                        }]
                    }
                }],
                "error": null
            }
        }"#;
        let (candles, meta) = YahooStocksFeed::parse_chart_json(sample).unwrap();
        assert_eq!(meta.symbol, "NVDA");
        assert_eq!(meta.currency, "USD");
        assert_eq!(candles.len(), 2);
        assert_eq!(candles[0].open, Price::from_f64(126.0));
        assert_eq!(candles[1].close, Price::from_f64(128.5));

        let agg = aggregate_candles(&candles, 2);
        assert_eq!(agg.len(), 1);
        assert_eq!(agg[0].open, Price::from_f64(126.0));
        assert_eq!(agg[0].high, Price::from_f64(129.0));
        assert_eq!(agg[0].low, Price::from_f64(125.5));
        assert_eq!(agg[0].close, Price::from_f64(128.5));
    }
}
