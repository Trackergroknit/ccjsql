// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Sandboxed `.wasm` Indicator Plugin SDK Scaffolder (`candel wasm init`) and
//! Zero-Ambient-Authority Binary Verifier & Fuel Profiler (`candel wasm verify`).

use candel_core::generate_synthetic_candles;
use candel_wasm::{
    build_kalman_filter_wasm, build_orderflow_pressure_wasm, build_supersmoother_filter_wasm,
    WasmInstance, WasmVal,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const DEFAULT_VERIFY_BARS: usize = 500;
pub const DEFAULT_FUEL_LIMIT_PER_BAR: u64 = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasmInitReport {
    pub crate_name: String,
    pub target_dir: String,
    pub cargo_toml_path: String,
    pub lib_rs_path: String,
    pub build_command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasmModuleAudit {
    pub plugin_name: String,
    pub source_path: String,
    pub size_bytes: usize,
    pub magic_header_valid: bool,
    pub zero_ambient_imports: bool,
    pub bounded_linear_memory: bool,
    pub exports: Vec<String>,
    pub bars_evaluated: usize,
    pub fuel_limit_per_bar: u64,
    pub total_fuel_used: u64,
    pub max_fuel_single_bar: u64,
    pub avg_fuel_per_bar: f64,
    pub finite_output_count: usize,
    pub first_output: Option<f64>,
    pub last_output: Option<f64>,
    pub min_output: Option<f64>,
    pub max_output: Option<f64>,
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasmVerifyReport {
    pub mode: String,
    pub bars: usize,
    pub fuel_limit_per_bar: u64,
    pub all_verified: bool,
    pub modules: Vec<WasmModuleAudit>,
}

pub fn sanitize_crate_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("plugin name must not be empty".to_string());
    }

    let mut out = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '-' || ch == '_' {
            out.push('_');
        }
    }
    let cleaned = out.trim_matches('_').to_string();
    if cleaned.is_empty() {
        return Err(format!(
            "plugin name '{raw}' contains no ASCII alphanumeric characters"
        ));
    }

    if cleaned
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_digit())
    {
        Ok(format!("candel_plugin_{cleaned}"))
    } else {
        Ok(cleaned)
    }
}

/// Scaffolds a zero-dependency `#![no_std]` Rust `.wasm` indicator plugin crate compatible
/// with `crates/candel-wasm`'s `on_bar(open, high, low, close, volume) -> f64`, `init`, and `reset` ABI.
pub fn scaffold_wasm_plugin(
    raw_name: &str,
    dir_override: Option<&Path>,
) -> Result<WasmInitReport, String> {
    let crate_name = sanitize_crate_name(raw_name)?;
    let root_dir: PathBuf = match dir_override {
        Some(custom) => custom.to_path_buf(),
        None => PathBuf::from(&crate_name),
    };
    let src_dir = root_dir.join("src");

    fs::create_dir_all(&src_dir).map_err(|e| {
        format!(
            "failed to create plugin directory '{}': {e}",
            src_dir.display()
        )
    })?;

    let cargo_toml_path = root_dir.join("Cargo.toml");
    let lib_rs_path = src_dir.join("lib.rs");

    let cargo_toml = format!(
        r#"[package]
name = "{crate_name}"
version = "0.1.0"
edition = "2021"
license = "AGPL-3.0-or-later"
description = "Sandboxed zero-ambient-authority Candel .wasm quant indicator plugin."

[lib]
crate-type = ["cdylib"]

[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
panic = "abort"
strip = "symbols"
"#
    );

    let lib_rs = format!(
        r#"// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.
//
// Plugin: `{crate_name}`
// Target: `wasm32-unknown-unknown` (zero host imports, <= 16 linear memory pages)

#![no_std]

use core::panic::PanicInfo;
use core::ptr::{{addr_of, addr_of_mut}};

#[panic_handler]
fn panic(_info: &PanicInfo<'_>) -> ! {{
    loop {{}}
}}

struct FilterState {{
    initialized: bool,
    alpha: f64,
    ema_estimate: f64,
}}

static mut STATE: FilterState = FilterState {{
    initialized: false,
    alpha: 2.0 / (14.0 + 1.0),
    ema_estimate: 0.0,
}};

/// Optional period initializer invoked by `candel-wasm` prior to bar streaming.
#[no_mangle]
pub extern "C" fn init(period: f64) {{
    let safe_period = if period > 1.0 {{ period }} else {{ 14.0 }};
    // SAFETY: `candel-wasm` executes each sandboxed `.wasm` instance single-threaded.
    unsafe {{
        (*addr_of_mut!(STATE)).initialized = false;
        (*addr_of_mut!(STATE)).alpha = 2.0 / (safe_period + 1.0);
        (*addr_of_mut!(STATE)).ema_estimate = 0.0;
    }}
}}

/// Resets internal indicator state registers between symbol or timeframe reloads.
#[no_mangle]
pub extern "C" fn reset() {{
    // SAFETY: `candel-wasm` executes each sandboxed `.wasm` instance single-threaded.
    unsafe {{
        (*addr_of_mut!(STATE)).initialized = false;
        (*addr_of_mut!(STATE)).ema_estimate = 0.0;
    }}
}}

/// Streaming OHLCV callback evaluated by `candel-wasm` under deterministic CPU instruction fuel metering.
#[no_mangle]
pub extern "C" fn on_bar(open: f64, high: f64, low: f64, close: f64, _volume: f64) -> f64 {{
    let hlc4 = (open + high + low + close) * 0.25;
    // SAFETY: `candel-wasm` executes each sandboxed `.wasm` instance single-threaded.
    unsafe {{
        let initialized = (*addr_of!(STATE)).initialized;
        let alpha = (*addr_of!(STATE)).alpha;
        let prev = (*addr_of!(STATE)).ema_estimate;
        let next = if !initialized {{
            (*addr_of_mut!(STATE)).initialized = true;
            hlc4
        }} else {{
            prev + alpha * (hlc4 - prev)
        }};
        (*addr_of_mut!(STATE)).ema_estimate = next;
        next
    }}
}}
"#
    );

    fs::write(&cargo_toml_path, cargo_toml)
        .map_err(|e| format!("failed to write '{}': {e}", cargo_toml_path.display()))?;
    fs::write(&lib_rs_path, lib_rs)
        .map_err(|e| format!("failed to write '{}': {e}", lib_rs_path.display()))?;

    Ok(WasmInitReport {
        crate_name,
        target_dir: root_dir.display().to_string(),
        cargo_toml_path: cargo_toml_path.display().to_string(),
        lib_rs_path: lib_rs_path.display().to_string(),
        build_command: "cargo build --target wasm32-unknown-unknown --release".to_string(),
    })
}

