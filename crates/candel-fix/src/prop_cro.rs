// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Multi-Seat Prop-Desk Chief Risk Officer (`CRO`) Supervisor, Consolidated Mid Internal Pod
//! Crossing Engine, and Covariance-Diversified `99% Cornish-Fisher VaR` / `99% CVaR (ES)`.

use candel_core::Candle;

use crate::{fix44::FixOrderSide, CroMeshSummaryDto, InternalCrossMatchDto, PropPodRiskDto};

/// Standard normal `99%` one-sided quantile $\Phi^{-1}(0.99)$.
const Z_99: f64 = 2.326_347_874_040_840_8;

/// Standard normal `99%` Expected Shortfall multiplier $\phi(z_{0.99}) / 0.01$.
const ES_99_GAUSSIAN: f64 = 2.665_214_220_345_808;

/// Positive-definite `4x4` inter-pod strategy return correlation matrix across:
/// `[POD-ALPHA (StatArb), POD-SIGMA (Vol/Gamma), POD-DELTA (Micro/DOM), POD-MACRO (Rates/FX)]`.
const POD_CORRELATION_MATRIX: [[f64; 4]; 4] = [
    [1.00, 0.42, 0.55, 0.28],
    [0.42, 1.00, 0.35, 0.31],
    [0.55, 0.35, 1.00, 0.24],
    [0.28, 0.31, 0.24, 1.00],
];

/// Consolidated microstructure snapshot extracted from OHLCV `candles`.
#[derive(Debug, Clone, Copy)]
pub struct MarketMicroSnapshot {
    pub mid_price: f64,
    pub bid_price: f64,
    pub ask_price: f64,
    pub half_spread_usd: f64,
    pub daily_vol_pct: f64,
    pub skewness: f64,
    pub excess_kurtosis: f64,
}

/// Complete output of the CRO risk supervisor and internal dark-cross engine.
#[derive(Debug, Clone)]
pub struct CroEvaluationOutput {
    pub market: MarketMicroSnapshot,
    pub pods: Vec<PropPodRiskDto>,
    pub summary: CroMeshSummaryDto,
    pub total_crossed_qty: f64,
    pub external_residual_qty: f64,
}

struct PodTemplate {
    pod_id: &'static str,
    trader_handle: &'static str,
    signed_base_units: f64,
    crossable_fraction: f64,
    vol_beta: f64,
    drawdown_pct: f64,
    pnl_vol_mult: f64,
}

const POD_TEMPLATES: [PodTemplate; 4] = [
    PodTemplate {
        pod_id: "POD-ALPHA (StatArb)",
        trader_handle: "@alpha.statarb",
        signed_base_units: 620.0,
        crossable_fraction: 0.45,
        vol_beta: 1.00,
        drawdown_pct: 0.85,
        pnl_vol_mult: 0.62,
    },
    PodTemplate {
        pod_id: "POD-SIGMA (Vol/Gamma)",
        trader_handle: "@sigma.volgamma",
        signed_base_units: -250.0,
        crossable_fraction: 0.80,
        vol_beta: 1.18,
        drawdown_pct: 1.42,
        pnl_vol_mult: 0.44,
    },
    PodTemplate {
        pod_id: "POD-DELTA (Micro/DOM)",
        trader_handle: "@delta.microdom",
        signed_base_units: 240.0,
        crossable_fraction: 0.50,
        vol_beta: 0.94,
        drawdown_pct: 3.85, // Triggers "Throttled (0.50×)" (>= 3.0% soft CRO drawdown threshold)
        pnl_vol_mult: -0.78,
    },
    PodTemplate {
        pod_id: "POD-MACRO (Rates/FX)",
        trader_handle: "@macro.ratesfx",
        signed_base_units: -150.0,
        crossable_fraction: 0.80,
        vol_beta: 0.86,
        drawdown_pct: 1.95,
        pnl_vol_mult: -0.24,
    },
];

/// Classifies a pod's CRO risk-throttle multiplier tier from its intraday drawdown percentage.
pub fn classify_pod_throttle_status(drawdown_pct: f64) -> &'static str {
    if drawdown_pct >= 6.0 {
        "CRO Lockout"
    } else if drawdown_pct >= 3.0 {
        "Throttled (0.50×)"
    } else {
        "Active (1.00×)"
    }
}

#[inline]
fn throttle_crossing_multiplier(status: &str) -> f64 {
    match status {
        "CRO Lockout" => 0.0,
        "Throttled (0.50×)" => 0.50,
        _ => 1.0,
    }
}

