// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Hot-reloadable `.wasm` plugin registry and built-in binary `.wasm` quant indicators.
//! Every plugin runs inside `WasmInstance` with zero filesystem/network imports and strict
//! per-bar CPU instruction fuel limits.

use crate::vm::{WasmError, WasmInstance, WasmVal};
use candel_core::Candle;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasmPluginInfo {
    pub id: String,
    pub file_name: String,
    pub display_name: String,
    pub pane: String,
    pub default_color: String,
    pub size_bytes: usize,
    pub exports: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasmPluginRunOutput {
    pub plugin_id: String,
    pub display_name: String,
    pub pane: String,
    pub color: String,
    pub values: Vec<Option<f64>>,
    pub total_fuel_used: u64,
}

#[derive(Debug, Clone)]
pub struct WasmPluginRegistry {
    dir: PathBuf,
}

impl WasmPluginRegistry {
    pub fn new(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref().to_path_buf();
        let _ = fs::create_dir_all(&dir);
        let reg = Self { dir };
        reg.seed_builtin_wasm_modules();
        reg
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.dir
    }

    /// Seeds real compiled `.wasm` binary modules (`\0asm\x01\0\0\0`) into `<app_data_dir>/plugins/`
    /// on first boot so users can inspect, hot-reload, or add custom Rust/C/Zig `.wasm` indicators.
    pub fn seed_builtin_wasm_modules(&self) {
        let builtins = [
            ("kalman_adaptive_trend.wasm", build_kalman_filter_wasm()),
            (
                "ehlers_supersmoother.wasm",
                build_supersmoother_filter_wasm(),
            ),
            ("orderflow_delta_z.wasm", build_orderflow_pressure_wasm()),
        ];
        for (fname, bytes) in builtins {
            let target = self.dir.join(fname);
            if !target.exists() {
                let _ = fs::write(&target, &bytes);
            }
        }
    }

    /// Scans the plugins folder on demand (1-click hot-reload) and validates every `.wasm` binary.
    pub fn list_plugins(&self) -> Vec<WasmPluginInfo> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("wasm") {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let Ok(inst) = WasmInstance::from_bytes(&bytes) else {
                continue;
            };
            if !inst.has_export("on_bar") {
                continue;
            }
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("plugin.wasm")
                .to_string();
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("plugin")
                .to_string();

            let (display_name, pane, default_color) = metadata_for_stem(&stem);
            out.push(WasmPluginInfo {
                id: stem,
                file_name: fname,
                display_name,
                pane,
                default_color,
                size_bytes: bytes.len(),
                exports: inst.exported_functions(),
            });
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Installs or updates a custom `.wasm` binary after validating zero-import sandbox invariants.
    pub fn install_wasm_bytes(
        &self,
        raw_name: &str,
        bytes: &[u8],
    ) -> Result<WasmPluginInfo, WasmError> {
        let inst = WasmInstance::from_bytes(bytes)?;
        if !inst.has_export("on_bar") {
            return Err(WasmError::ExportNotFound("on_bar".into()));
        }
        let clean_stem: String = raw_name
            .trim_end_matches(".wasm")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let stem = if clean_stem.is_empty() {
            "custom_indicator".to_string()
        } else {
            clean_stem
        };
        let fname = format!("{stem}.wasm");
        fs::write(self.dir.join(&fname), bytes)
            .map_err(|e| WasmError::InvalidModule(e.to_string()))?;

        let (display_name, pane, default_color) = metadata_for_stem(&stem);
        Ok(WasmPluginInfo {
            id: stem,
            file_name: fname,
            display_name,
            pane,
            default_color,
            size_bytes: bytes.len(),
            exports: inst.exported_functions(),
        })
    }

    /// Executes an installed `.wasm` indicator across `candles` (`on_bar(open, high, low, close, volume) -> f64`)
    /// under a strict per-bar CPU instruction fuel cap.
    pub fn execute_plugin(
        &self,
        plugin_id: &str,
        candles: &[Candle],
        param: Option<f64>,
        max_fuel_per_bar: u64,
    ) -> Result<WasmPluginRunOutput, WasmError> {
        let clean: String = plugin_id
            .trim_end_matches(".wasm")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let path = self.dir.join(format!("{clean}.wasm"));
        let bytes = fs::read(&path)
            .map_err(|_| WasmError::InvalidModule(format!("plugin '{clean}.wasm' not found")))?;
        let mut inst = WasmInstance::from_bytes(&bytes)?;

        let mut total_fuel = 0u64;
        if inst.has_export("init") {
            let (_, f) = inst.call_export(
                "init",
                &[WasmVal::F64(param.unwrap_or(14.0))],
                max_fuel_per_bar,
            )?;
            total_fuel += f;
        }

        let mut values = Vec::with_capacity(candles.len());
        for c in candles {
            let args = [
                WasmVal::F64(c.open.to_f64()),
                WasmVal::F64(c.high.to_f64()),
                WasmVal::F64(c.low.to_f64()),
                WasmVal::F64(c.close.to_f64()),
                WasmVal::F64(c.volume.to_f64()),
            ];
            let (ret, f) = inst.call_export("on_bar", &args, max_fuel_per_bar)?;
            total_fuel += f;
            let v = ret.map(|x| x.as_f64()).filter(|x| x.is_finite());
            values.push(v);
        }

        let (display_name, pane, color) = metadata_for_stem(&clean);
        Ok(WasmPluginRunOutput {
            plugin_id: clean,
            display_name,
            pane,
            color,
            values,
            total_fuel_used: total_fuel,
        })
    }
}

fn metadata_for_stem(stem: &str) -> (String, String, String) {
    match stem {
        "kalman_adaptive_trend" => (
            "WASM: Kalman Adaptive Trend".into(),
            "main".into(),
            "#22d3ee".into(),
        ),
        "ehlers_supersmoother" => (
            "WASM: Ehlers 2-Pole SuperSmoother".into(),
            "main".into(),
            "#f472b6".into(),
        ),
        "orderflow_delta_z" => (
            "WASM: Intrabar Orderflow Impulse".into(),
            "sub".into(),
            "#34d399".into(),
        ),
        other => (
            format!("WASM: {}", other.replace('_', " ")),
            "main".into(),
            "#b4c5ff".into(),
        ),
    }
}

// ============================================================================
// DETERMINISTIC WASM BINARY ASSEMBLER FOR BUILT-IN `.wasm` QUANT MODULES
// ============================================================================
fn push_uleb(buf: &mut Vec<u8>, mut val: usize) {
    loop {
        let mut b = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            b |= 0x80;
        }
        buf.push(b);
        if val == 0 {
            break;
        }
    }
}

fn push_section(module: &mut Vec<u8>, id: u8, payload: &[u8]) {
    module.push(id);
    push_uleb(module, payload.len());
    module.extend_from_slice(payload);
}

fn assemble_indicator_wasm(num_f64_globals: usize, on_bar_body_ops: &[u8]) -> Vec<u8> {
    let mut m = Vec::from(b"\0asm\x01\0\0\0".as_slice());

    // Section 1: Type section -> type 0: `(f64, f64, f64, f64, f64) -> f64`
    let type_sec = [
        0x01, // 1 type
        0x60, // func
        0x05, 0x7C, 0x7C, 0x7C, 0x7C, 0x7C, // 5 x f64 params (open, high, low, close, volume)
        0x01, 0x7C, // 1 x f64 result
    ];
    push_section(&mut m, 1, &type_sec);

    // Section 3: Function section -> func 0 uses type 0
    push_section(&mut m, 3, &[0x01, 0x00]);

    // Section 6: Global section -> `num_f64_globals` mutable f64 state registers initialized to 0.0
    if num_f64_globals > 0 {
        let mut gsec = Vec::new();
        push_uleb(&mut gsec, num_f64_globals);
        for _ in 0..num_f64_globals {
            gsec.push(0x7C); // f64
            gsec.push(0x01); // mutable
            gsec.push(0x44); // f64.const 0.0
            gsec.extend_from_slice(&0.0_f64.to_le_bytes());
            gsec.push(0x0B); // end
        }
        push_section(&mut m, 6, &gsec);
    }

    // Section 7: Export section -> export "on_bar" (func 0)
    let mut esec = Vec::new();
    esec.push(0x01);
    let name = b"on_bar";
    push_uleb(&mut esec, name.len());
    esec.extend_from_slice(name);
    esec.push(0x00); // func export
    esec.push(0x00); // index 0
    push_section(&mut m, 7, &esec);

    // Section 10: Code section -> 1 function with 2 f64 scratch locals (indices 5 & 6)
    let mut body = Vec::new();
    body.push(0x01); // 1 local group
    body.push(0x02); // count = 2
    body.push(0x7C); // f64
    body.extend_from_slice(on_bar_body_ops);
    body.push(0x0B); // end

    let mut csec = Vec::new();
    csec.push(0x01); // 1 function body
    push_uleb(&mut csec, body.len());
    csec.extend_from_slice(&body);
    push_section(&mut m, 10, &csec);

    m
}

fn f64_const_op(v: f64) -> [u8; 9] {
    let mut out = [0u8; 9];
    out[0] = 0x44;
    out[1..9].copy_from_slice(&v.to_le_bytes());
    out
}

/// Built-in `.wasm` #1: Kalman Adaptive Velocity Trend Filter
/// Globals: `g0 = initialized (0 or 1)`, `g1 = state_est`, `g2 = velocity_est`
pub fn build_kalman_filter_wasm() -> Vec<u8> {
    let mut ops = Vec::new();
    // Typical price = (high + low + close * 2.0) * 0.25 -> local 5
    ops.extend_from_slice(&[0x20, 0x01]); // local.get 1 (high)
    ops.extend_from_slice(&[0x20, 0x02]); // local.get 2 (low)
    ops.push(0xA0); // f64.add
    ops.extend_from_slice(&[0x20, 0x03]); // local.get 3 (close)
    ops.extend_from_slice(&f64_const_op(2.0));
    ops.push(0xA2); // f64.mul
    ops.push(0xA0); // f64.add
    ops.extend_from_slice(&f64_const_op(0.25));
    ops.push(0xA2); // f64.mul
    ops.extend_from_slice(&[0x21, 0x05]); // local.set 5 (meas)

    // if g0 == 0.0 { g0 = 1.0; g1 = meas; g2 = 0.0; }
    ops.extend_from_slice(&[0x23, 0x00]); // global.get 0
    ops.extend_from_slice(&f64_const_op(0.0));
    ops.push(0x61); // f64.eq
    ops.extend_from_slice(&[0x04, 0x40]); // if (void)
    ops.extend_from_slice(&f64_const_op(1.0));
    ops.extend_from_slice(&[0x24, 0x00]); // global.set 0
    ops.extend_from_slice(&[0x20, 0x05]); // local.get 5
    ops.extend_from_slice(&[0x24, 0x01]); // global.set 1
    ops.push(0x05); // else
                    // pred = g1 + g2 -> local 6; err = meas - pred
    ops.extend_from_slice(&[0x23, 0x01]);
    ops.extend_from_slice(&[0x23, 0x02]);
    ops.push(0xA0); // pred
    ops.extend_from_slice(&[0x22, 0x06]); // local.tee 6
    ops.extend_from_slice(&[0x20, 0x05]); // meas
    ops.extend_from_slice(&[0x20, 0x06]); // pred
    ops.push(0xA1); // err = meas - pred
    ops.extend_from_slice(&[0x21, 0x05]); // local.set 5 = err
    ops.push(0x1A); // drop tee'd pred
                    // g1 = pred + 0.24 * err
    ops.extend_from_slice(&[0x20, 0x06]);
    ops.extend_from_slice(&[0x20, 0x05]);
    ops.extend_from_slice(&f64_const_op(0.24));
    ops.push(0xA2);
    ops.push(0xA0);
    ops.extend_from_slice(&[0x24, 0x01]);
    // g2 = g2 * 0.88 + 0.045 * err
    ops.extend_from_slice(&[0x23, 0x02]);
    ops.extend_from_slice(&f64_const_op(0.88));
    ops.push(0xA2);
    ops.extend_from_slice(&[0x20, 0x05]);
    ops.extend_from_slice(&f64_const_op(0.045));
    ops.push(0xA2);
    ops.push(0xA0);
    ops.extend_from_slice(&[0x24, 0x02]);
    ops.push(0x0B); // end if

    ops.extend_from_slice(&[0x23, 0x01]); // return g1
    assemble_indicator_wasm(3, &ops)
}

/// Built-in `.wasm` #2: Ehlers 2-Pole SuperSmoother Filter (10-bar cutoff)
/// Globals: `g0 = init`, `g1 = filt_1`, `g2 = filt_2`, `g3 = prev_src`
pub fn build_supersmoother_filter_wasm() -> Vec<u8> {
    // 10-bar SuperSmoother coefficients: c1 = 0.08879, c2 = 1.32677, c3 = -0.41556
    let c1 = 0.08879_f64;
    let c2 = 1.32677_f64;
    let c3 = -0.41556_f64;
    let mut ops = Vec::new();
    // src = (high + low) * 0.5 -> local 5
    ops.extend_from_slice(&[0x20, 0x01, 0x20, 0x02, 0xA0]);
    ops.extend_from_slice(&f64_const_op(0.5));
    ops.push(0xA2);
    ops.extend_from_slice(&[0x21, 0x05]);

    ops.extend_from_slice(&[0x23, 0x00]);
    ops.extend_from_slice(&f64_const_op(0.0));
    ops.push(0x61);
    ops.extend_from_slice(&[0x04, 0x40]); // if g0 == 0
    ops.extend_from_slice(&f64_const_op(1.0));
    ops.extend_from_slice(&[0x24, 0x00]);
    ops.extend_from_slice(&[0x20, 0x05, 0x24, 0x01]);
    ops.extend_from_slice(&[0x20, 0x05, 0x24, 0x02]);
    ops.extend_from_slice(&[0x20, 0x05, 0x24, 0x03]);
    ops.push(0x05); // else
                    // next = c1 * (src + prev_src) * 0.5 + c2 * filt_1 + c3 * filt_2 -> local 6
    ops.extend_from_slice(&[0x20, 0x05, 0x23, 0x03, 0xA0]);
    ops.extend_from_slice(&f64_const_op(0.5 * c1));
    ops.push(0xA2);
    ops.extend_from_slice(&[0x23, 0x01]);
    ops.extend_from_slice(&f64_const_op(c2));
    ops.push(0xA2);
    ops.push(0xA0);
    ops.extend_from_slice(&[0x23, 0x02]);
    ops.extend_from_slice(&f64_const_op(c3));
    ops.push(0xA2);
    ops.push(0xA0);
    ops.extend_from_slice(&[0x21, 0x06]); // next
                                          // shift registers: g2 = g1; g1 = next; g3 = src
    ops.extend_from_slice(&[0x23, 0x01, 0x24, 0x02]);
    ops.extend_from_slice(&[0x20, 0x06, 0x24, 0x01]);
    ops.extend_from_slice(&[0x20, 0x05, 0x24, 0x03]);
    ops.push(0x0B);

    ops.extend_from_slice(&[0x23, 0x01]); // return g1
    assemble_indicator_wasm(4, &ops)
}

/// Built-in `.wasm` #3: Intrabar Orderflow Impulse Oscillator (`[-100, +100]` sub-pane)
pub fn build_orderflow_pressure_wasm() -> Vec<u8> {
    let mut ops = Vec::new();
    // range = max(high - low, 1e-6) -> local 5
    ops.extend_from_slice(&[0x20, 0x01, 0x20, 0x02, 0xA1]);
    ops.extend_from_slice(&f64_const_op(1e-6));
    ops.push(0xA5); // f64.max
    ops.extend_from_slice(&[0x21, 0x05]);
    // raw_pressure = ((close - open) / range) * 100.0 -> local 6
    ops.extend_from_slice(&[0x20, 0x03, 0x20, 0x00, 0xA1]);
    ops.extend_from_slice(&[0x20, 0x05, 0xA3]);
    ops.extend_from_slice(&f64_const_op(100.0));
    ops.push(0xA2);
    ops.extend_from_slice(&[0x21, 0x06]);
    // EMA smooth: g0 = g0 * 0.75 + local6 * 0.25
    ops.extend_from_slice(&[0x23, 0x00]);
    ops.extend_from_slice(&f64_const_op(0.75));
    ops.push(0xA2);
    ops.extend_from_slice(&[0x20, 0x06]);
    ops.extend_from_slice(&f64_const_op(0.25));
    ops.push(0xA2);
    ops.push(0xA0);
    ops.extend_from_slice(&[0x24, 0x00]);
    ops.extend_from_slice(&[0x23, 0x00]);
    assemble_indicator_wasm(1, &ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn wasm_registry_seeds_runs_and_enforces_fuel_and_import_isolation() {
        let tmp = std::env::temp_dir().join(format!("candel_wasm_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let reg = WasmPluginRegistry::new(&tmp);

        let plugins = reg.list_plugins();
        assert_eq!(plugins.len(), 3);

        let candles = generate_synthetic_candles(80, 125.0, 900);
        let out = reg
            .execute_plugin("kalman_adaptive_trend", &candles, None, 10_000)
            .expect("kalman .wasm executes cleanly");
        assert_eq!(out.values.len(), 80);
        assert!(out.values.last().and_then(|x| *x).is_some());
        assert!(out.total_fuel_used > 80);

        // Fuel limit of 3 instructions per bar must deterministically abort
        let fuel_err = reg
            .execute_plugin("kalman_adaptive_trend", &candles, None, 3)
            .expect_err("must hit fuel cap");
        assert!(matches!(fuel_err, WasmError::FuelExhausted(3)));

        // Module with an import section (ambient host call) must be rejected immediately
        let mut malicious = Vec::from(b"\0asm\x01\0\0\0".as_slice());
        push_section(
            &mut malicious,
            2,
            &[
                0x01, 0x04, b'w', b'a', b's', b'i', 0x02, b'f', b's', 0x00, 0x00,
            ],
        );
        let denied = WasmInstance::from_bytes(&malicious).expect_err("imports must be denied");
        assert!(matches!(denied, WasmError::ImportDenied(_)));

        let _ = fs::remove_dir_all(&tmp);
    }
}
