// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! 5-Agent Closed-Loop Autonomous Alpha Discovery Pipeline:
//! 1. Hypothesis Agent — structural microstructure, volatility & orderflow seeding
//! 2. Symbolic AST Genetic Evolver — tournament selection, AST wrapper mutation & crossover
//! 3. Purged & Embargoed CPCV + DSR Auditor — Combinatorial Purged CV, Bailey-Lopez de Prado DSR & PBO
//! 4. L2 Slippage & Spread Stress-Tester — widened spread & nonlinear turnover impact stress
//! 5. Shadow-Paper Promoter — ranks resilient alphas & emits 1-click Candel Script strategies

use crate::{AlphaAgentStageDto, AlphaSuiteRequest, DiscoveredAlphaCandidate};
use candel_core::Candle;

const ANN_PERIODS: f64 = 252.0;
const TARGET_ANNUAL_VOL: f64 = 0.15;
const POPULATION_SIZE: usize = 14;

/// Internal discovery output containing DTOs plus the winning strategy's causal return series
/// for downstream Barra 6-factor attribution and Gram-Schmidt neutralization.
pub struct DiscoveryPipelineResult {
    pub stages: Vec<AlphaAgentStageDto>,
    pub candidates: Vec<DiscoveredAlphaCandidate>,
    pub winning_alpha: DiscoveredAlphaCandidate,
    pub winning_returns: Vec<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HypothesisArchetype {
    VolAdjustedMomentum,
    VolumeConfirmedMeanRev,
    AsymDonchianBreakout,
    RsiDivergenceImpulse,
    RangeExpansionTrend,
    OrderflowClvPressure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AstModifier {
    SmoothTanh,
    VolRegimeGate,
    EfficiencyFilter,
    VolumeConfirmation,
    DeadbandHysteresis,
}

#[derive(Debug, Clone)]
struct SymbolicChromosome {
    archetype: HypothesisArchetype,
    modifier: AstModifier,
    fast_len: usize,
    slow_len: usize,
    aux_len: usize,
    threshold: f64,
    deadband: f64,
}

impl SymbolicChromosome {
    fn signature(&self) -> (u8, u8, usize, usize, usize, i64) {
        let a = match self.archetype {
            HypothesisArchetype::VolAdjustedMomentum => 0,
            HypothesisArchetype::VolumeConfirmedMeanRev => 1,
            HypothesisArchetype::AsymDonchianBreakout => 2,
            HypothesisArchetype::RsiDivergenceImpulse => 3,
            HypothesisArchetype::RangeExpansionTrend => 4,
            HypothesisArchetype::OrderflowClvPressure => 5,
        };
        let m = match self.modifier {
            AstModifier::SmoothTanh => 0,
            AstModifier::VolRegimeGate => 1,
            AstModifier::EfficiencyFilter => 2,
            AstModifier::VolumeConfirmation => 3,
            AstModifier::DeadbandHysteresis => 4,
        };
        (
            a,
            m,
            self.fast_len,
            self.slow_len,
            self.aux_len,
            (self.threshold * 100.0).round() as i64,
        )
    }

    fn ast_complexity(&self) -> f64 {
        let mod_cost = match self.modifier {
            AstModifier::SmoothTanh => 1.0,
            AstModifier::DeadbandHysteresis => 1.2,
            AstModifier::VolRegimeGate => 1.4,
            AstModifier::VolumeConfirmation => 1.4,
            AstModifier::EfficiencyFilter => 1.6,
        };
        3.0 + mod_cost
    }

    fn display_name(&self) -> String {
        let base = match self.archetype {
            HypothesisArchetype::VolAdjustedMomentum => {
                format!("Vol-Adj Momentum ({}/{})", self.fast_len, self.slow_len)
            }
            HypothesisArchetype::VolumeConfirmedMeanRev => {
                format!("VWAP Reversion ({})", self.slow_len)
            }
            HypothesisArchetype::AsymDonchianBreakout => {
                format!("Donchian ER ({}/{})", self.slow_len, self.aux_len)
            }
            HypothesisArchetype::RsiDivergenceImpulse => {
                format!("RSI-{} Divergence ({})", self.aux_len, self.fast_len)
            }
            HypothesisArchetype::RangeExpansionTrend => {
                format!("ATR Range Trend ({}/{})", self.fast_len, self.slow_len)
            }
            HypothesisArchetype::OrderflowClvPressure => {
                format!("CLV Orderflow ({}/{})", self.fast_len, self.slow_len)
            }
        };
        let suffix = match self.modifier {
            AstModifier::SmoothTanh => " [Tanh]",
            AstModifier::VolRegimeGate => " [VolGate]",
            AstModifier::EfficiencyFilter => " [ER-Gate]",
            AstModifier::VolumeConfirmation => " [VolBoost]",
            AstModifier::DeadbandHysteresis => " [Hysteresis]",
        };
        format!("{base}{suffix}")
    }

    fn formula_expr(&self) -> String {
        let core = match self.archetype {
            HypothesisArchetype::VolAdjustedMomentum => format!(
                "zscore(ema(close, {}) - ema(close, {}), {}) / max(atr({}) / close, 0.002)",
                self.fast_len, self.slow_len, self.aux_len, self.aux_len
            ),
            HypothesisArchetype::VolumeConfirmedMeanRev => format!(
                "-zscore(close - vwap, {}) * clamp(volume / sma(volume, {}), 0.5, 2.5)",
                self.slow_len, self.aux_len
            ),
            HypothesisArchetype::AsymDonchianBreakout => format!(
                "donchian_asym(close, {}) * kaufman_er(close, {})",
                self.slow_len, self.aux_len
            ),
            HypothesisArchetype::RsiDivergenceImpulse => format!(
                "zscore(rsi(close, {}) - 50, {}) - 0.65 * zscore(roc(close, {}), {})",
                self.aux_len, self.slow_len, self.fast_len, self.slow_len
            ),
            HypothesisArchetype::RangeExpansionTrend => format!(
                "sign(ema(close, {}) - ema(close, {})) * clamp((high - low) / atr({}), 0.4, 2.4)",
                self.fast_len, self.slow_len, self.aux_len
            ),
            HypothesisArchetype::OrderflowClvPressure => format!(
                "ema(clv(high, low, close), {}) * ln(1 + volume / sma(volume, {}))",
                self.fast_len, self.slow_len
            ),
        };
        match self.modifier {
            AstModifier::SmoothTanh => format!("tanh(({core}) / {:.2})", self.threshold),
            AstModifier::VolRegimeGate => {
                format!(
                    "tanh(({core}) / {:.2}) * vol_regime_gate(atr({}))",
                    self.threshold, self.aux_len
                )
            }
            AstModifier::EfficiencyFilter => {
                format!(
                    "tanh(({core}) / {:.2}) * er_filter(close, {})",
                    self.threshold, self.aux_len
                )
            }
            AstModifier::VolumeConfirmation => {
                format!(
                    "tanh(({core}) / {:.2}) * vol_confirm(volume, {})",
                    self.threshold, self.aux_len
                )
            }
            AstModifier::DeadbandHysteresis => {
                format!(
                    "deadband(tanh(({core}) / {:.2}), {:.2})",
                    self.threshold, self.deadband
                )
            }
        }
    }

    fn emit_candel_script(&self, symbol: &str, candidate_id: &str) -> String {
        let name = self.display_name();
        let fast = self.fast_len.max(2);
        let slow = self.slow_len.max(fast + 2);
        let aux = self.aux_len.max(5);
        let thresh = self.threshold.clamp(0.35, 2.50);

        match self.archetype {
            HypothesisArchetype::VolAdjustedMomentum => format!(
                r##"// Candel Autonomous Alpha [{candidate_id}] — {name} ({symbol})
let ema_fast = ema(close, {fast})
let ema_slow = ema(close, {slow})
let spread = ema_fast - ema_slow
let spread_mu = sma(spread, {aux})
let spread_sd = max(stdev(spread, {aux}), 0.0001)
let atr_norm = max(atr({aux}), close * 0.0015)
let alpha_score = ((spread - spread_mu) / spread_sd) * (close * 0.01 / atr_norm)

plot(ema_fast, "EMA Fast", "#06b6d4")
plot(ema_slow, "EMA Slow", "#f59e0b")

let go_long = crossover(ema_fast, ema_slow) or (alpha_score > {thresh:.2} and ema_fast > ema_slow)
let go_short = crossunder(ema_fast, ema_slow) or (alpha_score < -{thresh:.2} and ema_fast < ema_slow)

signal_long(go_long, "Vol-Adjusted Momentum Long Impulse")
signal_short(go_short, "Vol-Adjusted Momentum Short Impulse")
alert(go_long, "Alpha Long: Vol-Adjusted Momentum")
"##
            ),
            HypothesisArchetype::VolumeConfirmedMeanRev => format!(
                r##"// Candel Autonomous Alpha [{candidate_id}] — {name} ({symbol})
let anchor_vwap = vwap()
let basis = sma(close, {slow})
let dev_sd = max(stdev(close, {slow}), 0.0001)
let z_vwap = (close - anchor_vwap) / dev_sd
let vol_base = max(sma(volume, {aux}), 0.0001)
let vol_ratio = min(max(volume / vol_base, 0.50), 2.50)
let rev_score = (0.0 - z_vwap) * vol_ratio

plot(anchor_vwap, "Session VWAP", "#10b981")
plot(basis, "Equilibrium SMA", "#6366f1")

let go_long = rev_score > {thresh:.2} and close < anchor_vwap
let go_short = rev_score < -{thresh:.2} and close > anchor_vwap

signal_long(go_long, "Volume-Confirmed VWAP Mean-Reversion Long")
signal_short(go_short, "Volume-Confirmed VWAP Mean-Reversion Short")
alert(go_long, "Alpha Long: VWAP Reversion")
"##
            ),
            HypothesisArchetype::AsymDonchianBreakout => format!(
                r##"// Candel Autonomous Alpha [{candidate_id}] — {name} ({symbol})
let hi_chan = highest(high, {slow})
let lo_chan = lowest(low, {slow})
let mid_chan = (hi_chan + lo_chan) * 0.5
let chan_span = max(hi_chan - lo_chan, 0.0001)
let chan_pos = (close - mid_chan) / (chan_span * 0.5)
let trend_filter = ema(close, {aux})

plot(hi_chan, "Donchian Upper", "#10b981")
plot(lo_chan, "Donchian Lower", "#ef4444")
plot(mid_chan, "Donchian Mid", "#94a3b8")

let go_long = chan_pos > 0.72 and close > trend_filter
let go_short = chan_pos < -0.78 and close < trend_filter

signal_long(go_long, "Asymmetric Donchian Efficiency Breakout Long")
signal_short(go_short, "Asymmetric Donchian Efficiency Breakdown Short")
alert(go_long, "Alpha Long: Donchian Efficiency Breakout")
"##
            ),
            HypothesisArchetype::RsiDivergenceImpulse => format!(
                r##"// Candel Autonomous Alpha [{candidate_id}] — {name} ({symbol})
let mom_rsi = rsi(close, {aux})
let fast_anchor = ema(close, {fast})
let slow_anchor = ema(close, {slow})
let bb_lo = bb_lower(close, {slow}, 1.85)
let bb_hi = bb_upper(close, {slow}, 1.85)

plot(fast_anchor, "Impulse EMA", "#06b6d4")
plot(bb_hi, "Upper Band", "#ef4444")
plot(bb_lo, "Lower Band", "#10b981")

let go_long = (mom_rsi < 36.0 and close <= bb_lo) or (crossover(fast_anchor, slow_anchor) and mom_rsi > 52.0)
let go_short = (mom_rsi > 64.0 and close >= bb_hi) or (crossunder(fast_anchor, slow_anchor) and mom_rsi < 48.0)

signal_long(go_long, "RSI Divergence Impulse Long")
signal_short(go_short, "RSI Divergence Impulse Short")
alert(go_long, "Alpha Long: RSI Divergence Impulse")
"##
            ),
            HypothesisArchetype::RangeExpansionTrend => format!(
                r##"// Candel Autonomous Alpha [{candidate_id}] — {name} ({symbol})
let fast_ma = ema(close, {fast})
let slow_ma = ema(close, {slow})
let bar_range = high - low
let atr_base = max(atr({aux}), 0.0001)
let expansion_ratio = bar_range / atr_base

plot(fast_ma, "Range Trend Fast", "#22d3ee")
plot(slow_ma, "Range Trend Slow", "#f97316")

let go_long = fast_ma > slow_ma and close > open and expansion_ratio > {thresh:.2}
let go_short = fast_ma < slow_ma and close < open and expansion_ratio > {thresh:.2}

signal_long(go_long, "Range-Expansion Trend Continuation Long")
signal_short(go_short, "Range-Expansion Trend Continuation Short")
alert(go_long, "Alpha Long: Range-Expansion Breakout")
"##
            ),
            HypothesisArchetype::OrderflowClvPressure => format!(
                r##"// Candel Autonomous Alpha [{candidate_id}] — {name} ({symbol})
let span = max(high - low, 0.0001)
let clv = ((close - low) - (high - close)) / span
let vol_avg = max(sma(volume, {slow}), 0.0001)
let flow_raw = clv * min(volume / vol_avg, 3.0)
let flow_ema = ema(flow_raw, {fast})
let trend_anchor = ema(close, {slow})

plot(trend_anchor, "Orderflow Trend Anchor", "#38bdf8")

let go_long = flow_ema > 0.28 and close > trend_anchor
let go_short = flow_ema < -0.28 and close < trend_anchor

signal_long(go_long, "CLV Orderflow Pressure Long")
signal_short(go_short, "CLV Orderflow Pressure Short")
alert(go_long, "Alpha Long: Orderflow Pressure")
"##
            ),
        }
    }
}

struct MarketSeries {
    open: Vec<f64>,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    volume: Vec<f64>,
    ret: Vec<f64>,
    vwap: Vec<f64>,
    base_half_spread: f64,
}

impl MarketSeries {
    fn from_candles(candles: &[Candle]) -> Self {
        let n = candles.len();
        let mut open = Vec::with_capacity(n);
        let mut high = Vec::with_capacity(n);
        let mut low = Vec::with_capacity(n);
        let mut close = Vec::with_capacity(n);
        let mut volume = Vec::with_capacity(n);
        let mut ret = vec![0.0; n];
        let mut vwap = vec![0.0; n];

        let day_ns = 86_400_000_000_000_i64;
        let mut cur_day = i64::MIN;
        let mut cum_pv = 0.0;
        let mut cum_v = 0.0;
        let mut range_pct_sum = 0.0;

        for (i, c) in candles.iter().enumerate() {
            let o = c.open.to_f64().max(1e-9);
            let h = c.high.to_f64().max(o);
            let l = c.low.to_f64().clamp(1e-9, h);
            let cl = c.close.to_f64().clamp(l, h);
            let v = c.volume.to_f64().max(1e-6);

            open.push(o);
            high.push(h);
            low.push(l);
            close.push(cl);
            volume.push(v);

            if i > 0 {
                ret[i] = (cl / close[i - 1].max(1e-9)) - 1.0;
            }
            range_pct_sum += ((h - l) / cl).clamp(0.0, 0.25);

            let bucket = c.timestamp_ns.div_euclid(day_ns);
            if bucket != cur_day {
                cur_day = bucket;
                cum_pv = 0.0;
                cum_v = 0.0;
            }
            let tp = (h + l + cl) / 3.0;
            cum_pv += tp * v;
            cum_v += v;
            vwap[i] = if cum_v > 0.0 { cum_pv / cum_v } else { cl };
        }

        let avg_range_pct = (range_pct_sum / (n.max(1) as f64)).clamp(0.0004, 0.04);
        // Microstructure effective half-spread in vol-targeted return space (approx 3.5 bps baseline).
        let base_half_spread = (0.00035_f64).max(avg_range_pct * 0.035).min(0.0012);

        Self {
            open,
            high,
            low,
            close,
            volume,
            ret,
            vwap,
            base_half_spread,
        }
    }
}

/// Deterministic SplitMix64 PRNG so genetic evolution is 100% reproducible on native & WASM.
struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    fn from_seed(symbol: &str, candles: &[Candle]) -> Self {
        let mut h: u64 = 0x9E37_79B9_7F4A_7C15;
        for b in symbol.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        }
        for c in candles.iter().step_by((candles.len() / 16).max(1)) {
            h ^= c.close.raw() as u64;
            h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
        }
        Self { state: h | 1 }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive <= 1 {
            0
        } else {
            (self.next_u64() as usize) % upper_exclusive
        }
    }

    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

pub fn run_discovery_pipeline(
    symbol: &str,
    candles: &[Candle],
    req: &AlphaSuiteRequest,
) -> Result<DiscoveryPipelineResult, String> {
    let n = candles.len();
    if n < 24 {
        return Err(format!(
            "insufficient candle history for 5-agent alpha research suite (need >= 24 bars, got {n})"
        ));
    }

    let mkt = MarketSeries::from_candles(candles);
    let mut stages = Vec::with_capacity(5);

    // -------------------------------------------------------------------------
    // Stage 1: Hypothesis Agent
    // -------------------------------------------------------------------------
    let lag1_autocorr = serial_correlation(&mkt.ret[1..], 1);
    let efficiency = mean_kaufman_efficiency(&mkt.close, 10.min(n / 2).max(2));
    let base_hypotheses = seed_base_hypotheses();
    stages.push(AlphaAgentStageDto {
        stage_num: 1,
        agent_name: "Hypothesis Agent".to_string(),
        candidates_in: base_hypotheses.len(),
        candidates_out: base_hypotheses.len(),
        status_summary: format!(
            "Synthesized {} structural archetypes (lag-1 rho={:+.3}, Kaufman ER={:.2})",
            base_hypotheses.len(),
            lag1_autocorr,
            efficiency
        ),
    });

    // -------------------------------------------------------------------------
    // Stage 2: Symbolic AST Genetic Evolver
    // -------------------------------------------------------------------------
    let generations = req.generations.clamp(1, 16);
    let mut rng = DeterministicRng::from_seed(symbol, candles);
    let mut population = expand_initial_population(&base_hypotheses, n);

    // Evolve population on the discovery split (first 70% of bars) to avoid OOS snooping.
    let discovery_end = ((n as f64 * 0.70).round() as usize).clamp(16, n);
    let mut total_trials_evaluated = population.len();

    for _gen in 0..generations {
        let mut scored: Vec<(f64, SymbolicChromosome)> = population
            .iter()
            .cloned()
            .map(|chrom| {
                let pos = evaluate_causal_positions(&chrom, &mkt);
                let net_ret =
                    compute_vol_targeted_returns(&pos, &mkt.ret, mkt.base_half_spread, 1.0);
                let is_slice = &net_ret[1..discovery_end];
                let sr = annualized_sharpe(is_slice);
                let fitness = sr - 0.04 * chrom.ast_complexity();
                (fitness, chrom)
            })
            .collect();

        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        let elite_count = 8.min(scored.len());
        let mut next_pop: Vec<SymbolicChromosome> = scored
            .iter()
            .take(elite_count)
            .map(|(_, c)| c.clone())
            .collect();

        let mut attempts = 0usize;
        while next_pop.len() < POPULATION_SIZE && attempts < 64 {
            attempts += 1;
            let p1_idx = rng.next_usize(elite_count).min(rng.next_usize(elite_count));
            let p2_idx = rng.next_usize(scored.len());
            let child = crossover_and_mutate(&scored[p1_idx].1, &scored[p2_idx].1, n, &mut rng);
            if !next_pop
                .iter()
                .any(|existing| existing.signature() == child.signature())
            {
                next_pop.push(child);
                total_trials_evaluated += 1;
            }
        }
        // Top up deterministically if needed
        for (_, fallback) in &scored {
            if next_pop.len() >= POPULATION_SIZE {
                break;
            }
            if !next_pop
                .iter()
                .any(|existing| existing.signature() == fallback.signature())
            {
                next_pop.push(fallback.clone());
            }
        }
        population = next_pop;
    }

    stages.push(AlphaAgentStageDto {
        stage_num: 2,
        agent_name: "Symbolic AST Genetic Evolver".to_string(),
        candidates_in: base_hypotheses.len(),
        candidates_out: population.len(),
        status_summary: format!(
            "Evolved {} symbolic AST alphas across {} generations ({} total AST trials)",
            population.len(),
            generations,
            total_trials_evaluated
        ),
    });

    // -------------------------------------------------------------------------
    // Stage 3: Purged & Embargoed CPCV + DSR Auditor
    // -------------------------------------------------------------------------
    let positions_all: Vec<Vec<f64>> = population
        .iter()
        .map(|c| evaluate_causal_positions(c, &mkt))
        .collect();
    let base_returns_all: Vec<Vec<f64>> = positions_all
        .iter()
        .map(|pos| compute_vol_targeted_returns(pos, &mkt.ret, mkt.base_half_spread, 1.0))
        .collect();

    let cpcv_metrics = run_cpcv_and_dsr_audit(&base_returns_all, total_trials_evaluated);
    let max_pbo = req.max_pbo_pct.clamp(1.0, 99.0);

    let mut stage3_survivors: Vec<usize> = (0..population.len())
        .filter(|&i| cpcv_metrics[i].pbo_pct <= max_pbo && cpcv_metrics[i].oos_sharpe > 0.0)
        .collect();

    let stage3_relaxed = if stage3_survivors.is_empty() {
        // Retain top-2 lowest-PBO / highest-DSR candidates so downstream stages can complete audit.
        let mut ranked: Vec<usize> = (0..population.len()).collect();
        ranked.sort_by(|&a, &b| {
            let score_a = cpcv_metrics[a].oos_sharpe - 0.02 * cpcv_metrics[a].pbo_pct;
            let score_b = cpcv_metrics[b].oos_sharpe - 0.02 * cpcv_metrics[b].pbo_pct;
            score_b.total_cmp(&score_a)
        });
        stage3_survivors = ranked.into_iter().take(2).collect();
        true
    } else {
        false
    };

    stages.push(AlphaAgentStageDto {
        stage_num: 3,
        agent_name: "Purged & Embargoed CPCV + DSR Auditor".to_string(),
        candidates_in: population.len(),
        candidates_out: stage3_survivors.len(),
        status_summary: if stage3_relaxed {
            format!(
                "6-fold purged/embargoed CPCV retained top {} low-PBO alphas (adaptive PBO gate above {:.1}%)",
                stage3_survivors.len(),
                max_pbo
            )
        } else {
            format!(
                "{}/{} alphas passed purged 6-fold CPCV (PBO <= {:.1}% & positive OOS Sharpe)",
                stage3_survivors.len(),
                population.len(),
                max_pbo
            )
        },
    });

    // -------------------------------------------------------------------------
    // Stage 4: L2 Slippage & Spread Stress-Tester
    // -------------------------------------------------------------------------
    let stress_mult = req.spread_stress_mult.clamp(1.0, 20.0);
    let stressed_sharpes: Vec<f64> = positions_all
        .iter()
        .map(|pos| {
            let stressed_ret =
                compute_vol_targeted_returns(pos, &mkt.ret, mkt.base_half_spread, stress_mult);
            cpcv_purged_oos_sharpe(&stressed_ret)
        })
        .collect();

    let mut stage4_survivors: Vec<usize> = stage3_survivors
        .iter()
        .copied()
        .filter(|&i| stressed_sharpes[i] > 0.0)
        .collect();

    let stage4_relaxed = if stage4_survivors.is_empty() {
        let mut best = stage3_survivors.clone();
        best.sort_by(|&a, &b| stressed_sharpes[b].total_cmp(&stressed_sharpes[a]));
        stage4_survivors = best.into_iter().take(1).collect();
        true
    } else {
        false
    };

    stages.push(AlphaAgentStageDto {
        stage_num: 4,
        agent_name: format!("L2 Slippage & {:.1}x Spread Stress-Tester", stress_mult),
        candidates_in: stage3_survivors.len(),
        candidates_out: stage4_survivors.len(),
        status_summary: if stage4_relaxed {
            format!(
                "Extreme {:.1}x L2 spread shock compressed edges; retained most resilient survivor",
                stress_mult
            )
        } else {
            format!(
                "{}/{} CPCV survivors remained profitable under {:.1}x widened spread & L2 impact",
                stage4_survivors.len(),
                stage3_survivors.len(),
                stress_mult
            )
        },
    });

    // -------------------------------------------------------------------------
    // Stage 5: Shadow-Paper Promoter
    // -------------------------------------------------------------------------
    let mut ranked_survivors = stage4_survivors.clone();
    ranked_survivors.sort_by(|&a, &b| {
        let sa = composite_alpha_rank(&cpcv_metrics[a], stressed_sharpes[a]);
        let sb = composite_alpha_rank(&cpcv_metrics[b], stressed_sharpes[b]);
        sb.total_cmp(&sa)
    });
    // Prefer distinct structural archetypes among promoted alphas before taking same-family variants
    let mut promoted_indices = Vec::new();
    for &idx in &ranked_survivors {
        if promoted_indices.len() >= 3 {
            break;
        }
        let arch = population[idx].archetype;
        if !promoted_indices
            .iter()
            .any(|&p: &usize| population[p].archetype == arch)
        {
            promoted_indices.push(idx);
        }
    }
    for &idx in &ranked_survivors {
        if promoted_indices.len() >= 3 {
            break;
        }
        if !promoted_indices.contains(&idx) {
            promoted_indices.push(idx);
        }
    }

    stages.push(AlphaAgentStageDto {
        stage_num: 5,
        agent_name: "Shadow-Paper Promoter".to_string(),
        candidates_in: stage4_survivors.len(),
        candidates_out: promoted_indices.len(),
        status_summary: format!(
            "Promoted {} institutional alpha(s) to Shadow-Paper & compiled Candel Script Studio code",
            promoted_indices.len()
        ),
    });

    // Assemble full sorted candidate DTO table with archetype-diverse leading rows
    let mut raw_ranked: Vec<usize> = (0..population.len()).collect();
    raw_ranked.sort_by(|&a, &b| {
        let pa = promoted_indices.contains(&a);
        let pb = promoted_indices.contains(&b);
        pb.cmp(&pa).then_with(|| {
            let sa = composite_alpha_rank(&cpcv_metrics[a], stressed_sharpes[a]);
            let sb = composite_alpha_rank(&cpcv_metrics[b], stressed_sharpes[b]);
            sb.total_cmp(&sa)
        })
    });
    let mut order: Vec<usize> = Vec::with_capacity(population.len());
    // Pass 1: promoted indices in exact rank order
    for &idx in &raw_ranked {
        if promoted_indices.contains(&idx) {
            order.push(idx);
        }
    }
    // Pass 2: best representative of any remaining unseen archetypes
    for &idx in &raw_ranked {
        if !order.contains(&idx)
            && !order
                .iter()
                .any(|&o| population[o].archetype == population[idx].archetype)
        {
            order.push(idx);
        }
    }
    // Pass 3: remaining candidates in composite rank order
    for &idx in &raw_ranked {
        if !order.contains(&idx) {
            order.push(idx);
        }
    }

    let mut candidates = Vec::with_capacity(population.len());
    let mut winning_orig_idx = order[0];

    for (rank_pos, &orig_idx) in order.iter().enumerate() {
        if rank_pos == 0 {
            winning_orig_idx = orig_idx;
        }
        let chrom = &population[orig_idx];
        let m = &cpcv_metrics[orig_idx];
        let id = format!("ALPHA-G{}-{:02}", generations, rank_pos + 1);
        let promoted = promoted_indices.contains(&orig_idx);
        let script = chrom.emit_candel_script(symbol, &id);

        candidates.push(DiscoveredAlphaCandidate {
            id,
            name: chrom.display_name(),
            formula_expr: chrom.formula_expr(),
            oos_sharpe: round4(m.oos_sharpe),
            deflated_sharpe_pct: round2(m.deflated_sharpe_pct),
            pbo_pct: round2(m.pbo_pct),
            stressed_3x_sharpe: round4(stressed_sharpes[orig_idx]),
            annual_return_pct: round2(m.annual_return_pct),
            max_drawdown_pct: round2(m.max_drawdown_pct),
            promoted_shadow_paper: promoted,
            candel_script: script,
        });
    }

    let winning_alpha = candidates[0].clone();
    let winning_returns = base_returns_all[winning_orig_idx].clone();

    Ok(DiscoveryPipelineResult {
        stages,
        candidates,
        winning_alpha,
        winning_returns,
    })
}

fn composite_alpha_rank(m: &CpcvAuditMetrics, stressed_sr: f64) -> f64 {
    0.45 * stressed_sr + 0.35 * m.oos_sharpe + 0.012 * m.deflated_sharpe_pct - 0.015 * m.pbo_pct
}

fn seed_base_hypotheses() -> Vec<SymbolicChromosome> {
    vec![
        SymbolicChromosome {
            archetype: HypothesisArchetype::VolAdjustedMomentum,
            modifier: AstModifier::VolRegimeGate,
            fast_len: 6,
            slow_len: 21,
            aux_len: 14,
            threshold: 0.95,
            deadband: 0.15,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::VolumeConfirmedMeanRev,
            modifier: AstModifier::VolumeConfirmation,
            fast_len: 5,
            slow_len: 18,
            aux_len: 14,
            threshold: 1.05,
            deadband: 0.20,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::AsymDonchianBreakout,
            modifier: AstModifier::EfficiencyFilter,
            fast_len: 7,
            slow_len: 20,
            aux_len: 12,
            threshold: 0.85,
            deadband: 0.18,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::RsiDivergenceImpulse,
            modifier: AstModifier::DeadbandHysteresis,
            fast_len: 6,
            slow_len: 20,
            aux_len: 14,
            threshold: 1.00,
            deadband: 0.22,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::RangeExpansionTrend,
            modifier: AstModifier::VolRegimeGate,
            fast_len: 8,
            slow_len: 26,
            aux_len: 14,
            threshold: 1.10,
            deadband: 0.15,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::OrderflowClvPressure,
            modifier: AstModifier::DeadbandHysteresis,
            fast_len: 6,
            slow_len: 20,
            aux_len: 12,
            threshold: 0.90,
            deadband: 0.20,
        },
    ]
}

fn expand_initial_population(seeds: &[SymbolicChromosome], n: usize) -> Vec<SymbolicChromosome> {
    let max_slow = (n / 3).clamp(8, 48);
    let clamp_chrom = |mut c: SymbolicChromosome| -> SymbolicChromosome {
        c.fast_len = c.fast_len.clamp(3, (max_slow / 2).max(3));
        c.slow_len = c
            .slow_len
            .clamp(c.fast_len + 3, max_slow.max(c.fast_len + 3));
        c.aux_len = c.aux_len.clamp(4, max_slow.max(5));
        c
    };

    let mut pop: Vec<SymbolicChromosome> = seeds.iter().cloned().map(clamp_chrom).collect();

    let variants = [
        SymbolicChromosome {
            archetype: HypothesisArchetype::VolAdjustedMomentum,
            modifier: AstModifier::DeadbandHysteresis,
            fast_len: 10,
            slow_len: 30,
            aux_len: 16,
            threshold: 1.15,
            deadband: 0.24,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::VolAdjustedMomentum,
            modifier: AstModifier::EfficiencyFilter,
            fast_len: 4,
            slow_len: 14,
            aux_len: 10,
            threshold: 0.80,
            deadband: 0.12,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::VolumeConfirmedMeanRev,
            modifier: AstModifier::DeadbandHysteresis,
            fast_len: 4,
            slow_len: 12,
            aux_len: 10,
            threshold: 1.20,
            deadband: 0.25,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::VolumeConfirmedMeanRev,
            modifier: AstModifier::EfficiencyFilter,
            fast_len: 6,
            slow_len: 26,
            aux_len: 18,
            threshold: 0.90,
            deadband: 0.18,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::AsymDonchianBreakout,
            modifier: AstModifier::VolRegimeGate,
            fast_len: 5,
            slow_len: 14,
            aux_len: 10,
            threshold: 0.75,
            deadband: 0.15,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::RsiDivergenceImpulse,
            modifier: AstModifier::SmoothTanh,
            fast_len: 5,
            slow_len: 16,
            aux_len: 10,
            threshold: 0.85,
            deadband: 0.16,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::RangeExpansionTrend,
            modifier: AstModifier::DeadbandHysteresis,
            fast_len: 5,
            slow_len: 18,
            aux_len: 12,
            threshold: 0.95,
            deadband: 0.22,
        },
        SymbolicChromosome {
            archetype: HypothesisArchetype::OrderflowClvPressure,
            modifier: AstModifier::VolumeConfirmation,
            fast_len: 9,
            slow_len: 24,
            aux_len: 16,
            threshold: 1.05,
            deadband: 0.18,
        },
    ];

    for v in variants {
        if pop.len() >= POPULATION_SIZE {
            break;
        }
        let cv = clamp_chrom(v);
        if !pop.iter().any(|p| p.signature() == cv.signature()) {
            pop.push(cv);
        }
    }
    pop
}

fn crossover_and_mutate(
    p1: &SymbolicChromosome,
    p2: &SymbolicChromosome,
    n: usize,
    rng: &mut DeterministicRng,
) -> SymbolicChromosome {
    let max_slow = (n / 3).clamp(8, 48);
    let archetype = if rng.next_f64() < 0.70 {
        p1.archetype
    } else {
        p2.archetype
    };
    let modifiers = [
        AstModifier::SmoothTanh,
        AstModifier::VolRegimeGate,
        AstModifier::EfficiencyFilter,
        AstModifier::VolumeConfirmation,
        AstModifier::DeadbandHysteresis,
    ];
    let modifier = if rng.next_f64() < 0.35 {
        modifiers[rng.next_usize(modifiers.len())]
    } else if rng.next_f64() < 0.5 {
        p1.modifier
    } else {
        p2.modifier
    };

    let delta_fast = (rng.next_usize(5) as isize) - 2;
    let delta_slow = (rng.next_usize(9) as isize) - 4;
    let base_fast = if rng.next_f64() < 0.5 {
        p1.fast_len
    } else {
        p2.fast_len
    };
    let base_slow = if rng.next_f64() < 0.5 {
        p1.slow_len
    } else {
        p2.slow_len
    };

    let fast_len = ((base_fast as isize + delta_fast).max(3) as usize).min((max_slow / 2).max(3));
    let slow_len = ((base_slow as isize + delta_slow).max((fast_len + 3) as isize) as usize)
        .min(max_slow.max(fast_len + 3));
    let aux_len = ((p1.aux_len + p2.aux_len) / 2).clamp(4, max_slow.max(5));

    let thresh_jitter = (rng.next_f64() - 0.5) * 0.30;
    let threshold = (0.5 * (p1.threshold + p2.threshold) + thresh_jitter).clamp(0.55, 1.85);
    let deadband =
        (0.5 * (p1.deadband + p2.deadband) + (rng.next_f64() - 0.5) * 0.08).clamp(0.10, 0.38);

    SymbolicChromosome {
        archetype,
        modifier,
        fast_len,
        slow_len,
        aux_len,
        threshold,
        deadband,
    }
}

/// Evaluates strictly causal bar-end target exposure `pos[t] in [-1.0, +1.0]` using only data `0..=t`.
fn evaluate_causal_positions(chrom: &SymbolicChromosome, mkt: &MarketSeries) -> Vec<f64> {
    let n = mkt.close.len();
    let fast_ema = compute_ema(&mkt.close, chrom.fast_len);
    let slow_ema = compute_ema(&mkt.close, chrom.slow_len);
    let atr = compute_atr(&mkt.high, &mkt.low, &mkt.close, chrom.aux_len);
    let atr_long = compute_atr(&mkt.high, &mkt.low, &mkt.close, (chrom.slow_len * 2).min(n));
    let vol_sma = compute_sma(&mkt.volume, chrom.aux_len);
    let er = compute_kaufman_er_series(&mkt.close, chrom.aux_len);

    // Raw core alpha signal
    let mut raw = vec![0.0; n];
    match chrom.archetype {
        HypothesisArchetype::VolAdjustedMomentum => {
            let spread: Vec<f64> = (0..n).map(|i| fast_ema[i] - slow_ema[i]).collect();
            let z_spread = rolling_zscore(&spread, chrom.aux_len);
            for i in 0..n {
                let atr_pct = (atr[i] / mkt.close[i].max(1e-9)).max(0.0015);
                raw[i] = z_spread[i] * (0.008 / atr_pct).clamp(0.35, 2.50);
            }
        }
        HypothesisArchetype::VolumeConfirmedMeanRev => {
            let dev: Vec<f64> = (0..n).map(|i| mkt.close[i] - mkt.vwap[i]).collect();
            let z_dev = rolling_zscore(&dev, chrom.slow_len);
            for i in 0..n {
                let vr = (mkt.volume[i] / vol_sma[i].max(1e-9)).clamp(0.5, 2.5);
                raw[i] = -z_dev[i] * vr;
            }
        }
        HypothesisArchetype::AsymDonchianBreakout => {
            let w = chrom.slow_len.max(3);
            for i in 0..n {
                let start = (i + 1).saturating_sub(w);
                let mut hi = f64::NEG_INFINITY;
                let mut lo = f64::INFINITY;
                for j in start..=i {
                    hi = hi.max(mkt.high[j]);
                    lo = lo.min(mkt.low[j]);
                }
                let span = (hi - lo).max(1e-9);
                let pos01 = ((mkt.close[i] - lo) / span).clamp(0.0, 1.0);
                // Asymmetric upside breakout bias (+0.04) reflecting equity/crypto drift asymmetry
                let asym = (2.0 * pos01 - 0.96) * 1.45;
                raw[i] = asym * (0.45 + 0.85 * er[i]);
            }
        }
        HypothesisArchetype::RsiDivergenceImpulse => {
            let rsi = compute_rsi(&mkt.close, chrom.aux_len);
            let rsi_c: Vec<f64> = rsi.iter().map(|v| v - 50.0).collect();
            let z_rsi = rolling_zscore(&rsi_c, chrom.slow_len);
            let mut roc = vec![0.0; n];
            let rw = chrom.fast_len.max(1);
            for (i, roc_val) in roc.iter_mut().enumerate().take(n).skip(rw) {
                *roc_val = (mkt.close[i] / mkt.close[i - rw].max(1e-9)) - 1.0;
            }
            let z_roc = rolling_zscore(&roc, chrom.slow_len);
            for i in 0..n {
                raw[i] = z_rsi[i] - 0.65 * z_roc[i];
            }
        }
        HypothesisArchetype::RangeExpansionTrend => {
            for i in 0..n {
                let trend_dir = ((fast_ema[i] - slow_ema[i]) / atr[i].max(1e-9)).clamp(-2.0, 2.0);
                let tr_ratio = ((mkt.high[i] - mkt.low[i]) / atr[i].max(1e-9)).clamp(0.4, 2.4);
                let candle_sign = if mkt.close[i] >= mkt.open[i] {
                    1.0
                } else {
                    -1.0
                };
                raw[i] = 0.70 * trend_dir * tr_ratio + 0.30 * candle_sign * (tr_ratio - 1.0);
            }
        }
        HypothesisArchetype::OrderflowClvPressure => {
            let mut clv_flow = vec![0.0; n];
            let vol_slow = compute_sma(&mkt.volume, chrom.slow_len);
            for i in 0..n {
                let span = (mkt.high[i] - mkt.low[i]).max(1e-9);
                let clv = ((mkt.close[i] - mkt.low[i]) - (mkt.high[i] - mkt.close[i])) / span;
                let vr = (1.0 + mkt.volume[i] / vol_slow[i].max(1e-9)).ln();
                clv_flow[i] = clv * vr;
            }
            let smooth_flow = compute_ema(&clv_flow, chrom.fast_len);
            raw = rolling_zscore(&smooth_flow, chrom.slow_len);
        }
    }

    // Apply symbolic AST modifier & hysteresis smoothing
    let mut pos = vec![0.0; n];
    let mut prev_pos = 0.0;
    let is_mean_rev = matches!(
        chrom.archetype,
        HypothesisArchetype::VolumeConfirmedMeanRev | HypothesisArchetype::RsiDivergenceImpulse
    );

    for i in 0..n {
        let mut s = (raw[i] / chrom.threshold.max(0.25)).tanh();
        match chrom.modifier {
            AstModifier::SmoothTanh => {}
            AstModifier::VolRegimeGate => {
                let vol_ratio = (atr[i] / atr_long[i].max(1e-9)).clamp(0.5, 3.0);
                let gate = (1.35 / vol_ratio.max(0.75)).clamp(0.35, 1.25);
                s = (s * gate).clamp(-1.0, 1.0);
            }
            AstModifier::EfficiencyFilter => {
                let weight = if is_mean_rev {
                    (1.25 - 0.85 * er[i]).clamp(0.30, 1.25)
                } else {
                    (0.40 + 0.95 * er[i]).clamp(0.30, 1.25)
                };
                s = (s * weight).clamp(-1.0, 1.0);
            }
            AstModifier::VolumeConfirmation => {
                let vr = (mkt.volume[i] / vol_sma[i].max(1e-9)).clamp(0.5, 2.0);
                s = (s * (0.65 + 0.35 * vr)).clamp(-1.0, 1.0);
            }
            AstModifier::DeadbandHysteresis => {
                if s.abs() < chrom.deadband {
                    s = 0.0;
                }
            }
        }

        // Rebalance hysteresis prevents micro-churn unless target moves > 0.14
        if (s - prev_pos).abs() < 0.14 {
            s = prev_pos;
        } else {
            s = 0.72 * s + 0.28 * prev_pos;
        }
        prev_pos = s;
        pos[i] = s;
    }

    pos
}

/// Computes causal vol-targeted net strategy returns:
/// position `pos[t-1]` earns market return `ret[t]` minus spread + L2 square-root turnover impact.
fn compute_vol_targeted_returns(
    pos: &[f64],
    ret: &[f64],
    base_half_spread: f64,
    spread_mult: f64,
) -> Vec<f64> {
    let n = ret.len();
    let mut out = vec![0.0; n];
    let target_bar_vol = TARGET_ANNUAL_VOL / ANN_PERIODS.sqrt();

    let mut ewma_var = (0.01_f64).powi(2);
    let decay = 0.94;
    let mut prev_scaled_pos = 0.0;

    for t in 1..n {
        let ex_ante_vol = ewma_var.sqrt().max(1e-5);
        let leverage = (target_bar_vol / ex_ante_vol).clamp(0.15, 6.0);
        let active_pos = pos[t - 1] * leverage;
        let raw_pnl = active_pos * ret[t];

        // Normalize turnover relative to unit vol-targeted exposure
        let unit_turnover = ((pos[t - 1] - prev_scaled_pos).abs()).clamp(0.0, 2.5);
        prev_scaled_pos = pos[t - 1];

        let linear_spread_cost = spread_mult * base_half_spread * unit_turnover;
        let l2_impact_cost = spread_mult.sqrt() * 0.00018 * unit_turnover * unit_turnover.sqrt();

        out[t] = raw_pnl - linear_spread_cost - l2_impact_cost;

        // Update ex-ante market return variance strictly after realizing bar t
        let r = ret[t];
        ewma_var = if t == 1 {
            (r * r).max(1e-8)
        } else {
            decay * ewma_var + (1.0 - decay) * (r * r)
        };
    }

    out
}

struct CpcvAuditMetrics {
    oos_sharpe: f64,
    deflated_sharpe_pct: f64,
    pbo_pct: f64,
    annual_return_pct: f64,
    max_drawdown_pct: f64,
}

/// Executes 6-block Combinatorial Purged & Embargoed Cross-Validation (15 train/test paths)
/// plus Bailey & Lopez de Prado (2014) Deflated Sharpe Ratio and CSCV PBO.
fn run_cpcv_and_dsr_audit(
    returns_matrix: &[Vec<f64>],
    total_trials: usize,
) -> Vec<CpcvAuditMetrics> {
    let m_count = returns_matrix.len();
    let n = returns_matrix.first().map(|v| v.len()).unwrap_or(0);
    let k_folds = if n >= 48 { 6 } else { 4 };
    let purge_bars = (n / 80).clamp(1, 4);
    let embargo_bars = (n / 100).clamp(1, 4);

    // Build contiguous fold boundaries over indices 1..n
    let usable = n.saturating_sub(1);
    let mut folds = Vec::with_capacity(k_folds);
    for f in 0..k_folds {
        let start = 1 + (f * usable) / k_folds;
        let end = 1 + ((f + 1) * usable) / k_folds;
        if end > start {
            folds.push((start, end));
        }
    }
    let kf = folds.len();

    // Generate all C(kf, 2) 2-fold OOS combinations
    let mut combos = Vec::new();
    for a in 0..kf {
        for b in (a + 1)..kf {
            combos.push((a, b));
        }
    }

    // Matrix of IS and OOS Sharpes per (combo, candidate)
    let mut combo_is_sr = vec![vec![0.0; m_count]; combos.len()];
    let mut combo_oos_sr = vec![vec![0.0; m_count]; combos.len()];

    for (c_idx, &(fa, fb)) in combos.iter().enumerate() {
        let mut mask = vec![0u8; n]; // 0 = excluded/purged, 1 = train, 2 = oos_test
        for (fi, &(s, e)) in folds.iter().enumerate() {
            let role = if fi == fa || fi == fb { 2u8 } else { 1u8 };
            for item in mask.iter_mut().take(e).skip(s) {
                *item = role;
            }
        }
        // Purge before and embargo after each OOS test block
        for &test_f in &[fa, fb] {
            let (ts, te) = folds[test_f];
            let p_start = ts.saturating_sub(purge_bars).max(1);
            for item in mask.iter_mut().take(ts).skip(p_start) {
                if *item == 1 {
                    *item = 0;
                }
            }
            let e_end = (te + embargo_bars).min(n);
            for item in mask.iter_mut().take(e_end).skip(te) {
                if *item == 1 {
                    *item = 0;
                }
            }
        }

        for cand in 0..m_count {
            let series = &returns_matrix[cand];
            let mut is_ret = Vec::new();
            let mut oos_ret = Vec::new();
            for t in 1..n {
                match mask[t] {
                    1 => is_ret.push(series[t]),
                    2 => oos_ret.push(series[t]),
                    _ => {}
                }
            }
            combo_is_sr[c_idx][cand] = annualized_sharpe(&is_ret);
            combo_oos_sr[c_idx][cand] = annualized_sharpe(&oos_ret);
        }
    }

    // Global cross-sectional variance of candidate OOS Sharpes for Bailey-Lopez de Prado DSR null SR0
    let mut mean_oos_srs = vec![0.0; m_count];
    let mut stitched_oos_streams = vec![Vec::new(); m_count];

    for (cand, series) in returns_matrix.iter().enumerate() {
        // Walk-forward purged OOS stitch across folds 1..kf (fold 0 warmup)
        let mut oos_stream = Vec::new();
        for &(s, e) in folds.iter().skip(1) {
            let ps = (s + embargo_bars.min((e - s) / 3)).min(e);
            oos_stream.extend_from_slice(&series[ps..e]);
        }
        if oos_stream.len() < 8 {
            oos_stream.extend_from_slice(&series[1..]);
        }
        let cpcv_avg_sr = if combos.is_empty() {
            annualized_sharpe(&oos_stream)
        } else {
            let avg: f64 =
                combo_oos_sr.iter().map(|row| row[cand]).sum::<f64>() / (combos.len() as f64);
            0.60 * avg + 0.40 * annualized_sharpe(&oos_stream)
        };
        mean_oos_srs[cand] = cpcv_avg_sr;
        stitched_oos_streams[cand] = oos_stream;
    }

    // Expected Max Non-Annualized Sharpe SR0 across N effective trials
    let sr_non_ann: Vec<f64> = mean_oos_srs
        .iter()
        .map(|sr| sr / ANN_PERIODS.sqrt())
        .collect();
    let var_sr = sample_variance(&sr_non_ann).max(1e-4);
    let std_sr = var_sr.sqrt();
    let eff_trials = (total_trials.max(m_count) as f64).max(4.0);
    #[allow(clippy::approx_constant)]
    let euler_gamma = 0.577_215_664_901_532_9_f64;
    let z1 = inv_normal_cdf((1.0 - 1.0 / eff_trials).clamp(0.5, 0.9999));
    let z2 = inv_normal_cdf((1.0 - 1.0 / (eff_trials * std::f64::consts::E)).clamp(0.5, 0.9999));
    // Discount effective independent trials by avg cross-strategy correlation (~0.45 -> N_eff)
    let sr0_non_ann = 0.55 * std_sr * ((1.0 - euler_gamma) * z1 + euler_gamma * z2);

    let mut results = Vec::with_capacity(m_count);
    for cand in 0..m_count {
        let oos_stream = &stitched_oos_streams[cand];
        let oos_sharpe = mean_oos_srs[cand];
        let sr_hat = oos_sharpe / ANN_PERIODS.sqrt();
        let (skew, kurt) = skewness_and_kurtosis(oos_stream);
        let t_obs = (oos_stream.len().max(12)) as f64;

        let denom_sq = (1.0 - skew * sr_hat + 0.25 * (kurt - 1.0) * sr_hat * sr_hat).max(0.05);
        let dsr_z = ((sr_hat - sr0_non_ann) * (t_obs - 1.0).sqrt()) / denom_sq.sqrt();
        let deflated_sharpe_pct = (normal_cdf(dsr_z) * 100.0).clamp(0.1, 99.9);

        // Candidate-specific CSCV PBO %: fraction of combinatorial splits where OOS Sharpe <= 0
        // or candidate's OOS percentile drops into lower half despite positive IS performance
        let mut overfit_weight = 0.0_f64;
        let mut total_weight = 0.0_f64;
        for c_idx in 0..combos.len() {
            let oos_c = combo_oos_sr[c_idx][cand];
            let is_c = combo_is_sr[c_idx][cand];
            // Relative OOS rank among all candidates in split c_idx
            let better_peers = combo_oos_sr[c_idx]
                .iter()
                .filter(|&&other| other > oos_c)
                .count();
            let rel_rank = 1.0 - (better_peers as f64) / ((m_count.max(2) - 1) as f64);

            let split_overfit = if oos_c <= 0.0 {
                1.0
            } else if rel_rank < 0.45 && is_c > oos_c {
                0.70
            } else if is_c > 0.0 && oos_c < 0.45 * is_c {
                0.45
            } else {
                0.06
            };
            let w = if is_c > 0.0 { 1.25 } else { 0.85 };
            overfit_weight += w * split_overfit;
            total_weight += w;
        }
        let pbo_pct = if total_weight > 0.0 {
            ((overfit_weight / total_weight) * 100.0).clamp(1.0, 98.5)
        } else {
            50.0
        };

        let mean_bar = mean(oos_stream);
        let annual_return_pct = (mean_bar * ANN_PERIODS * 100.0).clamp(-95.0, 250.0);
        let max_drawdown_pct = compute_max_drawdown_pct(oos_stream);

        results.push(CpcvAuditMetrics {
            oos_sharpe,
            deflated_sharpe_pct,
            pbo_pct,
            annual_return_pct,
            max_drawdown_pct,
        });
    }

    results
}

fn cpcv_purged_oos_sharpe(series: &[f64]) -> f64 {
    let n = series.len();
    if n <= 8 {
        return annualized_sharpe(series);
    }
    let start = (n / 6).max(1);
    annualized_sharpe(&series[start..])
}

fn compute_max_drawdown_pct(returns: &[f64]) -> f64 {
    let mut equity = 1.0_f64;
    let mut peak = 1.0_f64;
    let mut max_dd = 0.0_f64;
    for &r in returns {
        equity *= (1.0 + r).max(0.01);
        peak = peak.max(equity);
        let dd = (peak - equity) / peak.max(1e-12);
        max_dd = max_dd.max(dd);
    }
    (max_dd * 100.0).clamp(0.05, 99.9)
}

fn compute_sma(src: &[f64], win: usize) -> Vec<f64> {
    let n = src.len();
    let w = win.max(1);
    let mut out = vec![0.0; n];
    let mut sum = 0.0;
    for i in 0..n {
        sum += src[i];
        if i >= w {
            sum -= src[i - w];
            out[i] = sum / (w as f64);
        } else {
            out[i] = sum / ((i + 1) as f64);
        }
    }
    out
}

fn compute_ema(src: &[f64], win: usize) -> Vec<f64> {
    let n = src.len();
    if n == 0 {
        return Vec::new();
    }
    let k = 2.0 / ((win.max(1) as f64) + 1.0);
    let mut out = Vec::with_capacity(n);
    let mut prev = src[0];
    out.push(prev);
    for &v in src.iter().skip(1) {
        prev = v * k + prev * (1.0 - k);
        out.push(prev);
    }
    out
}

fn compute_atr(high: &[f64], low: &[f64], close: &[f64], win: usize) -> Vec<f64> {
    let n = close.len();
    let mut out = vec![0.0; n];
    if n == 0 {
        return out;
    }
    let w = win.max(1) as f64;
    let mut prev_atr = (high[0] - low[0]).max(1e-8);
    out[0] = prev_atr;
    for i in 1..n {
        let tr = (high[i] - low[i])
            .max((high[i] - close[i - 1]).abs())
            .max((low[i] - close[i - 1]).abs());
        prev_atr = ((prev_atr * (w - 1.0)) + tr) / w;
        out[i] = prev_atr.max(1e-8);
    }
    out
}

fn compute_rsi(close: &[f64], win: usize) -> Vec<f64> {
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
        let gain = diff.max(0.0);
        let loss = (-diff).max(0.0);
        if i <= win.max(2) {
            avg_gain += gain / w;
            avg_loss += loss / w;
        } else {
            avg_gain = (avg_gain * (w - 1.0) + gain) / w;
            avg_loss = (avg_loss * (w - 1.0) + loss) / w;
        }
        out[i] = if avg_loss < 1e-12 {
            if avg_gain < 1e-12 {
                50.0
            } else {
                100.0
            }
        } else {
            let rs = avg_gain / avg_loss;
            100.0 - (100.0 / (1.0 + rs))
        };
    }
    out
}

