// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Stateful time-stepping live algorithmic Smart Order Router (`SOR`) execution runner
//! driving `TWAP`, `VWAP`, `POV`, `Iceberg`, and **Almgren & Chriss (2000)** Optimal IS
//! parent-to-child slice schedules across live Crypto and US Equities venues (including
//! `IEX` D-Limit crumbling-quote routing under toxic `OFI` sweeps).

use candel_core::{next_entity_uuid, Candle};
use candel_exec::slicers::{
    almgren_chriss_inventory_trajectory, compute_almgren_chriss_kappa, estimate_bar_volatility,
    extract_horizon_candles, iceberg_peak_and_reserve, SliceMicrostructure,
};
use candel_exec::sor::{is_crypto_symbol, SliceRoutingInput, SmartOrderRouter};
use candel_exec::{ChildSliceFill, ExecAlgoKind, ExecSide};
use serde::{Deserialize, Serialize};

/// Lifecycle status of a live time-stepping [`LiveSorEngine`] execution session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveRunnerStatus {
    Idle,
    Running,
    Paused,
    Completed,
    Aborted,
}

/// Parent order start configuration for launching a live [`LiveSorEngine`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveSorStartRequest {
    pub symbol: String,
    pub algo: ExecAlgoKind,
    pub side: ExecSide,
    pub target_notional_usd: f64,
    pub horizon_slices: usize,
    pub urgency: f64,
    pub max_pov_pct: f64,
    pub execution_target: String, // "paper_desk", "alpaca_paper", "binance_testnet", "hyperliquid_testnet"
}

impl Default for LiveSorStartRequest {
    fn default() -> Self {
        Self {
            symbol: "NASDAQ:NVDA".to_string(),
            algo: ExecAlgoKind::AlmgrenChriss,
            side: ExecSide::Buy,
            target_notional_usd: 250_000.0,
            horizon_slices: 16,
            urgency: 1.0,
            max_pov_pct: 12.0,
            execution_target: "paper_desk".to_string(),
        }
    }
}

/// Real-time market microstructure observation consumed on each [`LiveSorEngine::step`] invocation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveSorStepInput {
    pub live_price: f64,
    pub live_bid: Option<f64>,
    pub live_ask: Option<f64>,
    pub bar_volume: f64,
    pub ofi_imbalance: f64, // [-1.0, 1.0]
}

/// Serializable point-in-time telemetry snapshot of a [`LiveSorEngine`] session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveSorSnapshotDto {
    pub runner_id: String,
    pub symbol: String,
    pub algo_label: String,
    pub side: ExecSide,
    pub execution_target: String,
    pub status: LiveRunnerStatus,
    pub arrival_mid_price: f64,
    pub target_notional_usd: f64,
    pub target_total_qty: f64,
    pub filled_qty: f64,
    pub filled_notional_usd: f64,
    pub remaining_qty: f64,
    pub completion_pct: f64,
    pub slices_completed: usize,
    pub horizon_slices: usize,
    pub avg_fill_price: f64,
    pub live_is_bps: f64,
    pub maker_fills: usize,
    pub ofi_repegs: usize,
    pub last_slice: Option<ChildSliceFill>,
    pub executed_slices: Vec<ChildSliceFill>,
}

/// Stateful time-stepping institutional execution algorithm & cross-venue Smart Order Router.
pub struct LiveSorEngine {
    runner_id: String,
    symbol: String,
    algo: ExecAlgoKind,
    side: ExecSide,
    execution_target: String,
    status: LiveRunnerStatus,
    arrival_mid_price: f64,
    target_notional_usd: f64,
    target_total_qty: f64,
    horizon_slices: usize,
    urgency: f64,
    max_pov_pct: f64,
    bar_sigma: f64,
    avg_bar_vol: f64,
    schedule_weights: Vec<f64>,
    router: SmartOrderRouter,
    filled_qty: f64,
    filled_notional_usd: f64,
    remaining_qty: f64,
    slices_completed: usize,
    maker_fills: usize,
    ofi_repegs: usize,
    executed_slices: Vec<ChildSliceFill>,
}

