// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 2 Sandboxed WebAssembly (`.wasm`) Plugin Host (`v1.4`):
//! Pure-Rust fuel-metered `.wasm` VM enforcing zero filesystem/network ambient authority
//! and hot-reloadable indicator execution.

pub mod registry;
pub mod vm;

pub use registry::{
    build_kalman_filter_wasm, build_orderflow_pressure_wasm, build_supersmoother_filter_wasm,
    WasmPluginInfo, WasmPluginRegistry, WasmPluginRunOutput,
};
pub use vm::{FuncType, ValType, WasmError, WasmInstance, WasmVal};