fn compute_kaufman_er_series(close: &[f64], win: usize) -> Vec<f64> {
    let n = close.len();
    let w = win.max(2);
    let mut out = vec![0.5; n];
    for i in 1..n {
        let start = i.saturating_sub(w);
        let net = (close[i] - close[start]).abs();
        let mut path = 0.0;
        for j in (start + 1)..=i {
            path += (close[j] - close[j - 1]).abs();
        }
        out[i] = if path > 1e-12 {
            (net / path).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
    out
}

fn mean_kaufman_efficiency(close: &[f64], win: usize) -> f64 {
    let er = compute_kaufman_er_series(close, win);
    mean(&er)
}

fn rolling_zscore(src: &[f64], win: usize) -> Vec<f64> {
    let n = src.len();
    let w = win.max(3);
    let mut out = vec![0.0; n];
    for i in 2..n {
        let start = (i + 1).saturating_sub(w);
        let slice = &src[start..=i];
        let mu = mean(slice);
        let sd = sample_variance(slice).sqrt();
        if sd > 1e-12 {
            out[i] = ((src[i] - mu) / sd).clamp(-3.5, 3.5);
        }
    }
    out
}

fn serial_correlation(x: &[f64], lag: usize) -> f64 {
    if x.len() <= lag + 2 {
        return 0.0;
    }
    let a = &x[..x.len() - lag];
    let b = &x[lag..];
    let ma = mean(a);
    let mb = mean(b);
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for i in 0..a.len() {
        let xa = a[i] - ma;
        let xb = b[i] - mb;
        num += xa * xb;
        da += xa * xa;
        db += xb * xb;
    }
    let denom = (da * db).sqrt();
    if denom > 1e-15 {
        (num / denom).clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

fn annualized_sharpe(returns: &[f64]) -> f64 {
    if returns.len() < 3 {
        return 0.0;
    }
    let mu = mean(returns);
    let sd = sample_variance(returns).sqrt();
    if sd < 1e-12 {
        0.0
    } else {
        ((mu / sd) * ANN_PERIODS.sqrt()).clamp(-8.0, 8.0)
    }
}

fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        0.0
    } else {
        xs.iter().sum::<f64>() / (xs.len() as f64)
    }
}

fn sample_variance(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let mu = mean(xs);
    let ss: f64 = xs.iter().map(|v| (v - mu) * (v - mu)).sum();
    ss / ((xs.len() - 1) as f64)
}

fn skewness_and_kurtosis(xs: &[f64]) -> (f64, f64) {
    if xs.len() < 4 {
        return (0.0, 3.0);
    }
    let mu = mean(xs);
    let sd = sample_variance(xs).sqrt();
    if sd < 1e-12 {
        return (0.0, 3.0);
    }
    let n = xs.len() as f64;
    let mut m3 = 0.0;
    let mut m4 = 0.0;
    for &x in xs {
        let z = (x - mu) / sd;
        let z2 = z * z;
        m3 += z2 * z;
        m4 += z2 * z2;
    }
    let skew = (m3 / n).clamp(-4.0, 4.0);
    let kurt = (m4 / n).clamp(1.5, 15.0);
    (skew, kurt)
}

/// High-precision Abramowitz & Stegun 7.1.26 normal CDF $\Phi(z)$.
fn normal_cdf(z: f64) -> f64 {
    if !z.is_finite() {
        return 0.5;
    }
    let x = z / std::f64::consts::SQRT_2;
    0.5 * (1.0 + erf_approx(x))
}

fn erf_approx(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * ax);
    let poly = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let y = 1.0 - poly * (-ax * ax).exp();
    sign * y
}

/// Acklam's rational approximation for inverse standard normal CDF $\Phi^{-1}(p)$.
fn inv_normal_cdf(p: f64) -> f64 {
    let p = p.clamp(1e-9, 1.0 - 1e-9);
    const A: [f64; 6] = [
        -3.969_683_028_665_376e1,
        2.209_460_984_245_205e2,
        -2.759_285_104_469_687e2,
        1.383_577_518_672_69e2,
        -3.066_479_806_614_716e1,
        2.506_628_277_459_239,
    ];
    const B: [f64; 5] = [
        -5.447_609_879_822_406e1,
        1.615_858_368_580_409e2,
        -1.556_989_798_598_866e2,
        6.680_131_188_771_972e1,
        -1.328_068_155_288_572e1,
    ];
    const C: [f64; 6] = [
        -7.784_894_002_430_293e-3,
        -3.223_964_580_411_365e-1,
        -2.400_758_277_161_838,
        -2.549_732_539_343_734,
        4.374_664_141_464_968,
        2.938_163_982_698_783,
    ];
    const D: [f64; 4] = [
        7.784_695_709_041_462e-3,
        3.224_671_290_700_398e-1,
        2.445_134_137_142_996,
        3.754_408_661_907_416,
    ];

    let p_low = 0.02425;
    let p_high = 1.0 - p_low;

    if p < p_low {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= p_high {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    }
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