/// Validates a `.wasm` binary against `candel-wasm` sandbox invariants (`\0asm\x01\0\0\0` magic,
/// zero ambient host imports, `<= 16` pages linear memory, `on_bar` export) and benchmarks fuel
/// across `bars` synthetic OHLCV candles.
pub fn verify_wasm_bytes(
    plugin_name: &str,
    source_path: &str,
    bytes: &[u8],
    bars: usize,
    fuel_limit_per_bar: u64,
) -> Result<WasmModuleAudit, String> {
    let eval_bars = bars.max(1);
    let fuel_cap = fuel_limit_per_bar.max(1);
    let magic_header_valid = bytes.len() >= 8 && &bytes[0..8] == b"\0asm\x01\0\0\0";
    if !magic_header_valid {
        return Err(format!(
            "module '{plugin_name}' failed WebAssembly MVP magic check (expected \\0asm\\x01\\0\\0\\0)"
        ));
    }

    let mut inst = WasmInstance::from_bytes(bytes)
        .map_err(|e| format!("module '{plugin_name}' rejected by candel-wasm sandbox: {e}"))?;

    if !inst.has_export("on_bar") {
        return Err(format!(
            "module '{plugin_name}' is missing required exported function `on_bar(f64, f64, f64, f64, f64) -> f64`"
        ));
    }

    let exports = inst.exported_functions();
    let mut total_fuel_used = 0u64;

    if inst.has_export("reset") {
        let (_, reset_fuel) = inst
            .call_export("reset", &[], fuel_cap)
            .map_err(|e| format!("module '{plugin_name}' trapped during `reset()`: {e}"))?;
        total_fuel_used += reset_fuel;
    }

    if inst.has_export("init") {
        let (_, init_fuel) = inst
            .call_export("init", &[WasmVal::F64(14.0)], fuel_cap)
            .map_err(|e| format!("module '{plugin_name}' trapped during `init(14.0)`: {e}"))?;
        total_fuel_used += init_fuel;
    }

    let candles = generate_synthetic_candles(eval_bars, 145.0, 60);
    let mut max_fuel_single_bar = 0u64;
    let mut finite_output_count = 0usize;
    let mut first_output: Option<f64> = None;
    let mut last_output: Option<f64> = None;
    let mut min_output: Option<f64> = None;
    let mut max_output: Option<f64> = None;

    for bar in &candles {
        let args = [
            WasmVal::F64(bar.open.to_f64()),
            WasmVal::F64(bar.high.to_f64()),
            WasmVal::F64(bar.low.to_f64()),
            WasmVal::F64(bar.close.to_f64()),
            WasmVal::F64(bar.volume.to_f64()),
        ];
        let (ret, bar_fuel) = inst
            .call_export("on_bar", &args, fuel_cap)
            .map_err(|e| format!("module '{plugin_name}' trapped during `on_bar`: {e}"))?;

        total_fuel_used += bar_fuel;
        max_fuel_single_bar = max_fuel_single_bar.max(bar_fuel);

        if let Some(val) = ret.map(WasmVal::as_f64).filter(|v| v.is_finite()) {
            finite_output_count += 1;
            if first_output.is_none() {
                first_output = Some(val);
            }
            last_output = Some(val);
            min_output = Some(min_output.map_or(val, |cur| cur.min(val)));
            max_output = Some(max_output.map_or(val, |cur| cur.max(val)));
        }
    }

    Ok(WasmModuleAudit {
        plugin_name: plugin_name.to_string(),
        source_path: source_path.to_string(),
        size_bytes: bytes.len(),
        magic_header_valid: true,
        zero_ambient_imports: true,
        bounded_linear_memory: true,
        exports,
        bars_evaluated: eval_bars,
        fuel_limit_per_bar: fuel_cap,
        total_fuel_used,
        max_fuel_single_bar,
        avg_fuel_per_bar: (total_fuel_used as f64) / (eval_bars as f64),
        finite_output_count,
        first_output,
        last_output,
        min_output,
        max_output,
        verified: finite_output_count > 0,
    })
}