impl LiveSorEngine {
    /// Initializes and starts a live execution schedule calibrated from `arrival_candles`.
    pub fn start(req: &LiveSorStartRequest, arrival_candles: &[Candle]) -> Result<Self, String> {
        if arrival_candles.is_empty() {
            return Err("Cannot start LiveSorEngine: arrival_candles is empty.".to_string());
        }
        if !req.target_notional_usd.is_finite() || req.target_notional_usd <= 0.0 {
            return Err("target_notional_usd must be finite and strictly positive.".to_string());
        }
        if req.horizon_slices == 0 {
            return Err("horizon_slices must be at least 1.".to_string());
        }

        let symbol = if req.symbol.trim().is_empty() {
            "NASDAQ:NVDA".to_string()
        } else {
            req.symbol.trim().to_string()
        };
        let execution_target = if req.execution_target.trim().is_empty() {
            "paper_desk".to_string()
        } else {
            req.execution_target.trim().to_string()
        };

        let horizon_slices = req.horizon_slices.min(512);
        let urgency = if req.urgency.is_finite() {
            req.urgency.clamp(0.1, 5.0)
        } else {
            1.0
        };
        let max_pov_pct = if req.max_pov_pct.is_finite() {
            req.max_pov_pct.clamp(0.5, 100.0)
        } else {
            12.0
        };

        let arrival_bar = arrival_candles[arrival_candles.len() - 1];
        let arrival_mid_price = {
            let close = arrival_bar.close.to_f64();
            if close > 0.0 {
                close
            } else {
                arrival_bar.open.to_f64()
            }
        };
        if !arrival_mid_price.is_finite() || arrival_mid_price <= 0.0 {
            return Err("Arrival mid price must be strictly positive.".to_string());
        }

        let target_total_qty = req.target_notional_usd / arrival_mid_price;
        let window = extract_horizon_candles(arrival_candles, horizon_slices);
        let bar_sigma = estimate_bar_volatility(arrival_candles);
        let avg_bar_vol = (window
            .iter()
            .map(|c| c.volume.to_f64().max(0.0))
            .sum::<f64>()
            / window.len() as f64)
            .max(1.0);

        let kappa = compute_almgren_chriss_kappa(bar_sigma, urgency, target_total_qty, avg_bar_vol);
        let schedule_weights = build_schedule_weights(req.algo, horizon_slices, &window, kappa);

        let router_venue_hint = if is_crypto_route(&symbol, &execution_target) {
            "BTCUSDT"
        } else {
            "NASDAQ:NVDA"
        };
        let router = SmartOrderRouter::new(router_venue_hint, arrival_mid_price, req.side);

        Ok(Self {
            runner_id: format!("sor-{}", next_entity_uuid()),
            symbol,
            algo: req.algo,
            side: req.side,
            execution_target,
            status: LiveRunnerStatus::Running,
            arrival_mid_price,
            target_notional_usd: req.target_notional_usd,
            target_total_qty,
            horizon_slices,
            urgency,
            max_pov_pct,
            bar_sigma,
            avg_bar_vol,
            schedule_weights,
            router,
            filled_qty: 0.0,
            filled_notional_usd: 0.0,
            remaining_qty: target_total_qty,
            slices_completed: 0,
            maker_fills: 0,
            ofi_repegs: 0,
            executed_slices: Vec::with_capacity(horizon_slices),
        })
    }

