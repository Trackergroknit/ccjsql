// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::{
    binance::BinanceFeed,
    coinbase::CoinbaseFeed,
    event::FeedError,
    stocks::{aggregate_candles, YahooStocksFeed},
};
use candel_core::{Candle, Symbol, Timeframe};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetClass {
    Stock,
    Etf,
    Crypto,
}

impl AssetClass {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Stock => "STOCK",
            Self::Etf => "ETF",
            Self::Crypto => "CRYPTO",
        }
    }

    pub fn is_equity(self) -> bool {
        matches!(self, Self::Stock | Self::Etf)
    }
}

#[derive(Debug, Clone)]
pub struct InstrumentInfo {
    pub symbol: Symbol,
    pub name: &'static str,
    pub asset_class: AssetClass,
    pub seed_price: f64,
}

#[derive(Debug, Clone)]
pub struct LoadedSeries {
    pub symbol: Symbol,
    pub asset_class: AssetClass,
    pub source_label: String,
    pub candles: Vec<Candle>,
    pub is_live_source: bool,
}

/// Curated multi-asset catalog spanning US Equities, ETFs, and Crypto pairs.
pub const DEFAULT_INSTRUMENTS: &[InstrumentInfo] = &[
    // Flagship Stocks
    InstrumentInfo {
        symbol: Symbol {
            exchange: String::new(),
            ticker: String::new(),
        },
        name: "",
        asset_class: AssetClass::Stock,
        seed_price: 0.0,
    },
];

pub fn builtin_watchlist() -> Vec<InstrumentInfo> {
    vec![
        // Stocks & ETFs (Dec 2026 calibrated fallback levels)
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "NVDA"),
            name: "NVIDIA Corp.",
            asset_class: AssetClass::Stock,
            seed_price: 121.30,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "AAPL"),
            name: "Apple Inc.",
            asset_class: AssetClass::Stock,
            seed_price: 327.68,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "MSFT"),
            name: "Microsoft Corp.",
            asset_class: AssetClass::Stock,
            seed_price: 423.49,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "TSLA"),
            name: "Tesla Inc.",
            asset_class: AssetClass::Stock,
            seed_price: 370.24,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "AMZN"),
            name: "Amazon.com Inc.",
            asset_class: AssetClass::Stock,
            seed_price: 251.16,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "META"),
            name: "Meta Platforms",
            asset_class: AssetClass::Stock,
            seed_price: 667.68,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "GOOGL"),
            name: "Alphabet Inc.",
            asset_class: AssetClass::Stock,
            seed_price: 263.90,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "AMD"),
            name: "AMD Inc.",
            asset_class: AssetClass::Stock,
            seed_price: 442.58,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "PLTR"),
            name: "Palantir Tech.",
            asset_class: AssetClass::Stock,
            seed_price: 178.61,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "NFLX"),
            name: "Netflix Inc.",
            asset_class: AssetClass::Stock,
            seed_price: 58.51,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "COIN"),
            name: "Coinbase Global",
            asset_class: AssetClass::Stock,
            seed_price: 88.77,
        },
        InstrumentInfo {
            symbol: Symbol::new("AMEX", "SPY"),
            name: "SPDR S&P 500 ETF",
            asset_class: AssetClass::Etf,
            seed_price: 688.57,
        },
        InstrumentInfo {
            symbol: Symbol::new("NASDAQ", "QQQ"),
            name: "Invesco QQQ ETF",
            asset_class: AssetClass::Etf,
            seed_price: 626.53,
        },
        // Crypto Spot
        InstrumentInfo {
            symbol: Symbol::new("BINANCE", "BTCUSDT"),
            name: "Bitcoin / USDT",
            asset_class: AssetClass::Crypto,
            seed_price: 43_853.0,
        },
        InstrumentInfo {
            symbol: Symbol::new("BINANCE", "ETHUSDT"),
            name: "Ethereum / USDT",
            asset_class: AssetClass::Crypto,
            seed_price: 1_369.0,
        },
        InstrumentInfo {
            symbol: Symbol::new("BINANCE", "SOLUSDT"),
            name: "Solana / USDT",
            asset_class: AssetClass::Crypto,
            seed_price: 55.01,
        },
        InstrumentInfo {
            symbol: Symbol::new("BINANCE", "BNBUSDT"),
            name: "BNB / USDT",
            asset_class: AssetClass::Crypto,
            seed_price: 426.55,
        },
        InstrumentInfo {
            symbol: Symbol::new("BINANCE", "XRPUSDT"),
            name: "XRP / USDT",
            asset_class: AssetClass::Crypto,
            seed_price: 0.733,
        },
        InstrumentInfo {
            symbol: Symbol::new("BINANCE", "AVAXUSDT"),
            name: "Avalanche / USDT",
            asset_class: AssetClass::Crypto,
            seed_price: 5.61,
        },
        InstrumentInfo {
            symbol: Symbol::new("BINANCE", "DOGEUSDT"),
            name: "Dogecoin / USDT",
            asset_class: AssetClass::Crypto,
            seed_price: 0.0437,
        },
    ]
}

