// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::Candle;
use candel_script::{
    SandboxLimits, ScriptEngine, ScriptError, ScriptOutput, SignalSide, TradeSignal,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BacktestError {
    #[error("need at least 2 candles to run a backtest")]
    InsufficientData,
    #[error("invalid backtest configuration: {0}")]
    InvalidConfig(String),
    #[error("script error: {0}")]
    Script(#[from] ScriptError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PositionSide {
    Long,
    Short,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestConfig {
    pub initial_capital: f64,
    /// Fraction of current equity allocated per position (0.0..=1.0).
    pub position_size_pct: f64,
    /// Commission per side in basis points (e.g. 4.0 = 0.04%).
    pub commission_bps: f64,
    /// Adverse execution slippage per side in basis points.
    pub slippage_bps: f64,
    /// Half-spread paid on entry and exit in basis points.
    pub spread_bps: f64,
    pub allow_short: bool,
    /// Optional hard stop-loss percentage from entry price (e.g. Some(0.02) = 2%).
    pub stop_loss_pct: Option<f64>,
    /// Optional hard take-profit percentage from entry price (e.g. Some(0.05) = 5%).
    pub take_profit_pct: Option<f64>,
    /// Number of seeded Monte Carlo bootstrap permutations (0 disables).
    pub monte_carlo_runs: usize,
    pub seed: u64,
}

impl Default for BacktestConfig {
    fn default() -> Self {
        Self {
            initial_capital: 10_000.0,
            position_size_pct: 0.95,
            commission_bps: 4.0,
            slippage_bps: 2.0,
            spread_bps: 1.0,
            allow_short: true,
            stop_loss_pct: None,
            take_profit_pct: None,
            monte_carlo_runs: 500,
            seed: 20_260_501,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosedTrade {
    pub entry_bar: usize,
    pub exit_bar: usize,
    pub entry_timestamp_ns: i64,
    pub exit_timestamp_ns: i64,
    pub side: PositionSide,
    pub entry_price: f64,
    pub exit_price: f64,
    pub quantity: f64,
    pub gross_pnl: f64,
    pub fees: f64,
    pub net_pnl: f64,
    pub return_pct: f64,
    pub exit_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EquityPoint {
    pub bar_index: usize,
    pub timestamp_ns: i64,
    pub equity: f64,
    pub drawdown_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceMetrics {
    pub initial_capital: f64,
    pub final_equity: f64,
    pub net_profit: f64,
    pub total_return_pct: f64,
    pub max_drawdown_pct: f64,
    pub sharpe_ratio: f64,
    pub sortino_ratio: f64,
    pub calmar_ratio: f64,
    pub profit_factor: f64,
    pub win_rate_pct: f64,
    pub total_trades: usize,
    pub winning_trades: usize,
    pub losing_trades: usize,
    pub avg_win: f64,
    pub avg_loss: f64,
    pub expectancy: f64,
    pub max_consecutive_losses: usize,
    pub total_fees: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonteCarloSummary {
    pub runs: usize,
    pub p5_final_equity: f64,
    pub p50_final_equity: f64,
    pub p95_final_equity: f64,
    pub p95_max_drawdown_pct: f64,
    pub probability_of_profit_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestReport {
    pub metrics: PerformanceMetrics,
    pub monte_carlo: MonteCarloSummary,
    pub trades: Vec<ClosedTrade>,
    pub equity_curve: Vec<EquityPoint>,
    pub script_output: Option<ScriptOutput>,
}

#[derive(Debug, Clone)]
struct OpenPosition {
    side: PositionSide,
    entry_bar: usize,
    entry_timestamp_ns: i64,
    entry_price: f64,
    quantity: f64,
    entry_fee: f64,
}

pub struct BacktestEngine;

impl BacktestEngine {
    /// Compiles and executes a `candel-script` program, then runs a zero-lookahead backtest.
    pub fn run_script(
        candles: &[Candle],
        script_source: &str,
        limits: SandboxLimits,
        config: &BacktestConfig,
    ) -> Result<BacktestReport, BacktestError> {
        let engine = ScriptEngine::new(limits);
        let script_out = engine.run(script_source, candles)?;
        let mut report = Self::run_signals(candles, &script_out.signals, config)?;
        report.script_output = Some(script_out);
        Ok(report)
    }

    /// Executes a deterministic, zero-lookahead backtest from a list of bar-close signals.
    ///
    /// A signal emitted on bar `i` is queued and filled on bar `i + 1` open with adverse
    /// spread + slippage + commission so strategies can never peek into future bars.
    pub fn run_signals(
        candles: &[Candle],
        signals: &[TradeSignal],
        config: &BacktestConfig,
    ) -> Result<BacktestReport, BacktestError> {
        if candles.len() < 2 {
            return Err(BacktestError::InsufficientData);
        }
        if config.initial_capital <= 0.0 || !(0.0..=1.0).contains(&config.position_size_pct) {
            return Err(BacktestError::InvalidConfig(
                "initial_capital must be > 0 and position_size_pct in 0..=1".into(),
            ));
        }

        // Index signals by bar_index (keep last signal per bar if multiple fire on same bar)
        let mut signal_by_bar: Vec<Option<&TradeSignal>> = vec![None; candles.len()];
        for sig in signals {
            if sig.bar_index < candles.len() {
                signal_by_bar[sig.bar_index] = Some(sig);
            }
        }

        let adverse_bps = (config.slippage_bps + config.spread_bps) / 10_000.0;
        let fee_rate = config.commission_bps / 10_000.0;

        let mut cash = config.initial_capital;
        let mut position: Option<OpenPosition> = None;
        let mut pending: Option<SignalSide> = None;
        let mut trades: Vec<ClosedTrade> = Vec::new();
        let mut equity_curve: Vec<EquityPoint> = Vec::with_capacity(candles.len());
        let mut peak_equity = config.initial_capital;
        let mut total_fees = 0.0;

        for (i, bar) in candles.iter().enumerate() {
            let open_px = bar.open.to_f64();
            let high_px = bar.high.to_f64();
            let low_px = bar.low.to_f64();
            let close_px = bar.close.to_f64();

            // 1. Execute any pending signal from previous bar's close at this bar's open
            if let Some(sig_side) = pending.take() {
                match sig_side {
                    SignalSide::Exit => {
                        if let Some(pos) = position.take() {
                            let fill = Self::apply_adverse_exit(pos.side, open_px, adverse_bps);
                            let trade = Self::close_trade(
                                pos,
                                i,
                                bar.timestamp_ns,
                                fill,
                                fee_rate,
                                "Signal Exit",
                            );
                            cash += trade.net_pnl + trade.entry_fee_refund();
                            total_fees += trade.fees;
                            trades.push(trade);
                        }
                    }
                    SignalSide::Long => {
                        if let Some(pos) = &position {
                            if pos.side == PositionSide::Short {
                                let pos = position.take().unwrap();
                                let fill = Self::apply_adverse_exit(pos.side, open_px, adverse_bps);
                                let trade = Self::close_trade(
                                    pos,
                                    i,
                                    bar.timestamp_ns,
                                    fill,
                                    fee_rate,
                                    "Reverse to Long",
                                );
                                cash += trade.net_pnl + trade.entry_fee_refund();
                                total_fees += trade.fees;
                                trades.push(trade);
                            }
                        }
                        if position.is_none() && cash > 0.0 {
                            let fill = open_px * (1.0 + adverse_bps);
                            let notional = cash * config.position_size_pct;
                            let entry_fee = notional * fee_rate;
                            let qty = (notional - entry_fee).max(0.0) / fill;
                            if qty > 0.0 {
                                cash -= entry_fee;
                                position = Some(OpenPosition {
                                    side: PositionSide::Long,
                                    entry_bar: i,
                                    entry_timestamp_ns: bar.timestamp_ns,
                                    entry_price: fill,
                                    quantity: qty,
                                    entry_fee,
                                });
                            }
                        }
                    }
                    SignalSide::Short if config.allow_short => {
                        if let Some(pos) = &position {
                            if pos.side == PositionSide::Long {
                                let pos = position.take().unwrap();
                                let fill = Self::apply_adverse_exit(pos.side, open_px, adverse_bps);
                                let trade = Self::close_trade(
                                    pos,
                                    i,
                                    bar.timestamp_ns,
                                    fill,
                                    fee_rate,
                                    "Reverse to Short",
                                );
                                cash += trade.net_pnl + trade.entry_fee_refund();
                                total_fees += trade.fees;
                                trades.push(trade);
                            }
                        }
                        if position.is_none() && cash > 0.0 {
                            let fill = open_px * (1.0 - adverse_bps);
                            let notional = cash * config.position_size_pct;
                            let entry_fee = notional * fee_rate;
                            let qty = (notional - entry_fee).max(0.0) / fill;
                            if qty > 0.0 {
                                cash -= entry_fee;
                                position = Some(OpenPosition {
                                    side: PositionSide::Short,
                                    entry_bar: i,
                                    entry_timestamp_ns: bar.timestamp_ns,
                                    entry_price: fill,
                                    quantity: qty,
                                    entry_fee,
                                });
                            }
                        }
                    }
                    SignalSide::Short => {}
                }
            }

            // 2. Check intra-bar stop-loss / take-profit (conservative: stop checked first)
            if let Some(pos) = &position {
                let mut triggered: Option<(f64, &'static str)> = None;
                if let Some(sl_pct) = config.stop_loss_pct {
                    match pos.side {
                        PositionSide::Long => {
                            let stop_px = pos.entry_price * (1.0 - sl_pct);
                            if low_px <= stop_px {
                                triggered = Some((stop_px * (1.0 - adverse_bps), "Stop Loss"));
                            }
                        }
                        PositionSide::Short => {
                            let stop_px = pos.entry_price * (1.0 + sl_pct);
                            if high_px >= stop_px {
                                triggered = Some((stop_px * (1.0 + adverse_bps), "Stop Loss"));
                            }
                        }
                    }
                }
                if triggered.is_none() {
                    if let Some(tp_pct) = config.take_profit_pct {
                        match pos.side {
                            PositionSide::Long => {
                                let tp_px = pos.entry_price * (1.0 + tp_pct);
                                if high_px >= tp_px {
                                    triggered = Some((tp_px * (1.0 - adverse_bps), "Take Profit"));
                                }
                            }
                            PositionSide::Short => {
                                let tp_px = pos.entry_price * (1.0 - tp_pct);
                                if low_px <= tp_px {
                                    triggered = Some((tp_px * (1.0 + adverse_bps), "Take Profit"));
                                }
                            }
                        }
                    }
                }
                if let Some((fill, reason)) = triggered {
                    let pos = position.take().unwrap();
                    let trade = Self::close_trade(pos, i, bar.timestamp_ns, fill, fee_rate, reason);
                    cash += trade.net_pnl + trade.entry_fee_refund();
                    total_fees += trade.fees;
                    trades.push(trade);
                }
            }

            // 3. Mark-to-market equity at bar close
            let unrealized = position
                .as_ref()
                .map(|p| match p.side {
                    PositionSide::Long => (close_px - p.entry_price) * p.quantity,
                    PositionSide::Short => (p.entry_price - close_px) * p.quantity,
                })
                .unwrap_or(0.0);
            let equity = (cash + unrealized).max(0.0);
            if equity > peak_equity {
                peak_equity = equity;
            }
            let dd = if peak_equity > 0.0 {
                ((peak_equity - equity) / peak_equity) * 100.0
            } else {
                0.0
            };
            equity_curve.push(EquityPoint {
                bar_index: i,
                timestamp_ns: bar.timestamp_ns,
                equity,
                drawdown_pct: dd,
            });

            // 4. Queue signal from this bar close for next bar open
            if let Some(sig) = signal_by_bar[i] {
                pending = Some(sig.side);
            }
        }

        // Force-close any open position on the final bar close for clean reporting
        if let Some(pos) = position.take() {
            let last_idx = candles.len() - 1;
            let last = &candles[last_idx];
            let fill = Self::apply_adverse_exit(pos.side, last.close.to_f64(), adverse_bps);
            let trade = Self::close_trade(
                pos,
                last_idx,
                last.timestamp_ns,
                fill,
                fee_rate,
                "End of Test",
            );
            cash += trade.net_pnl + trade.entry_fee_refund();
            total_fees += trade.fees;
            trades.push(trade);
            if let Some(ep) = equity_curve.last_mut() {
                ep.equity = cash.max(0.0);
            }
        }

        let metrics =
            Self::compute_metrics(config.initial_capital, &equity_curve, &trades, total_fees);
        let monte_carlo = Self::run_monte_carlo(
            config.initial_capital,
            &trades,
            config.monte_carlo_runs,
            config.seed,
        );

        Ok(BacktestReport {
            metrics,
            monte_carlo,
            trades,
            equity_curve,
            script_output: None,
        })
    }

    fn apply_adverse_exit(side: PositionSide, price: f64, adverse_bps: f64) -> f64 {
        match side {
            PositionSide::Long => price * (1.0 - adverse_bps),
            PositionSide::Short => price * (1.0 + adverse_bps),
        }
    }

    fn close_trade(
        pos: OpenPosition,
        exit_bar: usize,
        exit_timestamp_ns: i64,
        exit_price: f64,
        fee_rate: f64,
        reason: &str,
    ) -> ClosedTrade {
        let gross_pnl = match pos.side {
            PositionSide::Long => (exit_price - pos.entry_price) * pos.quantity,
            PositionSide::Short => (pos.entry_price - exit_price) * pos.quantity,
        };
        let exit_fee = (exit_price * pos.quantity) * fee_rate;
        let total_fee = pos.entry_fee + exit_fee;
        let net_pnl = gross_pnl - total_fee;
        let entry_notional = pos.entry_price * pos.quantity;
        let return_pct = if entry_notional > 0.0 {
            (net_pnl / entry_notional) * 100.0
        } else {
            0.0
        };
        ClosedTrade {
            entry_bar: pos.entry_bar,
            exit_bar,
            entry_timestamp_ns: pos.entry_timestamp_ns,
            exit_timestamp_ns,
            side: pos.side,
            entry_price: pos.entry_price,
            exit_price,
            quantity: pos.quantity,
            gross_pnl,
            fees: total_fee,
            net_pnl,
            return_pct,
            exit_reason: reason.to_string(),
        }
    }

    fn compute_metrics(
        initial_capital: f64,
        equity_curve: &[EquityPoint],
        trades: &[ClosedTrade],
        total_fees: f64,
    ) -> PerformanceMetrics {
        let final_equity = equity_curve
            .last()
            .map(|e| e.equity)
            .unwrap_or(initial_capital);
        let net_profit = final_equity - initial_capital;
        let total_return_pct = (net_profit / initial_capital) * 100.0;
        let max_drawdown_pct = equity_curve
            .iter()
            .map(|e| e.drawdown_pct)
            .fold(0.0_f64, f64::max);

        // Bar-to-bar returns for Sharpe & Sortino
        let mut bar_rets = Vec::with_capacity(equity_curve.len());
        for w in equity_curve.windows(2) {
            if w[0].equity > 0.0 {
                bar_rets.push((w[1].equity - w[0].equity) / w[0].equity);
            }
        }
        let mean_ret = if bar_rets.is_empty() {
            0.0
        } else {
            bar_rets.iter().sum::<f64>() / bar_rets.len() as f64
        };
        let variance = if bar_rets.len() > 1 {
            bar_rets.iter().map(|r| (r - mean_ret).powi(2)).sum::<f64>()
                / (bar_rets.len() - 1) as f64
        } else {
            0.0
        };
        let std_dev = variance.sqrt();
        let ann_factor = 252.0_f64.sqrt();
        let sharpe_ratio = if std_dev > 1e-12 {
            (mean_ret / std_dev) * ann_factor
        } else {
            0.0
        };

        let downside_var = if bar_rets.len() > 1 {
            bar_rets.iter().map(|r| r.min(0.0).powi(2)).sum::<f64>() / (bar_rets.len() - 1) as f64
        } else {
            0.0
        };
        let downside_dev = downside_var.sqrt();
        let sortino_ratio = if downside_dev > 1e-12 {
            (mean_ret / downside_dev) * ann_factor
        } else {
            0.0
        };

        let calmar_ratio = if max_drawdown_pct > 1e-6 {
            total_return_pct / max_drawdown_pct
        } else {
            0.0
        };

        let total_trades = trades.len();
        let mut winning_trades = 0usize;
        let mut losing_trades = 0usize;
        let mut gross_wins = 0.0;
        let mut gross_losses = 0.0;
        let mut cur_loss_streak = 0usize;
        let mut max_consecutive_losses = 0usize;

        for t in trades {
            if t.net_pnl > 0.0 {
                winning_trades += 1;
                gross_wins += t.net_pnl;
                cur_loss_streak = 0;
            } else {
                losing_trades += 1;
                gross_losses += t.net_pnl.abs();
                cur_loss_streak += 1;
                max_consecutive_losses = max_consecutive_losses.max(cur_loss_streak);
            }
        }

        let profit_factor = if gross_losses > 1e-9 {
            gross_wins / gross_losses
        } else if gross_wins > 0.0 {
            99.0
        } else {
            0.0
        };
        let win_rate_pct = if total_trades > 0 {
            (winning_trades as f64 / total_trades as f64) * 100.0
        } else {
            0.0
        };
        let avg_win = if winning_trades > 0 {
            gross_wins / winning_trades as f64
        } else {
            0.0
        };
        let avg_loss = if losing_trades > 0 {
            gross_losses / losing_trades as f64
        } else {
            0.0
        };
        let expectancy = if total_trades > 0 {
            trades.iter().map(|t| t.net_pnl).sum::<f64>() / total_trades as f64
        } else {
            0.0
        };

        PerformanceMetrics {
            initial_capital,
            final_equity,
            net_profit,
            total_return_pct,
            max_drawdown_pct,
            sharpe_ratio,
            sortino_ratio,
            calmar_ratio,
            profit_factor,
            win_rate_pct,
            total_trades,
            winning_trades,
            losing_trades,
            avg_win,
            avg_loss,
            expectancy,
            max_consecutive_losses,
            total_fees,
        }
    }

    fn run_monte_carlo(
        initial_capital: f64,
        trades: &[ClosedTrade],
        runs: usize,
        seed: u64,
    ) -> MonteCarloSummary {
        if runs == 0 || trades.is_empty() {
            return MonteCarloSummary {
                runs: 0,
                p5_final_equity: initial_capital,
                p50_final_equity: initial_capital,
                p95_final_equity: initial_capital,
                p95_max_drawdown_pct: 0.0,
                probability_of_profit_pct: 0.0,
            };
        }

        let returns: Vec<f64> = trades.iter().map(|t| t.return_pct / 100.0).collect();
        let n = returns.len();
        let mut rng = SplitMix64::new(seed);
        let mut finals = Vec::with_capacity(runs);
        let mut max_dds = Vec::with_capacity(runs);
        let mut profitable = 0usize;

        for _ in 0..runs {
            let mut eq = initial_capital;
            let mut peak = eq;
            let mut max_dd = 0.0_f64;
            for _ in 0..n {
                let idx = (rng.next_u64() as usize) % n;
                eq = (eq * (1.0 + returns[idx])).max(0.0);
                if eq > peak {
                    peak = eq;
                }
                if peak > 0.0 {
                    let dd = ((peak - eq) / peak) * 100.0;
                    max_dd = max_dd.max(dd);
                }
            }
            if eq > initial_capital {
                profitable += 1;
            }
            finals.push(eq);
            max_dds.push(max_dd);
        }

        finals.sort_by(|a, b| a.total_cmp(b));
        max_dds.sort_by(|a, b| a.total_cmp(b));

        let pct = |sorted: &[f64], p: f64| -> f64 {
            let idx = (((sorted.len() - 1) as f64) * p).round() as usize;
            sorted[idx.min(sorted.len() - 1)]
        };

        MonteCarloSummary {
            runs,
            p5_final_equity: pct(&finals, 0.05),
            p50_final_equity: pct(&finals, 0.50),
            p95_final_equity: pct(&finals, 0.95),
            p95_max_drawdown_pct: pct(&max_dds, 0.95),
            probability_of_profit_pct: (profitable as f64 / runs as f64) * 100.0,
        }
    }
}

impl ClosedTrade {
    /// Since `entry_fee` was already deducted from `cash` on entry, refund it when adding `net_pnl`
    /// (which already includes both entry and exit fees).
    fn entry_fee_refund(&self) -> f64 {
        let total_pnl_delta = self.gross_pnl - self.net_pnl;
        // entry_fee + exit_fee == total_pnl_delta; entry_fee was subtracted at open
        // We compute entry_fee symmetrically via ratio of entry vs exit notional:
        let entry_n = self.entry_price * self.quantity;
        let exit_n = self.exit_price * self.quantity;
        let denom = entry_n + exit_n;
        if denom > 0.0 {
            total_pnl_delta * (entry_n / denom)
        } else {
            0.0
        }
    }
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Price, Quantity};
    use candel_script::DEFAULT_EMA_CROSS_SCRIPT;

    fn wave_candles(n: usize) -> Vec<Candle> {
        (0..n)
            .map(|i| {
                let p = 100.0 + ((i as f64) * 0.22).sin() * 14.0 + (i as f64) * 0.15;
                Candle {
                    timestamp_ns: (i as i64) * 900_000_000_000,
                    open: Price::from_f64(p - 0.3),
                    high: Price::from_f64(p + 1.5),
                    low: Price::from_f64(p - 1.5),
                    close: Price::from_f64(p + 0.3),
                    volume: Quantity::from_f64(800.0),
                }
            })
            .collect()
    }

    #[test]
    fn script_backtest_is_deterministic_with_monte_carlo() {
        let candles = wave_candles(180);
        let cfg = BacktestConfig::default();
        let r1 = BacktestEngine::run_script(
            &candles,
            DEFAULT_EMA_CROSS_SCRIPT,
            SandboxLimits::default(),
            &cfg,
        )
        .unwrap();
        let r2 = BacktestEngine::run_script(
            &candles,
            DEFAULT_EMA_CROSS_SCRIPT,
            SandboxLimits::default(),
            &cfg,
        )
        .unwrap();

        assert!(r1.metrics.total_trades > 0);
        assert_eq!(r1.equity_curve.len(), candles.len());
        assert!((r1.metrics.final_equity - r2.metrics.final_equity).abs() < 1e-9);
        assert!((r1.monte_carlo.p50_final_equity - r2.monte_carlo.p50_final_equity).abs() < 1e-9);
        assert!(r1.monte_carlo.p5_final_equity <= r1.monte_carlo.p50_final_equity);
        assert!(r1.monte_carlo.p50_final_equity <= r1.monte_carlo.p95_final_equity);
    }

    #[test]
    fn signals_execute_on_next_bar_open_without_lookahead() {
        let candles = wave_candles(20);
        let signals = vec![TradeSignal {
            bar_index: 5,
            timestamp_ns: candles[5].timestamp_ns,
            side: SignalSide::Long,
            reason: "entry".into(),
        }];
        let cfg = BacktestConfig {
            commission_bps: 0.0,
            slippage_bps: 0.0,
            spread_bps: 0.0,
            monte_carlo_runs: 0,
            ..Default::default()
        };
        let report = BacktestEngine::run_signals(&candles, &signals, &cfg).unwrap();
        assert_eq!(report.trades.len(), 1);
        assert_eq!(report.trades[0].entry_bar, 6);
        assert!((report.trades[0].entry_price - candles[6].open.to_f64()).abs() < 1e-6);
    }
}
