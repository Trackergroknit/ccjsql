// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::{
    context::{MarketContext, MarketRegime},
    provider::{AiError, AiGateway, ProviderConfig},
};
use candel_core::{
    Actor, AnchorPoint, ChartCommand, CommandBus, CommandEnvelope, DrawingObject, DrawingStyle,
    DrawingTool, Price,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketBias {
    Bullish,
    Bearish,
    Neutral,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopilotRequest {
    pub prompt: String,
    pub context: MarketContext,
    pub provider_config: ProviderConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopilotResponse {
    pub summary: String,
    pub bias: MarketBias,
    pub confidence: f32,
    #[serde(default)]
    pub key_levels: Vec<f64>,
    #[serde(default)]
    pub commands: Vec<ChartCommand>,
}

/// Validated execution plan ready to dispatch onto `candel_core::CommandBus`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CopilotPlan {
    pub agent_id: String,
    pub summary: String,
    pub bias: MarketBias,
    pub confidence: f32,
    pub key_levels: Vec<f64>,
    pub envelopes: Vec<CommandEnvelope>,
}

/// Chart-Native AI Copilot: serializes market context + `ChartCommand` JSON schema and returns executable `CommandEnvelope`s.
#[derive(Debug, Clone, Default)]
pub struct ChartCopilot {
    gateway: AiGateway,
}

impl ChartCopilot {
    pub fn new() -> Self {
        Self {
            gateway: AiGateway::new(),
        }
    }

    pub fn build_system_prompt() -> String {
        let schema = CommandBus::export_ai_tool_schema();
        format!(
            concat!(
                "You are Candel Copilot (https://candel.app), an institutional-grade quantitative chart analyst.\n",
                "You have 100% tool parity with human traders through the unified `ChartCommand` schema.\n",
                "RULES:\n",
                "1. Always return ONLY a single valid JSON object matching:\n",
                "   {{\"summary\": string, \"bias\": \"bullish\"|\"bearish\"|\"neutral\", \"confidence\": 0.0..1.0, \"key_levels\": [f64], \"commands\": [ChartCommand]}}\n",
                "2. Ground EVERY anchor timestamp_ns and price strictly in the provided `recent_candles`, `swing_highs`, and `swing_lows` — never invent timestamps.\n",
                "3. Put structural drawings on layer \"AI: Structure\", support/resistance & zones on \"AI: Liquidity\", and R:R trade plans on \"AI: Scenarios\".\n",
                "4. Tag every DrawingObject with `author: {{\"kind\": \"ai\", \"agent_id\": \"candel-copilot\", \"rationale\": \"...\"}}`.\n",
                "5. Keep drawings clean, high-conviction, and non-overlapping (typically 2 to 6 commands).\n\n",
                "ChartCommand JSON Schema:\n{}"
            ),
            schema
        )
    }

    pub async fn run(&self, req: &CopilotRequest) -> Result<CopilotPlan, AiError> {
        let system_prompt = Self::build_system_prompt();
        let ctx_json = serde_json::to_string(&req.context)
            .map_err(|e| AiError::ParseError(format!("failed to serialize context: {e}")))?;
        let user_prompt = format!(
            "User request: {}\n\nMarketContext JSON:\n{}",
            req.prompt, ctx_json
        );

        let raw = self
            .gateway
            .complete(
                &req.provider_config,
                &system_prompt,
                &user_prompt,
                req.context.chart_image_png_base64.as_deref(),
            )
            .await?;

        let parsed = parse_copilot_response(&raw)?;
        let agent_id = format!(
            "{}:{}",
            req.provider_config.provider.id(),
            req.provider_config.model
        );
        let batch_id = Uuid::new_v4();
        let envelopes = parsed
            .commands
            .into_iter()
            .map(|cmd| {
                let mut env = CommandEnvelope::new(
                    Actor::Ai {
                        agent_id: agent_id.clone(),
                        rationale: Some(parsed.summary.clone()),
                    },
                    cmd,
                );
                env.batch_id = Some(batch_id);
                env
            })
            .collect();

        Ok(CopilotPlan {
            agent_id,
            summary: parsed.summary,
            bias: parsed.bias,
            confidence: parsed.confidence.clamp(0.0_f32, 1.0_f32),
            key_levels: parsed.key_levels,
            envelopes,
        })
    }
}

/// Extracts and parses a `CopilotResponse` from raw LLM output (supports raw JSON or ```json code fences).
pub fn parse_copilot_response(raw: &str) -> Result<CopilotResponse, AiError> {
    let cleaned = extract_json_object(raw)
        .ok_or_else(|| AiError::ParseError("no JSON object found in AI response".into()))?;
    serde_json::from_str::<CopilotResponse>(cleaned)
        .map_err(|e| AiError::ParseError(format!("{e}")))
}

fn extract_json_object(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        return Some(trimmed);
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end > start {
        Some(&trimmed[start..=end])
    } else {
        None
    }
}

/// Deterministic, zero-cost local AI structure pass grounded in `MarketContext` swings, ATR, RSI, VWAP, and Supertrend.
/// Runs offline without an API key so users can test full AI-layer `ChartCommand` parity immediately.
pub fn deterministic_structure_plan(ctx: &MarketContext, prompt: &str) -> CopilotPlan {
    let bull_votes = [
        ctx.indicators
            .ema20
            .zip(ctx.indicators.ema50)
            .map(|(e20, e50)| e20 > e50),
        ctx.indicators.supertrend_bullish,
        ctx.indicators.vwap.map(|v| ctx.last_price >= v),
        ctx.indicators.rsi14.map(|r| r >= 50.0),
    ]
    .into_iter()
    .flatten()
    .filter(|&b| b)
    .count();

    let bias = if bull_votes >= 3 {
        MarketBias::Bullish
    } else if bull_votes <= 1 {
        MarketBias::Bearish
    } else {
        MarketBias::Neutral
    };

    let regime_label = match ctx.indicators.regime {
        Some(MarketRegime::StrongTrend) => "strong trend",
        Some(MarketRegime::Trending) => "trending",
        Some(MarketRegime::Ranging) | None => "ranging",
    };

    let mut commands = Vec::new();
    let mut key_levels = Vec::new();
    let actor = Actor::Ai {
        agent_id: "candel-local-structure".into(),
        rationale: Some(format!("Local structure pass for: {prompt}")),
    };

    let first_ts = ctx.recent_candles.first().map(|c| c.ts).unwrap_or(0);
    let last_ts = ctx.recent_candles.last().map(|c| c.ts).unwrap_or(0);

    // 1. Key resistance & support horizontal lines on "AI: Liquidity"
    if ctx.window_high > ctx.window_low {
        key_levels.push(ctx.window_high);
        key_levels.push(ctx.window_low);

        commands.push(ChartCommand::DrawObject {
            object: DrawingObject::new(
                "AI: Liquidity",
                actor.clone(),
                DrawingTool::HorizontalLine,
                vec![AnchorPoint {
                    timestamp_ns: last_ts,
                    price: Price::from_f64(ctx.window_high),
                }],
                DrawingStyle {
                    stroke_color: "#F43F5E".into(),
                    label: Some(format!("AI Liquidity High {:.2}", ctx.window_high)),
                    ..Default::default()
                },
            ),
        });

        commands.push(ChartCommand::DrawObject {
            object: DrawingObject::new(
                "AI: Liquidity",
                actor.clone(),
                DrawingTool::HorizontalLine,
                vec![AnchorPoint {
                    timestamp_ns: last_ts,
                    price: Price::from_f64(ctx.window_low),
                }],
                DrawingStyle {
                    stroke_color: "#10B981".into(),
                    label: Some(format!("AI Liquidity Low {:.2}", ctx.window_low)),
                    ..Default::default()
                },
            ),
        });
    }

    // 2. Swing Fibonacci retracement on "AI: Structure"
    if let (Some(sh), Some(sl)) = (ctx.swing_highs.last(), ctx.swing_lows.last()) {
        commands.push(ChartCommand::DrawObject {
            object: DrawingObject::new(
                "AI: Structure",
                actor.clone(),
                DrawingTool::FibRetracement {
                    levels: vec![
                        0.0_f32, 0.236_f32, 0.382_f32, 0.5_f32, 0.618_f32, 0.786_f32, 1.0_f32,
                    ],
                    extend_right: false,
                },
                vec![
                    AnchorPoint {
                        timestamp_ns: sl.timestamp_ns,
                        price: Price::from_f64(sl.price),
                    },
                    AnchorPoint {
                        timestamp_ns: sh.timestamp_ns,
                        price: Price::from_f64(sh.price),
                    },
                ],
                DrawingStyle {
                    stroke_color: "#38BDF8".into(),
                    label: Some("AI Swing Fib".into()),
                    ..Default::default()
                },
            ),
        });
    }

    // 3. ATR-calibrated Risk/Reward scenario box on "AI: Scenarios"
    let atr = ctx
        .indicators
        .atr14
        .unwrap_or((ctx.window_high - ctx.window_low) * 0.1)
        .max(1e-4);
    let entry = ctx.last_price;
    let is_long = bias != MarketBias::Bearish;
    let (sl_price, tp_price) = if is_long {
        (entry - atr * 1.5, entry + atr * 3.75)
    } else {
        (entry + atr * 1.5, entry - atr * 3.75)
    };

    if entry > 0.0 && last_ts > first_ts {
        let bar_dt = (last_ts - first_ts) / (ctx.recent_candles.len().max(2) as i64 - 1);
        let end_ts = last_ts + bar_dt * 16;
        let tool = if is_long {
            DrawingTool::LongPosition {
                entry: Price::from_f64(entry),
                stop_loss: Price::from_f64(sl_price),
                take_profit: Price::from_f64(tp_price),
                risk_percent: Some(1.0_f32),
            }
        } else {
            DrawingTool::ShortPosition {
                entry: Price::from_f64(entry),
                stop_loss: Price::from_f64(sl_price),
                take_profit: Price::from_f64(tp_price),
                risk_percent: Some(1.0_f32),
            }
        };

        commands.push(ChartCommand::DrawObject {
            object: DrawingObject::new(
                "AI: Scenarios",
                actor.clone(),
                tool,
                vec![
                    AnchorPoint {
                        timestamp_ns: last_ts,
                        price: Price::from_f64(entry),
                    },
                    AnchorPoint {
                        timestamp_ns: end_ts,
                        price: Price::from_f64(entry),
                    },
                ],
                DrawingStyle {
                    label: Some(if is_long {
                        "AI 2.5R Long Scenario".into()
                    } else {
                        "AI 2.5R Short Scenario".into()
                    }),
                    ..Default::default()
                },
            ),
        });
    }

    let rsi_txt = ctx
        .indicators
        .rsi14
        .map(|r| format!("{r:.1}"))
        .unwrap_or_else(|| "n/a".into());
    let summary = format!(
        "{} ({}) is in a {} regime at {:.2} (RSI14={}, ATR14={:.2}). Plotted liquidity bounds, swing Fibs, and a 2.5R {} scenario.",
        ctx.symbol,
        ctx.timeframe,
        regime_label,
        ctx.last_price,
        rsi_txt,
        atr,
        if is_long { "long" } else { "short" }
    );

    let batch_id = Uuid::new_v4();
    let envelopes = commands
        .into_iter()
        .map(|cmd| {
            let mut env = CommandEnvelope::new(actor.clone(), cmd);
            env.batch_id = Some(batch_id);
            env
        })
        .collect();

    CopilotPlan {
        agent_id: "candel-local-structure".into(),
        summary,
        bias,
        confidence: if bias == MarketBias::Neutral {
            0.55_f32
        } else {
            0.72_f32
        },
        key_levels,
        envelopes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::build_market_context;
    use candel_core::{generate_synthetic_candles, ChartState};

    #[test]
    fn parses_fenced_copilot_json() {
        let raw = r#"Here is the analysis:
```json
{
  "summary": "Bullish structure above VWAP",
  "bias": "bullish",
  "confidence": 0.82,
  "key_levels": [94500.0, 96200.0],
  "commands": [
    { "action": "set_chart_type", "chart_type": "heikin_ashi" }
  ]
}
```"#;
        let parsed = parse_copilot_response(raw).expect("should parse fenced JSON");
        assert_eq!(parsed.bias, MarketBias::Bullish);
        assert_eq!(parsed.commands.len(), 1);
    }

    #[test]
    fn deterministic_plan_dispatches_cleanly_onto_command_bus() {
        let candles = generate_synthetic_candles(250, 95_000.0, 60);
        let state = ChartState::default();
        let ctx = build_market_context(&state, &candles, 80, None);
        let plan = deterministic_structure_plan(&ctx, "Analyze structure and risk/reward");
        assert!(!plan.envelopes.is_empty());

        let mut bus = CommandBus::new(state);
        for env in plan.envelopes {
            bus.dispatch(env).expect("AI command must dispatch cleanly");
        }
        assert!(bus.state().drawings.len() >= 3);
    }
}
