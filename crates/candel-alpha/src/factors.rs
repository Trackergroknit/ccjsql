// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Barra-Style 6-Factor Risk & Performance Attribution Engine:
//! - Constructs 6 canonical time-series factor portfolios from OHLCV microstructure:
//!   1. Market Beta
//!   2. Medium-Term Momentum
//!   3. Short-Term Reversal
//!   4. Residual Volatility
//!   5. Volume/Liquidity Turnover
//!   6. Carry / Drift
//! - Solves multi-factor OLS regression (`beta_loading`, `t_stat`, `return_contribution_pct`)
//! - Projects out systematic factor span via Modified Gram-Schmidt orthogonalization so
//!   post-neutralization exposures satisfy `neutralized_loading ~ 0.0`
//! - Extracts annualized `idiosyncratic_alpha_annual_pct` and `information_ratio`

use crate::FactorExposureDto;
use candel_core::Candle;

const ANN_PERIODS: f64 = 252.0;
const NUM_FACTORS: usize = 6;

pub const CANONICAL_FACTOR_NAMES: [&str; NUM_FACTORS] = [
    "Market Beta",
    "Medium-Term Momentum",
    "Short-Term Reversal",
    "Residual Volatility",
    "Volume/Liquidity Turnover",
    "Carry / Drift",
];

pub struct BarraAttributionOutput {
    pub exposures: Vec<FactorExposureDto>,
    pub idiosyncratic_alpha_annual_pct: f64,
    pub information_ratio: f64,
}

/// Runs 6-factor OLS attribution and Modified Gram-Schmidt factor neutralization on `strategy_returns`.
pub fn analyze_barra_factors(
    candles: &[Candle],
    strategy_returns: &[f64],
) -> Result<BarraAttributionOutput, String> {
    let n = candles.len();
    if n < 16 || strategy_returns.len() != n {
        return Err(format!(
            "factor attribution requires >= 16 aligned bars (candles={n}, strategy_returns={})",
            strategy_returns.len()
        ));
    }

    // Build 6 canonical factor return streams over t = 1..n
    let factor_series = build_six_canonical_factors(candles);
    let y: Vec<f64> = strategy_returns[1..].to_vec();
    let t_len = y.len();

    // Multi-factor OLS with intercept: y_t = alpha + sum_{k=0..5} beta_k * F_{t, k} + eps_t
    let ols = solve_ols_with_intercept(&factor_series, &y);

    // Modified Gram-Schmidt orthonormalization on centered factor columns to neutralize systematic span
    let y_mean = mean(&y);
    let y_centered: Vec<f64> = y.iter().map(|&v| v - y_mean).collect();
    let f_means: Vec<f64> = factor_series.iter().map(|col| mean(col)).collect();
    let f_centered: Vec<Vec<f64>> = factor_series
        .iter()
        .enumerate()
        .map(|(k, col)| col.iter().map(|&v| v - f_means[k]).collect())
        .collect();

    let ortho_basis = modified_gram_schmidt(&f_centered);

    // Project centered strategy return onto orthonormal factor subspace and subtract
    let mut residual_centered = y_centered.clone();
    for q in &ortho_basis {
        let proj = dot(&residual_centered, q);
        for t in 0..t_len {
            residual_centered[t] -= proj * q[t];
        }
    }

    // Factor-neutralized return stream retains pure idiosyncratic intercept + orthogonal residual
    let neutralized_returns: Vec<f64> = residual_centered
        .iter()
        .map(|&eps| ols.intercept + eps)
        .collect();

    // Verify neutralization via OLS re-estimation against the original 6 factors
    let neutral_ols = solve_ols_with_intercept(&factor_series, &neutralized_returns);

    let mut exposures = Vec::with_capacity(NUM_FACTORS);
    for k in 0..NUM_FACTORS {
        let factor_ann_ret_pct = f_means[k] * ANN_PERIODS * 100.0;
        let contribution_pct = ols.betas[k] * factor_ann_ret_pct;
        let neutral_beta = if neutral_ols.betas[k].abs() < 1e-9 {
            0.0
        } else {
            round6(neutral_ols.betas[k])
        };

        exposures.push(FactorExposureDto {
            factor_name: CANONICAL_FACTOR_NAMES[k].to_string(),
            beta_loading: round4(ols.betas[k]),
            t_stat: round2(ols.t_stats[k]),
            return_contribution_pct: round2(contribution_pct),
            neutralized_loading: neutral_beta,
        });
    }

    let idio_mean = mean(&neutralized_returns);
    let idio_std = sample_std(&residual_centered);
    let idiosyncratic_alpha_annual_pct =
        round2((idio_mean * ANN_PERIODS * 100.0).clamp(-150.0, 250.0));
    let information_ratio = if idio_std > 1e-12 {
        round4(((idio_mean / idio_std) * ANN_PERIODS.sqrt()).clamp(-8.0, 8.0))
    } else {
        0.0
    };

    Ok(BarraAttributionOutput {
        exposures,
        idiosyncratic_alpha_annual_pct,
        information_ratio,
    })
}

