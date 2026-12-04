// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Fixed-point price scaled by 1e8 (100_000_000) to eliminate floating-point rounding bugs
/// across order execution, backtesting, and drawing anchor persistence.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
pub struct Price(pub i64);

impl Price {
    pub const SCALE: i64 = 100_000_000;
    pub const SCALE_F64: f64 = 100_000_000.0;

    #[inline]
    pub fn from_f64(value: f64) -> Self {
        Self((value * Self::SCALE_F64).round() as i64)
    }

    #[inline]
    pub fn to_f64(self) -> f64 {
        (self.0 as f64) / Self::SCALE_F64
    }

    #[inline]
    pub const fn raw(self) -> i64 {
        self.0
    }
}

impl fmt::Display for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.4}", self.to_f64())
    }
}

/// Fixed-point quantity scaled by 1e8.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
pub struct Quantity(pub i64);

impl Quantity {
    pub const SCALE_F64: f64 = 100_000_000.0;

    #[inline]
    pub fn from_f64(value: f64) -> Self {
        Self((value * Self::SCALE_F64).round() as i64)
    }

    #[inline]
    pub fn to_f64(self) -> f64 {
        (self.0 as f64) / Self::SCALE_F64
    }
}

/// Canonical instrument identifier (e.g. BINANCE:BTCUSDT, NASDAQ:NVDA).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Symbol {
    pub exchange: String,
    pub ticker: String,
}

impl Symbol {
    pub fn new(exchange: impl Into<String>, ticker: impl Into<String>) -> Self {
        Self {
            exchange: exchange.into(),
            ticker: ticker.into(),
        }
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.exchange, self.ticker)
    }
}

/// Supported chart timeframes and non-time bar aggregations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Timeframe {
    Seconds(u32),
    Minutes(u32),
    Hours(u32),
    Days(u32),
    Weeks(u32),
    Months(u32),
    Ticks(u32),
    Range(i64),
    Renko(i64),
}

impl Timeframe {
    pub fn label(&self) -> String {
        match self {
            Self::Seconds(v) => format!("{v}s"),
            Self::Minutes(v) => format!("{v}m"),
            Self::Hours(v) => format!("{v}h"),
            Self::Days(v) => format!("{v}D"),
            Self::Weeks(v) => format!("{v}W"),
            Self::Months(v) => format!("{v}M"),
            Self::Ticks(v) => format!("{v}T"),
            Self::Range(v) => format!("{v}R"),
            Self::Renko(v) => format!("Renko({v})"),
        }
    }
}

/// Canonical OHLCV bar with nanosecond UTC open timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Candle {
    pub timestamp_ns: i64,
    pub open: Price,
    pub high: Price,
    pub low: Price,
    pub close: Price,
    pub volume: Quantity,
}

impl Candle {
    #[inline]
    pub fn is_bullish(&self) -> bool {
        self.close >= self.open
    }
}

/// Canonical trade tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tick {
    pub timestamp_ns: i64,
    pub price: Price,
    pub quantity: Quantity,
    pub is_buyer_maker: bool,
}

/// Level-2 orderbook price level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct L2Level {
    pub price: Price,
    pub quantity: Quantity,
}

/// Full TradingView-grade chart rendering modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChartType {
    #[default]
    Candles,
    HollowCandles,
    VolumeCandles,
    BarsOhlc,
    HlcArea,
    Line,
    LineWithMarkers,
    StepLine,
    Area,
    Baseline,
    Columns,
    HighLow,
    HeikinAshi,
    Renko,
    LineBreak,
    Kagi,
    PointAndFigure,
    VolumeFootprint,
    MarketProfileTpo,
}

/// Serializable indicator configuration added by either a human or AI agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct IndicatorSpec {
    pub id: String,
    pub name: String,
    pub pane: u8,
    pub params: serde_json::Value,
    pub visible: bool,
}
