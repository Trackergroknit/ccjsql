// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Multi-venue Smart Order Router (`SOR`) routing child slices across fragmented Crypto
//! (`Binance`, `Bybit v5`, `Coinbase`, `Hyperliquid L1`, `OKX`) and US Equities/ETF
//! (`NASDAQ`, `NYSE Arca`, `Cboe BZX`, `IEX` D-Limit) order books using fee-, rebate-,
//! spread-, and depth-impact-adjusted net effective prices.

use crate::slicers::SliceMicrostructure;
use crate::{ExecAlgoKind, ExecSide, VenueAllocationDto};

/// Static institutional venue fee & microstructure profile.
#[derive(Debug, Clone, Copy)]
struct VenueProfile {
    name: &'static str,
    maker_fee_bps: f64,
    taker_fee_bps: f64,
    base_half_spread_bps: f64,
    liquidity_weight: f64,
    has_dlimit_protection: bool,
}

const CRYPTO_VENUES: [VenueProfile; 5] = [
    VenueProfile {
        name: "Binance",
        maker_fee_bps: -0.2,
        taker_fee_bps: 3.8,
        base_half_spread_bps: 1.35,
        liquidity_weight: 0.34,
        has_dlimit_protection: false,
    },
    VenueProfile {
        name: "Bybit v5",
        maker_fee_bps: -0.2,
        taker_fee_bps: 4.2,
        base_half_spread_bps: 1.50,
        liquidity_weight: 0.22,
        has_dlimit_protection: false,
    },
    VenueProfile {
        name: "Coinbase",
        maker_fee_bps: 1.5,
        taker_fee_bps: 6.0,
        base_half_spread_bps: 1.25,
        liquidity_weight: 0.14,
        has_dlimit_protection: false,
    },
    VenueProfile {
        name: "Hyperliquid L1",
        maker_fee_bps: -0.2,
        taker_fee_bps: 3.5,
        base_half_spread_bps: 1.45,
        liquidity_weight: 0.16,
        has_dlimit_protection: false,
    },
    VenueProfile {
        name: "OKX",
        maker_fee_bps: 0.0,
        taker_fee_bps: 4.0,
        base_half_spread_bps: 1.48,
        liquidity_weight: 0.14,
        has_dlimit_protection: false,
    },
];

const EQUITY_VENUES: [VenueProfile; 4] = [
    VenueProfile {
        name: "NASDAQ",
        maker_fee_bps: -0.28,
        taker_fee_bps: 0.30,
        base_half_spread_bps: 1.05,
        liquidity_weight: 0.36,
        has_dlimit_protection: false,
    },
    VenueProfile {
        name: "NYSE Arca",
        maker_fee_bps: -0.25,
        taker_fee_bps: 0.29,
        base_half_spread_bps: 1.12,
        liquidity_weight: 0.26,
        has_dlimit_protection: false,
    },
    VenueProfile {
        name: "Cboe BZX",
        maker_fee_bps: -0.32,
        taker_fee_bps: 0.30,
        base_half_spread_bps: 1.18,
        liquidity_weight: 0.20,
        has_dlimit_protection: false,
    },
    VenueProfile {
        name: "IEX",
        maker_fee_bps: 0.0,
        taker_fee_bps: 0.09,
        base_half_spread_bps: 1.10,
        liquidity_weight: 0.18,
        has_dlimit_protection: true,
    },
];

/// Determines whether `symbol` belongs to crypto spot/perp books (`USDT`, `BTC`, `ETH`, `SOL`).
pub fn is_crypto_symbol(symbol: &str) -> bool {
    let upper = symbol.to_ascii_uppercase();
    upper.contains("USDT")
        || upper.contains("BTC")
        || upper.contains("ETH")
        || upper.contains("SOL")
}

/// Inputs required by the Smart Order Router to price and split a single child slice.
#[derive(Debug, Clone, Copy)]
pub struct SliceRoutingInput {
    pub slice_idx: usize,
    pub algo: ExecAlgoKind,
    pub side: ExecSide,
    pub arrival_mid: f64,
    pub bar_sigma: f64,
    pub filled_qty: f64,
    pub micro: SliceMicrostructure,
}

