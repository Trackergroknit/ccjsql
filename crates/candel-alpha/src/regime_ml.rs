// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Pure-Rust Statistical & Tensor Regime Inference Engine (`wasm32`-ready, zero C/OS deps):
//! 1. 3-State Bivariate Gaussian Hidden Markov Model (`HMM` log-space forward filtering +
//!    shrinkage EM emission calibration over `(log_return, range_vol)`):
//!    - State 0: `Low-Vol Bull Expansion`
//!    - State 1: `Balanced Mean-Reversion`
//!    - State 2: `High-Vol Crisis / Liquidation`
//! 2. Adams & MacKay (2007) Bayesian Online Changepoint Detection (`BOCPD`) with conjugate
//!    Normal-Inverse-Gamma Student-t predictive hazards over `(log_return, range_vol)`.
//! 3. Pure-Rust 2-Layer `GELU` -> `tanh` Dense Tensor MLP scoring directional conviction
//!    (`-1.0..=+1.0`) and risk-adjusted position sizing (`0.25..=1.50`).

use crate::RegimeInferenceDto;
use candel_core::Candle;

pub const REGIME_LOW_VOL_BULL: &str = "Low-Vol Bull Expansion";
pub const REGIME_BALANCED_MEAN_REV: &str = "Balanced Mean-Reversion";
pub const REGIME_HIGH_VOL_CRISIS: &str = "High-Vol Crisis / Liquidation";

/// Runs full HMM + BOCPD + 2-Layer GELU/tanh Tensor MLP inference over `candles`.
pub fn infer_market_regime(candles: &[Candle]) -> Result<RegimeInferenceDto, String> {
    let n = candles.len();
    if n < 12 {
        return Err(format!("regime inference requires >= 12 candles (got {n})"));
    }

    let obs = extract_standardized_emissions(candles);
    let hmm_probs = run_three_state_gaussian_hmm(&obs);
    let bocpd_prob = run_adams_mackay_bocpd(&obs);
    let conviction = run_two_layer_tensor_mlp(candles, &hmm_probs, bocpd_prob);

    let (p_bull, p_bal, p_crisis) = normalize_exact_simplex(hmm_probs);
    let current_regime = if p_bull >= p_bal && p_bull >= p_crisis {
        REGIME_LOW_VOL_BULL.to_string()
    } else if p_crisis >= p_bull && p_crisis >= p_bal {
        REGIME_HIGH_VOL_CRISIS.to_string()
    } else {
        REGIME_BALANCED_MEAN_REV.to_string()
    };

    // Position sizing multiplier in [0.25, 1.50]: expands in stable Low-Vol Bull with high MLP
    // conviction, contracts defensively during Crisis or BOCPD structural breaks.
    let regime_base = 1.18 * p_bull + 0.92 * p_bal + 0.34 * p_crisis;
    let break_damping = 1.0 - 0.50 * bocpd_prob;
    let conviction_boost = 0.32 * conviction.abs() * (1.0 - 0.85 * p_crisis);
    let recommended_sizing_mult =
        round4((regime_base * break_damping + conviction_boost).clamp(0.25, 1.50));

    Ok(RegimeInferenceDto {
        current_regime,
        prob_low_vol_bull: p_bull,
        prob_balanced_mean_rev: p_bal,
        prob_high_vol_crisis: p_crisis,
        bocpd_changepoint_prob: round4(bocpd_prob.clamp(0.0, 1.0)),
        tensor_mlp_conviction: round4(conviction.clamp(-1.0, 1.0)),
        recommended_sizing_mult,
    })
}

#[derive(Debug, Clone, Copy)]
struct EmissionObs {
    z_ret: f64,
    z_vol: f64,
}