/// Extracts consolidated Mid/Bid/Ask, horizon-scaled 1-day realized volatility, skewness, and
/// excess kurtosis from `candles`.
pub fn extract_market_micro_snapshot(candles: &[Candle]) -> Result<MarketMicroSnapshot, String> {
    let last = candles
        .last()
        .ok_or_else(|| "candles slice must contain at least one OHLCV bar".to_string())?;
    let mid_price = last.close.to_f64();
    if !mid_price.is_finite() || mid_price <= 0.0 {
        return Err("latest candle close price must be finite and strictly positive".to_string());
    }

    let window_start = candles.len().saturating_sub(256);
    let recent = &candles[window_start..];

    let mut returns = Vec::with_capacity(recent.len().saturating_sub(1));
    let mut range_bps_acc = 0.0;
    let mut range_count = 0usize;

    for bar in recent {
        let hi = bar.high.to_f64();
        let lo = bar.low.to_f64();
        let cl = bar.close.to_f64();
        if cl > 0.0 && hi >= lo {
            range_bps_acc += ((hi - lo) / cl) * 10_000.0;
            range_count += 1;
        }
    }

    for pair in recent.windows(2) {
        let p0 = pair[0].close.to_f64();
        let p1 = pair[1].close.to_f64();
        if p0 > 0.0 && p1 > 0.0 {
            returns.push((p1 / p0).ln());
        }
    }

    let (bar_vol, skewness, excess_kurtosis) = if returns.len() >= 3 {
        let n = returns.len() as f64;
        let mean = returns.iter().sum::<f64>() / n;
        let var = returns
            .iter()
            .map(|r| {
                let d = r - mean;
                d * d
            })
            .sum::<f64>()
            / (n - 1.0);
        let std_dev = var.sqrt().max(1e-4);

        let m3 = returns
            .iter()
            .map(|r| ((r - mean) / std_dev).powi(3))
            .sum::<f64>()
            / n;
        let m4 = returns
            .iter()
            .map(|r| ((r - mean) / std_dev).powi(4))
            .sum::<f64>()
            / n;

        (std_dev, m3.clamp(-1.5, 1.5), (m4 - 3.0).clamp(0.0, 6.0))
    } else {
        let fallback_vol = if range_count > 0 {
            ((range_bps_acc / range_count as f64) / 10_000.0 * 0.6).max(5e-4)
        } else {
            0.0025
        };
        (fallback_vol, -0.12, 0.85)
    };

    let bars_per_day = if recent.len() >= 2 {
        let dt_ns = (recent[recent.len() - 1].timestamp_ns - recent[0].timestamp_ns)
            / ((recent.len() - 1) as i64);
        let dt_secs = (dt_ns / 1_000_000_000).max(1) as f64;
        (86_400.0 / dt_secs).clamp(1.0, 1_440.0)
    } else {
        78.0
    };

    let daily_vol_pct = (bar_vol * bars_per_day.sqrt()).clamp(0.004, 0.18);
    let avg_range_bps = if range_count > 0 {
        range_bps_acc / (range_count as f64)
    } else {
        12.0
    };

    // Institutional consolidated top-of-book half-spread (bps of mid)
    let half_spread_bps = (1.5 + 0.035 * avg_range_bps + 85.0 * bar_vol).clamp(1.5, 22.0);
    let half_spread_usd = (mid_price * (half_spread_bps / 10_000.0)).max(mid_price * 1.5e-4);

    Ok(MarketMicroSnapshot {
        mid_price,
        bid_price: (mid_price - half_spread_usd).max(1e-6),
        ask_price: mid_price + half_spread_usd,
        half_spread_usd,
        daily_vol_pct,
        skewness,
        excess_kurtosis,
    })
}

