// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperSide {
    Long,
    Short,
}

impl PaperSide {
    pub fn label(self) -> &'static str {
        match self {
            Self::Long => "LONG",
            Self::Short => "SHORT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperOrderType {
    Market,
    Limit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperWorkingOrder {
    pub id: Uuid,
    pub symbol_key: String,
    pub side: PaperSide,
    pub limit_price: f64,
    pub quantity: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub initial_risk_per_unit: Option<f64>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperPosition {
    pub id: Uuid,
    pub symbol_key: String,
    pub side: PaperSide,
    pub entry_price: f64,
    pub quantity: f64,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
    pub initial_risk_per_unit: Option<f64>,
    pub entry_fee: f64,
    pub opened_at_ms: i64,
    pub last_price: f64,
    pub unrealized_pnl: f64,
    pub unrealized_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperClosedTrade {
    pub id: Uuid,
    pub symbol_key: String,
    pub side: PaperSide,
    pub entry_price: f64,
    pub exit_price: f64,
    pub quantity: f64,
    pub fees: f64,
    pub net_pnl: f64,
    pub return_pct: f64,
    pub r_multiple: Option<f64>,
    pub exit_reason: String,
    pub closed_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperAccountSummary {
    pub initial_balance: f64,
    pub cash_balance: f64,
    pub equity: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub win_rate_pct: f64,
    pub total_closed: usize,
    pub avg_r_multiple: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaceOrderInput {
    pub symbol_key: String,
    pub side: PaperSide,
    pub order_type: PaperOrderType,
    pub current_market_price: f64,
    pub limit_price: Option<f64>,
    pub quantity: Option<f64>,
    pub risk_pct: Option<f64>,
    pub stop_loss: Option<f64>,
    pub take_profit: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaperAccount {
    pub initial_balance: f64,
    pub cash_balance: f64,
    pub realized_pnl: f64,
    pub fee_bps: f64,
    pub positions: Vec<PaperPosition>,
    pub working_orders: Vec<PaperWorkingOrder>,
    pub closed_trades: Vec<PaperClosedTrade>,
}

impl Default for PaperAccount {
    fn default() -> Self {
        Self::new(100_000.0, 4.0)
    }
}

fn now_epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl PaperAccount {
    pub fn new(initial_balance: f64, fee_bps: f64) -> Self {
        let cap = initial_balance.max(100.0);
        Self {
            initial_balance: cap,
            cash_balance: cap,
            realized_pnl: 0.0,
            fee_bps: fee_bps.max(0.0),
            positions: Vec::new(),
            working_orders: Vec::new(),
            closed_trades: Vec::new(),
        }
    }

    pub fn reset(&mut self, initial_balance: f64) {
        *self = Self::new(initial_balance, self.fee_bps);
    }

    pub fn summary(&self) -> PaperAccountSummary {
        let unrealized: f64 = self.positions.iter().map(|p| p.unrealized_pnl).sum();
        let equity = (self.cash_balance + unrealized).max(0.0);
        let total = self.closed_trades.len();
        let wins = self
            .closed_trades
            .iter()
            .filter(|t| t.net_pnl > 0.0)
            .count();
        let win_rate_pct = if total > 0 {
            (wins as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        let r_vals: Vec<f64> = self
            .closed_trades
            .iter()
            .filter_map(|t| t.r_multiple)
            .collect();
        let avg_r_multiple = if r_vals.is_empty() {
            None
        } else {
            Some(r_vals.iter().sum::<f64>() / (r_vals.len() as f64))
        };

        PaperAccountSummary {
            initial_balance: self.initial_balance,
            cash_balance: self.cash_balance,
            equity,
            unrealized_pnl: unrealized,
            realized_pnl: self.realized_pnl,
            win_rate_pct,
            total_closed: total,
            avg_r_multiple,
        }
    }

    pub fn place_order(&mut self, input: PlaceOrderInput) -> Result<String, String> {
        if input.current_market_price <= 0.0 {
            return Err("invalid market price".into());
        }
        let ref_entry = match input.order_type {
            PaperOrderType::Market => input.current_market_price,
            PaperOrderType::Limit => input
                .limit_price
                .filter(|&p| p > 0.0)
                .ok_or_else(|| "limit order requires a positive limit price".to_string())?,
        };

        // Validate SL / TP side orientation if provided
        if let Some(sl) = input.stop_loss {
            if input.side == PaperSide::Long && sl >= ref_entry {
                return Err("Long stop-loss must be below entry price".into());
            }
            if input.side == PaperSide::Short && sl <= ref_entry {
                return Err("Short stop-loss must be above entry price".into());
            }
        }
        if let Some(tp) = input.take_profit {
            if input.side == PaperSide::Long && tp <= ref_entry {
                return Err("Long take-profit must be above entry price".into());
            }
            if input.side == PaperSide::Short && tp >= ref_entry {
                return Err("Short take-profit must be below entry price".into());
            }
        }

        let risk_per_unit = input
            .stop_loss
            .map(|sl| (ref_entry - sl).abs())
            .filter(|&d| d > 1e-9);

        let equity = self.summary().equity.max(100.0);
        let qty = if let Some(explicit_q) = input.quantity.filter(|&q| q > 0.0) {
            explicit_q
        } else if let (Some(rpct), Some(rpu)) = (input.risk_pct, risk_per_unit) {
            let risk_dollars = equity * (rpct.clamp(0.05, 25.0) / 100.0);
            (risk_dollars / rpu).min((equity * 2.0) / ref_entry)
        } else {
            // Default 10% equity notional allocation
            (equity * 0.10) / ref_entry
        };

        if qty <= 0.0 || !qty.is_finite() {
            return Err("computed order quantity must be positive".into());
        }

        match input.order_type {
            PaperOrderType::Market => {
                self.open_filled_position(
                    input.symbol_key.clone(),
                    input.side,
                    ref_entry,
                    qty,
                    input.stop_loss,
                    input.take_profit,
                    risk_per_unit,
                );
                Ok(format!(
                    "Filled {} {:.4} {} @ {:.2}",
                    input.side.label(),
                    qty,
                    input.symbol_key,
                    ref_entry
                ))
            }
            PaperOrderType::Limit => {
                // Check if limit order is immediately marketable
                let marketable = match input.side {
                    PaperSide::Long => input.current_market_price <= ref_entry,
                    PaperSide::Short => input.current_market_price >= ref_entry,
                };
                if marketable {
                    self.open_filled_position(
                        input.symbol_key.clone(),
                        input.side,
                        input.current_market_price,
                        qty,
                        input.stop_loss,
                        input.take_profit,
                        risk_per_unit,
                    );
                    Ok(format!(
                        "Filled marketable Limit {} {:.4} {} @ {:.2}",
                        input.side.label(),
                        qty,
                        input.symbol_key,
                        input.current_market_price
                    ))
                } else {
                    self.working_orders.push(PaperWorkingOrder {
                        id: Uuid::new_v4(),
                        symbol_key: input.symbol_key.clone(),
                        side: input.side,
                        limit_price: ref_entry,
                        quantity: qty,
                        stop_loss: input.stop_loss,
                        take_profit: input.take_profit,
                        initial_risk_per_unit: risk_per_unit,
                        created_at_ms: now_epoch_ms(),
                    });
                    Ok(format!(
                        "Placed Limit {} {:.4} {} @ {:.2}",
                        input.side.label(),
                        qty,
                        input.symbol_key,
                        ref_entry
                    ))
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open_filled_position(
        &mut self,
        symbol_key: String,
        side: PaperSide,
        fill_price: f64,
        quantity: f64,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
        initial_risk_per_unit: Option<f64>,
    ) {
        let fee = (fill_price * quantity) * (self.fee_bps / 10_000.0);
        self.cash_balance -= fee;
        self.positions.push(PaperPosition {
            id: Uuid::new_v4(),
            symbol_key,
            side,
            entry_price: fill_price,
            quantity,
            stop_loss,
            take_profit,
            initial_risk_per_unit,
            entry_fee: fee,
            opened_at_ms: now_epoch_ms(),
            last_price: fill_price,
            unrealized_pnl: -fee,
            unrealized_pct: 0.0,
        });
    }

    pub fn update_position_brackets(
        &mut self,
        id: Uuid,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    ) -> bool {
        if let Some(pos) = self.positions.iter_mut().find(|p| p.id == id) {
            pos.stop_loss = stop_loss.filter(|&v| v > 0.0);
            pos.take_profit = take_profit.filter(|&v| v > 0.0);
            if pos.initial_risk_per_unit.is_none() {
                pos.initial_risk_per_unit = pos
                    .stop_loss
                    .map(|sl| (pos.entry_price - sl).abs())
                    .filter(|&d| d > 1e-9);
            }
            return true;
        }
        false
    }

    pub fn update_working_order(
        &mut self,
        id: Uuid,
        limit_price: Option<f64>,
        stop_loss: Option<f64>,
        take_profit: Option<f64>,
    ) -> bool {
        if let Some(ord) = self.working_orders.iter_mut().find(|o| o.id == id) {
            if let Some(lp) = limit_price.filter(|&v| v > 0.0) {
                ord.limit_price = lp;
            }
            ord.stop_loss = stop_loss.filter(|&v| v > 0.0);
            ord.take_profit = take_profit.filter(|&v| v > 0.0);
            return true;
        }
        false
    }

    pub fn cancel_working_order(&mut self, id: Uuid) -> bool {
        let before = self.working_orders.len();
        self.working_orders.retain(|o| o.id != id);
        self.working_orders.len() < before
    }

    pub fn close_position(
        &mut self,
        id: Uuid,
        exit_price_override: Option<f64>,
        reason: &str,
    ) -> Option<PaperClosedTrade> {
        let idx = self.positions.iter().position(|p| p.id == id)?;
        let pos = self.positions.remove(idx);
        let exit_price = exit_price_override
            .filter(|&p| p > 0.0)
            .unwrap_or(pos.last_price);

        let gross = match pos.side {
            PaperSide::Long => (exit_price - pos.entry_price) * pos.quantity,
            PaperSide::Short => (pos.entry_price - exit_price) * pos.quantity,
        };
        let exit_fee = (exit_price * pos.quantity) * (self.fee_bps / 10_000.0);
        let total_fees = pos.entry_fee + exit_fee;
        let net_pnl = gross - total_fees;
        let notional = (pos.entry_price * pos.quantity).max(1e-9);
        let return_pct = (net_pnl / notional) * 100.0;
        let r_multiple = pos.initial_risk_per_unit.and_then(|rpu| {
            let total_risk = rpu * pos.quantity;
            if total_risk > 1e-9 {
                Some(net_pnl / total_risk)
            } else {
                None
            }
        });

        self.cash_balance += gross - exit_fee;
        self.realized_pnl += net_pnl;

        let closed = PaperClosedTrade {
            id: pos.id,
            symbol_key: pos.symbol_key,
            side: pos.side,
            entry_price: pos.entry_price,
            exit_price,
            quantity: pos.quantity,
            fees: total_fees,
            net_pnl,
            return_pct,
            r_multiple,
            exit_reason: reason.to_string(),
            closed_at_ms: now_epoch_ms(),
        };
        self.closed_trades.insert(0, closed.clone());
        Some(closed)
    }

    /// Cancels all working limit orders and market-closes every open position immediately.
    /// Returns `(cancelled_working_orders, closed_positions, net_flattened_pnl_usd)`.
    pub fn emergency_flatten_all(&mut self, fallback_price: f64) -> (usize, usize, f64) {
        let cancelled = self.working_orders.len();
        self.working_orders.clear();

        let ids_and_prices: Vec<(Uuid, f64)> = self
            .positions
            .iter()
            .map(|p| {
                let px = if p.last_price > 0.0 {
                    p.last_price
                } else if p.entry_price > 0.0 {
                    p.entry_price
                } else {
                    fallback_price.max(0.01)
                };
                (p.id, px)
            })
            .collect();

        let mut closed_count = 0usize;
        let mut net_pnl = 0.0f64;
        for (id, px) in ids_and_prices {
            if let Some(tr) = self.close_position(id, Some(px), "EMERGENCY KILL-SWITCH FLATTEN") {
                closed_count += 1;
                net_pnl += tr.net_pnl;
            }
        }
        (cancelled, closed_count, net_pnl)
    }

    /// Evaluates working limit orders and active SL/TP brackets against a live price tick.
    pub fn on_price_update(&mut self, ticker_or_symbol: &str, price: f64) -> Vec<String> {
        if price <= 0.0 {
            return Vec::new();
        }
        let mut events = Vec::new();
        let matches_sym = |sym_key: &str| {
            sym_key == ticker_or_symbol
                || sym_key.rsplit(':').next().is_some_and(|tk| {
                    tk.replace(['-', '/'], "") == ticker_or_symbol.replace(['-', '/'], "")
                })
        };

        // 1. Check working limit orders
        let mut filled_orders = Vec::new();
        self.working_orders.retain(|ord| {
            if !matches_sym(&ord.symbol_key) {
                return true;
            }
            let hit = match ord.side {
                PaperSide::Long => price <= ord.limit_price,
                PaperSide::Short => price >= ord.limit_price,
            };
            if hit {
                filled_orders.push(ord.clone());
                false
            } else {
                true
            }
        });
        for ord in filled_orders {
            self.open_filled_position(
                ord.symbol_key.clone(),
                ord.side,
                ord.limit_price,
                ord.quantity,
                ord.stop_loss,
                ord.take_profit,
                ord.initial_risk_per_unit,
            );
            events.push(format!(
                "Limit Filled: {} {:.4} {} @ {:.2}",
                ord.side.label(),
                ord.quantity,
                ord.symbol_key,
                ord.limit_price
            ));
        }

        // 2. Update mark-to-market uPnL and evaluate SL / TP hits
        let mut to_close: Vec<(Uuid, f64, &'static str)> = Vec::new();
        for pos in &mut self.positions {
            if !matches_sym(&pos.symbol_key) {
                continue;
            }
            pos.last_price = price;
            let gross = match pos.side {
                PaperSide::Long => (price - pos.entry_price) * pos.quantity,
                PaperSide::Short => (pos.entry_price - price) * pos.quantity,
            };
            pos.unrealized_pnl = gross - pos.entry_fee;
            let notional = (pos.entry_price * pos.quantity).max(1e-9);
            pos.unrealized_pct = (pos.unrealized_pnl / notional) * 100.0;

            if let Some(sl) = pos.stop_loss {
                let sl_hit = match pos.side {
                    PaperSide::Long => price <= sl,
                    PaperSide::Short => price >= sl,
                };
                if sl_hit {
                    to_close.push((pos.id, sl, "Stop-Loss Hit"));
                    continue;
                }
            }
            if let Some(tp) = pos.take_profit {
                let tp_hit = match pos.side {
                    PaperSide::Long => price >= tp,
                    PaperSide::Short => price <= tp,
                };
                if tp_hit {
                    to_close.push((pos.id, tp, "Take-Profit Hit"));
                }
            }
        }

        for (id, fill_p, reason) in to_close {
            if let Some(tr) = self.close_position(id, Some(fill_p), reason) {
                events.push(format!(
                    "{}: {} {} ({:+.2} USD)",
                    reason,
                    tr.side.label(),
                    tr.symbol_key,
                    tr.net_pnl
                ));
            }
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_broker_sizes_by_risk_fills_limits_and_hits_tp_sl() {
        let mut acct = PaperAccount::new(100_000.0, 4.0);

        // 1% risk ($1,000) with $5 stop distance => 200 shares
        acct.place_order(PlaceOrderInput {
            symbol_key: "NASDAQ:NVDA".into(),
            side: PaperSide::Long,
            order_type: PaperOrderType::Limit,
            current_market_price: 130.0,
            limit_price: Some(125.0),
            quantity: None,
            risk_pct: Some(1.0),
            stop_loss: Some(120.0),
            take_profit: Some(137.5),
        })
        .unwrap();

        assert_eq!(acct.working_orders.len(), 1);
        assert_eq!(acct.positions.len(), 0);

        // Price drops to 124.8 => triggers limit buy @ 125.0
        let ev1 = acct.on_price_update("NVDA", 124.8);
        assert_eq!(ev1.len(), 1);
        assert_eq!(acct.positions.len(), 1);
        assert!((acct.positions[0].quantity - 200.0).abs() < 1e-6);

        // Drag TP slightly higher to 140.0 (3R!)
        let pid = acct.positions[0].id;
        assert!(acct.update_position_brackets(pid, Some(120.0), Some(140.0)));

        // Price rallies to 140.2 => triggers Take-Profit @ 140.0!
        let ev2 = acct.on_price_update("NASDAQ:NVDA", 140.2);
        assert_eq!(ev2.len(), 1);
        assert_eq!(acct.positions.len(), 0);
        assert_eq!(acct.closed_trades.len(), 1);
        let tr = &acct.closed_trades[0];
        assert!(tr.net_pnl > 2_900.0);
        assert!(tr.r_multiple.unwrap() > 2.9);

        // Verify emergency_flatten_all cancels working limits and flattens open positions
        acct.place_order(PlaceOrderInput {
            symbol_key: "BINANCE:BTCUSDT".into(),
            side: PaperSide::Long,
            order_type: PaperOrderType::Market,
            current_market_price: 95_000.0,
            limit_price: None,
            quantity: Some(0.25),
            risk_pct: None,
            stop_loss: None,
            take_profit: None,
        })
        .unwrap();
        acct.place_order(PlaceOrderInput {
            symbol_key: "NASDAQ:AAPL".into(),
            side: PaperSide::Short,
            order_type: PaperOrderType::Limit,
            current_market_price: 225.0,
            limit_price: Some(230.0),
            quantity: Some(20.0),
            risk_pct: None,
            stop_loss: None,
            take_profit: None,
        })
        .unwrap();
        let (cancelled, closed, _pnl) = acct.emergency_flatten_all(95_100.0);
        assert_eq!(cancelled, 1);
        assert_eq!(closed, 1);
        assert!(acct.positions.is_empty());
        assert!(acct.working_orders.is_empty());
    }
}
