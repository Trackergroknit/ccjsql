// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 1 Orderflow & Market Microstructure Engine (`v1.1` – `v1.2`):
//! - Sequence-verified L2 Orderbook reconstruction, Whale Wall & Pulling Velocity detection, and DOM Ladder (`book`)
//! - Bid×Ask Footprint Clusters with `>= 300%` Stacked Diagonal Imbalances and Cumulative Volume Delta `CVD` (`footprint`)
//! - CME 30-Minute Lettered TPO Market Profile with Initial Balance, Single Prints, Poor High/Low & Naked POCs (`tpo`)
//! - Bookmap-style Resting Liquidity Heatmap Matrix (`heatmap`)

pub mod book;
pub mod footprint;
pub mod heatmap;
pub mod tpo;

#[cfg(not(target_arch = "wasm32"))]
pub use book::fetch_or_synthesize_l2;
pub use book::{
    auto_ladder_tick_size, synthesize_book_from_candles, DomLadderSnapshot, DomRung, L2OrderBook,
    MicrostructureSignals, OrderBookError,
};
pub use footprint::{compute_footprints, FootprintBar, FootprintCell, FootprintSeries};
pub use heatmap::{compute_liquidity_heatmap, LiquidityHeatmapDto};
pub use tpo::{compute_tpo_profiles, TpoRow, TpoSessionProfile};
