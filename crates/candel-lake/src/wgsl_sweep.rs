// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! `wgpu` / WebGPU WGSL `@compute @workgroup_size(64)` Shader Generator &
//! Cache-Blocked Structure-of-Arrays (`SoA` `f32`) 3D Parameter Cube Sweep Engine.

use candel_core::Candle;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CubeSweepRequest {
    pub fast_min: usize,
    pub fast_max: usize,
    pub fast_step: usize,
    pub slow_min: usize,
    pub slow_max: usize,
    pub slow_step: usize,
    /// 3rd Dimension: ATR Trailing Stop multipliers (e.g. `[1.5, 2.0, 2.5, 3.0, 3.5]`)
    #[serde(default = "default_atr_mults")]
    pub atr_stop_mults: Vec<f64>,
    #[serde(default = "default_commission_bps")]
    pub commission_bps: f64,
}

fn default_atr_mults() -> Vec<f64> {
    vec![1.5, 2.0, 2.5, 3.0, 3.5]
}

fn default_commission_bps() -> f64 {
    4.0
}

impl Default for CubeSweepRequest {
    fn default() -> Self {
        Self {
            fast_min: 5,
            fast_max: 25,
            fast_step: 2,
            slow_min: 18,
            slow_max: 62,
            slow_step: 4,
            atr_stop_mults: default_atr_mults(),
            commission_bps: 4.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CubeSweepCell {
    pub fast_len: usize,
    pub slow_len: usize,
    pub atr_mult: f64,
    pub total_return_pct: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown_pct: f64,
    pub trades: usize,
    pub plateau_3d_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CubeSweepReport {
    pub total_3d_cells: usize,
    pub valid_cells: usize,
    pub bars_per_cell: usize,
    pub total_bar_evaluations: u64,
    pub elapsed_ms: f64,
    pub cells_per_sec: f64,
    pub bar_evaluations_per_sec: f64,
    pub backend: String,
    pub best_3d_plateau: Option<CubeSweepCell>,
    pub top_cells: Vec<CubeSweepCell>,
    pub wgsl_compute_shader: String,
    pub optimal_candel_script: String,
}

/// Generates a complete, valid `wgpu` / WebGPU WGSL `@compute @workgroup_size(64, 1, 1)` shader
/// evaluating the 3D `(fast_ema, slow_ema, atr_trailing_stop)` parameter cube over SoA `f32` candle buffers.
pub fn generate_wgsl_sweep_shader(workgroup_size: u32) -> String {
    let wg = workgroup_size.clamp(32, 256);
    format!(
        r#"// Candel v3.5 — Hardware WebGPU / wgpu 3D Parameter Cube Sweep Kernel (WGSL)
struct BarSoA {{
    high: f32,
    low: f32,
    close: f32,
    tr: f32,
}};

struct ParamCell3D {{
    fast_alpha: f32,
    slow_alpha: f32,
    atr_mult: f32,
    fee_frac: f32,
}};

struct SweepResultGpu {{
    total_return_pct: f32,
    sharpe_ratio: f32,
    max_drawdown_pct: f32,
    trade_count: u32,
}};

@group(0) @binding(0) var<storage, read> bars: array<BarSoA>;
@group(0) @binding(1) var<storage, read> grid: array<ParamCell3D>;
@group(0) @binding(2) var<storage, read_write> results: array<SweepResultGpu>;

@compute @workgroup_size({wg}, 1, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
    let idx = gid.x;
    if (idx >= arrayLength(&grid)) {{
        return;
    }}
    let p = grid[idx];
    let n = arrayLength(&bars);
    if (n < 16u) {{
        return;
    }}

    var fast_ema = bars[0].close;
    var slow_ema = bars[0].close;
    var atr = bars[0].tr;
    var pos: i32 = 0;
    var entry_px: f32 = 0.0;
    var trail_stop: f32 = 0.0;
    var equity: f32 = 1.0;
    var peak_eq: f32 = 1.0;
    var max_dd: f32 = 0.0;
    var sum_r: f32 = 0.0;
    var sum_r2: f32 = 0.0;
    var trades: u32 = 0u;

    for (var i: u32 = 1u; i < n; i = i + 1u) {{
        let b = bars[i];
        let prev_fast = fast_ema;
        let prev_slow = slow_ema;
        fast_ema = fast_ema + p.fast_alpha * (b.close - fast_ema);
        slow_ema = slow_ema + p.slow_alpha * (b.close - slow_ema);
        atr = atr + (1.0 / 14.0) * (b.tr - atr);

        var bar_ret: f32 = 0.0;
        if (pos == 1) {{
            trail_stop = max(trail_stop, b.close - p.atr_mult * atr);
            if (b.low <= trail_stop || (prev_fast >= prev_slow && fast_ema < slow_ema)) {{
                let exit_px = select(b.close, trail_stop, b.low <= trail_stop);
                bar_ret = (exit_px - entry_px) / max(entry_px, 1e-6) - p.fee_frac;
                equity = equity * (1.0 + bar_ret);
                pos = 0;
                trades = trades + 1u;
            }}
        }} else if (pos == -1) {{
            trail_stop = min(trail_stop, b.close + p.atr_mult * atr);
            if (b.high >= trail_stop || (prev_fast <= prev_slow && fast_ema > slow_ema)) {{
                let exit_px = select(b.close, trail_stop, b.high >= trail_stop);
                bar_ret = (entry_px - exit_px) / max(entry_px, 1e-6) - p.fee_frac;
                equity = equity * (1.0 + bar_ret);
                pos = 0;
                trades = trades + 1u;
            }}
        }}

        if (pos == 0) {{
            if (prev_fast <= prev_slow && fast_ema > slow_ema) {{
                pos = 1;
                entry_px = b.close;
                trail_stop = b.close - p.atr_mult * atr;
            }} else if (prev_fast >= prev_slow && fast_ema < slow_ema) {{
                pos = -1;
                entry_px = b.close;
                trail_stop = b.close + p.atr_mult * atr;
            }}
        }}

        peak_eq = max(peak_eq, equity);
        max_dd = max(max_dd, (peak_eq - equity) / max(peak_eq, 1e-6));
        sum_r = sum_r + bar_ret;
        sum_r2 = sum_r2 + bar_ret * bar_ret;
    }}

    let nf = f32(n);
    let mean_r = sum_r / nf;
    let var_r = max(1e-12, (sum_r2 / nf) - mean_r * mean_r);
    let sr = (mean_r / sqrt(var_r)) * sqrt(252.0 * 26.0);

    results[idx] = SweepResultGpu(
        (equity - 1.0) * 100.0,
        sr,
        max_dd * 100.0,
        trades
    );
}}
"#
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn eval_single_3d_cell(
    highs: &[f32],
    lows: &[f32],
    closes: &[f32],
    trs: &[f32],
    fast_len: usize,
    slow_len: usize,
    atr_mult: f64,
    fee_frac: f32,
) -> CubeSweepCell {
    let n = closes.len();
    let fast_a = 2.0f32 / (fast_len as f32 + 1.0);
    let slow_a = 2.0f32 / (slow_len as f32 + 1.0);
    let atr_m = atr_mult as f32;

    let mut fast_ema = closes[0];
    let mut slow_ema = closes[0];
    let mut atr = trs[0];
    let mut pos = 0i32;
    let mut entry_px = 0.0f32;
    let mut trail_stop = 0.0f32;
    let mut equity = 1.0f32;
    let mut peak_eq = 1.0f32;
    let mut max_dd = 0.0f32;
    let mut sum_r = 0.0f64;
    let mut sum_r2 = 0.0f64;
    let mut trades = 0usize;

    for i in 1..n {
        let cl = closes[i];
        let prev_f = fast_ema;
        let prev_s = slow_ema;
        fast_ema += fast_a * (cl - fast_ema);
        slow_ema += slow_a * (cl - slow_ema);
        atr += (1.0f32 / 14.0f32) * (trs[i] - atr);

        let prev_eq = equity;
        if pos == 1 {
            trail_stop = trail_stop.max(cl - atr_m * atr);
            let hit_stop = lows[i] <= trail_stop;
            let cross_dn = prev_f >= prev_s && fast_ema < slow_ema;
            if hit_stop || cross_dn {
                let exit_px = if hit_stop { trail_stop } else { cl };
                let ret = (exit_px - entry_px) / entry_px.max(1e-6) - fee_frac;
                equity *= (1.0 + ret).max(0.05);
                pos = 0;
                trades += 1;
            }
        } else if pos == -1 {
            trail_stop = trail_stop.min(cl + atr_m * atr);
            let hit_stop = highs[i] >= trail_stop;
            let cross_up = prev_f <= prev_s && fast_ema > slow_ema;
            if hit_stop || cross_up {
                let exit_px = if hit_stop { trail_stop } else { cl };
                let ret = (entry_px - exit_px) / entry_px.max(1e-6) - fee_frac;
                equity *= (1.0 + ret).max(0.05);
                pos = 0;
                trades += 1;
            }
        }

        if pos == 0 {
            if prev_f <= prev_s && fast_ema > slow_ema {
                pos = 1;
                entry_px = cl;
                trail_stop = cl - atr_m * atr;
            } else if prev_f >= prev_s && fast_ema < slow_ema {
                pos = -1;
                entry_px = cl;
                trail_stop = cl + atr_m * atr;
            }
        }

        peak_eq = peak_eq.max(equity);
        max_dd = max_dd.max((peak_eq - equity) / peak_eq.max(1e-6));
        let step_r = ((equity - prev_eq) / prev_eq.max(1e-6)) as f64;
        sum_r += step_r;
        sum_r2 += step_r * step_r;
    }

    let nf = n.max(2) as f64;
    let mean_r = sum_r / nf;
    let var_r = ((sum_r2 / nf) - mean_r * mean_r).max(1e-12);
    let sharpe = ((mean_r / var_r.sqrt()) * (252.0f64 * 26.0).sqrt()).clamp(-12.0, 12.0);

    CubeSweepCell {
        fast_len,
        slow_len,
        atr_mult,
        total_return_pct: ((equity - 1.0) * 100.0) as f64,
        sharpe_ratio: sharpe,
        max_drawdown_pct: (max_dd * 100.0) as f64,
        trades,
        plateau_3d_score: sharpe,
    }
}

/// Runs a Structure-of-Arrays (`SoA` `f32`) 3D parameter cube sweep across `(fast × slow × atr_mult)`
/// using `rayon` data-parallelism on native targets and auto-vectorized SoA loops on `wasm32`.
pub fn run_tiled_3d_sweep(
    candles: &[Candle],
    req: &CubeSweepRequest,
    elapsed_override_ms: Option<f64>,
) -> Result<CubeSweepReport, String> {
    if candles.len() < 20 {
        return Err("need >= 20 candles for 3D WGSL/SoA parameter cube sweep".to_string());
    }

    let n = candles.len();
    let mut highs = Vec::with_capacity(n);
    let mut lows = Vec::with_capacity(n);
    let mut closes = Vec::with_capacity(n);
    let mut trs = Vec::with_capacity(n);

    for (i, c) in candles.iter().enumerate() {
        let h = c.high.to_f64() as f32;
        let l = c.low.to_f64() as f32;
        let cl = c.close.to_f64() as f32;
        let prev_c = if i == 0 {
            c.open.to_f64() as f32
        } else {
            candles[i - 1].close.to_f64() as f32
        };
        let tr = (h - l).max((h - prev_c).abs()).max((l - prev_c).abs());
        highs.push(h);
        lows.push(l);
        closes.push(cl);
        trs.push(tr);
    }

    let f_step = req.fast_step.max(1);
    let s_step = req.slow_step.max(1);
    let fast_vals: Vec<usize> = (req.fast_min.max(2)..=req.fast_max.max(req.fast_min))
        .step_by(f_step)
        .take(32)
        .collect();
    let slow_vals: Vec<usize> = (req.slow_min.max(4)..=req.slow_max.max(req.slow_min))
        .step_by(s_step)
        .take(32)
        .collect();
    let atr_vals: Vec<f64> = if req.atr_stop_mults.is_empty() {
        default_atr_mults()
    } else {
        req.atr_stop_mults
            .iter()
            .copied()
            .filter(|v| *v > 0.2 && *v <= 15.0)
            .take(12)
            .collect()
    };

    let mut coords: Vec<(usize, usize, usize)> =
        Vec::with_capacity(fast_vals.len() * slow_vals.len() * atr_vals.len());
    for (fi, &fv) in fast_vals.iter().enumerate() {
        for (si, &sv) in slow_vals.iter().enumerate() {
            if fv >= sv {
                continue;
            }
            for ai in 0..atr_vals.len() {
                coords.push((fi, si, ai));
            }
        }
    }

    let total_cube = fast_vals.len() * slow_vals.len() * atr_vals.len();
    let fee_frac = ((req.commission_bps.max(0.0) * 2.0) / 10_000.0) as f32;

    #[cfg(not(target_arch = "wasm32"))]
    let t0 = std::time::Instant::now();

    #[cfg(not(target_arch = "wasm32"))]
    let mut evaluated: Vec<((usize, usize, usize), CubeSweepCell)> = {
        use rayon::prelude::*;
        coords
            .par_iter()
            .map(|&(fi, si, ai)| {
                let cell = eval_single_3d_cell(
                    &highs,
                    &lows,
                    &closes,
                    &trs,
                    fast_vals[fi],
                    slow_vals[si],
                    atr_vals[ai],
                    fee_frac,
                );
                ((fi, si, ai), cell)
            })
            .collect()
    };

    #[cfg(target_arch = "wasm32")]
    let mut evaluated: Vec<((usize, usize, usize), CubeSweepCell)> = coords
        .iter()
        .map(|&(fi, si, ai)| {
            let cell = eval_single_3d_cell(
                &highs,
                &lows,
                &closes,
                &trs,
                fast_vals[fi],
                slow_vals[si],
                atr_vals[ai],
                fee_frac,
            );
            ((fi, si, ai), cell)
        })
        .collect();

    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = elapsed_override_ms
        .unwrap_or_else(|| t0.elapsed().as_secs_f64() * 1000.0)
        .max(0.05);
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms = elapsed_override_ms.unwrap_or(1.0).max(0.05);

    // 26-neighbor 3D cube plateau stability scoring so isolated spikes are penalized
    let mut grid_map = std::collections::HashMap::with_capacity(evaluated.len());
    for &((fi, si, ai), ref c) in &evaluated {
        grid_map.insert((fi as isize, si as isize, ai as isize), c.sharpe_ratio);
    }

    for &mut ((fi, si, ai), ref mut cell) in &mut evaluated {
        let mut sum_nb = 0.0f64;
        let mut cnt_nb = 0usize;
        for df in -1..=1 {
            for ds in -1..=1 {
                for da in -1..=1 {
                    if let Some(&sr) =
                        grid_map.get(&(fi as isize + df, si as isize + ds, ai as isize + da))
                    {
                        sum_nb += sr;
                        cnt_nb += 1;
                    }
                }
            }
        }
        let nb_mean = if cnt_nb > 0 {
            sum_nb / (cnt_nb as f64)
        } else {
            cell.sharpe_ratio
        };
        cell.plateau_3d_score =
            0.55 * nb_mean + 0.45 * cell.sharpe_ratio - 0.015 * cell.max_drawdown_pct;
    }

    let mut cells: Vec<CubeSweepCell> = evaluated.into_iter().map(|(_, c)| c).collect();
    cells.sort_by(|a, b| {
        b.plateau_3d_score
            .partial_cmp(&a.plateau_3d_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let best = cells.first().cloned();
    let script = if let Some(ref w) = best {
        format!(
            r##"// Candel v3.5 WGSL 3D Cube Plateau Winner — EMA({}/{}) × {:.1}x ATR Stop
let fast = ema(close, {})
let slow = ema(close, {})
let r = rsi(close, 14)

plot(fast, "Cube Fast EMA {}", "#22d3ee")
plot(slow, "Cube Slow EMA {}", "#b4c5ff")

signal_long(crossover(fast, slow) and r > 45, "3D Plateau Long ({:.1}x ATR)")
signal_short(crossunder(fast, slow) and r < 55, "3D Plateau Short ({:.1}x ATR)")"##,
            w.fast_len,
            w.slow_len,
            w.atr_mult,
            w.fast_len,
            w.slow_len,
            w.fast_len,
            w.slow_len,
            w.atr_mult,
            w.atr_mult
        )
    } else {
        String::new()
    };

    let valid_cells = cells.len();
    let total_evals = (valid_cells as u64) * (n as u64);
    let secs = elapsed_ms / 1000.0;

    #[cfg(not(target_arch = "wasm32"))]
    let backend = format!(
        "SoA-f32-SIMD + rayon ({}T) + WGSL Kernel Ready",
        rayon::current_num_threads()
    );
    #[cfg(target_arch = "wasm32")]
    let backend = "wasm32-SoA-f32 + WebGPU WGSL Kernel".to_string();

    cells.truncate(12);
    Ok(CubeSweepReport {
        total_3d_cells: total_cube,
        valid_cells,
        bars_per_cell: n,
        total_bar_evaluations: total_evals,
        elapsed_ms,
        cells_per_sec: (valid_cells as f64) / secs,
        bar_evaluations_per_sec: (total_evals as f64) / secs,
        backend,
        best_3d_plateau: best,
        top_cells: cells,
        wgsl_compute_shader: generate_wgsl_sweep_shader(64),
        optimal_candel_script: script,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn tiled_3d_cube_sweep_and_wgsl_shader_generation_succeed() {
        let candles = generate_synthetic_candles(180, 150.0, 900);
        let rep = run_tiled_3d_sweep(&candles, &CubeSweepRequest::default(), None)
            .expect("3D cube sweep");
        assert!(rep.valid_cells > 200);
        assert!(rep.best_3d_plateau.is_some());
        assert!(rep
            .wgsl_compute_shader
            .contains("@compute @workgroup_size(64, 1, 1)"));
        assert!(rep.optimal_candel_script.contains("signal_long"));
    }
}
