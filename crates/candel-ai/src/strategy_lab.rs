// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_backtest::{BacktestConfig, BacktestEngine, PerformanceMetrics};
use candel_core::Candle;
use candel_script::SandboxLimits;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyLabConfig {
    /// Fraction of candles used for in-sample evaluation (default 0.70).
    pub train_split: f64,
    /// Minimum out-of-sample trades required to pass walk-forward validation.
    pub min_oos_trades: usize,
    pub backtest: BacktestConfig,
}

impl Default for StrategyLabConfig {
    fn default() -> Self {
        Self {
            train_split: 0.70,
            min_oos_trades: 1,
            backtest: BacktestConfig {
                monte_carlo_runs: 200,
                ..Default::default()
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateEvaluation {
    pub name: String,
    pub source: String,
    pub in_sample: PerformanceMetrics,
    pub out_of_sample: PerformanceMetrics,
    /// Out-of-sample return / max(abs(in-sample return), 1.0) — detects curve-fitting.
    pub walk_forward_ratio: f64,
    pub passed_walk_forward: bool,
    pub composite_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrategyLabReport {
    pub winner: Option<CandidateEvaluation>,
    pub candidates: Vec<CandidateEvaluation>,
    pub train_bars: usize,
    pub test_bars: usize,
}

/// Self-evolving strategy lab: generates candidate strategies, compiles & backtests
/// them through `candel-script` + `candel-backtest`, and validates with a 70/30
/// walk-forward split to catch overfitting.
pub struct StrategyLab;

impl StrategyLab {
    fn candidate_library() -> Vec<(&'static str, &'static str)> {
        vec![
            (
                "EMA 9/21 Momentum Cross",
                r##"let fast = ema(close, 9)
let slow = ema(close, 21)
let r = rsi(close, 14)
plot(fast, "EMA 9", "#4f46e5")
plot(slow, "EMA 21", "#f59e0b")
signal_long(crossover(fast, slow) and r > 45, "EMA 9/21 bull cross")
signal_short(crossunder(fast, slow) and r < 55, "EMA 9/21 bear cross")"##,
            ),
            (
                "Fast EMA 5/13 Impulse",
                r##"let f = ema(close, 5)
let s = ema(close, 13)
plot(f, "EMA 5", "#06b6d4")
plot(s, "EMA 13", "#a855f7")
signal_long(crossover(f, s), "Fast impulse long")
signal_short(crossunder(f, s), "Fast impulse short")"##,
            ),
            (
                "RSI 14 Mean Reversion",
                r##"let r = rsi(close, 14)
let trend = ema(close, 50)
plot(trend, "EMA 50", "#f59e0b")
signal_long(r < 32 and close > trend * 0.96, "RSI oversold bounce")
signal_short(r > 68 and close < trend * 1.04, "RSI overbought fade")"##,
            ),
            (
                "Donchian 20 Breakout",
                r##"let hi = highest(high, 20)
let lo = lowest(low, 20)
plot(hi, "High 20", "#22c55e")
plot(lo, "Low 20", "#ef4444")
signal_long(close > hi[1], "20-bar high breakout")
signal_short(close < lo[1], "20-bar low breakdown")"##,
            ),
        ]
    }

    pub fn evolve(candles: &[Candle], config: &StrategyLabConfig) -> StrategyLabReport {
        if candles.len() < 40 {
            return StrategyLabReport {
                winner: None,
                candidates: Vec::new(),
                train_bars: candles.len(),
                test_bars: 0,
            };
        }

        let split = ((candles.len() as f64) * config.train_split.clamp(0.5, 0.85)).round() as usize;
        let split = split.clamp(25, candles.len() - 15);
        let train = &candles[..split];
        let test = &candles[split..];

        let mut evaluated = Vec::new();
        for (name, source) in Self::candidate_library() {
            let Ok(is_rep) = BacktestEngine::run_script(
                train,
                source,
                SandboxLimits::default(),
                &config.backtest,
            ) else {
                continue;
            };
            let Ok(oos_rep) = BacktestEngine::run_script(
                test,
                source,
                SandboxLimits::default(),
                &config.backtest,
            ) else {
                continue;
            };

            let is_ret = is_rep.metrics.total_return_pct;
            let oos_ret = oos_rep.metrics.total_return_pct;
            let wf_ratio = oos_ret / is_ret.abs().max(1.0);
            let passed = oos_rep.metrics.total_trades >= config.min_oos_trades
                && oos_rep.metrics.max_drawdown_pct < 35.0;

            let composite_score = (oos_rep.metrics.sharpe_ratio * 2.0) + (oos_ret * 0.25)
                - (oos_rep.metrics.max_drawdown_pct * 0.15)
                + (is_rep.metrics.sharpe_ratio * 0.5);

            evaluated.push(CandidateEvaluation {
                name: name.into(),
                source: source.into(),
                in_sample: is_rep.metrics,
                out_of_sample: oos_rep.metrics,
                walk_forward_ratio: wf_ratio,
                passed_walk_forward: passed,
                composite_score,
            });
        }

        evaluated.sort_by(|a, b| b.composite_score.total_cmp(&a.composite_score));
        let winner = evaluated.first().cloned();

        StrategyLabReport {
            winner,
            candidates: evaluated,
            train_bars: train.len(),
            test_bars: test.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn strategy_lab_evaluates_and_ranks_candidates_walk_forward() {
        let candles = generate_synthetic_candles(240, 100.0, 60);
        let report = StrategyLab::evolve(&candles, &StrategyLabConfig::default());
        assert_eq!(report.candidates.len(), 4);
        assert!(report.winner.is_some());
        assert!(report.train_bars > 0 && report.test_bars > 0);
    }
}