/// Verifies either an explicit `.wasm` binary file on disk or all 3 built-in `candel-wasm` modules.
pub fn verify_wasm_target(
    wasm_path: Option<&Path>,
    builtin: bool,
    bars: usize,
    fuel_limit_per_bar: u64,
) -> Result<WasmVerifyReport, String> {
    let eval_bars = if bars == 0 { DEFAULT_VERIFY_BARS } else { bars };
    let fuel_cap = if fuel_limit_per_bar == 0 {
        DEFAULT_FUEL_LIMIT_PER_BAR
    } else {
        fuel_limit_per_bar
    };

    if builtin {
        let builtins = [
            ("kalman_adaptive_trend", build_kalman_filter_wasm()),
            ("ehlers_supersmoother", build_supersmoother_filter_wasm()),
            ("orderflow_delta_z", build_orderflow_pressure_wasm()),
        ];
        let mut modules = Vec::with_capacity(builtins.len());
        for (name, bytes) in builtins {
            modules.push(verify_wasm_bytes(
                name,
                &format!("builtin://{name}.wasm"),
                &bytes,
                eval_bars,
                fuel_cap,
            )?);
        }
        let all_verified = modules.iter().all(|m| m.verified);
        return Ok(WasmVerifyReport {
            mode: "builtin_suite".to_string(),
            bars: eval_bars,
            fuel_limit_per_bar: fuel_cap,
            all_verified,
            modules,
        });
    }

    let path = wasm_path.ok_or_else(|| {
        "provide a `<path.wasm>` file or pass `--builtin` to verify Candel's 3 seeded `.wasm` plugins"
            .to_string()
    })?;
    let bytes = fs::read(path).map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
    let plugin_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom_plugin");

    let audit = verify_wasm_bytes(
        plugin_name,
        &path.display().to_string(),
        &bytes,
        eval_bars,
        fuel_cap,
    )?;
    let all_verified = audit.verified;

    Ok(WasmVerifyReport {
        mode: "file".to_string(),
        bars: eval_bars,
        fuel_limit_per_bar: fuel_cap,
        all_verified,
        modules: vec![audit],
    })
}

pub fn format_wasm_init_text(rep: &WasmInitReport) -> String {
    format!(
        "Scaffolded Candel .wasm plugin crate `{}`\n  Directory : {}\n  Manifest  : {}\n  ABI Entry : {}\n  Compile   : {}",
        rep.crate_name,
        rep.target_dir,
        rep.cargo_toml_path,
        rep.lib_rs_path,
        rep.build_command
    )
}

pub fn format_wasm_verify_text(rep: &WasmVerifyReport) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "Candel .wasm Sandbox Verification ({}, {} synthetic bars, fuel cap {}/bar) — Status: {}",
        rep.mode,
        rep.bars,
        rep.fuel_limit_per_bar,
        if rep.all_verified { "PASS" } else { "FAIL" }
    ));
    for m in &rep.modules {
        lines.push(format!(
            "  [{}] {} ({} B) | exports={:?} | fuel={} total ({:.1}/bar, max {}) | finite={}/{} | last={:.4}",
            if m.verified { "VERIFIED" } else { "INVALID" },
            m.plugin_name,
            m.size_bytes,
            m.exports,
            m.total_fuel_used,
            m.avg_fuel_per_bar,
            m.max_fuel_single_bar,
            m.finite_output_count,
            m.bars_evaluated,
            m.last_output.unwrap_or(f64::NAN),
        ));
    }
    lines.join("\n")
}