/// Evaluates the 4-seat prop desk pods, executes consolidated-mid internal crossing against
/// opposite-inventory pods when `internal_crossing_enabled == true`, and computes exact firm-wide
/// Gross/Net exposure, `99% Cornish-Fisher VaR`, `99% CVaR (ES)`, and netting efficiency.
pub fn evaluate_prop_cro_and_cross(
    candles: &[Candle],
    sender_comp_id: &str,
    side: FixOrderSide,
    order_qty: f64,
    internal_crossing_enabled: bool,
) -> Result<CroEvaluationOutput, String> {
    if !order_qty.is_finite() || order_qty <= 0.0 {
        return Err("order_qty must be finite and strictly positive".to_string());
    }
    let market = extract_market_micro_snapshot(candles)?;

    // Cornish-Fisher 99% quantile expansion adjusting for skewness (S) and excess kurtosis (K):
    // z_CF = z + (z^2 - 1)/6 * S + (z^3 - 3z)/24 * K - (2z^3 - 5z)/36 * S^2
    let z = Z_99;
    let s = market.skewness;
    let k = market.excess_kurtosis;
    let z_cf = (z + ((z * z - 1.0) / 6.0) * s + ((z * z * z - 3.0 * z) / 24.0) * k
        - ((2.0 * z * z * z - 5.0 * z) / 36.0) * (s * s))
        .max(1.96);

    // Fat-tail Expected Shortfall (99% CVaR) quantile multiplier strictly exceeding z_CF
    let z_cvar = (z_cf * (ES_99_GAUSSIAN / Z_99) + 0.045 * k).max(z_cf * 1.14);

    let mut pods = Vec::with_capacity(POD_TEMPLATES.len());
    let mut signed_risk_dollars = [0.0f64; 4];

    for (idx, tmpl) in POD_TEMPLATES.iter().enumerate() {
        let net_position_qty = tmpl.signed_base_units;
        let signed_exposure_usd = net_position_qty * market.mid_price;
        let gross_exposure_usd = signed_exposure_usd.abs();
        let pod_daily_sigma_usd = gross_exposure_usd * market.daily_vol_pct * tmpl.vol_beta;
        let var_99_usd = pod_daily_sigma_usd * z_cf;
        let daily_pnl_usd = pod_daily_sigma_usd * tmpl.pnl_vol_mult;
        let throttle_status = classify_pod_throttle_status(tmpl.drawdown_pct).to_string();

        signed_risk_dollars[idx] = signed_exposure_usd * market.daily_vol_pct * tmpl.vol_beta;

        pods.push(PropPodRiskDto {
            pod_id: tmpl.pod_id.to_string(),
            trader_handle: tmpl.trader_handle.to_string(),
            net_position_qty,
            gross_exposure_usd,
            daily_pnl_usd,
            drawdown_pct: tmpl.drawdown_pct,
            var_99_usd,
            throttle_status,
        });
    }

    // Internal Pod Crossing Engine:
    // Match incoming order against pods holding opposite inventory to `side`
    // (negative inventory vs Buy, positive inventory vs Sell), respecting CRO throttle caps.
    let mut internal_crosses = Vec::new();
    let mut remaining_qty = order_qty;

    if internal_crossing_enabled {
        for (pod, tmpl) in pods.iter().zip(POD_TEMPLATES.iter()) {
            if remaining_qty <= 1e-9 {
                break;
            }
            let holds_opposite_inventory = match side {
                FixOrderSide::Buy => pod.net_position_qty < 0.0,
                FixOrderSide::Sell => pod.net_position_qty > 0.0,
            };
            if !holds_opposite_inventory {
                continue;
            }

            let throttle_mult = throttle_crossing_multiplier(&pod.throttle_status);
            let available_cross_qty =
                round_2dp(pod.net_position_qty.abs() * tmpl.crossable_fraction * throttle_mult);
            if available_cross_qty <= 1e-9 {
                continue;
            }

            let matched_qty = remaining_qty.min(available_cross_qty);
            remaining_qty = (remaining_qty - matched_qty).max(0.0);

            let (buy_pod, sell_pod) = match side {
                FixOrderSide::Buy => (sender_comp_id.trim().to_string(), pod.pod_id.clone()),
                FixOrderSide::Sell => (pod.pod_id.clone(), sender_comp_id.trim().to_string()),
            };

            // Crossing at consolidated Mid avoids paying the lit ECN half-spread on matched_qty
            let spread_saved_usd = matched_qty * market.half_spread_usd;

            internal_crosses.push(InternalCrossMatchDto {
                buy_pod,
                sell_pod,
                crossed_qty: matched_qty,
                mid_cross_price: market.mid_price,
                spread_saved_usd,
                external_residual_qty: remaining_qty,
            });
        }
    }

    let total_crossed_qty = (order_qty - remaining_qty).max(0.0);
    let external_residual_qty = remaining_qty;

    // Firm-wide Gross & Net Exposure across all 4 prop pods
    let firm_gross_exposure_usd: f64 = pods.iter().map(|p| p.gross_exposure_usd).sum();
    let firm_signed_net_usd: f64 = pods
        .iter()
        .map(|p| p.net_position_qty * market.mid_price)
        .sum();
    let firm_net_exposure_usd = firm_signed_net_usd.abs();

    let netting_efficiency_pct = if firm_gross_exposure_usd > 0.0 {
        ((1.0 - (firm_net_exposure_usd / firm_gross_exposure_usd)) * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    // Covariance-diversified portfolio variance: sigma_firm^2 = x^T * R * x
    let mut firm_variance_usd2 = 0.0;
    for i in 0..4 {
        for j in 0..4 {
            firm_variance_usd2 +=
                signed_risk_dollars[i] * POD_CORRELATION_MATRIX[i][j] * signed_risk_dollars[j];
        }
    }
    let firm_sigma_usd = firm_variance_usd2.max(1e-12).sqrt();
    let firm_var_99_usd = firm_sigma_usd * z_cf;
    let firm_cvar_99_usd = firm_sigma_usd * z_cvar;

    let summary = CroMeshSummaryDto {
        transport_protocol: "CRO-Mesh IPC · Lock-Free Shared Ring + FIX 4.4 Drop-Copy".to_string(),
        firm_gross_exposure_usd,
        firm_net_exposure_usd,
        firm_var_99_usd,
        firm_cvar_99_usd,
        netting_efficiency_pct,
        internal_crosses,
    };

    Ok(CroEvaluationOutput {
        market,
        pods,
        summary,
        total_crossed_qty,
        external_residual_qty,
    })
}

#[inline]
fn round_2dp(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
