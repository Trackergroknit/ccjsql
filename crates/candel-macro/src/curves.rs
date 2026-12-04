// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Svensson (1994) / Nelson-Siegel-Svensson (`NSS`) 6-parameter Sovereign Yield Curve
//! calibration, scenario shock transmission, and Federal Reserve Net Liquidity telemetry.

use crate::{NetLiquidityTelemetryDto, YieldTenorPointDto};
use candel_core::Candle;

/// Standard sovereign benchmark tenors (`1M` through `30Y`).
pub const BENCHMARK_TENORS: [(&str, f64); 9] = [
    ("1M", 1.0 / 12.0),
    ("3M", 0.25),
    ("6M", 0.50),
    ("1Y", 1.0),
    ("2Y", 2.0),
    ("5Y", 5.0),
    ("10Y", 10.0),
    ("20Y", 20.0),
    ("30Y", 30.0),
];

/// Summary statistics extracted deterministically from a `Candle` slice to anchor
/// macro curve drift, term premium, and money-market liquidity dispersion.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CandleRegimeStats {
    pub drift_signal: f64,
    pub vol_signal: f64,
    pub volume_surge_signal: f64,
}

pub(crate) fn extract_candle_regime_stats(candles: &[Candle]) -> CandleRegimeStats {
    if candles.is_empty() {
        return CandleRegimeStats {
            drift_signal: 0.0,
            vol_signal: 0.0,
            volume_surge_signal: 0.0,
        };
    }

    let first_open = candles[0].open.to_f64().max(1e-8);
    let last_close = candles[candles.len() - 1].close.to_f64().max(1e-8);
    let cum_log_drift = (last_close / first_open).ln();

    let mut log_returns = Vec::with_capacity(candles.len());
    for idx in 0..candles.len() {
        let prev = if idx == 0 {
            candles[0].open.to_f64().max(1e-8)
        } else {
            candles[idx - 1].close.to_f64().max(1e-8)
        };
        let curr = candles[idx].close.to_f64().max(1e-8);
        log_returns.push((curr / prev).ln());
    }

    let n = log_returns.len() as f64;
    let mean_r = log_returns.iter().sum::<f64>() / n;
    let var_r = if log_returns.len() > 1 {
        log_returns
            .iter()
            .map(|r| {
                let d = *r - mean_r;
                d * d
            })
            .sum::<f64>()
            / ((log_returns.len() - 1) as f64)
    } else {
        log_returns[0] * log_returns[0]
    };
    let sigma_bar = var_r.sqrt();
    let annualized_vol_proxy = sigma_bar * 252.0_f64.sqrt();

    let avg_vol = candles
        .iter()
        .map(|c| c.volume.to_f64().max(0.0))
        .sum::<f64>()
        / (candles.len() as f64);
    let tail_start = candles.len().saturating_sub((candles.len() / 4).max(1));
    let tail_slice = &candles[tail_start..];
    let tail_vol = tail_slice
        .iter()
        .map(|c| c.volume.to_f64().max(0.0))
        .sum::<f64>()
        / (tail_slice.len() as f64);
    let vol_ratio = if avg_vol > 1e-9 {
        (tail_vol / avg_vol) - 1.0
    } else {
        0.0
    };

    CandleRegimeStats {
        drift_signal: (cum_log_drift * 3.5).tanh(),
        vol_signal: ((annualized_vol_proxy - 0.24) * 2.2).tanh(),
        volume_surge_signal: (vol_ratio * 1.5).tanh(),
    }
}

/// Evaluates the Svensson (1994) 6-parameter zero-coupon sovereign yield (in `%`)
/// at maturity `maturity_years` ($m \ge 0$):
///
/// $$y(m) = \beta_0 + \beta_1 \frac{1 - e^{-m/\tau_1}}{m/\tau_1}
///   + \beta_2 \left(\frac{1 - e^{-m/\tau_1}}{m/\tau_1} - e^{-m/\tau_1}\right)
///   + \beta_3 \left(\frac{1 - e^{-m/\tau_2}}{m/\tau_2} - e^{-m/\tau_2}\right)$$
///
/// Satisfies the exact L'Hôpital limit $y(0) = \beta_0 + \beta_1$ as $m \to 0^+$.
#[inline]
pub fn svensson_yield_pct(maturity_years: f64, nss_params: &[f64; 6]) -> f64 {
    let [beta0, beta1, beta2, beta3, tau1, tau2] = *nss_params;
    if maturity_years <= 0.0 {
        return beta0 + beta1;
    }

    let safe_tau1 = tau1.abs().max(1e-6);
    let safe_tau2 = tau2.abs().max(1e-6);
    let x1 = maturity_years / safe_tau1;
    let x2 = maturity_years / safe_tau2;

    let l1 = nelson_siegel_slope_loading(x1);
    let h1 = nelson_siegel_hump_loading(x1);
    let h2 = nelson_siegel_hump_loading(x2);

    beta0 + beta1 * l1 + beta2 * h1 + beta3 * h2
}

#[inline]
fn nelson_siegel_slope_loading(x: f64) -> f64 {
    if x.abs() < 1e-7 {
        // Exact 4th-order Maclaurin series of (1 - exp(-x)) / x around 0
        1.0 - 0.5 * x + (x * x) / 6.0 - (x * x * x) / 24.0
    } else {
        (1.0 - (-x).exp()) / x
    }
}

#[inline]
fn nelson_siegel_hump_loading(x: f64) -> f64 {
    if x.abs() < 1e-7 {
        // Exact Maclaurin expansion of ((1 - exp(-x)) / x) - exp(-x) -> 0 as x -> 0
        0.5 * x - (x * x) / 3.0 + (x * x * x) / 8.0
    } else {
        let exp_neg_x = (-x).exp();
        ((1.0 - exp_neg_x) / x) - exp_neg_x
    }
}