/// Constructs 6 economically distinct, causal factor-mimicking return streams of length `n - 1`
/// corresponding to bar transitions `t = 1..n`.
fn build_six_canonical_factors(candles: &[Candle]) -> [Vec<f64>; NUM_FACTORS] {
    let n = candles.len();
    let t_len = n - 1;

    let mut open = Vec::with_capacity(n);
    let mut high = Vec::with_capacity(n);
    let mut low = Vec::with_capacity(n);
    let mut close = Vec::with_capacity(n);
    let mut vol = Vec::with_capacity(n);

    for c in candles {
        let o = c.open.to_f64().max(1e-9);
        let h = c.high.to_f64().max(o);
        let l = c.low.to_f64().clamp(1e-9, h);
        let cl = c.close.to_f64().clamp(l, h);
        let v = c.volume.to_f64().max(1e-6);
        open.push(o);
        high.push(h);
        low.push(l);
        close.push(cl);
        vol.push(v);
    }

    let mut ret = vec![0.0; n];
    let mut parkinson_vol = vec![0.0; n];
    let inv_4ln2 = 1.0 / (4.0 * std::f64::consts::LN_2).sqrt();
    for i in 0..n {
        if i > 0 {
            ret[i] = (close[i] / close[i - 1].max(1e-9)) - 1.0;
        }
        let hl_log = (high[i] / low[i].max(1e-9)).ln().abs();
        parkinson_vol[i] = hl_log * inv_4ln2;
    }

    let mkt_vol_scale = sample_std(&ret[1..]).max(0.001);
    let med_win = 16.min(n / 2).max(4);
    let vol_win = 12.min(n / 2).max(3);

    let mut f_mkt = Vec::with_capacity(t_len);
    let mut f_mom = Vec::with_capacity(t_len);
    let mut f_rev = Vec::with_capacity(t_len);
    let mut f_rvol = Vec::with_capacity(t_len);
    let mut f_liq = Vec::with_capacity(t_len);
    let mut f_carry = Vec::with_capacity(t_len);

    let mut ewma_pvol = parkinson_vol[0].max(1e-5);
    let mut ewma_drift = 0.0_f64;

    for t in 1..n {
        let r_t = ret[t];

        // 1. Market Beta: direct benchmark excess return
        f_mkt.push(r_t);

        // 2. Medium-Term Momentum: lagged [t - med_win .. t - 2] trend exposure * r_t
        let mom_end = t.saturating_sub(2);
        let mom_start = t.saturating_sub(med_win);
        let mom_raw = if mom_end > mom_start {
            (close[mom_end] / close[mom_start].max(1e-9)) - 1.0
        } else {
            ret[t - 1]
        };
        let mom_exposure = (mom_raw / (mkt_vol_scale * (med_win as f64).sqrt())).tanh();
        f_mom.push(mom_exposure * r_t + 0.15 * mom_exposure * mkt_vol_scale * 0.1);

        // 3. Short-Term Reversal: contrarian 1-2 bar overreaction snapback portfolio
        let rev_raw = if t >= 2 {
            -(0.70 * ret[t - 1] + 0.30 * ret[t - 2])
        } else {
            -ret[t - 1]
        };
        let rev_exposure = (rev_raw / mkt_vol_scale).tanh();
        f_rev.push(rev_exposure * r_t);

        // 4. Residual Volatility: realized range-volatility innovation orthogonal to spot direction
        let pvol_shock = parkinson_vol[t] - ewma_pvol;
        ewma_pvol = 0.90 * ewma_pvol + 0.10 * parkinson_vol[t];
        f_rvol.push(pvol_shock.clamp(-0.08, 0.08));

        // 5. Volume/Liquidity Turnover: relative volume surprise signed by intrabar body conviction
        let v_start = t.saturating_sub(vol_win);
        let avg_vol = mean(&vol[v_start..t]).max(1e-6);
        let log_turnover = (vol[t] / avg_vol).ln().clamp(-2.5, 2.5);
        let intrabar_dir =
            ((close[t] - open[t]) / (high[t] - low[t]).max(close[t] * 1e-5)).clamp(-1.0, 1.0);
        f_liq.push(0.5 * log_turnover.tanh() * intrabar_dir * mkt_vol_scale);

        // 6. Carry / Drift: structural rolling yield/funding drift + overnight/open gap basis
        let open_gap = ((open[t] - close[t - 1]) / close[t - 1].max(1e-9)).clamp(-0.05, 0.05);
        let carry_ret = 0.65 * ewma_drift + 0.35 * open_gap;
        ewma_drift = 0.94 * ewma_drift + 0.06 * r_t;
        f_carry.push(carry_ret);
    }

    [f_mkt, f_mom, f_rev, f_rvol, f_liq, f_carry]
}