/// Per-slice SOR execution outcome with exact TCA component attributions.
#[derive(Debug, Clone)]
pub struct SliceRoutingOutcome {
    pub primary_venue: String,
    pub fill_price: f64,
    pub spread_capture_bps: f64,
    pub market_impact_bps: f64,
    pub net_fee_rebate_bps: f64,
}

#[derive(Debug, Clone)]
struct VenueAccumulator {
    profile: VenueProfile,
    quote_weight_sum: f64,
    weighted_bid_sum: f64,
    weighted_ask_sum: f64,
    routed_qty: f64,
    routed_notional_usd: f64,
    routed_effective_notional_usd: f64,
}

/// Stateful Smart Order Router accumulating venue-level allocations across all child slices.
pub struct SmartOrderRouter {
    venues: Vec<VenueAccumulator>,
    arrival_mid: f64,
    side: ExecSide,
}

impl SmartOrderRouter {
    /// Initializes multi-venue order books appropriate for `symbol` (Crypto vs US Equities/ETFs).
    pub fn new(symbol: &str, arrival_mid: f64, side: ExecSide) -> Self {
        let catalog: &[VenueProfile] = if is_crypto_symbol(symbol) {
            &CRYPTO_VENUES
        } else {
            &EQUITY_VENUES
        };

        let venues = catalog
            .iter()
            .copied()
            .map(|profile| VenueAccumulator {
                profile,
                quote_weight_sum: 0.0,
                weighted_bid_sum: 0.0,
                weighted_ask_sum: 0.0,
                routed_qty: 0.0,
                routed_notional_usd: 0.0,
                routed_effective_notional_usd: 0.0,
            })
            .collect();

        Self {
            venues,
            arrival_mid,
            side,
        }
    }

