// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Multi-Leg Options Strategy Builder, Payoff & Breakeven Solver, Probability of Profit (`PoP %`),
//! Portfolio 1st–3rd Order Greeks Aggregation & `Spot × IV` 2D Stress Matrix.

use crate::pricing::{
    norm_cdf, price_option_full, ExerciseStyle, OptionContractInput, OptionGreeks, OptionKind,
};
use crate::surface::VolSurfaceReport;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionLegSpec {
    pub kind: OptionKind,
    #[serde(default)]
    pub style: ExerciseStyle,
    /// Signed contract count (`+1` = Long 1 contract, `-1` = Short 1 contract; 100x multiplier for equities, 1x for crypto)
    pub quantity: f64,
    pub strike: f64,
    pub dte_days: u32,
    /// Optional explicit annualized IV (`%`). If `None`, interpolated directly from the 3D `SVI`/`SABR` surface!
    #[serde(default)]
    pub iv_pct_override: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiLegRequest {
    pub symbol: String,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub legs: Vec<OptionLegSpec>,
    #[serde(default)]
    pub underlying_shares: f64,
    #[serde(default = "default_contract_multiplier")]
    pub contract_multiplier: f64,
    #[serde(default = "default_rate")]
    pub risk_free_rate: f64,
    #[serde(default)]
    pub div_yield: f64,
}

fn default_contract_multiplier() -> f64 {
    100.0
}

fn default_rate() -> f64 {
    0.045
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegValuationDto {
    pub label: String,
    pub kind: OptionKind,
    pub quantity: f64,
    pub strike: f64,
    pub dte_days: u32,
    pub iv_pct: f64,
    pub unit_price: f64,
    pub leg_cost_usd: f64,
    pub greeks: OptionGreeks,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiLegPayoffCurvePoint {
    pub spot: f64,
    pub move_pct: f64,
    pub pnl_at_expiry: f64,
    pub pnl_t0_now: f64,
    pub pnl_mid_decay: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StressMatrixRow {
    pub iv_shock_pct: f64,
    /// PnL across spot shocks `[-15%, -10%, -5%, 0%, +5%, +10%, +15%]`
    pub spot_shocks_pct: Vec<f64>,
    pub pnl_cells: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiLegReport {
    pub strategy_name: String,
    pub spot: f64,
    pub contract_multiplier: f64,
    /// Positive = Net Debit Paid, Negative = Net Credit Received
    pub net_debit_usd: f64,
    pub max_profit_usd: f64,
    pub max_profit_unbounded: bool,
    pub max_loss_usd: f64,
    pub breakevens: Vec<f64>,
    pub probability_of_profit_pct: f64,
    pub net_greeks: OptionGreeks,
    pub legs: Vec<LegValuationDto>,
    pub curve: Vec<MultiLegPayoffCurvePoint>,
    pub stress_matrix: Vec<StressMatrixRow>,
}

fn round_nice_strike(px: f64) -> f64 {
    let step = if px >= 5000.0 {
        500.0
    } else if px >= 500.0 {
        10.0
    } else if px >= 100.0 {
        2.5
    } else if px >= 20.0 {
        1.0
    } else {
        0.5
    };
    ((px / step).round() * step).max(step)
}

/// Builds institutional preset multi-leg structures anchored to live underlying spot.
pub fn build_preset_strategy(
    preset: &str,
    spot: f64,
    is_crypto: bool,
) -> (String, Vec<OptionLegSpec>, f64) {
    let style = if is_crypto {
        ExerciseStyle::European
    } else {
        ExerciseStyle::American
    };
    let k_atm = round_nice_strike(spot);
    let k_dn1 = round_nice_strike(spot * 0.95);
    let k_dn2 = round_nice_strike(spot * 0.90);
    let k_up1 = round_nice_strike(spot * 1.05);
    let k_up2 = round_nice_strike(spot * 1.10);

    match preset {
        "iron_condor" => (
            "Short Iron Condor (30D Neutral Harvest)".to_string(),
            vec![
                OptionLegSpec {
                    kind: OptionKind::Put,
                    style,
                    quantity: 1.0,
                    strike: k_dn2,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Put,
                    style,
                    quantity: -1.0,
                    strike: k_dn1,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: -1.0,
                    strike: k_up1,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: 1.0,
                    strike: k_up2,
                    dte_days: 30,
                    iv_pct_override: None,
                },
            ],
            0.0,
        ),
        "broken_wing_butterfly" => (
            "Put Broken-Wing Butterfly (Zero-Cost Skew Harvest)".to_string(),
            vec![
                OptionLegSpec {
                    kind: OptionKind::Put,
                    style,
                    quantity: 1.0,
                    strike: k_atm,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Put,
                    style,
                    quantity: -2.0,
                    strike: k_dn1,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Put,
                    style,
                    quantity: 1.0,
                    strike: round_nice_strike(spot * 0.88),
                    dte_days: 30,
                    iv_pct_override: None,
                },
            ],
            0.0,
        ),
        "long_straddle" => (
            "Long ATM Straddle (Catalyst Volatility Breakout)".to_string(),
            vec![
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: 1.0,
                    strike: k_atm,
                    dte_days: 14,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Put,
                    style,
                    quantity: 1.0,
                    strike: k_atm,
                    dte_days: 14,
                    iv_pct_override: None,
                },
            ],
            0.0,
        ),
        "bull_call_spread" => (
            "Bull Call Vertical Spread (Defined-Risk Directional)".to_string(),
            vec![
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: 1.0,
                    strike: k_atm,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: -1.0,
                    strike: k_up2,
                    dte_days: 30,
                    iv_pct_override: None,
                },
            ],
            0.0,
        ),
        "calendar_spread" => (
            "ATM Call Calendar Spread (Front-End Theta / Vega Term Play)".to_string(),
            vec![
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: -1.0,
                    strike: k_atm,
                    dte_days: 14,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: 1.0,
                    strike: k_atm,
                    dte_days: 60,
                    iv_pct_override: None,
                },
            ],
            0.0,
        ),
        "gamma_scalp_0dte" => (
            "Delta-Neutral Long Gamma Scalp (7D Calls + Short Delta Hedge)".to_string(),
            vec![OptionLegSpec {
                kind: OptionKind::Call,
                style,
                quantity: 2.0,
                strike: k_atm,
                dte_days: 7,
                iv_pct_override: None,
            }],
            if is_crypto { -1.0 } else { -100.0 },
        ),
        _ => (
            "Short Iron Condor (30D Neutral Harvest)".to_string(),
            vec![
                OptionLegSpec {
                    kind: OptionKind::Put,
                    style,
                    quantity: 1.0,
                    strike: k_dn2,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Put,
                    style,
                    quantity: -1.0,
                    strike: k_dn1,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: -1.0,
                    strike: k_up1,
                    dte_days: 30,
                    iv_pct_override: None,
                },
                OptionLegSpec {
                    kind: OptionKind::Call,
                    style,
                    quantity: 1.0,
                    strike: k_up2,
                    dte_days: 30,
                    iv_pct_override: None,
                },
            ],
            0.0,
        ),
    }
}

fn interpolate_surface_iv(surface: &VolSurfaceReport, strike: f64, dte_days: u32) -> f64 {
    let mn = (strike / surface.spot.max(1e-8)).clamp(0.80, 1.20);
    let mut best_dist = f64::INFINITY;
    let mut best_iv = surface.atm_iv_30d_pct;
    for node in &surface.nodes {
        let d_mn = (node.moneyness - mn).abs() * 4.0;
        let d_t = ((node.dte_days as f64).ln() - (dte_days.max(1) as f64).ln()).abs();
        let dist = d_mn + d_t;
        if dist < best_dist {
            best_dist = dist;
            best_iv = node.blended_iv_pct;
        }
    }
    (best_iv / 100.0).clamp(0.05, 3.0)
}

/// Evaluates any multi-leg option + underlying delta structure against the calibrated 3D `SVI`/`SABR` surface.
pub fn evaluate_multileg_strategy(
    req: &MultiLegRequest,
    surface: &VolSurfaceReport,
) -> MultiLegReport {
    let is_crypto =
        req.symbol.contains("USDT") || req.symbol.contains("BTC") || req.symbol.contains("ETH");
    let mult = if is_crypto && (req.contract_multiplier - 100.0).abs() < 1e-6 {
        1.0
    } else {
        req.contract_multiplier.max(1.0)
    };

    let (strategy_name, legs_spec, auto_shares) = if !req.legs.is_empty() {
        (
            req.preset
                .clone()
                .unwrap_or_else(|| "Custom Multi-Leg Structure".to_string()),
            req.legs.clone(),
            req.underlying_shares,
        )
    } else {
        let p = req.preset.as_deref().unwrap_or("iron_condor");
        build_preset_strategy(p, surface.spot, is_crypto)
    };
    let shares = if req.underlying_shares.abs() > 1e-9 {
        req.underlying_shares
    } else {
        auto_shares
    };

    let min_dte = legs_spec
        .iter()
        .map(|l| l.dte_days.max(1))
        .min()
        .unwrap_or(30);
    let horizon_yr = (min_dte as f64) / 365.0;

    let mut net_debit = 0.0f64;
    let mut net_greeks = OptionGreeks {
        delta: shares,
        ..Default::default()
    };
    let mut leg_dtos = Vec::with_capacity(legs_spec.len());
    let mut resolved_ivs = Vec::with_capacity(legs_spec.len());

    for leg in &legs_spec {
        let iv = leg
            .iv_pct_override
            .map(|v| (v / 100.0).clamp(0.02, 4.0))
            .unwrap_or_else(|| interpolate_surface_iv(surface, leg.strike, leg.dte_days));
        resolved_ivs.push(iv);

        let val = price_option_full(&OptionContractInput {
            spot: surface.spot,
            strike: leg.strike,
            time_years: (leg.dte_days.max(1) as f64) / 365.0,
            vol: iv,
            rate: req.risk_free_rate,
            div_yield: req.div_yield,
            kind: leg.kind,
            style: leg.style,
        });

        let scale = leg.quantity * mult;
        let cost = val.price * scale;
        net_debit += cost;
        let scaled_g = val.greeks.scale(scale);
        net_greeks.add_assign(&scaled_g);

        leg_dtos.push(LegValuationDto {
            label: format!(
                "{}{} {} {:.2} ({}D)",
                if leg.quantity >= 0.0 { "+" } else { "" },
                leg.quantity,
                match leg.kind {
                    OptionKind::Call => "CALL",
                    OptionKind::Put => "PUT",
                },
                leg.strike,
                leg.dte_days
            ),
            kind: leg.kind,
            quantity: leg.quantity,
            strike: leg.strike,
            dte_days: leg.dte_days,
            iv_pct: iv * 100.0,
            unit_price: val.price,
            leg_cost_usd: cost,
            greeks: scaled_g,
        });
    }

    // Evaluate payoff across 81 spot grid points (-24% .. +24%)
    let eval_structure_at = |spot_grid: f64, elapsed_yr: f64, iv_shift: f64| -> f64 {
        let mut val_sum = shares * (spot_grid - surface.spot);
        for (idx, leg) in legs_spec.iter().enumerate() {
            let leg_t = ((leg.dte_days.max(1) as f64) / 365.0 - elapsed_yr).max(0.0);
            let leg_iv = (resolved_ivs[idx] + iv_shift).clamp(0.02, 4.0);
            let v = price_option_full(&OptionContractInput {
                spot: spot_grid,
                strike: leg.strike,
                time_years: leg_t,
                vol: leg_iv,
                rate: req.risk_free_rate,
                div_yield: req.div_yield,
                kind: leg.kind,
                style: leg.style,
            });
            val_sum += v.price * leg.quantity * mult;
        }
        val_sum - net_debit
    };

    let mut curve = Vec::with_capacity(81);
    let mut max_profit = f64::NEG_INFINITY;
    let mut max_loss = f64::INFINITY;

    for i in 0..=80 {
        let pct = -0.24 + (i as f64) * (0.48 / 80.0);
        let sp = (surface.spot * (1.0 + pct)).max(0.01);
        let pnl_exp = eval_structure_at(sp, horizon_yr, 0.0);
        let pnl_t0 = eval_structure_at(sp, 0.0, 0.0);
        let pnl_mid = eval_structure_at(sp, horizon_yr * 0.5, 0.0);
        max_profit = max_profit.max(pnl_exp);
        max_loss = max_loss.min(pnl_exp);
        curve.push(MultiLegPayoffCurvePoint {
            spot: sp,
            move_pct: pct * 100.0,
            pnl_at_expiry: pnl_exp,
            pnl_t0_now: pnl_t0,
            pnl_mid_decay: pnl_mid,
        });
    }

    // Check high-upside unboundedness (net positive call delta + share delta at +300% spot)
    let far_up = eval_structure_at(surface.spot * 3.0, horizon_yr, 0.0);
    let max_profit_unbounded = far_up > max_profit * 2.2 && far_up > surface.spot * mult * 0.5;

    // Linearly interpolate breakeven crossings along expiry curve
    let mut breakevens = Vec::new();
    for w in curve.windows(2) {
        let y0 = w[0].pnl_at_expiry;
        let y1 = w[1].pnl_at_expiry;
        if (y0 <= 0.0 && y1 > 0.0) || (y0 >= 0.0 && y1 < 0.0) {
            let frac = (-y0) / (y1 - y0);
            let be = w[0].spot + frac * (w[1].spot - w[0].spot);
            breakevens.push(be);
        }
    }

    // Lognormal risk-neutral Probability of Profit (PoP %) integrated across 120 Gauss-quantile nodes
    let atm_vol = (surface.atm_iv_30d_pct / 100.0).max(0.08);
    let mu_ln = (req.risk_free_rate - req.div_yield - 0.5 * atm_vol * atm_vol) * horizon_yr;
    let sig_ln = atm_vol * horizon_yr.sqrt();
    let mut pop_prob = 0.0f64;
    let steps = 120usize;
    for j in 0..steps {
        let z0 = -3.6 + (j as f64) * (7.2 / steps as f64);
        let z1 = z0 + (7.2 / steps as f64);
        let z_mid = 0.5 * (z0 + z1);
        let sp_node = surface.spot * (mu_ln + sig_ln * z_mid).exp();
        if eval_structure_at(sp_node, horizon_yr, 0.0) > 0.0 {
            pop_prob += norm_cdf(z1) - norm_cdf(z0);
        }
    }

    // 5 x 7 Spot x IV Instantaneous (T+1D) Scenario Stress Matrix
    let spot_shocks = vec![-15.0, -10.0, -5.0, 0.0, 5.0, 10.0, 15.0];
    let iv_shocks = [-10.0, -5.0, 0.0, 5.0, 10.0];
    let one_day_yr = (1.0f64 / 365.0).min(horizon_yr * 0.5);
    let mut stress_matrix = Vec::with_capacity(iv_shocks.len());

    for &iv_s in &iv_shocks {
        let cells: Vec<f64> = spot_shocks
            .iter()
            .map(|&sp_s| {
                let sp = (surface.spot * (1.0 + sp_s / 100.0)).max(0.01);
                eval_structure_at(sp, one_day_yr, iv_s / 100.0)
            })
            .collect();
        stress_matrix.push(StressMatrixRow {
            iv_shock_pct: iv_s,
            spot_shocks_pct: spot_shocks.clone(),
            pnl_cells: cells,
        });
    }

    MultiLegReport {
        strategy_name,
        spot: surface.spot,
        contract_multiplier: mult,
        net_debit_usd: net_debit,
        max_profit_usd: max_profit,
        max_profit_unbounded,
        max_loss_usd: max_loss,
        breakevens,
        probability_of_profit_pct: (pop_prob * 100.0).clamp(0.5, 99.5),
        net_greeks,
        legs: leg_dtos,
        curve,
        stress_matrix,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::calibrate_vol_surface;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn iron_condor_and_straddle_compute_valid_payoffs_breakevens_and_stress_matrix() {
        let candles = generate_synthetic_candles(180, 140.0, 900);
        let surf = calibrate_vol_surface("NASDAQ:NVDA", &candles, 252.0 * 26.0);

        let ic = evaluate_multileg_strategy(
            &MultiLegRequest {
                symbol: "NASDAQ:NVDA".into(),
                preset: Some("iron_condor".into()),
                legs: Vec::new(),
                underlying_shares: 0.0,
                contract_multiplier: 100.0,
                risk_free_rate: 0.045,
                div_yield: 0.0,
            },
            &surf,
        );
        // Short Iron Condor receives net credit (net_debit_usd < 0), positive theta, 2 breakevens
        assert!(
            ic.net_debit_usd < 0.0,
            "expected net credit on short iron condor"
        );
        assert_eq!(ic.breakevens.len(), 2);
        assert!(ic.net_greeks.theta_per_day > 0.0);
        assert_eq!(ic.stress_matrix.len(), 5);
        assert_eq!(ic.stress_matrix[0].pnl_cells.len(), 7);

        let straddle = evaluate_multileg_strategy(
            &MultiLegRequest {
                symbol: "NASDAQ:NVDA".into(),
                preset: Some("long_straddle".into()),
                legs: Vec::new(),
                underlying_shares: 0.0,
                contract_multiplier: 100.0,
                risk_free_rate: 0.045,
                div_yield: 0.0,
            },
            &surf,
        );
        assert!(straddle.net_debit_usd > 0.0);
        assert!(straddle.net_greeks.gamma > 0.0 && straddle.net_greeks.vega_per_1pct > 0.0);
    }
}
