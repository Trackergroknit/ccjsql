// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 9 (`v3.8`): Institutional Execution Algorithms (`TWAP`, `VWAP`, `POV`, `Iceberg`,
//! **Almgren & Chriss (2000)** Optimal Implementation Shortfall), Cross-Venue Smart Order Router
//! (`SOR`), and Post-Trade Transaction Cost Analysis (`TCA`).

pub mod slicers;
pub mod sor;
pub mod tca;

use candel_core::Candle;
use serde::{Deserialize, Serialize};

use slicers::{
    analyze_slice_microstructure, build_execution_schedule, compute_almgren_chriss_kappa,
    estimate_bar_volatility, extract_horizon_candles,
};
use sor::{SliceRoutingInput, SmartOrderRouter};
use tca::{compute_post_trade_tca, SliceTcaSample};

/// Institutional parent-to-child execution algorithm family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExecAlgoKind {
    Twap,
    Vwap,
    Pov,
    Iceberg,
    #[default]
    AlmgrenChriss,
}

impl ExecAlgoKind {
    /// Human-readable institutional label for execution reports and UI headers.
    pub fn label(self) -> &'static str {
        match self {
            Self::Twap => "TWAP (Time-Weighted Average Price)",
            Self::Vwap => "VWAP (U-Curve Institutional Volume)",
            Self::Pov => "POV (Percentage of Volume)",
            Self::Iceberg => "Iceberg (15% Peak + Hidden Reserve)",
            Self::AlmgrenChriss => "Almgren-Chriss Optimal IS",
        }
    }
}

/// Parent order execution side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExecSide {
    #[default]
    Buy,
    Sell,
}

/// Parent order simulation request parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExecAlgoRequest {
    pub symbol: String,
    pub algo: ExecAlgoKind,
    pub side: ExecSide,
    pub target_notional_usd: f64,
    pub horizon_slices: usize,
    pub urgency: f64,
    pub max_pov_pct: f64,
}

impl Default for ExecAlgoRequest {
    fn default() -> Self {
        Self {
            symbol: "NASDAQ:NVDA".to_string(),
            algo: ExecAlgoKind::AlmgrenChriss,
            side: ExecSide::Buy,
            target_notional_usd: 250_000.0,
            horizon_slices: 16,
            urgency: 1.0,
            max_pov_pct: 12.0,
        }
    }
}

/// Microstructure fill record for a single child slice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChildSliceFill {
    pub slice_idx: usize,
    pub remaining_inventory_pct: f64,
    pub target_slice_qty: f64,
    pub filled_qty: f64,
    pub venue: String,
    pub fill_price: f64,
    pub benchmark_vwap: f64,
    pub is_maker: bool,
    pub queue_ahead_qty: f64,
    pub ofi_toxicity_repeg: bool,
}

/// Smart Order Router (`SOR`) venue-level fee schedule, top-of-book quote, and routed notional share.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenueAllocationDto {
    pub venue: String,
    pub best_bid: f64,
    pub best_ask: f64,
    pub maker_fee_bps: f64,
    pub taker_fee_bps: f64,
    pub routed_notional_usd: f64,
    pub share_pct: f64,
    pub effective_price: f64,
}

/// Post-Trade Transaction Cost Analysis (`TCA`) attribution summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TcaAttributionDto {
    pub arrival_mid_price: f64,
    pub avg_fill_price: f64,
    pub interval_vwap_price: f64,
    pub implementation_shortfall_bps: f64,
    pub implementation_shortfall_usd: f64,
    pub vwap_slippage_bps: f64,
    pub spread_capture_bps: f64,
    pub market_impact_bps: f64,
    pub timing_delay_bps: f64,
    pub net_fee_rebate_bps: f64,
    pub maker_fill_ratio_pct: f64,
    pub toxicity_cancels_avoided: usize,
}