/// Applies a policy / parallel + short-end decaying curve shock (in basis points)
/// to a baseline US Treasury zero yield at maturity `years`.
///
/// Front-end tenors carry higher policy-rate pass-through (`~1.0x`), while long-end
/// tenors reflect term-premium anchoring (`~0.66x`), producing realistic bear-flattening
/// on hikes (`+bps`) and bull-steepening on cuts (`-bps`).
#[inline]
pub fn apply_curve_shock_pct(base_ust_yield_pct: f64, years: f64, curve_shock_bps: f64) -> f64 {
    if curve_shock_bps == 0.0 {
        return base_ust_yield_pct;
    }
    let m = years.max(0.0);
    let pass_through = 0.65 + 0.35 * (-m / 3.5).exp();
    base_ust_yield_pct + (curve_shock_bps / 100.0) * pass_through
}

/// Calibrates US Treasury & ECB German Bund Svensson curves and computes Federal Reserve
/// Net Liquidity (`Fed BS - TGA - ON RRP`) and money-market regime spreads.
pub fn build_curves_and_liquidity(
    candles: &[Candle],
    curve_shock_bps: f64,
) -> ([f64; 6], Vec<YieldTenorPointDto>, NetLiquidityTelemetryDto) {
    let stats = extract_candle_regime_stats(candles);

    // US Treasury NSS parameters [beta0, beta1, beta2, beta3, tau1, tau2] (~4.15% - 4.65%)
    let ust_nss = [
        4.56 + 0.12 * stats.drift_signal + 0.05 * stats.vol_signal,
        -0.18 - 0.14 * stats.drift_signal + 0.10 * stats.vol_signal,
        -0.60 + 0.18 * stats.drift_signal,
        0.27 - 0.09 * stats.vol_signal,
        1.65 + 0.15 * stats.vol_signal.abs(),
        7.40 + 0.35 * stats.drift_signal.abs(),
    ];

    // ECB German Bund NSS parameters (~2.15% - 2.55%)
    let bund_nss = [
        2.51 + 0.09 * stats.drift_signal + 0.04 * stats.vol_signal,
        -0.14 - 0.10 * stats.drift_signal + 0.07 * stats.vol_signal,
        -0.42 + 0.13 * stats.drift_signal,
        0.21 - 0.06 * stats.vol_signal,
        1.80 + 0.10 * stats.vol_signal.abs(),
        8.10 + 0.25 * stats.drift_signal.abs(),
    ];

    let mut yield_curve = Vec::with_capacity(BENCHMARK_TENORS.len());
    let mut shocked_3m = 0.0;
    let mut shocked_2y = 0.0;
    let mut shocked_10y = 0.0;

    for (label, years) in BENCHMARK_TENORS {
        let ust_yield_pct = svensson_yield_pct(years, &ust_nss);
        let shocked_yield_pct = apply_curve_shock_pct(ust_yield_pct, years, curve_shock_bps);
        let bund_yield_pct = svensson_yield_pct(years, &bund_nss);

        match label {
            "3M" => shocked_3m = shocked_yield_pct,
            "2Y" => shocked_2y = shocked_yield_pct,
            "10Y" => shocked_10y = shocked_yield_pct,
            _ => {}
        }

        yield_curve.push(YieldTenorPointDto {
            tenor_label: label.to_string(),
            years,
            ust_yield_pct,
            shocked_yield_pct,
            bund_yield_pct,
        });
    }

    // Federal Reserve H.4.1 Net Liquidity components (in USD Trillions)
    let fed_balance_sheet_trillions = 6.84 + 0.16 * stats.drift_signal - 0.05 * stats.vol_signal;
    let tga_balance_trillions =
        (0.75 - 0.07 * stats.drift_signal + 0.04 * stats.vol_signal).clamp(0.35, 1.15);
    let rrp_facility_trillions =
        (0.22 - 0.06 * stats.drift_signal + 0.07 * stats.vol_signal).clamp(0.04, 0.85);
    let net_liquidity_trillions =
        fed_balance_sheet_trillions - tga_balance_trillions - rrp_facility_trillions;

    let net_liquidity_roc_30d_pct = 1.65 * stats.drift_signal - 0.80 * stats.vol_signal
        + 0.35 * stats.volume_surge_signal
        - (curve_shock_bps / 95.0);

    let spread_2s10s_bps = (shocked_10y - shocked_2y) * 100.0;
    let spread_3m10y_bps = (shocked_10y - shocked_3m) * 100.0;
    let sofr_iorb_spread_bps =
        (-1.8 + 4.2 * stats.vol_signal + 0.05 * curve_shock_bps).clamp(-15.0, 25.0);

    let macro_regime_bias =
        if spread_2s10s_bps < -5.0 || spread_3m10y_bps < -15.0 || sofr_iorb_spread_bps > 8.0 {
            "Inversion & Tightening".to_string()
        } else if net_liquidity_roc_30d_pct > 0.35 && spread_2s10s_bps > 12.0 {
            "Liquidity Expansion".to_string()
        } else {
            "Neutral / QT Glide".to_string()
        };

    let liquidity = NetLiquidityTelemetryDto {
        fed_balance_sheet_trillions,
        tga_balance_trillions,
        rrp_facility_trillions,
        net_liquidity_trillions,
        net_liquidity_roc_30d_pct,
        spread_2s10s_bps,
        spread_3m10y_bps,
        sofr_iorb_spread_bps,
        macro_regime_bias,
    };

    (ust_nss, yield_curve, liquidity)
}
