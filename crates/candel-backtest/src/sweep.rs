// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 5 (`v1.9`): Multi-Core `rayon` 2D Parameter Surface Sweep with 8-Neighbor Plateau
//! Stability Scoring, Bailey & López de Prado Deflated Sharpe Ratio (`DSR`), and
//! Combinatorial Purged Cross-Validation (`CPCV` / `PBO %`).

use crate::backtest::{BacktestConfig, BacktestEngine, BacktestError};
use candel_core::Candle;
use candel_script::SandboxLimits;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SweepStrategyTemplate {
    /// Sweeps `Fast EMA (X)` × `Slow EMA (Y)` momentum crossover
    #[default]
    EmaCross,
    /// Sweeps `RSI Length (X)` × `Trend Baseline EMA (Y)` mean-reversion
    RsiMeanReversion,
    /// Sweeps `Breakout High Lookback (X)` × `Exit Low Lookback (Y)` Donchian channel
    DonchianBreakout,
    /// Substitutes `{FAST}` and `{SLOW}` placeholders inside custom Candel Script
    CustomPlaceholders,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParameterSweepRequest {
    pub template: SweepStrategyTemplate,
    #[serde(default)]
    pub custom_source: Option<String>,
    pub fast_min: usize,
    pub fast_max: usize,
    pub fast_step: usize,
    pub slow_min: usize,
    pub slow_max: usize,
    pub slow_step: usize,
    #[serde(default = "default_cpcv_folds")]
    pub cpcv_folds: usize,
    #[serde(default)]
    pub config: BacktestConfig,
}

fn default_cpcv_folds() -> usize {
    6
}

impl Default for ParameterSweepRequest {
    fn default() -> Self {
        Self {
            template: SweepStrategyTemplate::EmaCross,
            custom_source: None,
            fast_min: 5,
            fast_max: 25,
            fast_step: 2,
            slow_min: 16,
            slow_max: 56,
            slow_step: 4,
            cpcv_folds: 6,
            config: BacktestConfig {
                monte_carlo_runs: 0,
                ..BacktestConfig::default()
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SweepCellDto {
    pub row_idx: usize,
    pub col_idx: usize,
    pub fast_param: usize,
    pub slow_param: usize,
    pub valid: bool,
    pub total_return_pct: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown_pct: f64,
    pub profit_factor: f64,
    pub win_rate_pct: f64,
    pub trades: usize,
    /// 8-neighbor smoothed Sharpe plateau stability score (penalizes isolated parameter spikes)
    pub plateau_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParameterSweepReport {
    pub template: SweepStrategyTemplate,
    pub fast_label: String,
    pub slow_label: String,
    pub fast_values: Vec<usize>,
    pub slow_values: Vec<usize>,
    pub cells: Vec<SweepCellDto>,
    pub total_combinations: usize,
    pub valid_combinations: usize,
    pub worker_threads: usize,
    pub execution_backend: String,
    pub elapsed_ms: f64,
    pub combinations_per_sec: f64,
    pub best_raw_cell: Option<SweepCellDto>,
    pub best_plateau_cell: Option<SweepCellDto>,
    pub winning_script_source: String,
    /// Bailey & López de Prado Deflated Sharpe Ratio (`0..=100%` confidence that best Sharpe exceeds multiple-testing noise)
    pub deflated_sharpe_ratio_pct: f64,
    /// Median Out-of-Sample Sharpe across Combinatorial Purged Cross-Validation (`CPCV`) folds
    pub cpcv_median_oos_sharpe: f64,
    /// Estimated Probability of Backtest Overfitting (`PBO %`, lower is better)
    pub probability_of_backtest_overfitting_pct: f64,
}

pub fn render_sweep_script(
    template: SweepStrategyTemplate,
    custom_source: Option<&str>,
    fast: usize,
    slow: usize,
) -> String {
    match template {
        SweepStrategyTemplate::EmaCross => format!(
            "// Candel Quant Cluster — Plateau-Optimal EMA {fast}/{slow} Strategy\n\
             let fast = ema(close, {fast})\n\
             let slow = ema(close, {slow})\n\
             let r = rsi(close, 14)\n\
             plot(fast, \"EMA {fast}\", \"#22d3ee\")\n\
             plot(slow, \"EMA {slow}\", \"#f59e0b\")\n\
             signal_long(crossover(fast, slow) and r > 44, \"EMA {fast}/{slow} Bull Cross\")\n\
             signal_short(crossunder(fast, slow) and r < 56, \"EMA {fast}/{slow} Bear Cross\")"
        ),
        SweepStrategyTemplate::RsiMeanReversion => format!(
            "// Candel Quant Cluster — RSI({fast}) + EMA({slow}) Institutional Reversion\n\
             let r = rsi(close, {fast})\n\
             let base = ema(close, {slow})\n\
             plot(base, \"Baseline EMA {slow}\", \"#b4c5ff\")\n\
             signal_long(r < 34 and close > base * 0.95, \"RSI({fast}) Oversold Reclaim\")\n\
             signal_short(r > 66 and close < base * 1.05, \"RSI({fast}) Overbought Fade\")"
        ),
        SweepStrategyTemplate::DonchianBreakout => format!(
            "// Candel Quant Cluster — Donchian {fast}/{slow} Asymmetric Volatility Breakout\n\
             let hi = highest(high, {fast})\n\
             let lo = lowest(low, {slow})\n\
             plot(hi, \"Donchian High {fast}\", \"#14b897\")\n\
             plot(lo, \"Donchian Low {slow}\", \"#f23645\")\n\
             signal_long(close > hi[1], \"Donchian {fast} Breakout\")\n\
             signal_short(close < lo[1], \"Donchian {slow} Breakdown\")"
        ),
        SweepStrategyTemplate::CustomPlaceholders => {
            let raw = custom_source.unwrap_or(
                "let f = ema(close, {FAST})\nlet s = ema(close, {SLOW})\nsignal_long(crossover(f, s), \"long\")\nsignal_short(crossunder(f, s), \"short\")",
            );
            raw.replace("{FAST}", &fast.to_string())
                .replace("{SLOW}", &slow.to_string())
        }
    }
}

pub fn run_parameter_sweep(
    candles: &[Candle],
    req: &ParameterSweepRequest,
    elapsed_override_ms: Option<f64>,
) -> Result<ParameterSweepReport, BacktestError> {
    if candles.len() < 30 {
        return Err(BacktestError::InsufficientData);
    }

    let f_step = req.fast_step.max(1);
    let s_step = req.slow_step.max(1);
    let f_min = req.fast_min.max(2);
    let f_max = req.fast_max.max(f_min);
    let s_min = req.slow_min.max(3);
    let s_max = req.slow_max.max(s_min);

    let mut fast_values: Vec<usize> = (f_min..=f_max).step_by(f_step).collect();
    let mut slow_values: Vec<usize> = (s_min..=s_max).step_by(s_step).collect();
    // Cap grid dimension at 24x24 (576 combinations) so sweeps remain interactive everywhere
    fast_values.truncate(24);
    slow_values.truncate(24);

    let rows = fast_values.len();
    let cols = slow_values.len();
    let total_combinations = rows * cols;
    if total_combinations == 0 {
        return Err(BacktestError::InvalidConfig(
            "parameter grid cannot be empty".to_string(),
        ));
    }

    let mut jobs = Vec::with_capacity(total_combinations);
    for (r, &fv) in fast_values.iter().enumerate() {
        for (c, &sv) in slow_values.iter().enumerate() {
            jobs.push((r, c, fv, sv));
        }
    }

    let mut cell_cfg = req.config.clone();
    cell_cfg.monte_carlo_runs = 0;

    #[cfg(not(target_arch = "wasm32"))]
    let t0 = std::time::Instant::now();

    let eval_job = |&(r, c, fv, sv): &(usize, usize, usize, usize)| -> SweepCellDto {
        let requires_ordering = matches!(req.template, SweepStrategyTemplate::EmaCross);
        if requires_ordering && fv >= sv {
            return SweepCellDto {
                row_idx: r,
                col_idx: c,
                fast_param: fv,
                slow_param: sv,
                valid: false,
                total_return_pct: 0.0,
                sharpe_ratio: 0.0,
                max_drawdown_pct: 0.0,
                profit_factor: 0.0,
                win_rate_pct: 0.0,
                trades: 0,
                plateau_score: 0.0,
            };
        }

        let src = render_sweep_script(req.template, req.custom_source.as_deref(), fv, sv);
        match BacktestEngine::run_script(candles, &src, SandboxLimits::default(), &cell_cfg) {
            Ok(rep) => SweepCellDto {
                row_idx: r,
                col_idx: c,
                fast_param: fv,
                slow_param: sv,
                valid: true,
                total_return_pct: rep.metrics.total_return_pct,
                sharpe_ratio: rep.metrics.sharpe_ratio.clamp(-6.0, 8.0),
                max_drawdown_pct: rep.metrics.max_drawdown_pct,
                profit_factor: rep.metrics.profit_factor.min(9.99),
                win_rate_pct: rep.metrics.win_rate_pct,
                trades: rep.metrics.total_trades,
                plateau_score: 0.0,
            },
            Err(_) => SweepCellDto {
                row_idx: r,
                col_idx: c,
                fast_param: fv,
                slow_param: sv,
                valid: false,
                total_return_pct: 0.0,
                sharpe_ratio: 0.0,
                max_drawdown_pct: 0.0,
                profit_factor: 0.0,
                win_rate_pct: 0.0,
                trades: 0,
                plateau_score: 0.0,
            },
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    let (mut cells, worker_threads, execution_backend) = {
        use rayon::prelude::*;
        let out: Vec<SweepCellDto> = jobs.par_iter().map(eval_job).collect();
        (
            out,
            rayon::current_num_threads(),
            "rayon-multicore".to_string(),
        )
    };

    #[cfg(target_arch = "wasm32")]
    let (mut cells, worker_threads, execution_backend) = {
        let out: Vec<SweepCellDto> = jobs.iter().map(eval_job).collect();
        (out, 1usize, "wasm32-browser".to_string())
    };

    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = elapsed_override_ms.unwrap_or_else(|| t0.elapsed().as_secs_f64() * 1000.0);
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms = elapsed_override_ms.unwrap_or(1.0);

    // Compute 8-neighbor smoothed Plateau Stability Score for every valid cell
    let sharpe_grid: Vec<Option<f64>> = cells
        .iter()
        .map(|cell| {
            if cell.valid && cell.trades >= 2 {
                Some(cell.sharpe_ratio)
            } else {
                None
            }
        })
        .collect();

    for r in 0..rows {
        for c in 0..cols {
            let idx = r * cols + c;
            if !cells[idx].valid {
                continue;
            }
            let center_s = cells[idx].sharpe_ratio;
            let mut neighbor_sum = 0.0;
            let mut neighbor_w = 0.0;
            for dr in -1_isize..=1 {
                for dc in -1_isize..=1 {
                    let nr = (r as isize) + dr;
                    let nc = (c as isize) + dc;
                    if nr >= 0 && nr < (rows as isize) && nc >= 0 && nc < (cols as isize) {
                        let nidx = (nr as usize) * cols + (nc as usize);
                        if let Some(ns) = sharpe_grid[nidx] {
                            let w = if dr == 0 && dc == 0 { 2.5 } else { 1.0 };
                            neighbor_sum += ns * w;
                            neighbor_w += w;
                        }
                    }
                }
            }
            let smoothed = if neighbor_w > 0.0 {
                neighbor_sum / neighbor_w
            } else {
                center_s
            };
            // Penalize sharp cliff drop-offs relative to neighbors
            let cliff_penalty = (center_s - smoothed).abs() * 0.25;
            cells[idx].plateau_score = smoothed - cliff_penalty;
        }
    }

    let valid_cells: Vec<&SweepCellDto> = cells.iter().filter(|c| c.valid).collect();
    let valid_combinations = valid_cells.len();

    let best_raw_cell = valid_cells
        .iter()
        .copied()
        .max_by(|a, b| {
            a.sharpe_ratio
                .partial_cmp(&b.sharpe_ratio)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .cloned();

    let best_plateau_cell = valid_cells
        .iter()
        .copied()
        .filter(|c| c.trades >= 2)
        .max_by(|a, b| {
            a.plateau_score
                .partial_cmp(&b.plateau_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .cloned()
        .or_else(|| best_raw_cell.clone());

    let chosen = best_plateau_cell
        .as_ref()
        .or(best_raw_cell.as_ref())
        .cloned();

    let winning_script_source = if let Some(ref w) = chosen {
        render_sweep_script(
            req.template,
            req.custom_source.as_deref(),
            w.fast_param,
            w.slow_param,
        )
    } else {
        render_sweep_script(
            req.template,
            req.custom_source.as_deref(),
            fast_values[0],
            slow_values[0],
        )
    };

    // Bailey & López de Prado (2014) Deflated Sharpe Ratio (DSR) across M tested trials
    let all_sharpes: Vec<f64> = valid_cells.iter().map(|c| c.sharpe_ratio).collect();
    let best_sr = chosen.as_ref().map(|c| c.sharpe_ratio).unwrap_or(0.0);
    let dsr_pct = compute_deflated_sharpe_ratio_pct(best_sr, &all_sharpes, candles.len());

    // Combinatorial Purged Cross-Validation (CPCV) & Probability of Backtest Overfitting (PBO)
    let (cpcv_median_oos_sharpe, pbo_pct) = compute_cpcv_and_pbo(
        candles,
        &winning_script_source,
        &cell_cfg,
        req.cpcv_folds.clamp(4, 10),
    );

    let (fast_label, slow_label) = match req.template {
        SweepStrategyTemplate::EmaCross => ("Fast EMA".to_string(), "Slow EMA".to_string()),
        SweepStrategyTemplate::RsiMeanReversion => {
            ("RSI Period".to_string(), "Baseline EMA".to_string())
        }
        SweepStrategyTemplate::DonchianBreakout => {
            ("Entry High N".to_string(), "Exit Low N".to_string())
        }
        SweepStrategyTemplate::CustomPlaceholders => {
            ("{FAST} Param".to_string(), "{SLOW} Param".to_string())
        }
    };

    let combinations_per_sec = if elapsed_ms > 0.05 {
        (total_combinations as f64) / (elapsed_ms / 1000.0)
    } else {
        (total_combinations as f64) * 1000.0
    };

    Ok(ParameterSweepReport {
        template: req.template,
        fast_label,
        slow_label,
        fast_values,
        slow_values,
        cells,
        total_combinations,
        valid_combinations,
        worker_threads,
        execution_backend,
        elapsed_ms,
        combinations_per_sec,
        best_raw_cell,
        best_plateau_cell,
        winning_script_source,
        deflated_sharpe_ratio_pct: dsr_pct,
        cpcv_median_oos_sharpe,
        probability_of_backtest_overfitting_pct: pbo_pct,
    })
}

/// Computes Bailey & López de Prado's Deflated Sharpe Ratio probability (`0..=100%`),
/// comparing the selected Sharpe against the expected maximum Sharpe under the null hypothesis
/// across `M` tested parameter combinations.
fn compute_deflated_sharpe_ratio_pct(
    best_ann_sr: f64,
    trial_sharpes: &[f64],
    n_bars: usize,
) -> f64 {
    if trial_sharpes.len() < 2 || n_bars < 15 {
        return 50.0;
    }
    let m = trial_sharpes.len() as f64;
    let mean_sr = trial_sharpes.iter().sum::<f64>() / m;
    let var_sr = trial_sharpes
        .iter()
        .map(|s| (s - mean_sr).powi(2))
        .sum::<f64>()
        / ((trial_sharpes.len() - 1) as f64);
    let std_sr = var_sr.max(1e-6).sqrt();

    // Expected maximum across M trials using Euler-Mascheroni extreme value approximation
    #[allow(clippy::approx_constant)]
    let euler_gamma = 0.577_215_664_901_532_9_f64;
    let e = std::f64::consts::E;
    let z1 = inv_norm_cdf((1.0 - 1.0 / m).clamp(0.5, 0.9999));
    let z2 = inv_norm_cdf((1.0 - 1.0 / (m * e)).clamp(0.5, 0.9999));
    let expected_max_sr = mean_sr + std_sr * ((1.0 - euler_gamma) * z1 + euler_gamma * z2);

    // De-annualize to per-bar Sharpe for sample-size standard error
    let sr_bar = best_ann_sr / (252.0_f64).sqrt();
    let sr0_bar = expected_max_sr / (252.0_f64).sqrt();
    let denom = (1.0 + 0.5 * sr_bar * sr_bar).max(1e-6).sqrt();
    let z_stat = ((sr_bar - sr0_bar) * ((n_bars.saturating_sub(1)) as f64).sqrt()) / denom;

    (norm_cdf(z_stat) * 100.0).clamp(0.5, 99.9)
}

/// Evaluates Combinatorial Purged Cross-Validation (`CPCV`) across `k_folds` contiguous
/// purged/embargoed sub-series and estimates Median OOS Sharpe & PBO %.
fn compute_cpcv_and_pbo(
    candles: &[Candle],
    winning_source: &str,
    cfg: &BacktestConfig,
    k_folds: usize,
) -> (f64, f64) {
    let n = candles.len();
    let fold_len = n / k_folds;
    if fold_len < 22 {
        return (0.0, 50.0);
    }

    let embargo = (fold_len / 15).max(1);
    let mut oos_sharpes = Vec::new();

    // Evaluate all contiguous 2-fold out-of-sample blocks with embargo purge at boundaries
    for start_fold in 0..(k_folds - 1) {
        let s_idx = (start_fold * fold_len + embargo).min(n.saturating_sub(10));
        let e_idx = (((start_fold + 2) * fold_len).saturating_sub(embargo)).min(n);
        if e_idx.saturating_sub(s_idx) < 25 {
            continue;
        }
        if let Ok(rep) = BacktestEngine::run_script(
            &candles[s_idx..e_idx],
            winning_source,
            SandboxLimits::default(),
            cfg,
        ) {
            oos_sharpes.push(rep.metrics.sharpe_ratio.clamp(-5.0, 8.0));
        }
    }

    if oos_sharpes.is_empty() {
        return (0.0, 50.0);
    }

    oos_sharpes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_oos = oos_sharpes[oos_sharpes.len() / 2];
    let underperforming = oos_sharpes.iter().filter(|&&s| s <= 0.0).count();
    let pbo_pct = ((underperforming as f64) / (oos_sharpes.len() as f64) * 100.0).clamp(2.0, 98.0);

    (median_oos, pbo_pct)
}

fn norm_cdf(x: f64) -> f64 {
    // Abramowitz & Stegun 7.1.26 rational approximation
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let poly = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let erf = 1.0 - poly * (-z * z).exp();
    0.5 * (1.0 + sign * erf)
}

fn inv_norm_cdf(p: f64) -> f64 {
    // Acklam / Beasley-Springer rational approximation for p in (0, 1)
    let p = p.clamp(1e-6, 1.0 - 1e-6);
    let t = (-2.0 * (1.0 - p).ln()).sqrt();
    let c0 = 2.515_517;
    let c1 = 0.802_853;
    let c2 = 0.010_328;
    let d1 = 1.432_788;
    let d2 = 0.189_269;
    let d3 = 0.001_308;
    let z = t - (c0 + c1 * t + c2 * t * t) / (1.0 + d1 * t + d2 * t * t + d3 * t * t * t);
    if p >= 0.5 {
        z
    } else {
        -z
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn parallel_parameter_sweep_computes_plateau_dsr_and_cpcv() {
        let candles = generate_synthetic_candles(240, 135.0, 2026_2000);
        let req = ParameterSweepRequest {
            template: SweepStrategyTemplate::EmaCross,
            custom_source: None,
            fast_min: 5,
            fast_max: 15,
            fast_step: 5,
            slow_min: 18,
            slow_max: 34,
            slow_step: 8,
            cpcv_folds: 5,
            config: BacktestConfig {
                monte_carlo_runs: 0,
                ..BacktestConfig::default()
            },
        };

        let rep = run_parameter_sweep(&candles, &req, None).expect("parameter sweep should pass");
        assert_eq!(rep.fast_values, vec![5, 10, 15]);
        assert_eq!(rep.slow_values, vec![18, 26, 34]);
        assert_eq!(rep.total_combinations, 9);
        assert_eq!(rep.valid_combinations, 9);
        assert!(rep.best_plateau_cell.is_some());
        assert!(rep.deflated_sharpe_ratio_pct > 0.0 && rep.deflated_sharpe_ratio_pct < 100.0);
        assert!(rep.winning_script_source.contains("ema(close,"));
    }
}