/// Classifies any `Symbol` into Stock, ETF, or Crypto.
pub fn classify_symbol(symbol: &Symbol) -> AssetClass {
    let ex = symbol.exchange.to_uppercase();
    let tk = symbol.ticker.to_uppercase();
    if ex == "BINANCE"
        || ex == "COINBASE"
        || ex == "CRYPTO"
        || (ex == "HYPERLIQUID" && !tk.starts_with("XYZ:"))
        || tk.ends_with("USDT")
        || tk.ends_with("USDC")
        || tk.ends_with("-USD")
    {
        AssetClass::Crypto
    } else if matches!(
        tk.as_str(),
        "SPY"
            | "QQQ"
            | "IWM"
            | "DIA"
            | "GLD"
            | "TLT"
            | "VOO"
            | "SMH"
            | "TQQQ"
            | "SOXL"
            | "XLE"
            | "XBI"
    ) {
        AssetClass::Etf
    } else {
        AssetClass::Stock
    }
}

/// Parses free-form user input (`"NVDA"`, `"NASDAQ:AAPL"`, `"SOLUSDT"`, `"BTC-USD"`, `"SAP.DE"`)
/// into a canonical `Symbol`.
pub fn parse_user_symbol(raw: &str) -> Option<Symbol> {
    let trimmed = raw.trim().to_uppercase();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((ex, tk)) = trimmed.split_once(':') {
        let ex = ex.trim();
        let tk = tk.trim();
        if !ex.is_empty() && !tk.is_empty() {
            return Some(Symbol::new(ex, tk));
        }
    }

    // Check builtin catalog first
    for item in builtin_watchlist() {
        if item.symbol.ticker == trimmed {
            return Some(item.symbol);
        }
    }

    if trimmed.ends_with("USDT") || trimmed.ends_with("USDC") {
        Some(Symbol::new("BINANCE", trimmed))
    } else if trimmed.ends_with("-USD") {
        Some(Symbol::new("COINBASE", trimmed))
    } else {
        Some(Symbol::new("NASDAQ", trimmed))
    }
}

/// Unified multi-asset historical & live candle router across Stocks (Yahoo Finance)
/// and Crypto (`data-api.binance.vision` primary with automatic `api.binance.com` & Coinbase fallback).
#[derive(Debug, Clone, Default)]
pub struct MarketRouter {
    pub binance: BinanceFeed,
    pub coinbase: CoinbaseFeed,
    pub stocks: YahooStocksFeed,
}

impl MarketRouter {
    pub fn new() -> Self {
        Self {
            binance: BinanceFeed::new(),
            coinbase: CoinbaseFeed::new(),
            stocks: YahooStocksFeed::new(),
        }
    }