/// Extracts standardized `(log_return, range_vol)` emissions from `candles`.
/// Notice `z_ret` is scaled by robust return dispersion (zero-anchored so positive vs negative
/// drift separates Bull from Crisis) while `z_vol` is centered & scaled around log range volatility.
fn extract_standardized_emissions(candles: &[Candle]) -> Vec<EmissionObs> {
    let n = candles.len();
    let mut log_rets = Vec::with_capacity(n - 1);
    let mut log_vols = Vec::with_capacity(n - 1);

    for i in 1..n {
        let prev_c = candles[i - 1].close.to_f64().max(1e-9);
        let open_c = candles[i].open.to_f64().max(1e-9);
        let cur_c = candles[i].close.to_f64().max(1e-9);
        let hi = candles[i].high.to_f64().max(cur_c.max(open_c));
        let lo = candles[i].low.to_f64().clamp(1e-9, hi);

        let lr = (cur_c / prev_c).ln();
        // Separate turbulent intrabar range/wick volatility from clean directional trend body
        let body = (cur_c - open_c).abs();
        let eff_range = ((hi - lo) - 0.55 * body).max(cur_c * 1e-5);
        let range_frac = (eff_range / cur_c).max(1e-5);
        log_rets.push(lr);
        log_vols.push(range_frac.ln());
    }

    let mean_eff_vol =
        log_vols.iter().map(|lv| lv.exp()).sum::<f64>() / (log_vols.len().max(1) as f64);
    let ret_dispersion = (0.50 * sample_std(&log_rets) + 0.50 * mean_eff_vol).max(1e-4);

    let vol_mean = mean(&log_vols);
    let ref_log_vol = 0.60 * vol_mean + 0.40 * (0.0055_f64).ln();
    let vol_std = sample_std(&log_vols).max(0.35);

    log_rets
        .into_iter()
        .zip(log_vols)
        .map(|(lr, lv)| EmissionObs {
            z_ret: (lr / ret_dispersion).clamp(-5.5, 5.5),
            z_vol: ((lv - ref_log_vol) / vol_std).clamp(-4.5, 5.5),
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct BivariateGaussian {
    mu_r: f64,
    mu_v: f64,
    std_r: f64,
    std_v: f64,
    rho: f64,
}

impl BivariateGaussian {
    fn log_pdf(&self, obs: EmissionObs) -> f64 {
        let sr = self.std_r.max(0.25);
        let sv = self.std_v.max(0.25);
        let rho = self.rho.clamp(-0.85, 0.85);
        let one_minus_rho2 = (1.0 - rho * rho).max(0.10);

        let xr = (obs.z_ret - self.mu_r) / sr;
        let xv = (obs.z_vol - self.mu_v) / sv;
        let z = xr * xr - 2.0 * rho * xr * xv + xv * xv;

        let log_norm = -(2.0 * std::f64::consts::PI * sr * sv * one_minus_rho2.sqrt()).ln();
        log_norm - 0.5 * z / one_minus_rho2
    }
}

/// 3-State Gaussian HMM with shrinkage responsibility calibration + exact log-space forward filtering.
fn run_three_state_gaussian_hmm(obs: &[EmissionObs]) -> [f64; 3] {
    // Canonical anchor emissions preserving strict economic ordering:
    // 0: Low-Vol Bull Expansion, 1: Balanced Mean-Reversion, 2: High-Vol Crisis / Liquidation
    let anchors = [
        BivariateGaussian {
            mu_r: 0.90,
            mu_v: -0.45,
            std_r: 1.05,
            std_v: 0.90,
            rho: -0.12,
        },
        BivariateGaussian {
            mu_r: 0.00,
            mu_v: 0.00,
            std_r: 0.82,
            std_v: 0.85,
            rho: 0.00,
        },
        BivariateGaussian {
            mu_r: -0.95,
            mu_v: 1.30,
            std_r: 1.80,
            std_v: 1.45,
            rho: -0.42,
        },
    ];

    let trans: [[f64; 3]; 3] = [[0.92, 0.07, 0.01], [0.06, 0.88, 0.06], [0.02, 0.10, 0.88]];
    let log_trans = trans.map(|row| row.map(f64::ln));

    let mut states = anchors;

    // 2-step shrinkage E-M calibration adapts emission centroids/scales to asset empirical distribution
    // while anchoring state semantics so label switching cannot occur.
    for _em_iter in 0..2 {
        let mut sum_w = [1e-6_f64; 3];
        let mut sum_r = [0.0_f64; 3];
        let mut sum_v = [0.0_f64; 3];
        let mut sum_rr = [0.0_f64; 3];
        let mut sum_vv = [0.0_f64; 3];

        let mut log_alpha = [(1.0_f64 / 3.0).ln(); 3];
        for &o in obs {
            log_alpha = hmm_forward_step(&log_alpha, &log_trans, &states, o);
            let gamma = softmax3(log_alpha);
            for s in 0..3 {
                let w = gamma[s];
                sum_w[s] += w;
                sum_r[s] += w * o.z_ret;
                sum_v[s] += w * o.z_vol;
                let dr = o.z_ret - states[s].mu_r;
                let dv = o.z_vol - states[s].mu_v;
                sum_rr[s] += w * dr * dr;
                sum_vv[s] += w * dv * dv;
            }
        }

        let shrink = 0.72; // strong prior anchor + 28% empirical adaptation
        for s in 0..3 {
            let emp_mu_r = sum_r[s] / sum_w[s];
            let emp_mu_v = sum_v[s] / sum_w[s];
            let emp_std_r = (sum_rr[s] / sum_w[s]).sqrt().clamp(0.35, 2.80);
            let emp_std_v = (sum_vv[s] / sum_w[s]).sqrt().clamp(0.35, 2.80);

            states[s].mu_r = shrink * anchors[s].mu_r + (1.0 - shrink) * emp_mu_r;
            states[s].mu_v = shrink * anchors[s].mu_v + (1.0 - shrink) * emp_mu_v;
            states[s].std_r = shrink * anchors[s].std_r + (1.0 - shrink) * emp_std_r;
            states[s].std_v = shrink * anchors[s].std_v + (1.0 - shrink) * emp_std_v;
        }
        // Guarantee strict regime separation ordering
        states[0].mu_r = states[0].mu_r.max(0.15);
        states[0].mu_v = states[0].mu_v.min(-0.20);
        states[2].mu_r = states[2].mu_r.min(-0.20);
        states[2].mu_v = states[2].mu_v.max(0.45);
    }

    // Final exact log-space forward filter pass over t = 1..T
    let mut log_alpha = [(1.0_f64 / 3.0).ln(); 3];
    for &o in obs {
        log_alpha = hmm_forward_step(&log_alpha, &log_trans, &states, o);
    }

    softmax3(log_alpha)
}

fn hmm_forward_step(
    prev_log_alpha: &[f64; 3],
    log_trans: &[[f64; 3]; 3],
    states: &[BivariateGaussian; 3],
    obs: EmissionObs,
) -> [f64; 3] {
    let mut next = [0.0_f64; 3];
    for j in 0..3 {
        let pred = logsumexp3([
            prev_log_alpha[0] + log_trans[0][j],
            prev_log_alpha[1] + log_trans[1][j],
            prev_log_alpha[2] + log_trans[2][j],
        ]);
        next[j] = pred + states[j].log_pdf(obs);
    }
    let norm = logsumexp3(next);
    [next[0] - norm, next[1] - norm, next[2] - norm]
}

fn logsumexp3(xs: [f64; 3]) -> f64 {
    let m = xs[0].max(xs[1]).max(xs[2]);
    if !m.is_finite() {
        return -1e30;
    }
    m + ((xs[0] - m).exp() + (xs[1] - m).exp() + (xs[2] - m).exp()).ln()
}

fn softmax3(log_p: [f64; 3]) -> [f64; 3] {
    let lse = logsumexp3(log_p);
    let p0 = (log_p[0] - lse).exp().clamp(0.0, 1.0);
    let p1 = (log_p[1] - lse).exp().clamp(0.0, 1.0);
    let p2 = (log_p[2] - lse).exp().clamp(0.0, 1.0);
    let sum = (p0 + p1 + p2).max(1e-15);
    [p0 / sum, p1 / sum, p2 / sum]
}

fn normalize_exact_simplex(probs: [f64; 3]) -> (f64, f64, f64) {
    let sum = (probs[0] + probs[1] + probs[2]).max(1e-15);
    let r0 = ((probs[0] / sum) * 1_000_000.0).round() / 1_000_000.0;
    let r1 = ((probs[1] / sum) * 1_000_000.0).round() / 1_000_000.0;
    let r2 = ((probs[2] / sum) * 1_000_000.0).round() / 1_000_000.0;

    // Adjust largest probability component by residual delta so r0 + r1 + r2 == 1.0 within 1e-12
    if r0 >= r1 && r0 >= r2 {
        let adj0 = (1.0 - r1 - r2).clamp(0.0, 1.0);
        (adj0, r1, r2)
    } else if r1 >= r0 && r1 >= r2 {
        let adj1 = (1.0 - r0 - r2).clamp(0.0, 1.0);
        (r0, adj1, r2)
    } else {
        let adj2 = (1.0 - r0 - r1).clamp(0.0, 1.0);
        (r0, r1, adj2)
    }
}

#[derive(Debug, Clone, Copy)]
struct NigStats {
    mu: f64,
    kappa: f64,
    alpha: f64,
    beta: f64,
}

impl NigStats {
    fn prior() -> Self {
        Self {
            mu: 0.0,
            kappa: 0.5,
            alpha: 1.5,
            beta: 1.0,
        }
    }

    /// Conjugate Student-t log predictive density for Normal-Inverse-Gamma prior (Adams & MacKay 2007).
    fn log_predictive(&self, x: f64) -> f64 {
        let df = (2.0 * self.alpha).max(1.0);
        let scale_sq = (self.beta * (self.kappa + 1.0) / (self.alpha * self.kappa)).max(1e-6);
        let z2 = (x - self.mu) * (x - self.mu) / (df * scale_sq);

        ln_gamma(0.5 * (df + 1.0))
            - ln_gamma(0.5 * df)
            - 0.5 * (df * std::f64::consts::PI * scale_sq).ln()
            - 0.5 * (df + 1.0) * (1.0 + z2).ln()
    }

    fn update(self, x: f64) -> Self {
        let next_kappa = self.kappa + 1.0;
        let diff = x - self.mu;
        Self {
            mu: (self.kappa * self.mu + x) / next_kappa,
            kappa: next_kappa,
            alpha: self.alpha + 0.5,
            beta: self.beta + 0.5 * (self.kappa * diff * diff) / next_kappa,
        }
    }
}

/// Adams & MacKay (2007) Bayesian Online Changepoint Detection over bivariate `(z_ret, z_vol)`
/// returning posterior probability of an active structural regime break in `0.0..=1.0`.
fn run_adams_mackay_bocpd(obs: &[EmissionObs]) -> f64 {
    const MAX_RUN: usize = 96;
    const BREAK_HORIZON: usize = 4;

    let mut run_probs = vec![1.0_f64];
    let mut stats_r = vec![NigStats::prior()];
    let mut stats_v = vec![NigStats::prior()];
    let mut instant_break_bayes = 0.0_f64;

    for &o in obs {
        let cur_len = run_probs.len();
        let next_len = (cur_len + 1).min(MAX_RUN + 1);
        let mut next_probs = vec![0.0_f64; next_len];

        // Fresh post-changepoint prior predictive density
        let prior_pred = (NigStats::prior().log_predictive(o.z_ret)
            + NigStats::prior().log_predictive(o.z_vol))
        .clamp(-40.0, 20.0)
        .exp();

        let mut weighted_run_pred = 0.0;
        for r in 0..cur_len {
            let log_pi = stats_r[r].log_predictive(o.z_ret) + stats_v[r].log_predictive(o.z_vol);
            let pi_r = log_pi.clamp(-40.0, 20.0).exp();
            weighted_run_pred += run_probs[r] * pi_r;

            // Mature runs carry slightly higher structural hazard H(r) than brand-new runs
            let hazard = if r < 3 {
                0.015
            } else {
                (0.025 + 0.035 * ((r as f64) / 40.0).min(1.0)).clamp(0.015, 0.08)
            };

            next_probs[0] += run_probs[r] * pi_r * hazard;
            if r + 1 < next_len {
                next_probs[r + 1] += run_probs[r] * pi_r * (1.0 - hazard);
            } else {
                next_probs[next_len - 1] += run_probs[r] * pi_r * (1.0 - hazard);
            }
        }

        let norm: f64 = next_probs.iter().sum();
        if norm > 1e-30 && norm.is_finite() {
            for p in &mut next_probs {
                *p /= norm;
            }
        } else {
            next_probs.fill(0.0);
            next_probs[0] = 1.0;
        }

        // Instantaneous Bayes factor comparing fresh-regime prior vs prevailing run-length predictive
        let prior_hazard = 0.04;
        let bf_num = prior_hazard * prior_pred;
        let bf_den = bf_num + (1.0 - prior_hazard) * weighted_run_pred.max(1e-30);
        instant_break_bayes = (bf_num / bf_den).clamp(0.0, 1.0);

        // Conjugate NIG sufficient-statistic updates shifted by +1 run length
        let mut next_sr = Vec::with_capacity(next_len);
        let mut next_sv = Vec::with_capacity(next_len);
        next_sr.push(NigStats::prior());
        next_sv.push(NigStats::prior());
        for r in 0..(next_len - 1) {
            next_sr.push(stats_r[r].update(o.z_ret));
            next_sv.push(stats_v[r].update(o.z_vol));
        }

        run_probs = next_probs;
        stats_r = next_sr;
        stats_v = next_sv;
    }

    // Posterior mass on recent structural changepoint r_T <= BREAK_HORIZON blended with current-bar Bayes break
    let recent_mass: f64 = run_probs
        .iter()
        .take((BREAK_HORIZON + 1).min(run_probs.len()))
        .sum();
    (0.60 * recent_mass + 0.40 * instant_break_bayes).clamp(0.0, 1.0)
}

/// Lanczos approximation for $\ln \Gamma(z)$ (`z > 0`) in pure Rust.
fn ln_gamma(z: f64) -> f64 {
    const COEFFS: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if z < 0.5 {
        let pi = std::f64::consts::PI;
        return pi.ln() - (pi * z).sin().abs().max(1e-15).ln() - ln_gamma(1.0 - z);
    }
    let zm1 = z - 1.0;
    let mut x = COEFFS[0];
    for (i, &c) in COEFFS.iter().enumerate().skip(1) {
        x += c / (zm1 + (i as f64));
    }
    let t = zm1 + 7.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (zm1 + 0.5) * t.ln() - t + x.ln()
}

// =============================================================================
// Pure-Rust 2-Layer GELU -> tanh Dense Tensor MLP
// =============================================================================

struct Tensor2D {
    rows: usize,
    cols: usize,
    data: Vec<f64>,
}

impl Tensor2D {
    fn from_rows<const R: usize, const C: usize>(mat: &[[f64; C]; R]) -> Self {
        let mut data = Vec::with_capacity(R * C);
        for row in mat {
            data.extend_from_slice(row);
        }
        Self {
            rows: R,
            cols: C,
            data,
        }
    }

    fn matvec(&self, x: &[f64], bias: &[f64]) -> Vec<f64> {
        debug_assert_eq!(self.cols, x.len());
        debug_assert_eq!(self.rows, bias.len());
        let mut out = vec![0.0; self.rows];
        for (r, out_cell) in out.iter_mut().enumerate().take(self.rows) {
            let offset = r * self.cols;
            let row_slice = &self.data[offset..(offset + self.cols)];
            let mut acc = bias[r];
            for (&w, &xv) in row_slice.iter().zip(x.iter()) {
                acc += w * xv;
            }
            *out_cell = acc;
        }
        out
    }
}

#[inline]
fn gelu(x: f64) -> f64 {
    // Hendrycks & Gimpel (2016) Gaussian Error Linear Unit
    let sqrt_2_over_pi = 0.797_884_560_802_865_4_f64;
    let inner = sqrt_2_over_pi * (x + 0.044_715 * x * x * x);
    0.5 * x * (1.0 + inner.tanh())
}

fn layer_norm_inplace(v: &mut [f64]) {
    if v.is_empty() {
        return;
    }
    let mu = mean(v);
    let var = v.iter().map(|x| (x - mu) * (x - mu)).sum::<f64>() / (v.len() as f64);
    let inv_std = 1.0 / (var + 1e-5).sqrt();
    for x in v.iter_mut() {
        *x = (*x - mu) * inv_std;
    }
}

/// Evaluates a 2-Layer `8 -> 16 (LayerNorm + GELU) -> 1 (tanh)` Dense Tensor MLP with
/// online ridge-regularized readout calibration over the historical candle trajectory.
fn run_two_layer_tensor_mlp(candles: &[Candle], hmm_probs: &[f64; 3], bocpd_prob: f64) -> f64 {
    const IN_DIM: usize = 8;
    const HIDDEN_DIM: usize = 16;

    // Structured quantitative Layer-1 projection weights (16 hidden units x 8 microstructure inputs):
    // Inputs: [short_mom, med_trend, mean_rev, rsi_centered, clv_flow, vol_compression, regime_tilt, stability]
    const W1_RAW: [[f64; IN_DIM]; HIDDEN_DIM] = [
        [0.85, 0.45, -0.15, 0.30, 0.35, 0.25, 0.50, 0.30],
        [0.40, 0.85, -0.20, 0.25, 0.20, 0.30, 0.55, 0.35],
        [-0.20, -0.10, 0.90, -0.35, 0.25, 0.30, 0.05, 0.40],
        [0.35, 0.20, 0.10, 0.75, 0.55, 0.15, 0.25, 0.20],
        [0.30, 0.35, 0.15, 0.20, 0.90, 0.20, 0.30, 0.25],
        [0.65, 0.55, -0.30, 0.40, 0.40, -0.35, 0.60, -0.20],
        [-0.65, -0.50, 0.25, -0.45, -0.40, -0.40, -0.60, 0.15],
        [0.15, 0.25, 0.70, -0.25, 0.45, 0.45, 0.15, 0.50],
        [0.55, -0.25, 0.55, 0.15, 0.35, 0.20, 0.10, 0.30],
        [-0.45, 0.55, -0.35, -0.15, 0.25, 0.25, 0.20, 0.25],
        [0.50, 0.50, 0.00, 0.45, 0.50, 0.50, 0.45, 0.50],
        [-0.50, -0.45, -0.15, -0.50, -0.45, -0.30, -0.55, -0.20],
        [0.25, 0.60, 0.35, 0.10, 0.30, 0.55, 0.40, 0.45],
        [0.70, 0.15, -0.45, 0.55, 0.60, 0.10, 0.30, 0.20],
        [-0.30, -0.65, 0.40, -0.30, -0.25, -0.45, -0.50, 0.10],
        [0.20, 0.30, 0.30, 0.20, 0.40, 0.60, 0.65, 0.65],
    ];
    const B1: [f64; HIDDEN_DIM] = [
        0.05, 0.04, -0.02, 0.02, 0.03, -0.04, -0.05, 0.01, 0.00, 0.00, 0.06, -0.06, 0.03, 0.02,
        -0.03, 0.04,
    ];
    const W2_PRIOR: [f64; HIDDEN_DIM] = [
        0.34, 0.32, 0.22, 0.20, 0.26, 0.24, -0.30, 0.18, 0.14, 0.12, 0.28, -0.32, 0.20, 0.22,
        -0.26, 0.24,
    ];

    let w1 = Tensor2D::from_rows(&W1_RAW);
    let features = build_mlp_feature_trajectory(candles, hmm_probs, bocpd_prob);
    let n = candles.len();

    let forward_hidden = |feat: &[f64; IN_DIM]| -> [f64; HIDDEN_DIM] {
        let mut h = w1.matvec(feat, &B1);
        layer_norm_inplace(&mut h);
        let mut out = [0.0_f64; HIDDEN_DIM];
        for i in 0..HIDDEN_DIM {
            out[i] = gelu(h[i]);
        }
        out
    };

    // Online L2-regularized SGD fine-tuning of Layer-2 readout weights around W2_PRIOR
    let mut w2 = W2_PRIOR;
    let mut b2 = 0.0_f64;
    let lr = 0.018;
    let l2_shrink = 0.08;

    let mut close_rets = vec![0.0; n];
    for t in 1..n {
        let p0 = candles[t - 1].close.to_f64().max(1e-9);
        let p1 = candles[t].close.to_f64().max(1e-9);
        close_rets[t] = (p1 / p0) - 1.0;
    }
    let ret_scale = sample_std(&close_rets[1..]).max(1e-4);

    for t in 4..(n - 1) {
        let h_t = forward_hidden(&features[t]);
        let mut logit = b2;
        for j in 0..HIDDEN_DIM {
            logit += w2[j] * h_t[j];
        }
        let pred = logit.tanh();
        let target = (close_rets[t + 1] / (1.5 * ret_scale)).clamp(-1.0, 1.0);
        let err = pred - target;
        let d_tanh = (1.0 - pred * pred).max(0.05);
        let grad_common = err * d_tanh;

        for j in 0..HIDDEN_DIM {
            let reg = l2_shrink * (w2[j] - W2_PRIOR[j]);
            w2[j] = (w2[j] - lr * (grad_common * h_t[j] + reg)).clamp(-1.2, 1.2);
        }
        b2 = (b2 - lr * (grad_common + l2_shrink * b2)).clamp(-0.35, 0.35);
    }

    // Final inference on latest bar T - 1
    let h_last = forward_hidden(&features[n - 1]);
    let mut final_logit = b2;
    for j in 0..HIDDEN_DIM {
        final_logit += w2[j] * h_last[j];
    }
    (final_logit * 0.85).tanh().clamp(-1.0, 1.0)
}

fn build_mlp_feature_trajectory(
    candles: &[Candle],
    hmm_probs: &[f64; 3],
    bocpd_prob: f64,
) -> Vec<[f64; 8]> {
    let n = candles.len();
    let mut close = Vec::with_capacity(n);
    let mut high = Vec::with_capacity(n);
    let mut low = Vec::with_capacity(n);
    let mut vol = Vec::with_capacity(n);

    for c in candles {
        let o = c.open.to_f64().max(1e-9);
        let h = c.high.to_f64().max(o);
        let l = c.low.to_f64().clamp(1e-9, h);
        let cl = c.close.to_f64().clamp(l, h);
        close.push(cl);
        high.push(h);
        low.push(l);
        vol.push(c.volume.to_f64().max(1e-6));
    }

    let ema_fast = ema_series(&close, 6);
    let ema_med = ema_series(&close, 18);
    let ema_slow = ema_series(&close, 34.min(n));
    let atr_short = atr_series(&high, &low, &close, 8);
    let atr_long = atr_series(&high, &low, &close, 24.min(n));
    let rsi = rsi_series(&close, 14.min(n));
    let vol_avg = ema_series(&vol, 14.min(n));

    let regime_tilt = (hmm_probs[0] - hmm_probs[2]).clamp(-1.0, 1.0);
    let stability = (1.0 - 2.0 * bocpd_prob).clamp(-1.0, 1.0);

    let mut clv_flow = vec![0.0; n];
    for i in 0..n {
        let span = (high[i] - low[i]).max(1e-9);
        let clv = ((close[i] - low[i]) - (high[i] - close[i])) / span;
        let vr = (vol[i] / vol_avg[i].max(1e-9)).clamp(0.4, 2.5);
        clv_flow[i] = clv * vr;
    }
    let clv_smooth = ema_series(&clv_flow, 6);

    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let atr_s = atr_short[i].max(1e-9);
        let atr_l = atr_long[i].max(1e-9);

        let f_short_mom = ((ema_fast[i] - ema_med[i]) / atr_s).clamp(-2.5, 2.5) / 2.5;
        let f_med_trend = ((ema_med[i] - ema_slow[i]) / (1.5 * atr_l)).clamp(-2.5, 2.5) / 2.5;
        let f_mean_rev = (-(close[i] - ema_med[i]) / (1.8 * atr_s)).clamp(-2.5, 2.5) / 2.5;
        let f_rsi = ((rsi[i] - 50.0) / 30.0).clamp(-1.0, 1.0);
        let f_clv = clv_smooth[i].clamp(-1.5, 1.5) / 1.5;
        let f_vol_comp = (1.0 - (atr_s / atr_l)).clamp(-1.0, 1.0);

        out.push([
            f_short_mom,
            f_med_trend,
            f_mean_rev,
            f_rsi,
            f_clv,
            f_vol_comp,
            regime_tilt,
            stability,
        ]);
    }
    out
}

fn ema_series(src: &[f64], win: usize) -> Vec<f64> {
    if src.is_empty() {
        return Vec::new();
    }
    let k = 2.0 / ((win.max(1) as f64) + 1.0);
    let mut out = Vec::with_capacity(src.len());
    let mut prev = src[0];
    out.push(prev);
    for &x in src.iter().skip(1) {
        prev = x * k + prev * (1.0 - k);
        out.push(prev);
    }
    out
}

fn atr_series(high: &[f64], low: &[f64], close: &[f64], win: usize) -> Vec<f64> {
    let n = close.len();
    let mut out = vec![0.0; n];
    if n == 0 {
        return out;
    }
    let w = win.max(1) as f64;
    let mut prev = (high[0] - low[0]).max(1e-8);
    out[0] = prev;
    for i in 1..n {
        let tr = (high[i] - low[i])
            .max((high[i] - close[i - 1]).abs())
            .max((low[i] - close[i - 1]).abs());
        prev = ((prev * (w - 1.0)) + tr) / w;
        out[i] = prev.max(1e-8);
    }
    out
}

fn rsi_series(close: &[f64], win: usize) -> Vec<f64> {
    let n = close.len();
    let mut out = vec![50.0; n];
    if n <= 1 {
        return out;
    }
    let w = win.max(2) as f64;
    let mut avg_gain = 0.0;
    let mut avg_loss = 0.0;
    for i in 1..n {
        let diff = close[i] - close[i - 1];
        let g = diff.max(0.0);
        let l = (-diff).max(0.0);
        if i <= win.max(2) {
            avg_gain += g / w;
            avg_loss += l / w;
        } else {
            avg_gain = (avg_gain * (w - 1.0) + g) / w;
            avg_loss = (avg_loss * (w - 1.0) + l) / w;
        }
        out[i] = if avg_loss < 1e-12 {
            if avg_gain < 1e-12 {
                50.0
            } else {
                100.0
            }
        } else {
            100.0 - (100.0 / (1.0 + avg_gain / avg_loss))
        };
    }
    out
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

fn round4(x: f64) -> f64 {
    if x.is_finite() {
        (x * 10_000.0).round() / 10_000.0
    } else {
        0.0
    }
}