/// Complete execution plan, Smart Order Router venue breakdown, and Post-Trade TCA report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecSimulationReport {
    pub symbol: String,
    pub algo_label: String,
    pub side: ExecSide,
    pub total_qty: f64,
    pub total_notional_usd: f64,
    pub almgren_chriss_kappa: f64,
    pub slices: Vec<ChildSliceFill>,
    pub sor_venues: Vec<VenueAllocationDto>,
    pub tca: TcaAttributionDto,
}

/// Simulates an institutional parent-to-child execution schedule, cross-venue Smart Order Routing,
/// `FIFO` queue-position & `OFI` adverse-selection toxicity guards, and Post-Trade `TCA`.
pub fn simulate_execution_plan(
    symbol: &str,
    candles: &[Candle],
    req: &ExecAlgoRequest,
) -> Result<ExecSimulationReport, String> {
    if candles.is_empty() {
        return Err("Cannot simulate execution plan: candle series is empty.".to_string());
    }
    if !req.target_notional_usd.is_finite() || req.target_notional_usd <= 0.0 {
        return Err("target_notional_usd must be finite and strictly positive.".to_string());
    }
    if req.horizon_slices == 0 {
        return Err("horizon_slices must be at least 1.".to_string());
    }

    let resolved_symbol = if !symbol.trim().is_empty() {
        symbol.trim().to_string()
    } else if !req.symbol.trim().is_empty() {
        req.symbol.trim().to_string()
    } else {
        "NASDAQ:NVDA".to_string()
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

    let window = extract_horizon_candles(candles, horizon_slices);
    let first_bar = &window[0];
    let arrival_mid = {
        let open = first_bar.open.to_f64();
        if open > 0.0 {
            open
        } else {
            first_bar.close.to_f64()
        }
    };
    if !arrival_mid.is_finite() || arrival_mid <= 0.0 {
        return Err("Arrival mid price must be strictly positive.".to_string());
    }

    let parent_target_qty = req.target_notional_usd / arrival_mid;
    let bar_sigma = estimate_bar_volatility(candles);
    let avg_bar_vol = window
        .iter()
        .map(|c| c.volume.to_f64().max(0.0))
        .sum::<f64>()
        / window.len() as f64;

    let almgren_chriss_kappa =
        compute_almgren_chriss_kappa(bar_sigma, urgency, parent_target_qty, avg_bar_vol);

    let schedule = build_execution_schedule(
        req.algo,
        parent_target_qty,
        &window,
        almgren_chriss_kappa,
        max_pov_pct,
    );

    let mut router = SmartOrderRouter::new(&resolved_symbol, arrival_mid, req.side);
    let mut slices = Vec::with_capacity(schedule.len());
    let mut tca_samples = Vec::with_capacity(schedule.len());

    for planned in &schedule {
        let micro = analyze_slice_microstructure(
            req.algo,
            req.side,
            urgency,
            &planned.candle,
            planned.scheduled_fill_qty,
        );

        let routed = router.route_slice(&SliceRoutingInput {
            slice_idx: planned.slice_idx,
            algo: req.algo,
            side: req.side,
            arrival_mid,
            bar_sigma,
            filled_qty: planned.scheduled_fill_qty,
            micro,
        });

        slices.push(ChildSliceFill {
            slice_idx: planned.slice_idx,
            remaining_inventory_pct: planned.remaining_inventory_pct,
            target_slice_qty: planned.target_slice_qty,
            filled_qty: planned.scheduled_fill_qty,
            venue: routed.primary_venue,
            fill_price: routed.fill_price,
            benchmark_vwap: micro.benchmark_vwap,
            is_maker: micro.is_maker,
            queue_ahead_qty: micro.queue_ahead_qty,
            ofi_toxicity_repeg: micro.ofi_toxicity_repeg,
        });

        tca_samples.push(SliceTcaSample {
            filled_qty: planned.scheduled_fill_qty,
            reference_mid: micro.reference_mid,
            spread_capture_bps: routed.spread_capture_bps,
            market_impact_bps: routed.market_impact_bps,
            net_fee_rebate_bps: routed.net_fee_rebate_bps,
        });
    }

    let total_qty: f64 = slices.iter().map(|s| s.filled_qty).sum();
    let total_notional_usd: f64 = slices.iter().map(|s| s.filled_qty * s.fill_price).sum();
    let sor_venues = router.finalize_allocations();
    let tca = compute_post_trade_tca(req.side, arrival_mid, &window, &slices, &tca_samples);

    Ok(ExecSimulationReport {
        symbol: resolved_symbol,
        algo_label: req.algo.label().to_string(),
        side: req.side,
        total_qty,
        total_notional_usd,
        almgren_chriss_kappa,
        slices,
        sor_venues,
        tca,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{generate_synthetic_candles, Price, Quantity};

    fn make_flat_candles(count: usize, price: f64, volume: f64) -> Vec<Candle> {
        (0..count)
            .map(|i| Candle {
                timestamp_ns: 1_760_000_000_000_000_000 + (i as i64) * 60_000_000_000,
                open: Price::from_f64(price),
                high: Price::from_f64(price * 1.0005),
                low: Price::from_f64(price * 0.9995),
                close: Price::from_f64(price),
                volume: Quantity::from_f64(volume),
            })
            .collect()
    }

    #[test]
    fn serde_defaults_and_snake_case_contract() {
        let req: ExecAlgoRequest = serde_json::from_str("{}").expect("empty json uses defaults");
        assert_eq!(req.symbol, "NASDAQ:NVDA");
        assert_eq!(req.algo, ExecAlgoKind::AlmgrenChriss);
        assert_eq!(req.side, ExecSide::Buy);
        assert!((req.target_notional_usd - 250_000.0).abs() < 1e-9);
        assert_eq!(req.horizon_slices, 16);
        assert!((req.urgency - 1.0).abs() < 1e-9);
        assert!((req.max_pov_pct - 12.0).abs() < 1e-9);

        for (kind, json_str) in [
            (ExecAlgoKind::Twap, "\"twap\""),
            (ExecAlgoKind::Vwap, "\"vwap\""),
            (ExecAlgoKind::Pov, "\"pov\""),
            (ExecAlgoKind::Iceberg, "\"iceberg\""),
            (ExecAlgoKind::AlmgrenChriss, "\"almgren_chriss\""),
        ] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), json_str);
            assert_eq!(
                serde_json::from_str::<ExecAlgoKind>(json_str).unwrap(),
                kind
            );
        }
        assert_eq!(serde_json::to_string(&ExecSide::Buy).unwrap(), "\"buy\"");
        assert_eq!(serde_json::to_string(&ExecSide::Sell).unwrap(), "\"sell\"");
    }

    #[test]
    fn almgren_chriss_urgency_monotonicity_front_loads_inventory() {
        let candles = generate_synthetic_candles(120, 145.0, 60);

        let req_low = ExecAlgoRequest {
            algo: ExecAlgoKind::AlmgrenChriss,
            urgency: 0.15,
            horizon_slices: 16,
            ..Default::default()
        };
        let req_mid = ExecAlgoRequest {
            algo: ExecAlgoKind::AlmgrenChriss,
            urgency: 1.0,
            horizon_slices: 16,
            ..Default::default()
        };
        let req_high = ExecAlgoRequest {
            algo: ExecAlgoKind::AlmgrenChriss,
            urgency: 4.8,
            horizon_slices: 16,
            ..Default::default()
        };

        let rep_low = simulate_execution_plan("NASDAQ:NVDA", &candles, &req_low).unwrap();
        let rep_mid = simulate_execution_plan("NASDAQ:NVDA", &candles, &req_mid).unwrap();
        let rep_high = simulate_execution_plan("NASDAQ:NVDA", &candles, &req_high).unwrap();

        // Higher risk aversion (urgency) strictly increases decay rate kappa
        assert!(rep_high.almgren_chriss_kappa > rep_mid.almgren_chriss_kappa);
        assert!(rep_mid.almgren_chriss_kappa > rep_low.almgren_chriss_kappa);

        // Slice 0 executes strictly larger quantity under higher urgency
        assert!(rep_high.slices[0].filled_qty > rep_mid.slices[0].filled_qty);
        assert!(rep_mid.slices[0].filled_qty > rep_low.slices[0].filled_qty);

        // At every intermediate slice 0..15, higher urgency leaves strictly less remaining inventory %
        for idx in 0..15 {
            assert!(
                rep_high.slices[idx].remaining_inventory_pct
                    < rep_mid.slices[idx].remaining_inventory_pct,
                "slice {idx}: high={} should be < mid={}",
                rep_high.slices[idx].remaining_inventory_pct,
                rep_mid.slices[idx].remaining_inventory_pct
            );
            assert!(
                rep_mid.slices[idx].remaining_inventory_pct
                    < rep_low.slices[idx].remaining_inventory_pct,
                "slice {idx}: mid={} should be < low={}",
                rep_mid.slices[idx].remaining_inventory_pct,
                rep_low.slices[idx].remaining_inventory_pct
            );
        }

        // All schedules finish with 0% remaining inventory and identical total parent quantity
        assert!(rep_low.slices[15].remaining_inventory_pct.abs() < 1e-9);
        assert!(rep_mid.slices[15].remaining_inventory_pct.abs() < 1e-9);
        assert!(rep_high.slices[15].remaining_inventory_pct.abs() < 1e-9);
        assert!((rep_high.total_qty - rep_low.total_qty).abs() < 1e-6);
    }

    #[test]
    fn sor_multi_venue_allocations_sum_to_100_for_crypto_and_equities() {
        let crypto_candles = generate_synthetic_candles(80, 96_500.0, 60);
        for sym in ["BINANCE:BTCUSDT", "ETH-PERP", "SOLUSD", "DOGEUSDT"] {
            let crypto_req = ExecAlgoRequest {
                symbol: sym.to_string(),
                algo: ExecAlgoKind::Vwap,
                target_notional_usd: 500_000.0,
                horizon_slices: 16,
                ..Default::default()
            };
            let crypto_rep = simulate_execution_plan(sym, &crypto_candles, &crypto_req).unwrap();

            assert_eq!(crypto_rep.sor_venues.len(), 5);
            let crypto_names: Vec<&str> = crypto_rep
                .sor_venues
                .iter()
                .map(|v| v.venue.as_str())
                .collect();
            for expected in ["Binance", "Bybit v5", "Coinbase", "Hyperliquid L1", "OKX"] {
                assert!(
                    crypto_names.contains(&expected),
                    "missing crypto venue {expected}"
                );
            }

            let crypto_share_sum: f64 = crypto_rep.sor_venues.iter().map(|v| v.share_pct).sum();
            let crypto_notional_sum: f64 = crypto_rep
                .sor_venues
                .iter()
                .map(|v| v.routed_notional_usd)
                .sum();
            assert!((crypto_share_sum - 100.0).abs() < 1e-6);
            assert!((crypto_notional_sum - crypto_rep.total_notional_usd).abs() < 1e-4);

            for v in &crypto_rep.sor_venues {
                assert!(v.best_ask > v.best_bid);
                assert!((-0.2..=1.5).contains(&v.maker_fee_bps));
                assert!((3.5..=6.0).contains(&v.taker_fee_bps));
                assert!(v.routed_notional_usd > 0.0);
            }

            // SOR prefers low-fee/maker-rebate Binance over high-fee Coinbase
            let binance_share = crypto_rep
                .sor_venues
                .iter()
                .find(|v| v.venue == "Binance")
                .unwrap()
                .share_pct;
            let coinbase_share = crypto_rep
                .sor_venues
                .iter()
                .find(|v| v.venue == "Coinbase")
                .unwrap()
                .share_pct;
            assert!(binance_share > coinbase_share);
        }

        // US Equities check
        let eq_candles = generate_synthetic_candles(80, 140.0, 60);
        let eq_req = ExecAlgoRequest {
            symbol: "NASDAQ:NVDA".to_string(),
            algo: ExecAlgoKind::Twap,
            target_notional_usd: 250_000.0,
            horizon_slices: 16,
            ..Default::default()
        };
        let eq_rep = simulate_execution_plan("NASDAQ:NVDA", &eq_candles, &eq_req).unwrap();

        assert_eq!(eq_rep.sor_venues.len(), 4);
        let eq_names: Vec<&str> = eq_rep.sor_venues.iter().map(|v| v.venue.as_str()).collect();
        for expected in ["NASDAQ", "NYSE Arca", "Cboe BZX", "IEX"] {
            assert!(
                eq_names.contains(&expected),
                "missing equity venue {expected}"
            );
        }

        let eq_share_sum: f64 = eq_rep.sor_venues.iter().map(|v| v.share_pct).sum();
        let eq_notional_sum: f64 = eq_rep
            .sor_venues
            .iter()
            .map(|v| v.routed_notional_usd)
            .sum();
        assert!((eq_share_sum - 100.0).abs() < 1e-6);
        assert!((eq_notional_sum - eq_rep.total_notional_usd).abs() < 1e-4);
    }

    #[test]
    fn buy_and_sell_tca_attribution_invariants_hold() {
        let candles = generate_synthetic_candles(100, 520.0, 60);

        for side in [ExecSide::Buy, ExecSide::Sell] {
            let req = ExecAlgoRequest {
                symbol: "NASDAQ:SPY".to_string(),
                algo: ExecAlgoKind::AlmgrenChriss,
                side,
                target_notional_usd: 350_000.0,
                horizon_slices: 16,
                urgency: 1.4,
                max_pov_pct: 12.0,
            };

            let rep = simulate_execution_plan("NASDAQ:SPY", &candles, &req).unwrap();
            let tca = &rep.tca;

            let expected_is_bps = match side {
                ExecSide::Buy => {
                    ((tca.avg_fill_price - tca.arrival_mid_price) / tca.arrival_mid_price)
                        * 10_000.0
                }
                ExecSide::Sell => {
                    ((tca.arrival_mid_price - tca.avg_fill_price) / tca.arrival_mid_price)
                        * 10_000.0
                }
            };
            assert!(
                (tca.implementation_shortfall_bps - expected_is_bps).abs() < 1e-8,
                "IS bps mismatch for {side:?}"
            );

            let expected_is_usd = match side {
                ExecSide::Buy => (tca.avg_fill_price - tca.arrival_mid_price) * rep.total_qty,
                ExecSide::Sell => (tca.arrival_mid_price - tca.avg_fill_price) * rep.total_qty,
            };
            assert!((tca.implementation_shortfall_usd - expected_is_usd).abs() < 1e-6);

            let expected_vwap_bps = match side {
                ExecSide::Buy => {
                    ((tca.avg_fill_price - tca.interval_vwap_price) / tca.interval_vwap_price)
                        * 10_000.0
                }
                ExecSide::Sell => {
                    ((tca.interval_vwap_price - tca.avg_fill_price) / tca.interval_vwap_price)
                        * 10_000.0
                }
            };
            assert!((tca.vwap_slippage_bps - expected_vwap_bps).abs() < 1e-8);

            // Exact Perold price-component decomposition identity:
            // IS_bps = timing_delay_bps + market_impact_bps - spread_capture_bps
            let decomposed_is_bps =
                tca.timing_delay_bps + tca.market_impact_bps - tca.spread_capture_bps;
            assert!(
                (tca.implementation_shortfall_bps - decomposed_is_bps).abs() < 1e-6,
                "Perold decomposition mismatch: {} vs {}",
                tca.implementation_shortfall_bps,
                decomposed_is_bps
            );

            assert!(tca.market_impact_bps >= 0.0);
            assert!((0.0..=100.0).contains(&tca.maker_fill_ratio_pct));
            assert!(tca.toxicity_cancels_avoided > 0);
        }

        // Verify Buy vs Sell directional slippage sign on flat candles under aggressive taker urgency
        let flat = make_flat_candles(32, 200.0, 500.0);
        let buy_agg = simulate_execution_plan(
            "ETHUSDT",
            &flat,
            &ExecAlgoRequest {
                side: ExecSide::Buy,
                urgency: 4.5,
                ..Default::default()
            },
        )
        .unwrap();
        let sell_agg = simulate_execution_plan(
            "ETHUSDT",
            &flat,
            &ExecAlgoRequest {
                side: ExecSide::Sell,
                urgency: 4.5,
                ..Default::default()
            },
        )
        .unwrap();

        // Aggressive taker Buy fills ABOVE arrival mid, aggressive taker Sell fills BELOW arrival mid,
        // and both report positive implementation shortfall cost!
        assert!(buy_agg.tca.avg_fill_price > buy_agg.tca.arrival_mid_price);
        assert!(sell_agg.tca.avg_fill_price < sell_agg.tca.arrival_mid_price);
        assert!(buy_agg.tca.implementation_shortfall_bps > 0.0);
        assert!(sell_agg.tca.implementation_shortfall_bps > 0.0);
    }

    #[test]
    fn ofi_toxicity_guard_triggers_repeg_and_routes_toxic_equity_slices_to_iex_dlimit() {
        // Construct 4 slices: slice 0 & 2 calm balanced bars; slice 1 & 3 strong toxic sell sweeps
        let candles = vec![
            Candle {
                timestamp_ns: 1_760_000_000_000_000_000,
                open: Price::from_f64(100.0),
                high: Price::from_f64(100.05),
                low: Price::from_f64(99.95),
                close: Price::from_f64(100.0),
                volume: Quantity::from_f64(50_000.0),
            },
            Candle {
                timestamp_ns: 1_760_000_060_000_000_000,
                open: Price::from_f64(100.0),
                high: Price::from_f64(100.02),
                low: Price::from_f64(98.50),
                close: Price::from_f64(98.52),
                volume: Quantity::from_f64(50_000.0),
            },
            Candle {
                timestamp_ns: 1_760_000_120_000_000_000,
                open: Price::from_f64(98.52),
                high: Price::from_f64(98.57),
                low: Price::from_f64(98.47),
                close: Price::from_f64(98.52),
                volume: Quantity::from_f64(50_000.0),
            },
            Candle {
                timestamp_ns: 1_760_000_180_000_000_000,
                open: Price::from_f64(98.52),
                high: Price::from_f64(98.55),
                low: Price::from_f64(97.10),
                close: Price::from_f64(97.12),
                volume: Quantity::from_f64(50_000.0),
            },
        ];

        let rep = simulate_execution_plan(
            "NASDAQ:AAPL",
            &candles,
            &ExecAlgoRequest {
                algo: ExecAlgoKind::Twap,
                side: ExecSide::Buy,
                target_notional_usd: 100_000.0,
                horizon_slices: 4,
                urgency: 1.0,
                ..Default::default()
            },
        )
        .unwrap();

        assert!(!rep.slices[0].ofi_toxicity_repeg);
        assert!(rep.slices[0].is_maker);
        assert!(rep.slices[1].ofi_toxicity_repeg);
        assert!(!rep.slices[1].is_maker);
        assert_eq!(rep.slices[1].venue, "IEX");
        assert!(rep.slices[3].ofi_toxicity_repeg);
        assert_eq!(rep.slices[3].venue, "IEX");
        assert_eq!(rep.tca.toxicity_cancels_avoided, 2);
    }

    #[test]
    fn pov_caps_slice_participation_and_iceberg_reduces_market_impact() {
        let candles = make_flat_candles(20, 100.0, 150.0);
        let pov_req = ExecAlgoRequest {
            algo: ExecAlgoKind::Pov,
            target_notional_usd: 250_000.0,
            horizon_slices: 16,
            max_pov_pct: 10.0,
            ..Default::default()
        };
        let pov_rep = simulate_execution_plan("SOLUSDT", &candles, &pov_req).unwrap();
        for slice in &pov_rep.slices {
            // 10% of 150.0 bar volume = 15.0 max units per bar
            assert!(
                slice.filled_qty <= 15.0 + 1e-6,
                "POV cap breached: {}",
                slice.filled_qty
            );
        }

        // Iceberg 15% visible peak should exhibit strictly lower temporary market impact than lit TWAP
        let rich_candles = make_flat_candles(24, 100.0, 5_000.0);
        let twap_rep = simulate_execution_plan(
            "NASDAQ:NVDA",
            &rich_candles,
            &ExecAlgoRequest {
                algo: ExecAlgoKind::Twap,
                target_notional_usd: 300_000.0,
                horizon_slices: 16,
                ..Default::default()
            },
        )
        .unwrap();
        let iceberg_rep = simulate_execution_plan(
            "NASDAQ:NVDA",
            &rich_candles,
            &ExecAlgoRequest {
                algo: ExecAlgoKind::Iceberg,
                target_notional_usd: 300_000.0,
                horizon_slices: 16,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(iceberg_rep.tca.market_impact_bps < twap_rep.tca.market_impact_bps);
    }

    #[test]
    fn vwap_ucurve_weights_open_and_close_above_midday_on_uniform_volume_bars() {
        let flat_vol = make_flat_candles(20, 150.0, 2_000.0);
        let vwap_rep = simulate_execution_plan(
            "NASDAQ:NVDA",
            &flat_vol,
            &ExecAlgoRequest {
                algo: ExecAlgoKind::Vwap,
                horizon_slices: 16,
                ..Default::default()
            },
        )
        .unwrap();
        let open_qty = vwap_rep.slices[0].filled_qty;
        let midday_qty = vwap_rep.slices[8].filled_qty;
        let close_qty = vwap_rep.slices[15].filled_qty;
        assert!(open_qty > midday_qty);
        assert!(close_qty > midday_qty);
    }

    #[test]
    fn handles_short_candle_series_across_all_algos_and_rejects_invalid_inputs() {
        let short_candles = make_flat_candles(3, 100.0, 1_000.0);
        for algo in [
            ExecAlgoKind::Twap,
            ExecAlgoKind::Vwap,
            ExecAlgoKind::Pov,
            ExecAlgoKind::Iceberg,
            ExecAlgoKind::AlmgrenChriss,
        ] {
            let rep = simulate_execution_plan(
                "BTCUSDT",
                &short_candles,
                &ExecAlgoRequest {
                    algo,
                    horizon_slices: 12,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(rep.slices.len(), 12);
            assert!(rep.tca.avg_fill_price.is_finite());
            assert!(rep.tca.implementation_shortfall_bps.is_finite());
        }

        assert!(simulate_execution_plan("NASDAQ:NVDA", &[], &ExecAlgoRequest::default()).is_err());
        assert!(simulate_execution_plan(
            "NASDAQ:NVDA",
            &short_candles,
            &ExecAlgoRequest {
                target_notional_usd: -10.0,
                ..Default::default()
            }
        )
        .is_err());
        assert!(simulate_execution_plan(
            "NASDAQ:NVDA",
            &short_candles,
            &ExecAlgoRequest {
                horizon_slices: 0,
                ..Default::default()
            }
        )
        .is_err());
    }
}
