// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::{Candle, Symbol, Tick, Timeframe};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FeedError {
    #[error("HTTP request error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported timeframe for exchange: {0}")]
    UnsupportedTimeframe(String),
    #[error("malformed exchange payload: {0}")]
    MalformedPayload(String),
}

/// Unified live market event streamed from any exchange adapter into Candel.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FeedEvent {
    Tick {
        symbol: Symbol,
        tick: Tick,
    },
    Candle {
        symbol: Symbol,
        timeframe: Timeframe,
        candle: Candle,
        is_closed: bool,
    },
    Status {
        exchange: String,
        connected: bool,
        message: String,
    },
}
