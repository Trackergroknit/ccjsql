// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Deterministic zero-lookahead backtesting engine, Monte Carlo tear sheets,
//! cross-sectional multi-asset portfolio engine, multi-core `rayon` parameter sweeps
//! (`DSR` + `CPCV`), and interactive Bar Replay session manager.

pub mod backtest;
pub mod portfolio;
pub mod replay;
pub mod sweep;

pub use backtest::{
    BacktestConfig, BacktestEngine, BacktestError, BacktestReport, ClosedTrade, EquityPoint,
    MonteCarloSummary, PerformanceMetrics, PositionSide,
};
pub use portfolio::{
    run_portfolio_backtest, AssetAttributionDto, PortfolioAssetSeries, PortfolioBacktestConfig,
    PortfolioBacktestReport, PortfolioWeightingMode,
};
pub use replay::{BarReplaySession, ReplayPosition, ReplaySnapshot};
pub use sweep::{
    run_parameter_sweep, ParameterSweepReport, ParameterSweepRequest, SweepCellDto,
    SweepStrategyTemplate,
};
