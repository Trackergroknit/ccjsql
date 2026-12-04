// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::agent::{deterministic_structure_plan, ChartCopilot, CopilotRequest, MarketBias};
use crate::context::{MarketContext, MarketRegime};
use crate::provider::ProviderConfig;
use candel_core::CommandEnvelope;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CouncilRole {
    TechnicalStructure,
    OrderflowLiquidity,
    MacroCatalyst,
    DevilsAdvocate,
}

impl CouncilRole {
    pub const ALL: &'static [Self] = &[
        Self::TechnicalStructure,
        Self::OrderflowLiquidity,
        Self::MacroCatalyst,
        Self::DevilsAdvocate,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::TechnicalStructure => "Technical Structure",
            Self::OrderflowLiquidity => "Orderflow & Liquidity",
            Self::MacroCatalyst => "Macro & Volatility",
            Self::DevilsAdvocate => "Devil's Advocate",
        }
    }

    fn system_focus(self) -> &'static str {
        match self {
            Self::TechnicalStructure => {
                "Focus strictly on price structure, EMA alignment, swing highs/lows, ADX trend strength, and Fibonacci retracements."
            }
            Self::OrderflowLiquidity => {
                "Focus strictly on VWAP deviation, volume expansion, liquidity sweeps at swing extremes, and demand/supply imbalances."
            }
            Self::MacroCatalyst => {
                "Focus strictly on volatility regime (ATR, Bollinger bandwidth), momentum exhaustion, and risk-on/risk-off regime shifts."
            }
            Self::DevilsAdvocate => {
                "Challenge the dominant consensus. Identify bull/bear traps, invalidation levels, and where crowded positioning could fail."
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecialistReport {
    pub role: CouncilRole,
    pub title: String,
    pub bias: MarketBias,
    pub confidence: f32,
    pub thesis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CouncilVerdict {
    pub consensus_bias: MarketBias,
    pub consensus_confidence: f32,
    pub agreement_score: f32,
    pub executive_summary: String,
    pub devils_advocate_warning: String,
    pub specialists: Vec<SpecialistReport>,
    pub envelopes: Vec<CommandEnvelope>,
}

/// Multi-Agent Market Council running 4 parallel specialist perspectives.
#[derive(Clone, Default)]
pub struct MarketCouncil {
    copilot: ChartCopilot,
}

impl MarketCouncil {
    pub fn new() -> Self {
        Self {
            copilot: ChartCopilot::new(),
        }
    }

    /// Convenes all 4 specialists concurrently. When `provider_config` is `Some`, calls the
    /// configured BYOK LLM provider in parallel (`tokio::join!`); when `None`, runs instant
    /// deterministic multi-specialist synthesis with zero API cost.
    pub async fn convene(
        &self,
        ctx: &MarketContext,
        prompt: &str,
        provider_config: Option<&ProviderConfig>,
    ) -> CouncilVerdict {
        let Some(cfg) = provider_config else {
            return Self::deterministic_council(ctx, prompt);
        };

        let make_req = |role: CouncilRole| CopilotRequest {
            prompt: format!(
                "[ROLE: {}] {}\nUser question: {}",
                role.title(),
                role.system_focus(),
                prompt
            ),
            context: ctx.clone(),
            provider_config: cfg.clone(),
        };

        let r0 = make_req(CouncilRole::TechnicalStructure);
        let r1 = make_req(CouncilRole::OrderflowLiquidity);
        let r2 = make_req(CouncilRole::MacroCatalyst);
        let r3 = make_req(CouncilRole::DevilsAdvocate);

        let (p0, p1, p2, p3) = tokio::join!(
            self.copilot.run(&r0),
            self.copilot.run(&r1),
            self.copilot.run(&r2),
            self.copilot.run(&r3),
        );

        let fallback = Self::deterministic_council(ctx, prompt);
        let results = [p0, p1, p2, p3];
        let mut specialists = Vec::with_capacity(4);
        let mut envelopes = Vec::new();

        for (idx, res) in results.into_iter().enumerate() {
            let role = CouncilRole::ALL[idx];
            match res {
                Ok(plan) => {
                    if idx == 0 {
                        envelopes.extend(plan.envelopes);
                    }
                    specialists.push(SpecialistReport {
                        role,
                        title: role.title().into(),
                        bias: plan.bias,
                        confidence: plan.confidence,
                        thesis: plan.summary,
                    });
                }
                Err(_) => {
                    specialists.push(fallback.specialists[idx].clone());
                }
            }
        }

        if envelopes.is_empty() {
            envelopes = fallback.envelopes;
        }

        Self::synthesize(specialists, envelopes)
    }

    /// Instant deterministic 4-specialist council for offline / zero-cost operation.
    pub fn deterministic_council(ctx: &MarketContext, prompt: &str) -> CouncilVerdict {
        let ind = &ctx.indicators;
        let last = ctx.last_price;

        // 1. Technical Structure
        let tech_bull = ind
            .ema20
            .zip(ind.ema50)
            .map(|(e20, e50)| e20 > e50 && last >= e20)
            .unwrap_or(ctx.window_change_pct > 0.0);
        let tech_bear = ind
            .ema20
            .zip(ind.ema50)
            .map(|(e20, e50)| e20 < e50 && last <= e20)
            .unwrap_or(ctx.window_change_pct < 0.0);
        let (tech_bias, tech_conf, tech_thesis) = if tech_bull {
            (
                MarketBias::Bullish,
                0.78_f32,
                format!(
                    "EMA20 > EMA50 with price holding above trend support ({:.2}). Swing structure favors continuation.",
                    last
                ),
            )
        } else if tech_bear {
            (
                MarketBias::Bearish,
                0.76_f32,
                format!(
                    "EMA20 < EMA50 with price capped below dynamic resistance ({:.2}). Lower-high structure intact.",
                    last
                ),
            )
        } else {
            (
                MarketBias::Neutral,
                0.60_f32,
                "Price oscillating between EMA20 and EMA50; awaiting clean structural break."
                    .into(),
            )
        };

        // 2. Orderflow & Liquidity
        let above_vwap = ind.vwap.map(|v| last > v).unwrap_or(false);
        let rsi = ind.rsi14.unwrap_or(50.0);
        let (of_bias, of_conf, of_thesis) = if above_vwap && rsi < 70.0 {
            (
                MarketBias::Bullish,
                0.72_f32,
                format!(
                    "Trading above session VWAP with room before exhaustion (RSI {:.1}); bids absorbing dips.",
                    rsi
                ),
            )
        } else if !above_vwap && rsi > 30.0 {
            (
                MarketBias::Bearish,
                0.70_f32,
                format!(
                    "Trading below session VWAP (RSI {:.1}); resting supply overhead near recent swing highs.",
                    rsi
                ),
            )
        } else {
            (
                MarketBias::Neutral,
                0.58_f32,
                format!(
                    "Extended momentum (RSI {:.1}) near liquidity extreme; high probability of stop-run mean reversion.",
                    rsi
                ),
            )
        };

        // 3. Macro & Volatility
        let regime = ind.regime.unwrap_or(MarketRegime::Ranging);
        let atr_pct = ind
            .atr14
            .map(|a| if last > 0.0 { (a / last) * 100.0 } else { 0.0 })
            .unwrap_or(0.0);
        let (mac_bias, mac_conf, mac_thesis) = match regime {
            MarketRegime::StrongTrend | MarketRegime::Trending => {
                let b = if ind.supertrend_bullish.unwrap_or(ctx.window_change_pct >= 0.0) {
                    MarketBias::Bullish
                } else {
                    MarketBias::Bearish
                };
                (
                    b,
                    0.74_f32,
                    format!(
                        "Directional trend regime (ATR {:.2}% of price); volatility expansion supports trend-following.",
                        atr_pct
                    ),
                )
            }
            MarketRegime::Ranging => (
                MarketBias::Neutral,
                0.65_f32,
                format!(
                    "Compressed/ranging volatility regime (ATR {:.2}% of price); fade range extremes until breakout confirms.",
                    atr_pct
                ),
            ),
        };

        // 4. Devil's Advocate (explicitly challenges majority)
        let bull_votes = [tech_bias, of_bias, mac_bias]
            .iter()
            .filter(|&&b| b == MarketBias::Bullish)
            .count();
        let bear_votes = [tech_bias, of_bias, mac_bias]
            .iter()
            .filter(|&&b| b == MarketBias::Bearish)
            .count();

        let (da_bias, da_conf, da_thesis) = if bull_votes > bear_votes {
            (
                MarketBias::Bearish,
                0.62_f32,
                format!(
                    "Invalidation risk: loss of {:.2} window low or RSI divergence could trigger long liquidations.",
                    ctx.window_low
                ),
            )
        } else if bear_votes > bull_votes {
            (
                MarketBias::Bullish,
                0.62_f32,
                format!(
                    "Invalidation risk: reclaim above {:.2} window high would squeeze crowded shorts rapidly.",
                    ctx.window_high
                ),
            )
        } else {
            (
                MarketBias::Neutral,
                0.66_f32,
                "Chop hazard: conflicting trend and volatility signals increase whipsaw probability on tight stops.".into(),
            )
        };

        let specialists = vec![
            SpecialistReport {
                role: CouncilRole::TechnicalStructure,
                title: CouncilRole::TechnicalStructure.title().into(),
                bias: tech_bias,
                confidence: tech_conf,
                thesis: tech_thesis,
            },
            SpecialistReport {
                role: CouncilRole::OrderflowLiquidity,
                title: CouncilRole::OrderflowLiquidity.title().into(),
                bias: of_bias,
                confidence: of_conf,
                thesis: of_thesis,
            },
            SpecialistReport {
                role: CouncilRole::MacroCatalyst,
                title: CouncilRole::MacroCatalyst.title().into(),
                bias: mac_bias,
                confidence: mac_conf,
                thesis: mac_thesis,
            },
            SpecialistReport {
                role: CouncilRole::DevilsAdvocate,
                title: CouncilRole::DevilsAdvocate.title().into(),
                bias: da_bias,
                confidence: da_conf,
                thesis: da_thesis,
            },
        ];

        let plan = deterministic_structure_plan(ctx, prompt);
        Self::synthesize(specialists, plan.envelopes)
    }

    fn synthesize(
        specialists: Vec<SpecialistReport>,
        envelopes: Vec<CommandEnvelope>,
    ) -> CouncilVerdict {
        // Weight the 3 primary specialists more heavily than Devil's Advocate (whose job is dissent)
        let mut score = 0.0_f32;
        let mut total_w = 0.0_f32;
        for s in &specialists {
            let w = if s.role == CouncilRole::DevilsAdvocate {
                0.35_f32
            } else {
                1.0_f32
            };
            let dir = match s.bias {
                MarketBias::Bullish => 1.0_f32,
                MarketBias::Bearish => -1.0_f32,
                MarketBias::Neutral => 0.0_f32,
            };
            score += dir * s.confidence * w;
            total_w += w;
        }
        let norm = if total_w > 0.0 { score / total_w } else { 0.0 };
        let consensus_bias = if norm > 0.12 {
            MarketBias::Bullish
        } else if norm < -0.12 {
            MarketBias::Bearish
        } else {
            MarketBias::Neutral
        };

        let aligned = specialists
            .iter()
            .filter(|s| s.role != CouncilRole::DevilsAdvocate && s.bias == consensus_bias)
            .count();
        let agreement_score = (aligned as f32) / 3.0_f32;
        let consensus_confidence = (norm.abs() + 0.35_f32).clamp(0.35_f32, 0.95_f32);

        let devils_advocate_warning = specialists
            .iter()
            .find(|s| s.role == CouncilRole::DevilsAdvocate)
            .map(|s| s.thesis.clone())
            .unwrap_or_default();

        let executive_summary = format!(
            "Council consensus: {:?} ({:.0}% confidence, {}/3 primary specialists aligned).",
            consensus_bias,
            consensus_confidence * 100.0_f32,
            aligned
        );

        CouncilVerdict {
            consensus_bias,
            consensus_confidence,
            agreement_score,
            executive_summary,
            devils_advocate_warning,
            specialists,
            envelopes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::build_market_context;
    use candel_core::{generate_synthetic_candles, ChartState};

    #[tokio::test]
    async fn offline_council_returns_four_specialists_and_verdict() {
        let candles = generate_synthetic_candles(180, 95_000.0, 60);
        let ctx = build_market_context(&ChartState::default(), &candles, 80, None);
        let council = MarketCouncil::new();
        let verdict = council
            .convene(&ctx, "Evaluate trend continuation vs trap risk", None)
            .await;

        assert_eq!(verdict.specialists.len(), 4);
        assert!(!verdict.devils_advocate_warning.is_empty());
        assert!(!verdict.envelopes.is_empty());
    }
}