    pub async fn fetch_candles(
        &self,
        symbol: &Symbol,
        timeframe: Timeframe,
        limit: usize,
    ) -> Result<LoadedSeries, FeedError> {
        let class = classify_symbol(symbol);
        match class {
            AssetClass::Stock | AssetClass::Etf => {
                let (mut candles, meta) = self
                    .stocks
                    .fetch_historical_candles(&symbol.ticker, timeframe)
                    .await?;
                if candles.len() > limit {
                    candles = candles[candles.len() - limit..].to_vec();
                }
                let ex_label = if meta.exchange_name.is_empty() {
                    symbol.exchange.clone()
                } else {
                    meta.exchange_name
                };
                Ok(LoadedSeries {
                    symbol: symbol.clone(),
                    asset_class: class,
                    source_label: format!("YAHOO · {ex_label}"),
                    candles,
                    is_live_source: true,
                })
            }
            AssetClass::Crypto => {
                if symbol.exchange.eq_ignore_ascii_case("COINBASE") {
                    let product = to_coinbase_product(&symbol.ticker);
                    let candles = self
                        .fetch_coinbase_with_4h(&product, timeframe, limit)
                        .await?;
                    return Ok(LoadedSeries {
                        symbol: symbol.clone(),
                        asset_class: AssetClass::Crypto,
                        source_label: "COINBASE · LIVE".into(),
                        candles,
                        is_live_source: true,
                    });
                }

                // Try Binance Vision / Binance primary, fallback to Coinbase automatically
                let binance_ticker = symbol.ticker.replace(['-', '/'], "");
                match self
                    .binance
                    .fetch_historical_klines(&binance_ticker, timeframe, limit.min(1000))
                    .await
                {
                    Ok(candles) if !candles.is_empty() => Ok(LoadedSeries {
                        symbol: symbol.clone(),
                        asset_class: AssetClass::Crypto,
                        source_label: "BINANCE · LIVE".into(),
                        candles,
                        is_live_source: true,
                    }),
                    Err(primary_err) => {
                        let product = to_coinbase_product(&symbol.ticker);
                        match self
                            .fetch_coinbase_with_4h(&product, timeframe, limit)
                            .await
                        {
                            Ok(candles) if !candles.is_empty() => Ok(LoadedSeries {
                                symbol: symbol.clone(),
                                asset_class: AssetClass::Crypto,
                                source_label: "COINBASE · LIVE".into(),
                                candles,
                                is_live_source: true,
                            }),
                            _ => Err(primary_err),
                        }
                    }
                    Ok(_) => Err(FeedError::MalformedPayload("empty klines response".into())),
                }
            }
        }
    }

    async fn fetch_coinbase_with_4h(
        &self,
        product_id: &str,
        timeframe: Timeframe,
        limit: usize,
    ) -> Result<Vec<Candle>, FeedError> {
        let mut candles = match timeframe {
            Timeframe::Hours(4) => {
                let h1 = self
                    .coinbase
                    .fetch_historical_candles(product_id, Timeframe::Hours(1))
                    .await?;
                aggregate_candles(&h1, 4)
            }
            Timeframe::Weeks(1) => {
                let d1 = self
                    .coinbase
                    .fetch_historical_candles(product_id, Timeframe::Days(1))
                    .await?;
                aggregate_candles(&d1, 7)
            }
            other => {
                self.coinbase
                    .fetch_historical_candles(product_id, other)
                    .await?
            }
        };
        if candles.len() > limit {
            candles = candles[candles.len() - limit..].to_vec();
        }
        Ok(candles)
    }
}

pub fn to_coinbase_product(ticker: &str) -> String {
    let up = ticker.trim().to_uppercase();
    if up.contains('-') {
        return up;
    }
    if let Some(base) = up.strip_suffix("USDT") {
        format!("{base}-USD")
    } else if let Some(base) = up.strip_suffix("USDC") {
        format!("{base}-USD")
    } else if let Some(base) = up.strip_suffix("USD") {
        format!("{base}-USD")
    } else {
        format!("{up}-USD")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_and_parses_stocks_and_crypto_cleanly() {
        let nvda = parse_user_symbol("nvda").unwrap();
        assert_eq!(nvda, Symbol::new("NASDAQ", "NVDA"));
        assert_eq!(classify_symbol(&nvda), AssetClass::Stock);

        let spy = parse_user_symbol("SPY").unwrap();
        assert_eq!(classify_symbol(&spy), AssetClass::Etf);

        let sol = parse_user_symbol("solusdt").unwrap();
        assert_eq!(sol, Symbol::new("BINANCE", "SOLUSDT"));
        assert_eq!(classify_symbol(&sol), AssetClass::Crypto);
        assert_eq!(to_coinbase_product("SOLUSDT"), "SOL-USD");

        let custom = parse_user_symbol("NYSE:BRK-B").unwrap();
        assert_eq!(custom, Symbol::new("NYSE", "BRK-B"));
        assert_eq!(classify_symbol(&custom), AssetClass::Stock);
    }
}