    /// Evaluates fee-adjusted net effective prices across all venues for a child slice,
    /// splits slice liquidity via inverse marginal-cost water-filling, and returns the
    /// slice fill price, winning primary venue, and exact microstructure TCA components.
    pub fn route_slice(&mut self, input: &SliceRoutingInput) -> SliceRoutingOutcome {
        let mid = input.micro.reference_mid.max(1e-8);
        let p0 = self.arrival_mid.max(1e-8);
        let vol_widening = 1.0 + 18.0 * input.bar_sigma;
        let toxicity_widening = if input.micro.ofi_toxicity_repeg {
            1.28
        } else {
            1.0
        };

        // Effective impact footprint: Iceberg hides 85% reserve so displayed market signaling is reduced.
        let impact_qty = if input.algo == ExecAlgoKind::Iceberg {
            0.45 * input.filled_qty
        } else {
            input.filled_qty
        };

        let num_venues = self.venues.len();
        let mut venue_bids = vec![0.0; num_venues];
        let mut venue_asks = vec![0.0; num_venues];
        let mut venue_print_prices = vec![0.0; num_venues];
        let mut venue_eff_prices = vec![0.0; num_venues];
        let mut venue_spread_capture_bps = vec![0.0; num_venues];
        let mut venue_impact_bps = vec![0.0; num_venues];
        let mut venue_fee_bps = vec![0.0; num_venues];
        let mut all_in_cost_bps = vec![0.0; num_venues];

        for (v_idx, acc) in self.venues.iter().enumerate() {
            let prof = acc.profile;

            // Deterministic cross-venue micro-basis dispersion (zero RNG, pure phase function)
            let phase = (input.slice_idx as f64 + 1.0) * 1.37 + (v_idx as f64 + 1.0) * 2.11;
            let mut basis_bps = 0.42 * phase.sin() + 0.18 * input.micro.ofi_score * phase.cos();

            // IEX D-Limit crumbling-quote protection steps away from toxic OFI sweeps,
            // saving ~1.35 bps of adverse selection and dampening toxic sweep impact.
            if prof.has_dlimit_protection && input.micro.ofi_toxicity_repeg {
                basis_bps += match input.side {
                    ExecSide::Buy => -1.35,
                    ExecSide::Sell => 1.35,
                };
            }

            let half_spread_bps =
                (prof.base_half_spread_bps * vol_widening * toxicity_widening).max(0.25);

            let venue_mid = (mid + p0 * (basis_bps / 10_000.0)).max(mid * 0.5);
            let half_spread_px = p0 * (half_spread_bps / 10_000.0);
            let best_bid = (venue_mid - half_spread_px).max(1e-8);
            let best_ask = (venue_mid + half_spread_px).max(best_bid + 1e-8);

            // Depth-normalized square-root temporary market impact across pro-rata venue depth
            let agg_participation = (impact_qty / input.micro.bar_volume.max(1e-6)).max(0.0);
            let depth_factor = 0.82 + 0.10 / prof.liquidity_weight.sqrt();
            let dlimit_dampener = if prof.has_dlimit_protection && input.micro.ofi_toxicity_repeg {
                0.65
            } else {
                1.0
            };
            let sq_impact_bps = (0.34
                * input.bar_sigma
                * 10_000.0
                * agg_participation.sqrt()
                * depth_factor
                * dlimit_dampener)
                .min(180.0);

            let fee_bps = if input.micro.is_maker {
                prof.maker_fee_bps
            } else {
                prof.taker_fee_bps
            };

            // Spread capture relative to consolidated slice mid `mid` (scaled by `p0` for exact IS bps linearity):
            // Positive = captured spread / improved vs consolidated mid; negative = paid spread.
            let spread_cap_bps = match (input.side, input.micro.is_maker) {
                (ExecSide::Buy, true) => half_spread_bps - basis_bps,
                (ExecSide::Buy, false) => -half_spread_bps - basis_bps,
                (ExecSide::Sell, true) => half_spread_bps + basis_bps,
                (ExecSide::Sell, false) => -half_spread_bps + basis_bps,
            };

            let raw_print = match input.side {
                ExecSide::Buy => {
                    (mid + p0 * ((sq_impact_bps - spread_cap_bps) / 10_000.0)).max(1e-8)
                }
                ExecSide::Sell => {
                    (mid - p0 * ((sq_impact_bps - spread_cap_bps) / 10_000.0)).max(1e-8)
                }
            };

            // Fee-adjusted net effective price:
            // For Buy, lower effective price is optimal; for Sell, higher effective price is optimal.
            let fee_rate = fee_bps / 10_000.0;
            let eff_price = match input.side {
                ExecSide::Buy => raw_print * (1.0 + fee_rate),
                ExecSide::Sell => raw_print * (1.0 - fee_rate),
            };

            // Signed fee-adjusted execution cost vs consolidated mid in bps (lower is always better)
            let total_cost_bps = sq_impact_bps - spread_cap_bps + fee_bps;

            venue_bids[v_idx] = best_bid;
            venue_asks[v_idx] = best_ask;
            venue_print_prices[v_idx] = raw_print;
            venue_eff_prices[v_idx] = eff_price;
            venue_spread_capture_bps[v_idx] = spread_cap_bps;
            venue_impact_bps[v_idx] = sq_impact_bps;
            venue_fee_bps[v_idx] = fee_bps;
            all_in_cost_bps[v_idx] = total_cost_bps;
        }

        // Choose primary venue offering strictly best fee-adjusted net effective price
        // and compute multi-venue liquidity split via depth-weighted Boltzmann water-filling.
        let min_cost = all_in_cost_bps
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);

        let temp_bps = if self.venues.len() == 5 { 1.35 } else { 0.45 };
        let mut raw_scores = Vec::with_capacity(num_venues);
        for (v_idx, acc) in self.venues.iter().enumerate() {
            let cost_excess = (all_in_cost_bps[v_idx] - min_cost).max(0.0);
            let score = acc.profile.liquidity_weight * (-cost_excess / temp_bps).exp();
            raw_scores.push(score);
        }
        let score_sum: f64 = raw_scores.iter().sum::<f64>().max(1e-12);
        let weights: Vec<f64> = raw_scores.iter().map(|s| *s / score_sum).collect();