    /// Advances the live execution schedule by one slice using live quote, volume, and `OFI` telemetry.
    pub fn step(&mut self, input: &LiveSorStepInput) -> Result<LiveSorSnapshotDto, String> {
        if !input.live_price.is_finite() || input.live_price <= 0.0 {
            return Err("live_price must be finite and strictly positive.".to_string());
        }

        if self.status != LiveRunnerStatus::Running {
            return Ok(self.snapshot());
        }
        if self.slices_completed >= self.horizon_slices || self.remaining_qty <= 1e-12 {
            self.status = LiveRunnerStatus::Completed;
            return Ok(self.snapshot());
        }

        let slice_idx = self.slices_completed;
        let is_final_slice = (slice_idx + 1) >= self.horizon_slices;

        let bar_volume = if input.bar_volume.is_finite() && input.bar_volume > 0.0 {
            input.bar_volume
        } else {
            self.avg_bar_vol
        };
        let ofi_score = if input.ofi_imbalance.is_finite() {
            input.ofi_imbalance.clamp(-1.0, 1.0)
        } else {
            0.0
        };

        let (reference_mid, observed_spread) = match (input.live_bid, input.live_ask) {
            (Some(b), Some(a)) if b.is_finite() && a.is_finite() && b > 0.0 && a >= b => {
                (0.5 * (b + a), a - b)
            }
            _ => (input.live_price, 0.0),
        };
        let benchmark_vwap = 0.5 * (reference_mid + input.live_price);

        let weight = self.schedule_weights.get(slice_idx).copied().unwrap_or(0.0);
        let desired_qty = if is_final_slice && self.algo != ExecAlgoKind::Pov {
            self.remaining_qty.max(0.0)
        } else {
            (self.target_total_qty * weight)
                .min(self.remaining_qty)
                .max(0.0)
        };

        let (target_slice_qty, filled_slice_qty) = if self.algo == ExecAlgoKind::Pov {
            let target_qty = if is_final_slice {
                self.remaining_qty.max(0.0)
            } else {
                desired_qty
            };
            let pov_cap = (self.max_pov_pct / 100.0) * bar_volume;
            let fill_qty = target_qty.min(pov_cap).min(self.remaining_qty).max(0.0);
            (target_qty, fill_qty)
        } else {
            (desired_qty, desired_qty)
        };

        let rel_range = if observed_spread > 0.0 {
            observed_spread / reference_mid.max(1e-8)
        } else {
            0.5 * self.bar_sigma
        };
        let l1_depth_frac = (0.10 / (1.0 + 45.0 * rel_range)).clamp(0.025, 0.14);
        let (displayed_qty, queue_multiplier) = if self.algo == ExecAlgoKind::Iceberg {
            let (peak, _reserve) = iceberg_peak_and_reserve(filled_slice_qty);
            (peak, 1.30)
        } else {
            (filled_slice_qty, 1.0)
        };
        let queue_ahead_qty = bar_volume * l1_depth_frac * queue_multiplier;

        let toxic_sweep_thresh = (0.35 - 0.02 * self.urgency).clamp(0.24, 0.36);
        let runaway_thresh = (0.41 - 0.02 * self.urgency).clamp(0.28, 0.42);
        let ofi_toxicity_repeg = match self.side {
            ExecSide::Buy => ofi_score < -toxic_sweep_thresh || ofi_score > runaway_thresh,
            ExecSide::Sell => ofi_score > toxic_sweep_thresh || ofi_score < -runaway_thresh,
        };

        let passive_touch_capacity = 0.52 * bar_volume;
        let fifo_queue_clears = (queue_ahead_qty + displayed_qty) <= passive_touch_capacity;
        let is_maker = !ofi_toxicity_repeg && self.urgency < 3.8 && fifo_queue_clears;

        let micro = SliceMicrostructure {
            reference_mid,
            benchmark_vwap,
            bar_volume,
            ofi_score,
            queue_ahead_qty,
            displayed_qty,
            ofi_toxicity_repeg,
            is_maker,
        };

        let routed = self.router.route_slice(&SliceRoutingInput {
            slice_idx,
            algo: self.algo,
            side: self.side,
            arrival_mid: self.arrival_mid_price,
            bar_sigma: self.bar_sigma,
            filled_qty: filled_slice_qty,
            micro,
        });

        self.filled_qty += filled_slice_qty;
        self.filled_notional_usd += filled_slice_qty * routed.fill_price;
        self.remaining_qty = (self.target_total_qty - self.filled_qty).max(0.0);
        if self.remaining_qty <= self.target_total_qty * 1e-12 {
            self.remaining_qty = 0.0;
        }
        self.slices_completed += 1;

        if is_maker {
            self.maker_fills += 1;
        }
        if ofi_toxicity_repeg {
            self.ofi_repegs += 1;
        }

        let remaining_inventory_pct = if self.target_total_qty > 0.0 {
            (self.remaining_qty / self.target_total_qty) * 100.0
        } else {
            0.0
        };

        self.executed_slices.push(ChildSliceFill {
            slice_idx,
            remaining_inventory_pct,
            target_slice_qty,
            filled_qty: filled_slice_qty,
            venue: routed.primary_venue,
            fill_price: routed.fill_price,
            benchmark_vwap,
            is_maker,
            queue_ahead_qty,
            ofi_toxicity_repeg,
        });

        if self.slices_completed >= self.horizon_slices || self.remaining_qty == 0.0 {
            self.status = LiveRunnerStatus::Completed;
        }

        Ok(self.snapshot())
    }

