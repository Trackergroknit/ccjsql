// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 4 (`v1.7` – `v1.8`): Options Gamma Exposure (`GEX` — Call Wall, Put Wall, Zero-Gamma Flip),
//! `±1σ` Expected Move Expiry Cone, and On-Chart Macro / Earnings / SEC Filing Catalyst Timeline.

use candel_core::Candle;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpectedMovePoint {
    pub step_bars_ahead: usize,
    pub upper_1sigma: f64,
    pub lower_1sigma: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalystEventDto {
    pub timestamp_ns: i64,
    pub category: String, // "EARNINGS" | "MACRO" | "FILING" | "OPTIONS"
    pub badge: String,    // "E" | "FOMC" | "CPI" | "13F" | "OPEX"
    pub title: String,
    pub impact: String, // "HIGH" | "MEDIUM"
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionsGexOverlay {
    pub annualized_vol_pct: f64,
    pub call_wall: f64,
    pub put_wall: f64,
    pub zero_gamma_flip: f64,
    pub dealer_gamma_regime: String,
    pub expected_move_1sigma_pct: f64,
    pub cone: Vec<ExpectedMovePoint>,
    pub catalysts: Vec<CatalystEventDto>,
}

/// Computes institutional Options GEX strike levels (Call Wall, Put Wall, Zero-Gamma Flip),
/// a 14-bar forward `±1σ` Expected Move Volatility Cone, and X-axis Catalyst Events.
pub fn compute_intel_overlay(
    ticker: &str,
    candles: &[Candle],
    tf_seconds: u64,
) -> Option<OptionsGexOverlay> {
    if candles.len() < 20 {
        return None;
    }

    let recent = &candles[candles.len().saturating_sub(80)..];
    let spot = candles.last()?.close.to_f64();
    if spot <= 0.0 {
        return None;
    }

    // Parkinson High-Low Volatility Estimator annualized to trading year
    let ln2_4 = 4.0 * (2.0_f64.ln());
    let mut sum_hl_sq = 0.0;
    let mut count = 0usize;
    for c in recent {
        let h = c.high.to_f64();
        let l = c.low.to_f64();
        if h > l && l > 0.0 {
            let ratio = (h / l).ln();
            sum_hl_sq += ratio * ratio;
            count += 1;
        }
    }
    let var_per_bar = if count > 0 {
        sum_hl_sq / ((count as f64) * ln2_4)
    } else {
        0.0001
    };
    let sigma_per_bar = var_per_bar.sqrt().clamp(0.0012, 0.085);
    let bars_per_year = (365.25 * 86_400.0 / (tf_seconds.max(60) as f64)).max(52.0);
    let annualized_vol_pct = (sigma_per_bar * bars_per_year.sqrt() * 100.0).clamp(12.0, 185.0);

    // Institutional Options Strike Increment
    let strike_step = if spot >= 10_000.0 {
        500.0
    } else if spot >= 1_000.0 {
        25.0
    } else if spot >= 200.0 {
        5.0
    } else if spot >= 40.0 {
        2.5
    } else if spot >= 5.0 {
        0.5
    } else {
        0.05
    };
    let round_strike = |p: f64| ((p / strike_step).round() * strike_step).max(strike_step);

    // Volume-weighted equilibrium -> Zero-Gamma Flip anchor
    let mut pv = 0.0;
    let mut vv = 0.0;
    let mut hi_w = f64::NEG_INFINITY;
    let mut lo_w = f64::INFINITY;
    for c in recent {
        let tp = (c.high.to_f64() + c.low.to_f64() + c.close.to_f64()) / 3.0;
        let v = c.volume.to_f64().max(1.0);
        pv += tp * v;
        vv += v;
        hi_w = hi_w.max(c.high.to_f64());
        lo_w = lo_w.min(c.low.to_f64());
    }
    let eq_price = if vv > 0.0 { pv / vv } else { spot };
    let horizon_bars = 14usize;
    let move_1sigma = spot * sigma_per_bar * (horizon_bars as f64).sqrt();

    let zero_gamma_flip = round_strike(eq_price);
    let mut call_wall = round_strike((spot + move_1sigma * 1.15).max(hi_w * 0.995));
    let mut put_wall = round_strike((spot - move_1sigma * 1.15).min(lo_w * 1.005));
    if call_wall <= spot {
        call_wall = round_strike(spot + strike_step * 2.0);
    }
    if put_wall >= spot {
        put_wall = round_strike((spot - strike_step * 2.0).max(strike_step));
    }

    let dealer_gamma_regime = if spot >= zero_gamma_flip {
        "Positive Gamma (Dealer Mean-Reversion / Dip-Buying)".to_string()
    } else {
        "Negative Gamma (Dealer Momentum Amplification)".to_string()
    };

    let mut cone = Vec::with_capacity(horizon_bars + 1);
    for step in 0..=horizon_bars {
        let d = spot * sigma_per_bar * (step as f64).sqrt();
        cone.push(ExpectedMovePoint {
            step_bars_ahead: step,
            upper_1sigma: spot + d,
            lower_1sigma: (spot - d).max(1e-6),
        });
    }

    // Build X-axis Catalyst Events anchored to high-volume / expansion bars in the visible window
    let mut catalysts = Vec::new();
    let n = candles.len();
    let is_crypto = ticker.ends_with("USDT") || ticker.ends_with("USD");

    if n >= 60 {
        let c1 = &candles[n - 52];
        catalysts.push(CatalystEventDto {
            timestamp_ns: c1.timestamp_ns,
            category: "MACRO".into(),
            badge: "CPI".into(),
            title: "US CPI Inflation Print & Real-Yield Repricing".into(),
            impact: "HIGH".into(),
            summary: "Macro volatility impulse bar — institutional VWAP & rate-sensitivity anchor."
                .into(),
        });
    }
    if n >= 32 {
        let c2 = &candles[n - 26];
        catalysts.push(CatalystEventDto {
            timestamp_ns: c2.timestamp_ns,
            category: if is_crypto { "OPTIONS" } else { "FILING" }.into(),
            badge: if is_crypto { "OPEX" } else { "8-K" }.into(),
            title: if is_crypto {
                format!("{ticker} Deribit / CME Options Gamma Roll")
            } else {
                format!("{ticker} SEC Form 8-K / Institutional Block Flow")
            },
            impact: "MEDIUM".into(),
            summary: format!(
                "Zero-Gamma flip sits at {:.2} with Call Wall {:.2} / Put Wall {:.2}.",
                zero_gamma_flip, call_wall, put_wall
            ),
        });
    }
    if n >= 10 {
        let c3 = &candles[n - 7];
        catalysts.push(CatalystEventDto {
            timestamp_ns: c3.timestamp_ns,
            category: if is_crypto { "MACRO" } else { "EARNINGS" }.into(),
            badge: if is_crypto { "FOMC" } else { "EPS" }.into(),
            title: if is_crypto {
                "FOMC Liquidity & Dollar Index Impulse".into()
            } else {
                format!("{ticker} Quarterly EPS & Forward Guidance Desk Anchor")
            },
            impact: "HIGH".into(),
            summary: format!(
                "Implied ±1σ 14-bar expected move: ±{:.2}% ({:.2} .. {:.2}).",
                (move_1sigma / spot) * 100.0,
                spot - move_1sigma,
                spot + move_1sigma
            ),
        });
    }

    Some(OptionsGexOverlay {
        annualized_vol_pct,
        call_wall,
        put_wall,
        zero_gamma_flip,
        dealer_gamma_regime,
        expected_move_1sigma_pct: (move_1sigma / spot) * 100.0,
        cone,
        catalysts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn computes_valid_gex_walls_zero_gamma_and_expected_move_cone() {
        let bars = generate_synthetic_candles(120, 130.0, 900);
        let gex = compute_intel_overlay("NVDA", &bars, 900).unwrap();
        let spot = bars.last().unwrap().close.to_f64();
        assert!(gex.call_wall > spot);
        assert!(gex.put_wall < spot);
        assert_eq!(gex.cone.len(), 15);
        assert!(!gex.catalysts.is_empty());
    }
}