        // Primary venue for ChildSliceFill is the venue offering best fee-adjusted effective price
        let primary_idx = match input.side {
            ExecSide::Buy => venue_eff_prices
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i)
                .unwrap_or(0),
            ExecSide::Sell => venue_eff_prices
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i)
                .unwrap_or(0),
        };

        let mut fill_price = 0.0;
        let mut spread_capture_bps = 0.0;
        let mut market_impact_bps = 0.0;
        let mut net_fee_rebate_bps = 0.0;

        let quote_w = input.filled_qty.max(1e-6);
        for (v_idx, acc) in self.venues.iter_mut().enumerate() {
            let w = weights[v_idx];
            let leg_qty = input.filled_qty * w;
            let leg_notional = leg_qty * venue_print_prices[v_idx];
            let leg_eff_notional = leg_qty * venue_eff_prices[v_idx];

            acc.quote_weight_sum += quote_w;
            acc.weighted_bid_sum += quote_w * venue_bids[v_idx];
            acc.weighted_ask_sum += quote_w * venue_asks[v_idx];
            acc.routed_qty += leg_qty;
            acc.routed_notional_usd += leg_notional;
            acc.routed_effective_notional_usd += leg_eff_notional;

            fill_price += w * venue_print_prices[v_idx];
            spread_capture_bps += w * venue_spread_capture_bps[v_idx];
            market_impact_bps += w * venue_impact_bps[v_idx];
            net_fee_rebate_bps += w * venue_fee_bps[v_idx];
        }

        SliceRoutingOutcome {
            primary_venue: self.venues[primary_idx].profile.name.to_string(),
            fill_price,
            spread_capture_bps,
            market_impact_bps,
            net_fee_rebate_bps,
        }
    }

    /// Finalizes venue-level allocation DTOs sorted by routed notional share descending,
    /// guaranteeing `share_pct` sums to `100.0%` when total notional is positive.
    pub fn finalize_allocations(self) -> Vec<VenueAllocationDto> {
        let total_notional: f64 = self.venues.iter().map(|v| v.routed_notional_usd).sum();
        let n = self.venues.len();

        let mut dtos: Vec<VenueAllocationDto> = self
            .venues
            .into_iter()
            .map(|acc| {
                let qw = acc.quote_weight_sum.max(1e-9);
                let best_bid = if acc.quote_weight_sum > 0.0 {
                    acc.weighted_bid_sum / qw
                } else {
                    self.arrival_mid * 0.9999
                };
                let best_ask = if acc.quote_weight_sum > 0.0 {
                    acc.weighted_ask_sum / qw
                } else {
                    self.arrival_mid * 1.0001
                };

                let effective_price = if acc.routed_qty > 1e-12 {
                    acc.routed_effective_notional_usd / acc.routed_qty
                } else {
                    match self.side {
                        ExecSide::Buy => best_ask * (1.0 + acc.profile.taker_fee_bps / 10_000.0),
                        ExecSide::Sell => best_bid * (1.0 - acc.profile.taker_fee_bps / 10_000.0),
                    }
                };

                let share_pct = if total_notional > 1e-12 {
                    (acc.routed_notional_usd / total_notional) * 100.0
                } else if n > 0 {
                    100.0 / n as f64
                } else {
                    0.0
                };

                VenueAllocationDto {
                    venue: acc.profile.name.to_string(),
                    best_bid,
                    best_ask,
                    maker_fee_bps: acc.profile.maker_fee_bps,
                    taker_fee_bps: acc.profile.taker_fee_bps,
                    routed_notional_usd: acc.routed_notional_usd,
                    share_pct,
                    effective_price,
                }
            })
            .collect();

        dtos.sort_by(|a, b| b.routed_notional_usd.total_cmp(&a.routed_notional_usd));

        // Exact residual normalization so sum(share_pct) == 100.0 without floating-point drift
        if !dtos.is_empty() {
            let sum_other: f64 = dtos[1..].iter().map(|d| d.share_pct).sum();
            dtos[0].share_pct = (100.0 - sum_other).max(0.0);
        }

        dtos
    }
}