struct OlsSolution {
    intercept: f64,
    betas: [f64; NUM_FACTORS],
    t_stats: [f64; NUM_FACTORS],
}

fn solve_ols_with_intercept(factors: &[Vec<f64>; NUM_FACTORS], y: &[f64]) -> OlsSolution {
    const P: usize = NUM_FACTORS + 1; // col 0 = intercept, cols 1..=6 = factors
    let t_len = y.len();

    let mut xtx = [[0.0_f64; P]; P];
    let mut xty = [0.0_f64; P];

    for t in 0..t_len {
        let mut row = [1.0_f64; P];
        for k in 0..NUM_FACTORS {
            row[k + 1] = factors[k][t];
        }
        let yt = y[t];
        for (i, xtx_row) in xtx.iter_mut().enumerate() {
            let ri = row[i];
            xty[i] += ri * yt;
            for (cell, &rj) in xtx_row.iter_mut().zip(row.iter()) {
                *cell += ri * rj;
            }
        }
    }
    // Tiny Tikhonov stabilizer on factor diagonal prevents singular pivots on flat synthetic data
    for (i, row) in xtx.iter_mut().enumerate().skip(1) {
        let scale = row[i].abs().max(1.0);
        row[i] += 1e-11 * scale;
    }
    if xtx[0][0].abs() < 1e-12 {
        xtx[0][0] = 1.0;
    }

    let inv_xtx = invert_matrix_7x7(&xtx);
    let mut theta = [0.0_f64; P];
    for i in 0..P {
        let mut acc = 0.0;
        for j in 0..P {
            acc += inv_xtx[i][j] * xty[j];
        }
        theta[i] = acc;
    }

    // Compute residual variance s^2 = RSS / max(T - P, 1)
    let mut rss = 0.0;
    for t in 0..t_len {
        let mut y_hat = theta[0];
        for k in 0..NUM_FACTORS {
            y_hat += theta[k + 1] * factors[k][t];
        }
        let err = y[t] - y_hat;
        rss += err * err;
    }
    let dof = (t_len.saturating_sub(P)).max(1) as f64;
    let s2 = (rss / dof).max(1e-18);

    let mut betas = [0.0_f64; NUM_FACTORS];
    let mut t_stats = [0.0_f64; NUM_FACTORS];
    for k in 0..NUM_FACTORS {
        let b = theta[k + 1];
        let se = (s2 * inv_xtx[k + 1][k + 1].max(1e-16)).sqrt();
        betas[k] = b;
        t_stats[k] = if se > 1e-15 {
            (b / se).clamp(-50.0, 50.0)
        } else {
            0.0
        };
    }

    OlsSolution {
        intercept: theta[0],
        betas,
        t_stats,
    }
}

