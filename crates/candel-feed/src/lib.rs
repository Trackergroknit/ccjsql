// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

pub mod binance;
pub mod coinbase;
pub mod event;
pub mod router;
pub mod stocks;

pub use binance::BinanceFeed;
pub use coinbase::CoinbaseFeed;
pub use event::{FeedError, FeedEvent};
pub use router::{
    builtin_watchlist, classify_symbol, parse_user_symbol, to_coinbase_product, AssetClass,
    InstrumentInfo, LoadedSeries, MarketRouter,
};
pub use stocks::{aggregate_candles, StockQuoteMeta, YahooStocksFeed};
