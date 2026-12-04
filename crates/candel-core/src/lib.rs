// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

pub mod command;
pub mod data;
pub mod drawing;
pub mod types;

pub use command::{ChartCommand, ChartState, CommandBus, CommandEnvelope, CommandError};
pub use data::{generate_synthetic_candles, load_ohlcv_csv};
pub use drawing::{
    Actor, AnchorPoint, DrawingObject, DrawingStyle, DrawingTool, TimeframeVisibility,
};
pub use types::{
    Candle, ChartType, IndicatorSpec, L2Level, Price, Quantity, Symbol, Tick, Timeframe,
};

/// Generates an RFC-4122 v4 `Uuid` using OS CSPRNG on native targets and a zero-import
/// SplitMix128 atomic sequence on standalone `wasm32-unknown-unknown`.
pub fn next_entity_uuid() -> uuid::Uuid {
    #[cfg(not(target_arch = "wasm32"))]
    {
        uuid::Uuid::new_v4()
    }
    #[cfg(target_arch = "wasm32")]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
        let s = SEQ.fetch_add(1, Ordering::Relaxed);
        let mut z1 = s.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z1 = (z1 ^ (z1 >> 30)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z1 ^= z1 >> 31;
        let mut z2 = (s ^ 0xD1B5_4A32_D192_ED03).wrapping_mul(0x94D0_49BB_1331_11EB);
        z2 = (z2 ^ (z2 >> 27)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z2 ^= z2 >> 31;
        let mut bytes = [0u8; 16];
        bytes[..8].copy_from_slice(&z1.to_le_bytes());
        bytes[8..].copy_from_slice(&z2.to_le_bytes());
        // RFC 4122 version 4 & variant 1 bits
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        uuid::Uuid::from_bytes(bytes)
    }
}
