// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::backtest::{ClosedTrade, PositionSide};
use candel_core::Candle;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayPosition {
    pub side: PositionSide,
    pub entry_bar: usize,
    pub entry_timestamp_ns: i64,
    pub entry_price: f64,
    pub quantity: f64,
    pub entry_fee: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaySnapshot {
    pub cursor: usize,
    pub total_bars: usize,
    pub current_price: f64,
    pub cash: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub equity: f64,
    pub open_position: Option<ReplayPosition>,
    pub closed_trades: usize,
}

/// Interactive Bar Replay session with strict cursor isolation (zero future leakage).
#[derive(Debug, Clone)]
pub struct BarReplaySession {
    candles: Vec<Candle>,
    cursor: usize,
    initial_capital: f64,
    cash: f64,
    realized_pnl: f64,
    fee_bps: f64,
    position: Option<ReplayPosition>,
    closed_trades: Vec<ClosedTrade>,
}

impl BarReplaySession {
    pub fn new(
        candles: Vec<Candle>,
        start_cursor: usize,
        initial_capital: f64,
        fee_bps: f64,
    ) -> Self {
        let max_idx = candles.len().saturating_sub(1);
        Self {
            candles,
            cursor: start_cursor.min(max_idx),
            initial_capital,
            cash: initial_capital,
            realized_pnl: 0.0,
            fee_bps,
            position: None,
            closed_trades: Vec::new(),
        }
    }

    /// Returns ONLY candles up to and including the current replay cursor.
    /// Safe to pass directly into chart rendering or blind AI critiques.
    pub fn visible_candles(&self) -> &[Candle] {
        if self.candles.is_empty() {
            &[]
        } else {
            &self.candles[..=self.cursor]
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn total_bars(&self) -> usize {
        self.candles.len()
    }

    pub fn step_forward(&mut self, bars: usize) -> usize {
        let max_idx = self.candles.len().saturating_sub(1);
        self.cursor = (self.cursor + bars).min(max_idx);
        self.cursor
    }

    pub fn step_back(&mut self, bars: usize) -> usize {
        self.cursor = self.cursor.saturating_sub(bars);
        self.cursor
    }

    pub fn jump_to(&mut self, index: usize) -> usize {
        let max_idx = self.candles.len().saturating_sub(1);
        self.cursor = index.min(max_idx);
        self.cursor
    }

    pub fn reset(&mut self, start_cursor: usize) {
        let max_idx = self.candles.len().saturating_sub(1);
        self.cursor = start_cursor.min(max_idx);
        self.cash = self.initial_capital;
        self.realized_pnl = 0.0;
        self.position = None;
        self.closed_trades.clear();
    }

    pub fn current_price(&self) -> f64 {
        self.candles
            .get(self.cursor)
            .map(|c| c.close.to_f64())
            .unwrap_or(0.0)
    }

    pub fn open_market(&mut self, side: PositionSide, size_pct: f64) -> bool {
        if self.candles.is_empty() || self.position.is_some() {
            return false;
        }
        let price = self.current_price();
        if price <= 0.0 {
            return false;
        }
        let notional = self.cash * size_pct.clamp(0.05, 1.0);
        let fee = notional * (self.fee_bps / 10_000.0);
        let qty = (notional - fee).max(0.0) / price;
        if qty <= 0.0 {
            return false;
        }
        self.cash -= fee;
        self.position = Some(ReplayPosition {
            side,
            entry_bar: self.cursor,
            entry_timestamp_ns: self.candles[self.cursor].timestamp_ns,
            entry_price: price,
            quantity: qty,
            entry_fee: fee,
        });
        true
    }

    pub fn close_position(&mut self) -> Option<ClosedTrade> {
        let pos = self.position.take()?;
        let bar = &self.candles[self.cursor];
        let exit_price = bar.close.to_f64();
        let gross_pnl = match pos.side {
            PositionSide::Long => (exit_price - pos.entry_price) * pos.quantity,
            PositionSide::Short => (pos.entry_price - exit_price) * pos.quantity,
        };
        let exit_fee = (exit_price * pos.quantity) * (self.fee_bps / 10_000.0);
        let total_fees = pos.entry_fee + exit_fee;
        let net_pnl = gross_pnl - total_fees;
        let entry_notional = pos.entry_price * pos.quantity;
        let return_pct = if entry_notional > 0.0 {
            (net_pnl / entry_notional) * 100.0
        } else {
            0.0
        };
        self.cash += gross_pnl - exit_fee;
        self.realized_pnl += net_pnl;

        let trade = ClosedTrade {
            entry_bar: pos.entry_bar,
            exit_bar: self.cursor,
            entry_timestamp_ns: pos.entry_timestamp_ns,
            exit_timestamp_ns: bar.timestamp_ns,
            side: pos.side,
            entry_price: pos.entry_price,
            exit_price,
            quantity: pos.quantity,
            gross_pnl,
            fees: total_fees,
            net_pnl,
            return_pct,
            exit_reason: "Replay Manual Close".into(),
        };
        self.closed_trades.push(trade.clone());
        Some(trade)
    }

    pub fn unrealized_pnl(&self) -> f64 {
        let price = self.current_price();
        self.position
            .as_ref()
            .map(|p| match p.side {
                PositionSide::Long => (price - p.entry_price) * p.quantity,
                PositionSide::Short => (p.entry_price - price) * p.quantity,
            })
            .unwrap_or(0.0)
    }

    pub fn snapshot(&self) -> ReplaySnapshot {
        let unrealized = self.unrealized_pnl();
        ReplaySnapshot {
            cursor: self.cursor,
            total_bars: self.candles.len(),
            current_price: self.current_price(),
            cash: self.cash,
            unrealized_pnl: unrealized,
            realized_pnl: self.realized_pnl,
            equity: (self.cash + unrealized).max(0.0),
            open_position: self.position.clone(),
            closed_trades: self.closed_trades.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Price, Quantity};

    fn trending_candles(n: usize) -> Vec<Candle> {
        (0..n)
            .map(|i| {
                let p = 100.0 + (i as f64) * 2.0;
                Candle {
                    timestamp_ns: (i as i64) * 60_000_000_000,
                    open: Price::from_f64(p - 0.5),
                    high: Price::from_f64(p + 1.0),
                    low: Price::from_f64(p - 1.0),
                    close: Price::from_f64(p),
                    volume: Quantity::from_f64(100.0),
                }
            })
            .collect()
    }

    #[test]
    fn replay_isolates_future_bars_and_tracks_pnl() {
        let candles = trending_candles(30);
        let mut session = BarReplaySession::new(candles, 10, 10_000.0, 4.0);
        assert_eq!(session.visible_candles().len(), 11);
        assert!(session.open_market(PositionSide::Long, 0.5));
        session.step_forward(5);
        assert_eq!(session.visible_candles().len(), 16);
        assert!(session.unrealized_pnl() > 0.0);
        let trade = session.close_position().unwrap();
        assert!(trade.net_pnl > 0.0);
        assert_eq!(session.snapshot().closed_trades, 1);
    }
}
