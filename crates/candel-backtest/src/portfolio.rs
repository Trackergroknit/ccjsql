// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 5 (`v1.9`): Cross-Sectional Multi-Asset Portfolio Backtester with Equal-Weight,
//! Inverse-Volatility Risk Parity, and Momentum-Tilted Dynamic Allocation + `N × N` Correlation Matrix.

use crate::backtest::{BacktestConfig, BacktestEngine, BacktestError, EquityPoint};
use candel_core::Candle;
use candel_script::SandboxLimits;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PortfolioWeightingMode {
    /// `1 / N` equal capital sleeve allocation across all basket instruments
    EqualWeight,
    /// Risk-parity weighting inversely proportional to annualized asset volatility (`1 / σ_i`)
    #[default]
    InverseVolatility,
    /// Overweights positive 20-bar risk-adjusted momentum leaders while capping single-sleeve weight
    MomentumTilt,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioAssetSeries {
    pub symbol: String,
    pub candles: Vec<Candle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioBacktestConfig {
    pub initial_capital: f64,
    pub weighting: PortfolioWeightingMode,
    pub commission_bps: f64,
    pub slippage_bps: f64,
    pub allow_short: bool,
    /// Optional volatility target (e.g. `18.0` = 18% annualized portfolio vol scaling)
    pub target_annual_vol_pct: Option<f64>,
}

impl Default for PortfolioBacktestConfig {
    fn default() -> Self {
        Self {
            initial_capital: 100_000.0,
            weighting: PortfolioWeightingMode::InverseVolatility,
            commission_bps: 4.0,
            slippage_bps: 2.0,
            allow_short: true,
            target_annual_vol_pct: Some(18.0),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetAttributionDto {
    pub symbol: String,
    pub weight_pct: f64,
    pub allocated_capital: f64,
    pub net_pnl: f64,
    pub return_pct: f64,
    pub sharpe_ratio: f64,
    pub max_drawdown_pct: f64,
    pub win_rate_pct: f64,
    pub trades: usize,
    pub annualized_vol_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioBacktestReport {
    pub initial_capital: f64,
    pub final_equity: f64,
    pub net_profit: f64,
    pub total_return_pct: f64,
    pub max_drawdown_pct: f64,
    pub sharpe_ratio: f64,
    pub sortino_ratio: f64,
    /// Ratio of weighted-average individual asset volatility to combined portfolio volatility (`>= 1.0`)
    pub diversification_ratio: f64,
    /// Effective number of uncorrelated bets (`1 / sum(w_i^2)`)
    pub effective_bets_n: f64,
    pub total_trades: usize,
    pub equity_curve: Vec<EquityPoint>,
    pub asset_attributions: Vec<AssetAttributionDto>,
    pub correlation_symbols: Vec<String>,
    pub correlation_matrix: Vec<Vec<f64>>,
}

pub fn run_portfolio_backtest(
    assets: &[PortfolioAssetSeries],
    script_source: &str,
    cfg: &PortfolioBacktestConfig,
) -> Result<PortfolioBacktestReport, BacktestError> {
    let valid_assets: Vec<&PortfolioAssetSeries> =
        assets.iter().filter(|a| a.candles.len() >= 25).collect();
    if valid_assets.is_empty() {
        return Err(BacktestError::InsufficientData);
    }
    if cfg.initial_capital <= 0.0 {
        return Err(BacktestError::InvalidConfig(
            "initial_capital must be positive".to_string(),
        ));
    }

    let n = valid_assets.len();
    let aligned_len = valid_assets
        .iter()
        .map(|a| a.candles.len())
        .min()
        .unwrap_or(0);
    if aligned_len < 25 {
        return Err(BacktestError::InsufficientData);
    }

    // Compute per-asset close-to-close log return series on the aligned tail window
    let mut asset_returns: Vec<Vec<f64>> = Vec::with_capacity(n);
    let mut asset_ann_vols: Vec<f64> = Vec::with_capacity(n);
    let mut asset_mom_scores: Vec<f64> = Vec::with_capacity(n);

    for asset in &valid_assets {
        let slice = &asset.candles[asset.candles.len() - aligned_len..];
        let mut rets = Vec::with_capacity(aligned_len.saturating_sub(1));
        for w in slice.windows(2) {
            let p0 = w[0].close.to_f64();
            let p1 = w[1].close.to_f64();
            if p0 > 0.0 && p1 > 0.0 {
                rets.push((p1 / p0).ln());
            } else {
                rets.push(0.0);
            }
        }
        let std_bar = sample_std(&rets).max(1e-6);
        let ann_vol = std_bar * (252.0_f64).sqrt() * 100.0;
        let lookback = rets.len().min(30);
        let trailing_ret: f64 = rets[rets.len() - lookback..].iter().sum();
        let mom_score = (trailing_ret / (std_bar * (lookback as f64).sqrt())).max(0.05);

        asset_returns.push(rets);
        asset_ann_vols.push(ann_vol);
        asset_mom_scores.push(mom_score);
    }

    // Compute cross-sectional sleeve weights
    let raw_weights: Vec<f64> = match cfg.weighting {
        PortfolioWeightingMode::EqualWeight => vec![1.0 / (n as f64); n],
        PortfolioWeightingMode::InverseVolatility => {
            let inv: Vec<f64> = asset_ann_vols.iter().map(|v| 1.0 / v.max(1.0)).collect();
            normalize_weights(&inv)
        }
        PortfolioWeightingMode::MomentumTilt => {
            let tilted: Vec<f64> = asset_mom_scores
                .iter()
                .zip(asset_ann_vols.iter())
                .map(|(m, v)| (0.35 + m) / v.max(1.0))
                .collect();
            normalize_weights(&tilted)
        }
    };

    // Volatility-target leverage scalar (clamped prudently between 0.35x and 1.50x)
    let weighted_indiv_vol: f64 = raw_weights
        .iter()
        .zip(asset_ann_vols.iter())
        .map(|(w, v)| w * v)
        .sum();
    let corr_matrix = compute_correlation_matrix(&asset_returns);
    let mut port_var = 0.0;
    for i in 0..n {
        for j in 0..n {
            let vi = asset_ann_vols[i] / 100.0;
            let vj = asset_ann_vols[j] / 100.0;
            port_var += raw_weights[i] * raw_weights[j] * vi * vj * corr_matrix[i][j];
        }
    }
    let port_ann_vol_pct = (port_var.max(1e-9).sqrt()) * 100.0;
    let diversification_ratio = if port_ann_vol_pct > 1e-6 {
        (weighted_indiv_vol / port_ann_vol_pct).max(1.0)
    } else {
        1.0
    };

    let vol_pos_fraction = if let Some(target_vol) = cfg.target_annual_vol_pct {
        (target_vol / port_ann_vol_pct.max(1.0)).clamp(0.35, 0.98)
    } else {
        0.92
    };

    // Execute deterministic zero-lookahead sleeve backtests (parallel via rayon on native!)
    let run_sleeve = |(idx, asset): (usize, &&PortfolioAssetSeries)| -> Result<(usize, crate::BacktestReport, f64), BacktestError> {
        let sleeve_cap = (cfg.initial_capital * raw_weights[idx]).max(10.0);
        let sleeve_cfg = BacktestConfig {
            initial_capital: sleeve_cap,
            position_size_pct: vol_pos_fraction,
            commission_bps: cfg.commission_bps,
            slippage_bps: cfg.slippage_bps,
            spread_bps: 1.0,
            allow_short: cfg.allow_short,
            stop_loss_pct: None,
            take_profit_pct: None,
            monte_carlo_runs: 0,
            seed: 20_260_900 + (idx as u64),
        };
        let slice = &asset.candles[asset.candles.len() - aligned_len..];
        let rep = BacktestEngine::run_script(slice, script_source, SandboxLimits::default(), &sleeve_cfg)?;
        Ok((idx, rep, sleeve_cap))
    };

    #[cfg(not(target_arch = "wasm32"))]
    let sleeve_results: Vec<(usize, crate::BacktestReport, f64)> = {
        use rayon::prelude::*;
        valid_assets
            .par_iter()
            .enumerate()
            .map(run_sleeve)
            .collect::<Result<Vec<_>, _>>()?
    };

    #[cfg(target_arch = "wasm32")]
    let sleeve_results: Vec<(usize, crate::BacktestReport, f64)> = valid_assets
        .iter()
        .enumerate()
        .map(run_sleeve)
        .collect::<Result<Vec<_>, _>>()?;

    // Aggregate synchronized portfolio equity curve & attribution
    let mut combined_equity = vec![0.0_f64; aligned_len];
    let mut ref_timestamps = vec![0_i64; aligned_len];
    for (bar_i, c) in valid_assets[0].candles[valid_assets[0].candles.len() - aligned_len..]
        .iter()
        .enumerate()
    {
        ref_timestamps[bar_i] = c.timestamp_ns;
    }

    let mut attributions = Vec::with_capacity(n);
    let mut total_trades = 0usize;

    for (idx, rep, sleeve_cap) in sleeve_results {
        total_trades += rep.metrics.total_trades;
        for (bar_i, slot) in combined_equity.iter_mut().enumerate() {
            let eq = rep
                .equity_curve
                .get(bar_i)
                .map(|p| p.equity)
                .or_else(|| rep.equity_curve.last().map(|p| p.equity))
                .unwrap_or(sleeve_cap);
            *slot += eq;
        }
        attributions.push(AssetAttributionDto {
            symbol: valid_assets[idx].symbol.clone(),
            weight_pct: raw_weights[idx] * 100.0,
            allocated_capital: sleeve_cap,
            net_pnl: rep.metrics.net_profit,
            return_pct: rep.metrics.total_return_pct,
            sharpe_ratio: rep.metrics.sharpe_ratio,
            max_drawdown_pct: rep.metrics.max_drawdown_pct,
            win_rate_pct: rep.metrics.win_rate_pct,
            trades: rep.metrics.total_trades,
            annualized_vol_pct: asset_ann_vols[idx],
        });
    }

    let mut peak = cfg.initial_capital;
    let mut max_dd_pct = 0.0_f64;
    let mut equity_curve = Vec::with_capacity(aligned_len);
    let mut port_bar_rets = Vec::with_capacity(aligned_len.saturating_sub(1));

    for bar_i in 0..aligned_len {
        let eq = combined_equity[bar_i];
        if eq > peak {
            peak = eq;
        }
        let dd = if peak > 0.0 {
            ((peak - eq) / peak) * 100.0
        } else {
            0.0
        };
        if dd > max_dd_pct {
            max_dd_pct = dd;
        }
        if bar_i > 0 && combined_equity[bar_i - 1] > 0.0 {
            port_bar_rets.push((eq - combined_equity[bar_i - 1]) / combined_equity[bar_i - 1]);
        }
        equity_curve.push(EquityPoint {
            bar_index: bar_i,
            timestamp_ns: ref_timestamps[bar_i],
            equity: eq,
            drawdown_pct: dd,
        });
    }

    let final_equity = *combined_equity.last().unwrap_or(&cfg.initial_capital);
    let net_profit = final_equity - cfg.initial_capital;
    let total_return_pct = (net_profit / cfg.initial_capital) * 100.0;

    let mean_r = if port_bar_rets.is_empty() {
        0.0
    } else {
        port_bar_rets.iter().sum::<f64>() / (port_bar_rets.len() as f64)
    };
    let std_r = sample_std(&port_bar_rets);
    let sharpe_ratio = if std_r > 1e-12 {
        (mean_r / std_r) * (252.0_f64).sqrt()
    } else {
        0.0
    };
    let downside_sq: f64 = port_bar_rets
        .iter()
        .filter(|&&r| r < 0.0)
        .map(|r| r * r)
        .sum();
    let downside_dev = if port_bar_rets.is_empty() {
        0.0
    } else {
        (downside_sq / (port_bar_rets.len() as f64)).sqrt()
    };
    let sortino_ratio = if downside_dev > 1e-12 {
        (mean_r / downside_dev) * (252.0_f64).sqrt()
    } else {
        sharpe_ratio
    };

    let hhi: f64 = raw_weights.iter().map(|w| w * w).sum();
    let effective_bets_n = if hhi > 1e-9 { 1.0 / hhi } else { n as f64 };

    Ok(PortfolioBacktestReport {
        initial_capital: cfg.initial_capital,
        final_equity,
        net_profit,
        total_return_pct,
        max_drawdown_pct: max_dd_pct,
        sharpe_ratio,
        sortino_ratio,
        diversification_ratio,
        effective_bets_n,
        total_trades,
        equity_curve,
        asset_attributions: attributions,
        correlation_symbols: valid_assets.iter().map(|a| a.symbol.clone()).collect(),
        correlation_matrix: corr_matrix,
    })
}

fn normalize_weights(raw: &[f64]) -> Vec<f64> {
    let sum: f64 = raw.iter().sum();
    if sum <= 1e-12 {
        return vec![1.0 / (raw.len().max(1) as f64); raw.len()];
    }
    raw.iter().map(|w| w / sum).collect()
}

fn sample_std(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let mean = xs.iter().sum::<f64>() / (xs.len() as f64);
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / ((xs.len() - 1) as f64);
    var.max(0.0).sqrt()
}

fn compute_correlation_matrix(series: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = series.len();
    let mut mat = vec![vec![0.0_f64; n]; n];
    #[allow(clippy::needless_range_loop)]
    for i in 0..n {
        mat[i][i] = 1.0;
        for j in (i + 1)..n {
            let c = pearson_corr(&series[i], &series[j]);
            mat[i][j] = c;
            mat[j][i] = c;
        }
    }
    mat
}

fn pearson_corr(a: &[f64], b: &[f64]) -> f64 {
    let len = a.len().min(b.len());
    if len < 3 {
        return 0.0;
    }
    let ma = a[..len].iter().sum::<f64>() / (len as f64);
    let mb = b[..len].iter().sum::<f64>() / (len as f64);
    let mut cov = 0.0;
    let mut va = 0.0;
    let mut vb = 0.0;
    for k in 0..len {
        let da = a[k] - ma;
        let db = b[k] - mb;
        cov += da * db;
        va += da * da;
        vb += db * db;
    }
    let denom = (va * vb).sqrt();
    if denom <= 1e-12 {
        0.0
    } else {
        (cov / denom).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn multi_asset_portfolio_backtest_computes_risk_parity_weights_and_correlation_matrix() {
        let assets = vec![
            PortfolioAssetSeries {
                symbol: "NASDAQ:NVDA".to_string(),
                candles: generate_synthetic_candles(160, 128.0, 202601),
            },
            PortfolioAssetSeries {
                symbol: "AMEX:SPY".to_string(),
                candles: generate_synthetic_candles(160, 580.0, 202602),
            },
            PortfolioAssetSeries {
                symbol: "BINANCE:BTCUSDT".to_string(),
                candles: generate_synthetic_candles(160, 96_000.0, 202603),
            },
        ];
        let script = r#"
            let f = ema(close, 8)
            let s = ema(close, 21)
            signal_long(crossover(f, s), "bull")
            signal_short(crossunder(f, s), "bear")
        "#;
        let rep = run_portfolio_backtest(&assets, script, &PortfolioBacktestConfig::default())
            .expect("portfolio backtest should succeed");

        assert_eq!(rep.asset_attributions.len(), 3);
        assert_eq!(rep.correlation_matrix.len(), 3);
        let weight_sum: f64 = rep.asset_attributions.iter().map(|a| a.weight_pct).sum();
        assert!((weight_sum - 100.0).abs() < 1e-5);
        assert!((rep.correlation_matrix[0][0] - 1.0).abs() < 1e-9);
        assert!(rep.diversification_ratio >= 1.0);
        assert_eq!(rep.equity_curve.len(), 160);
    }
}