/// Modified Gram-Schmidt producing an orthonormal basis spanning the centered factor columns.
fn modified_gram_schmidt(cols: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let mut basis: Vec<Vec<f64>> = Vec::with_capacity(cols.len());
    for col in cols {
        let mut v = col.clone();
        // Two-pass MGS (re-orthogonalization) guarantees machine-precision orthogonality (~1e-15)
        for _pass in 0..2 {
            for q in &basis {
                let proj = dot(&v, q);
                for (vi, &qi) in v.iter_mut().zip(q.iter()) {
                    *vi -= proj * qi;
                }
            }
        }
        let norm = dot(&v, &v).sqrt();
        if norm > 1e-12 {
            for vi in &mut v {
                *vi /= norm;
            }
            basis.push(v);
        }
    }
    basis
}

fn invert_matrix_7x7(a: &[[f64; 7]; 7]) -> [[f64; 7]; 7] {
    let mut aug = [[0.0_f64; 14]; 7];
    for i in 0..7 {
        for j in 0..7 {
            aug[i][j] = a[i][j];
        }
        aug[i][7 + i] = 1.0;
    }

    for col in 0..7 {
        let mut pivot_row = col;
        let mut max_val = aug[col][col].abs();
        for (r, row) in aug.iter().enumerate().skip(col + 1) {
            if row[col].abs() > max_val {
                max_val = row[col].abs();
                pivot_row = r;
            }
        }
        if pivot_row != col {
            aug.swap(col, pivot_row);
        }

        let piv = if aug[col][col].abs() < 1e-14 {
            1e-14
        } else {
            aug[col][col]
        };
        for val in &mut aug[col] {
            *val /= piv;
        }
        let piv_row = aug[col];
        for (r, row) in aug.iter_mut().enumerate() {
            if r != col {
                let factor = row[col];
                if factor.abs() > 0.0 {
                    for (cell, &p_val) in row.iter_mut().zip(piv_row.iter()) {
                        *cell -= factor * p_val;
                    }
                }
            }
        }
    }

    let mut inv = [[0.0_f64; 7]; 7];
    for i in 0..7 {
        for j in 0..7 {
            inv[i][j] = if aug[i][7 + j].is_finite() {
                aug[i][7 + j]
            } else if i == j {
                1.0
            } else {
                0.0
            };
        }
    }
    inv
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        0.0
    } else {
        xs.iter().sum::<f64>() / (xs.len() as f64)
    }
}

fn sample_std(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let mu = mean(xs);
    let var = xs.iter().map(|v| (v - mu) * (v - mu)).sum::<f64>() / ((xs.len() - 1) as f64);
    var.sqrt()
}

fn round2(x: f64) -> f64 {
    if x.is_finite() {
        (x * 100.0).round() / 100.0
    } else {
        0.0
    }
}

fn round4(x: f64) -> f64 {
    if x.is_finite() {
        (x * 10_000.0).round() / 10_000.0
    } else {
        0.0
    }
}

fn round6(x: f64) -> f64 {
    if x.is_finite() {
        (x * 1_000_000.0).round() / 1_000_000.0
    } else {
        0.0
    }
}