    /// Pauses or resumes an active live runner (terminal `Completed`/`Aborted` states remain unchanged).
    pub fn set_paused(&mut self, paused: bool) -> LiveSorSnapshotDto {
        match (self.status, paused) {
            (LiveRunnerStatus::Running, true) => self.status = LiveRunnerStatus::Paused,
            (LiveRunnerStatus::Paused, false) => self.status = LiveRunnerStatus::Running,
            _ => {}
        }
        self.snapshot()
    }

    /// Immediately aborts an active or paused live runner, leaving remaining inventory unfilled.
    pub fn abort(&mut self) -> LiveSorSnapshotDto {
        if self.status != LiveRunnerStatus::Completed {
            self.status = LiveRunnerStatus::Aborted;
        }
        self.snapshot()
    }

    /// Builds a point-in-time [`LiveSorSnapshotDto`] of all execution, TCA, and slice metrics.
    pub fn snapshot(&self) -> LiveSorSnapshotDto {
        let avg_fill_price = if self.filled_qty > 1e-12 {
            self.filled_notional_usd / self.filled_qty
        } else {
            0.0
        };

        let live_is_bps = if self.filled_qty > 1e-12 && self.arrival_mid_price > 0.0 {
            match self.side {
                ExecSide::Buy => {
                    ((avg_fill_price - self.arrival_mid_price) / self.arrival_mid_price) * 10_000.0
                }
                ExecSide::Sell => {
                    ((self.arrival_mid_price - avg_fill_price) / self.arrival_mid_price) * 10_000.0
                }
            }
        } else {
            0.0
        };

        let completion_pct = if self.target_total_qty > 0.0 {
            ((self.filled_qty / self.target_total_qty) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };

        LiveSorSnapshotDto {
            runner_id: self.runner_id.clone(),
            symbol: self.symbol.clone(),
            algo_label: self.algo.label().to_string(),
            side: self.side,
            execution_target: self.execution_target.clone(),
            status: self.status,
            arrival_mid_price: self.arrival_mid_price,
            target_notional_usd: self.target_notional_usd,
            target_total_qty: self.target_total_qty,
            filled_qty: self.filled_qty,
            filled_notional_usd: self.filled_notional_usd,
            remaining_qty: self.remaining_qty,
            completion_pct,
            slices_completed: self.slices_completed,
            horizon_slices: self.horizon_slices,
            avg_fill_price,
            live_is_bps,
            maker_fills: self.maker_fills,
            ofi_repegs: self.ofi_repegs,
            last_slice: self.executed_slices.last().cloned(),
            executed_slices: self.executed_slices.clone(),
        }
    }
}

fn is_crypto_route(symbol: &str, execution_target: &str) -> bool {
    let sym = symbol.to_ascii_uppercase();
    let tgt = execution_target.to_ascii_lowercase();
    is_crypto_symbol(&sym)
        || sym.starts_with("BINANCE:")
        || sym.starts_with("BYBIT:")
        || sym.starts_with("COINBASE:")
        || sym.starts_with("HYPERLIQUID:")
        || sym.starts_with("OKX:")
        || sym.ends_with("-PERP")
        || sym.ends_with("USDC")
        || tgt.contains("binance")
        || tgt.contains("hyperliquid")
        || tgt.contains("bybit")
        || tgt.contains("coinbase")
}

fn build_schedule_weights(
    algo: ExecAlgoKind,
    horizon_slices: usize,
    window: &[Candle],
    kappa: f64,
) -> Vec<f64> {
    let n = horizon_slices.max(1);
    let uniform_w = 1.0 / n as f64;

    match algo {
        ExecAlgoKind::Twap => vec![uniform_w; n],
        ExecAlgoKind::Vwap => {
            let raw_vols: Vec<f64> = (0..n)
                .map(|j| {
                    window
                        .get(j)
                        .map(|c| c.volume.to_f64().max(1e-6))
                        .unwrap_or(1.0)
                })
                .collect();
            let total_hist_vol = raw_vols.iter().sum::<f64>().max(1e-6);

            let u_curve: Vec<f64> = (0..n)
                .map(|j| {
                    let u = (j as f64 + 0.5) / n as f64;
                    let centered = 2.0 * u - 1.0;
                    1.0 + 1.35 * centered * centered + 0.25 * u * u * u
                })
                .collect();
            let total_u = u_curve.iter().sum::<f64>().max(1e-6);

            let raw_weights: Vec<f64> = (0..n)
                .map(|j| 0.50 * (u_curve[j] / total_u) + 0.50 * (raw_vols[j] / total_hist_vol))
                .collect();
            normalize_weights(raw_weights)
        }
        ExecAlgoKind::Pov => {
            let raw_vols: Vec<f64> = (0..n)
                .map(|j| {
                    window
                        .get(j)
                        .map(|c| c.volume.to_f64().max(0.0))
                        .unwrap_or(0.0)
                })
                .collect();
            let sum_vol: f64 = raw_vols.iter().sum();
            if sum_vol > 1e-9 {
                normalize_weights(raw_vols)
            } else {
                vec![uniform_w; n]
            }
        }
        ExecAlgoKind::Iceberg => {
            let raw_vols: Vec<f64> = (0..n)
                .map(|j| {
                    window
                        .get(j)
                        .map(|c| c.volume.to_f64().max(1e-6))
                        .unwrap_or(1.0)
                })
                .collect();
            let sum_vol = raw_vols.iter().sum::<f64>().max(1e-6);
            let raw_weights: Vec<f64> = raw_vols
                .iter()
                .map(|v| 0.65 * uniform_w + 0.35 * (*v / sum_vol))
                .collect();
            normalize_weights(raw_weights)
        }
        ExecAlgoKind::AlmgrenChriss => {
            let inv = almgren_chriss_inventory_trajectory(1.0, n, kappa);
            let raw_weights: Vec<f64> = (0..n).map(|j| (inv[j] - inv[j + 1]).max(0.0)).collect();
            normalize_weights(raw_weights)
        }
    }
}

fn normalize_weights(mut weights: Vec<f64>) -> Vec<f64> {
    let sum: f64 = weights.iter().sum();
    if sum > 1e-12 {
        for w in &mut weights {
            *w /= sum;
        }
    } else if !weights.is_empty() {
        let u = 1.0 / weights.len() as f64;
        weights.fill(u);
    }
    weights
}
