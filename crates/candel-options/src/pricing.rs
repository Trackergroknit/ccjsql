// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Exact Black-Scholes-Merton (`BSM`), Barone-Adesi-Whaley (1987) Quadratic American Pricing,
//! and Full 1st-, 2nd- & 3rd-Order Greeks (`Delta`, `Gamma`, `Theta`, `Vega`, `Rho`, `Vanna`,
//! `Charm`, `Vomma`, `Speed`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKind {
    Call,
    Put,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExerciseStyle {
    #[default]
    American,
    European,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct OptionContractInput {
    pub spot: f64,
    pub strike: f64,
    /// Time to expiration in years (e.g. `30.0 / 365.0`)
    pub time_years: f64,
    /// Annualized implied volatility as decimal (e.g. `0.38` for `38%`)
    pub vol: f64,
    /// Continuous risk-free interest rate (e.g. `0.045`)
    pub rate: f64,
    /// Continuous dividend or perp funding yield (e.g. `0.005`)
    pub div_yield: f64,
    pub kind: OptionKind,
    #[serde(default)]
    pub style: ExerciseStyle,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct OptionGreeks {
    /// $\Delta = \partial V / \partial S$
    pub delta: f64,
    /// $\Gamma = \partial^2 V / \partial S^2$
    pub gamma: f64,
    /// $\Theta$ per calendar day ($\partial V / \partial t / 365$)
    pub theta_per_day: f64,
    /// $\nu$ per +1.0% IV move ($\partial V / \partial \sigma / 100$)
    pub vega_per_1pct: f64,
    /// $\rho$ per +1.0% rate move ($\partial V / \partial r / 100$)
    pub rho_per_1pct: f64,
    /// 2nd-order cross Greek: $\text{Vanna} = \partial \Delta / \partial \sigma$ (per +1% IV)
    pub vanna: f64,
    /// 2nd-order time-delta bleed: $\text{Charm} = -\partial \Delta / \partial \tau / 365$ (per day)
    pub charm_per_day: f64,
    /// 2nd-order vol convexity: $\text{Vomma (Volga)} = \partial^2 V / \partial \sigma^2 / 10000$
    pub vomma: f64,
    /// 3rd-order spot convexity: $\text{Speed} = \partial \Gamma / \partial S$
    pub speed: f64,
}

impl OptionGreeks {
    pub fn scale(&self, factor: f64) -> Self {
        Self {
            delta: self.delta * factor,
            gamma: self.gamma * factor,
            theta_per_day: self.theta_per_day * factor,
            vega_per_1pct: self.vega_per_1pct * factor,
            rho_per_1pct: self.rho_per_1pct * factor,
            vanna: self.vanna * factor,
            charm_per_day: self.charm_per_day * factor,
            vomma: self.vomma * factor,
            speed: self.speed * factor,
        }
    }

    pub fn add_assign(&mut self, other: &Self) {
        self.delta += other.delta;
        self.gamma += other.gamma;
        self.theta_per_day += other.theta_per_day;
        self.vega_per_1pct += other.vega_per_1pct;
        self.rho_per_1pct += other.rho_per_1pct;
        self.vanna += other.vanna;
        self.charm_per_day += other.charm_per_day;
        self.vomma += other.vomma;
        self.speed += other.speed;
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct OptionValuation {
    pub price: f64,
    pub european_price: f64,
    pub early_exercise_premium: f64,
    pub intrinsic_value: f64,
    pub extrinsic_value: f64,
    pub greeks: OptionGreeks,
}

#[inline]
pub fn norm_pdf(x: f64) -> f64 {
    const INV_SQRT_2PI: f64 = 0.398_942_280_401_432_7;
    INV_SQRT_2PI * (-0.5 * x * x).exp()
}

#[inline]
pub fn norm_cdf(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.3275911 * z);
    let poly = t
        * (0.254829592
            + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    let erf = 1.0 - poly * (-z * z).exp();
    0.5 * (1.0 + sign * erf)
}

#[inline]
pub fn intrinsic(spot: f64, strike: f64, kind: OptionKind) -> f64 {
    match kind {
        OptionKind::Call => (spot - strike).max(0.0),
        OptionKind::Put => (strike - spot).max(0.0),
    }
}

/// Closed-form Black-Scholes-Merton European option price.
pub fn bsm_european_price(inp: &OptionContractInput) -> f64 {
    let s = inp.spot.max(1e-8);
    let k = inp.strike.max(1e-8);
    if inp.time_years <= 1e-8 || inp.vol <= 1e-6 {
        return intrinsic(s, k, inp.kind);
    }
    let t = inp.time_years;
    let sig = inp.vol;
    let sqrt_t = t.sqrt();
    let d1 = ((s / k).ln() + (inp.rate - inp.div_yield + 0.5 * sig * sig) * t) / (sig * sqrt_t);
    let d2 = d1 - sig * sqrt_t;
    let df_r = (-inp.rate * t).exp();
    let df_q = (-inp.div_yield * t).exp();

    match inp.kind {
        OptionKind::Call => s * df_q * norm_cdf(d1) - k * df_r * norm_cdf(d2),
        OptionKind::Put => k * df_r * norm_cdf(-d2) - s * df_q * norm_cdf(-d1),
    }
    .max(0.0)
}

/// Barone-Adesi & Whaley (1987, *Journal of Finance*) quadratic American early-exercise pricer.
pub fn baw_american_price(inp: &OptionContractInput) -> f64 {
    let euro = bsm_european_price(inp);
    let s = inp.spot.max(1e-8);
    let k = inp.strike.max(1e-8);
    let intr = intrinsic(s, k, inp.kind);

    if inp.time_years <= 1e-6 || inp.vol <= 1e-5 {
        return intr;
    }

    // American Call on non-dividend-paying asset never exercises early when r >= 0
    if inp.kind == OptionKind::Call && inp.div_yield <= 1e-7 {
        return euro.max(intr);
    }
    // If r <= 0 for American Put, early exercise is suboptimal
    if inp.kind == OptionKind::Put && inp.rate <= 1e-7 {
        return euro.max(intr);
    }

    let t = inp.time_years;
    let sig = inp.vol;
    let sig2 = sig * sig;
    let r = inp.rate.max(1e-5);
    let b = inp.rate - inp.div_yield; // cost of carry

    let m = 2.0 * r / sig2;
    let n = 2.0 * b / sig2;
    let k_h = (1.0 - (-r * t).exp()).max(1e-8);
    let disc = ((n - 1.0) * (n - 1.0) + (4.0 * m / k_h)).max(0.0).sqrt();
    let df_q = (-inp.div_yield * t).exp();
    let sqrt_t = t.sqrt();

    match inp.kind {
        OptionKind::Call => {
            let q2 = 0.5 * (-(n - 1.0) + disc);
            if q2 <= 1.0001 {
                return euro.max(intr);
            }
            // Newton-Raphson for critical call exercise boundary S*
            let mut s_star = k * (q2 / (q2 - 1.0)).clamp(1.02, 4.0);
            for _ in 0..24 {
                let c_in = OptionContractInput {
                    spot: s_star,
                    style: ExerciseStyle::European,
                    ..*inp
                };
                let c_val = bsm_european_price(&c_in);
                let d1 = ((s_star / k).ln() + (b + 0.5 * sig2) * t) / (sig * sqrt_t);
                let lhs = s_star - k;
                let rhs = c_val + (1.0 - df_q * norm_cdf(d1)) * (s_star / q2);
                let err = lhs - rhs;
                if err.abs() < 1e-6 {
                    break;
                }
                let bi = df_q * norm_cdf(d1) * (1.0 - 1.0 / q2)
                    + (1.0 - (df_q * norm_pdf(d1)) / (sig * sqrt_t)) / q2;
                let slope = (1.0 - bi).abs().max(1e-4);
                s_star = (s_star - err / slope).max(k * 1.0001);
            }

            if s >= s_star {
                s - k
            } else {
                let d1_star = ((s_star / k).ln() + (b + 0.5 * sig2) * t) / (sig * sqrt_t);
                let a2 = (s_star / q2) * (1.0 - df_q * norm_cdf(d1_star));
                (euro + a2 * (s / s_star).powf(q2)).max(intr)
            }
        }
        OptionKind::Put => {
            let q1 = 0.5 * (-(n - 1.0) - disc);
            if q1 >= -0.0001 {
                return euro.max(intr);
            }
            // Newton-Raphson for critical put exercise boundary S**
            let mut s_star = k * (q1 / (q1 - 1.0)).clamp(0.20, 0.98);
            for _ in 0..24 {
                let p_in = OptionContractInput {
                    spot: s_star,
                    style: ExerciseStyle::European,
                    ..*inp
                };
                let p_val = bsm_european_price(&p_in);
                let d1 = ((s_star / k).ln() + (b + 0.5 * sig2) * t) / (sig * sqrt_t);
                let lhs = k - s_star;
                let rhs = p_val - (1.0 - df_q * norm_cdf(-d1)) * (s_star / q1);
                let err = lhs - rhs;
                if err.abs() < 1e-6 {
                    break;
                }
                let bi = -df_q * norm_cdf(-d1) * (1.0 - 1.0 / q1)
                    - (1.0 + (df_q * norm_pdf(-d1)) / (sig * sqrt_t)) / q1;
                let slope = (-1.0 - bi).abs().max(1e-4);
                s_star = (s_star + err / slope).clamp(k * 0.05, k * 0.9999);
            }

            if s <= s_star {
                k - s
            } else {
                let d1_star = ((s_star / k).ln() + (b + 0.5 * sig2) * t) / (sig * sqrt_t);
                let a1 = -(s_star / q1) * (1.0 - df_q * norm_cdf(-d1_star));
                (euro + a1 * (s / s_star).powf(q1)).max(intr)
            }
        }
    }
}

/// Computes exact valuation + analytical 1st-, 2nd- & 3rd-order Greeks (`Δ, Γ, Θ, ν, ρ, Vanna, Charm, Vomma, Speed`).
pub fn price_option_full(inp: &OptionContractInput) -> OptionValuation {
    let s = inp.spot.max(1e-8);
    let k = inp.strike.max(1e-8);
    let intr = intrinsic(s, k, inp.kind);
    let euro = bsm_european_price(inp);
    let price = match inp.style {
        ExerciseStyle::European => euro,
        ExerciseStyle::American => baw_american_price(inp),
    };

    if inp.time_years <= 1e-6 || inp.vol <= 1e-5 {
        let delta = match inp.kind {
            OptionKind::Call => {
                if s > k {
                    1.0
                } else {
                    0.0
                }
            }
            OptionKind::Put => {
                if s < k {
                    -1.0
                } else {
                    0.0
                }
            }
        };
        return OptionValuation {
            price,
            european_price: euro,
            early_exercise_premium: (price - euro).max(0.0),
            intrinsic_value: intr,
            extrinsic_value: (price - intr).max(0.0),
            greeks: OptionGreeks {
                delta,
                ..Default::default()
            },
        };
    }

    let t = inp.time_years;
    let sig = inp.vol;
    let r = inp.rate;
    let q = inp.div_yield;
    let sqrt_t = t.sqrt();
    let d1 = ((s / k).ln() + (r - q + 0.5 * sig * sig) * t) / (sig * sqrt_t);
    let d2 = d1 - sig * sqrt_t;
    let pdf_d1 = norm_pdf(d1);
    let df_r = (-r * t).exp();
    let df_q = (-q * t).exp();

    let (delta, theta_yr, rho_raw, charm_yr) = match inp.kind {
        OptionKind::Call => {
            let nd1 = norm_cdf(d1);
            let nd2 = norm_cdf(d2);
            let del = df_q * nd1;
            let th = -(s * df_q * pdf_d1 * sig) / (2.0 * sqrt_t) - r * k * df_r * nd2
                + q * s * df_q * nd1;
            let rh = k * t * df_r * nd2;
            let ch = q * df_q * nd1
                - df_q * pdf_d1 * (2.0 * (r - q) * t - d2 * sig * sqrt_t)
                    / (2.0 * t * sig * sqrt_t);
            (del, th, rh, ch)
        }
        OptionKind::Put => {
            let n_minus_d1 = norm_cdf(-d1);
            let n_minus_d2 = norm_cdf(-d2);
            let del = -df_q * n_minus_d1;
            let th = -(s * df_q * pdf_d1 * sig) / (2.0 * sqrt_t) + r * k * df_r * n_minus_d2
                - q * s * df_q * n_minus_d1;
            let rh = -k * t * df_r * n_minus_d2;
            let ch = -q * df_q * n_minus_d1
                - df_q * pdf_d1 * (2.0 * (r - q) * t - d2 * sig * sqrt_t)
                    / (2.0 * t * sig * sqrt_t);
            (del, th, rh, ch)
        }
    };

    let gamma = (df_q * pdf_d1) / (s * sig * sqrt_t);
    let vega_raw = s * df_q * pdf_d1 * sqrt_t;
    // Vanna = d(Delta)/d(sigma) scaled per +1% IV move
    let vanna = (-df_q * pdf_d1 * (d2 / sig)) * 0.01;
    // Vomma (Volga) = d^2V / d(sigma)^2 scaled per (1% IV)^2
    let vomma = (vega_raw * (d1 * d2) / sig) * 0.0001;
    // Speed = d(Gamma) / dS
    let speed = -(gamma / s) * (d1 / (sig * sqrt_t) + 1.0);

    OptionValuation {
        price,
        european_price: euro,
        early_exercise_premium: (price - euro).max(0.0),
        intrinsic_value: intr,
        extrinsic_value: (price - intr).max(0.0),
        greeks: OptionGreeks {
            delta,
            gamma,
            theta_per_day: theta_yr / 365.0,
            vega_per_1pct: vega_raw * 0.01,
            rho_per_1pct: rho_raw * 0.01,
            vanna,
            charm_per_day: charm_yr / 365.0,
            vomma,
            speed,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bsm_put_call_parity_and_baw_american_put_premium_hold() {
        let call_in = OptionContractInput {
            spot: 100.0,
            strike: 100.0,
            time_years: 0.5,
            vol: 0.25,
            rate: 0.05,
            div_yield: 0.01,
            kind: OptionKind::Call,
            style: ExerciseStyle::European,
        };
        let put_in = OptionContractInput {
            kind: OptionKind::Put,
            ..call_in
        };
        let c = price_option_full(&call_in);
        let p = price_option_full(&put_in);

        // Put-Call Parity: C - P = S*e^(-qT) - K*e^(-rT)
        let lhs = c.european_price - p.european_price;
        let rhs = 100.0 * (-0.01f64 * 0.5).exp() - 100.0 * (-0.05f64 * 0.5).exp();
        assert!(
            (lhs - rhs).abs() < 1e-6,
            "put-call parity mismatch: {lhs} vs {rhs}"
        );
        assert!(c.greeks.gamma > 0.0 && c.greeks.vega_per_1pct > 0.0);

        // Deep ITM American Put must carry strictly positive early-exercise premium over European Put
        let am_put = price_option_full(&OptionContractInput {
            spot: 72.0,
            strike: 100.0,
            time_years: 1.0,
            vol: 0.22,
            rate: 0.06,
            div_yield: 0.0,
            kind: OptionKind::Put,
            style: ExerciseStyle::American,
        });
        assert!(am_put.price >= 28.0);
        assert!(
            am_put.early_exercise_premium > 0.25,
            "expected >$0.25 American put early exercise premium, got {}",
            am_put.early_exercise_premium
        );
    }
}
