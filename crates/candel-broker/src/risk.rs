// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Unbypassable Pre-Trade Rust Risk Engine (`Phase 3 — v1.6`).
//! Sits strictly between UI / DOM / AI agents and execution adapters.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskGuardrailsConfig {
    pub enabled: bool,
    pub require_stop_loss: bool,
    pub max_risk_per_trade_pct: f64,
    pub max_daily_drawdown_pct: f64,
    pub max_open_positions: usize,
    pub max_notional_leverage: f64,
}

impl Default for RiskGuardrailsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            require_stop_loss: false,
            max_risk_per_trade_pct: 2.5,
            max_daily_drawdown_pct: 4.0,
            max_open_positions: 8,
            max_notional_leverage: 3.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PreTradeCheckInput {
    pub account_equity: f64,
    pub session_start_equity: f64,
    pub current_open_positions: usize,
    pub current_total_notional: f64,
    pub entry_price: f64,
    pub quantity: f64,
    pub stop_loss: Option<f64>,
    pub is_long: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Error)]
#[error("Risk Guardrail Blocked Order: {reason}")]
pub struct RiskRejection {
    pub rule: String,
    pub reason: String,
    pub lockout_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskStatusSummary {
    pub enabled: bool,
    pub daily_drawdown_pct: f64,
    pub max_daily_drawdown_pct: f64,
    pub circuit_breaker_tripped: bool,
    pub open_positions: usize,
    pub max_open_positions: usize,
}

pub struct RiskEngine;

impl RiskEngine {
    pub fn status(
        cfg: &RiskGuardrailsConfig,
        account_equity: f64,
        session_start_equity: f64,
        open_positions: usize,
    ) -> RiskStatusSummary {
        let base = session_start_equity.max(1.0);
        let dd_pct = (((base - account_equity) / base) * 100.0).max(0.0);
        let tripped = cfg.enabled && dd_pct >= cfg.max_daily_drawdown_pct;
        RiskStatusSummary {
            enabled: cfg.enabled,
            daily_drawdown_pct: dd_pct,
            max_daily_drawdown_pct: cfg.max_daily_drawdown_pct,
            circuit_breaker_tripped: tripped,
            open_positions,
            max_open_positions: cfg.max_open_positions,
        }
    }

    /// Deterministically validates an order against all active prop-desk risk guardrails before execution.
    pub fn evaluate(
        cfg: &RiskGuardrailsConfig,
        order: &PreTradeCheckInput,
    ) -> Result<(), RiskRejection> {
        if !cfg.enabled {
            return Ok(());
        }

        let eq = order.account_equity.max(1.0);
        let start_eq = order.session_start_equity.max(1.0);
        let daily_dd_pct = (((start_eq - eq) / start_eq) * 100.0).max(0.0);

        // 1. Daily Drawdown Circuit Breaker
        if daily_dd_pct >= cfg.max_daily_drawdown_pct {
            return Err(RiskRejection {
                rule: "daily_drawdown_lockout".into(),
                reason: format!(
                    "Daily drawdown circuit breaker tripped ({:.2}% >= {:.2}% limit). New positions are locked.",
                    daily_dd_pct, cfg.max_daily_drawdown_pct
                ),
                lockout_active: true,
            });
        }

        // 2. Max Open Positions Cap
        if order.current_open_positions >= cfg.max_open_positions {
            return Err(RiskRejection {
                rule: "max_open_positions".into(),
                reason: format!(
                    "Maximum open positions reached ({}/{}). Close an existing position first.",
                    order.current_open_positions, cfg.max_open_positions
                ),
                lockout_active: false,
            });
        }

        // 3. Mandatory Stop-Loss Check
        if cfg.require_stop_loss && order.stop_loss.is_none() {
            return Err(RiskRejection {
                rule: "require_stop_loss".into(),
                reason: "Mandatory Stop-Loss guardrail is enabled — attach a Stop-Loss price before submitting."
                    .into(),
                lockout_active: false,
            });
        }

        // 4. Max Risk Per Trade % Check (when Stop-Loss is provided)
        if let Some(sl) = order.stop_loss {
            let invalid_dir = (order.is_long && sl >= order.entry_price)
                || (!order.is_long && sl <= order.entry_price);
            if invalid_dir {
                return Err(RiskRejection {
                    rule: "invalid_stop_direction".into(),
                    reason: if order.is_long {
                        "Long Stop-Loss must sit below Entry price.".into()
                    } else {
                        "Short Stop-Loss must sit above Entry price.".into()
                    },
                    lockout_active: false,
                });
            }
            let dollar_risk = (order.entry_price - sl).abs() * order.quantity;
            let risk_pct = (dollar_risk / eq) * 100.0;
            if risk_pct > cfg.max_risk_per_trade_pct + 0.05 {
                return Err(RiskRejection {
                    rule: "max_risk_per_trade".into(),
                    reason: format!(
                        "Order risks {:.2}% of equity (exceeds {:.2}% per-trade cap).",
                        risk_pct, cfg.max_risk_per_trade_pct
                    ),
                    lockout_active: false,
                });
            }
        }

        // 5. Max Portfolio Notional Leverage Guard
        let new_notional = order.current_total_notional + (order.entry_price * order.quantity);
        let lev = new_notional / eq;
        if lev > cfg.max_notional_leverage + 1e-6 {
            return Err(RiskRejection {
                rule: "max_leverage".into(),
                reason: format!(
                    "Order brings portfolio notional leverage to {:.2}x (max {:.2}x cap).",
                    lev, cfg.max_notional_leverage
                ),
                lockout_active: false,
            });
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_engine_enforces_drawdown_lockout_and_stop_loss_caps() {
        let cfg = RiskGuardrailsConfig {
            enabled: true,
            require_stop_loss: true,
            max_risk_per_trade_pct: 1.5,
            max_daily_drawdown_pct: 3.0,
            max_open_positions: 4,
            max_notional_leverage: 2.0,
        };

        // Missing SL blocked
        let missing_sl = PreTradeCheckInput {
            account_equity: 100_000.0,
            session_start_equity: 100_000.0,
            current_open_positions: 0,
            current_total_notional: 0.0,
            entry_price: 100.0,
            quantity: 50.0,
            stop_loss: None,
            is_long: true,
        };
        assert_eq!(
            RiskEngine::evaluate(&cfg, &missing_sl).unwrap_err().rule,
            "require_stop_loss"
        );

        // Daily drawdown -3.5% trips hard lockout
        let tripped = PreTradeCheckInput {
            account_equity: 96_500.0,
            session_start_equity: 100_000.0,
            stop_loss: Some(98.0),
            ..missing_sl
        };
        let err = RiskEngine::evaluate(&cfg, &tripped).unwrap_err();
        assert!(err.lockout_active);
        assert_eq!(err.rule, "daily_drawdown_lockout");

        // Compliant 1.0% risk order passes cleanly
        let valid = PreTradeCheckInput {
            account_equity: 100_000.0,
            session_start_equity: 100_000.0,
            current_open_positions: 1,
            current_total_notional: 20_000.0,
            entry_price: 100.0,
            quantity: 500.0,
            stop_loss: Some(98.0), // $1,000 risk = 1.0%
            is_long: true,
        };
        assert!(RiskEngine::evaluate(&cfg, &valid).is_ok());
    }
}
