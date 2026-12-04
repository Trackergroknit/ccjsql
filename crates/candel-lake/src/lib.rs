// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 7 (`v3.1` – `v3.2`):
//! - Columnar delta-varint Tick & L3 Market-By-Order (`MBO`) Lakehouse (`.clake` binary blocks)
//!   & cache-line-aligned lock-free SPSC tick ring buffer (`lakehouse`)
//! - López de Prado Information-Driven Bars (**Volume Bars**, **Dollar Bars**, **Tick-Imbalance Bars**)
//!   & **Volume-Synchronized Probability of Informed Trading (`VPIN`)** (`infobars`)
//! - `wgpu` / WebGPU WGSL `@compute` Shader Generator & Tiled 3D Parameter Cube Sweep (`wgsl_sweep`)

pub mod infobars;
pub mod lakehouse;
pub mod wgsl_sweep;

pub use infobars::{
    build_information_bars, compute_vpin_series, InfoBarKind, InformationBarReport, VpinBucket,
    VpinReport,
};
pub use lakehouse::{
    synthesize_mbo_session_from_candles, ColumnarLakeBlock, LakeBlockStats, LockFreeTickRing,
    MboAction, MboEvent, MboReplaySummary, MboSide,
};
pub use wgsl_sweep::{
    generate_wgsl_sweep_shader, run_tiled_3d_sweep, CubeSweepCell, CubeSweepReport,
    CubeSweepRequest,
};
