// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Sandboxed, fuel-metered Pine-inspired scripting engine + Pine Script v5 transpiler
//! for custom indicators, alerts, and deterministic trading strategies.

pub mod engine;
pub mod lexer;
pub mod parser;
pub mod pine;

pub use engine::{
    SandboxLimits, ScriptAlert, ScriptEngine, ScriptError, ScriptOutput, ScriptPlot, SignalSide,
    TradeSignal, DEFAULT_EMA_CROSS_SCRIPT,
};
pub use pine::{transpile_pine_v5, TranspiledPine, SAMPLE_PINE_V5_SCRIPT};
