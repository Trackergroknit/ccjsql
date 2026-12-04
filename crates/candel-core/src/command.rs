// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::drawing::{Actor, DrawingObject};
use crate::types::{ChartType, IndicatorSpec, Price, Symbol, Timeframe};
use schemars::{schema_for, JsonSchema};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("drawing object {0} not found")]
    DrawingNotFound(Uuid),
    #[error("drawing object {0} is locked")]
    DrawingLocked(Uuid),
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
}

/// The Single Unified Command Enum for Candel.
/// Every action a human can perform in the UI and every action an AI agent can perform
/// via API/MCP flows through this exact enum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ChartCommand {
    // Drawings & Layers
    DrawObject {
        object: DrawingObject,
    },
    UpdateObject {
        object: DrawingObject,
    },
    DeleteObject {
        id: Uuid,
    },
    DeleteLayer {
        layer_id: String,
    },
    SetLayerVisibility {
        layer_id: String,
        visible: bool,
    },
    PromoteAiObjectToHuman {
        id: Uuid,
    },

    // Chart View & Mode
    SetSymbol {
        symbol: Symbol,
    },
    SetTimeframe {
        timeframe: Timeframe,
    },
    SetChartType {
        chart_type: ChartType,
    },
    SetViewport {
        start_timestamp_ns: i64,
        end_timestamp_ns: i64,
        min_price: Option<Price>,
        max_price: Option<Price>,
    },

    // Indicators
    AddIndicator {
        spec: IndicatorSpec,
    },
    RemoveIndicator {
        id: String,
    },

    // Alerts & Bar Replay
    CreateAlert {
        id: Uuid,
        name: String,
        condition_expr: String,
    },
    StartBarReplay {
        from_timestamp_ns: i64,
    },
    StepBarReplay {
        bars: u32,
    },
    StopBarReplay,
}

/// Wrapper capturing provenance and grouping for atomic multi-object AI passes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CommandEnvelope {
    pub id: Uuid,
    pub actor: Actor,
    pub batch_id: Option<Uuid>,
    pub command: ChartCommand,
}

impl CommandEnvelope {
    pub fn new(actor: Actor, command: ChartCommand) -> Self {
        Self {
            id: crate::next_entity_uuid(),
            actor,
            batch_id: None,
            command,
        }
    }
}

/// In-memory deterministic chart state mutated solely by `CommandBus`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartState {
    pub symbol: Symbol,
    pub timeframe: Timeframe,
    pub chart_type: ChartType,
    pub drawings: BTreeMap<Uuid, DrawingObject>,
    pub hidden_layers: BTreeSet<String>,
    pub indicators: BTreeMap<String, IndicatorSpec>,
    pub replay_timestamp_ns: Option<i64>,
}

impl Default for ChartState {
    fn default() -> Self {
        Self {
            symbol: Symbol::new("BINANCE", "BTCUSDT"),
            timeframe: Timeframe::Minutes(15),
            chart_type: ChartType::Candles,
            drawings: BTreeMap::new(),
            hidden_layers: BTreeSet::new(),
            indicators: BTreeMap::new(),
            replay_timestamp_ns: None,
        }
    }
}

/// Event-sourced command bus with full undo/redo snapshots.
#[derive(Debug, Default)]
pub struct CommandBus {
    state: ChartState,
    undo_stack: Vec<ChartState>,
    redo_stack: Vec<ChartState>,
    history: Vec<CommandEnvelope>,
}

impl CommandBus {
    pub fn new(initial: ChartState) -> Self {
        Self {
            state: initial,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            history: Vec::new(),
        }
    }

    pub fn state(&self) -> &ChartState {
        &self.state
    }

    pub fn history(&self) -> &[CommandEnvelope] {
        &self.history
    }

    /// Exports the exact JSON Schema of `ChartCommand` so any LLM API (OpenAI, Anthropic,
    /// Gemini, Ollama) or MCP client automatically gets 100% parity with human tools.
    pub fn export_ai_tool_schema() -> serde_json::Value {
        serde_json::to_value(schema_for!(ChartCommand)).expect("ChartCommand schema is valid")
    }

    pub fn dispatch(&mut self, envelope: CommandEnvelope) -> Result<(), CommandError> {
        let prev = self.state.clone();
        self.apply(&envelope.command)?;
        self.undo_stack.push(prev);
        self.redo_stack.clear();
        self.history.push(envelope);
        Ok(())
    }

    pub fn undo(&mut self) -> Result<(), CommandError> {
        let prev = self.undo_stack.pop().ok_or(CommandError::NothingToUndo)?;
        let current = std::mem::replace(&mut self.state, prev);
        self.redo_stack.push(current);
        Ok(())
    }

    pub fn redo(&mut self) -> Result<(), CommandError> {
        let next = self.redo_stack.pop().ok_or(CommandError::NothingToRedo)?;
        let current = std::mem::replace(&mut self.state, next);
        self.undo_stack.push(current);
        Ok(())
    }

    fn apply(&mut self, cmd: &ChartCommand) -> Result<(), CommandError> {
        match cmd {
            ChartCommand::DrawObject { object } => {
                self.state.drawings.insert(object.id, object.clone());
            }
            ChartCommand::UpdateObject { object } => {
                let existing = self
                    .state
                    .drawings
                    .get(&object.id)
                    .ok_or(CommandError::DrawingNotFound(object.id))?;
                if existing.locked {
                    return Err(CommandError::DrawingLocked(object.id));
                }
                self.state.drawings.insert(object.id, object.clone());
            }
            ChartCommand::DeleteObject { id } => {
                let existing = self
                    .state
                    .drawings
                    .get(id)
                    .ok_or(CommandError::DrawingNotFound(*id))?;
                if existing.locked {
                    return Err(CommandError::DrawingLocked(*id));
                }
                self.state.drawings.remove(id);
            }
            ChartCommand::DeleteLayer { layer_id } => {
                self.state
                    .drawings
                    .retain(|_, obj| obj.layer_id != *layer_id || obj.locked);
            }
            ChartCommand::SetLayerVisibility { layer_id, visible } => {
                if *visible {
                    self.state.hidden_layers.remove(layer_id);
                } else {
                    self.state.hidden_layers.insert(layer_id.clone());
                }
            }
            ChartCommand::PromoteAiObjectToHuman { id } => {
                let obj = self
                    .state
                    .drawings
                    .get_mut(id)
                    .ok_or(CommandError::DrawingNotFound(*id))?;
                obj.author = Actor::Human;
                obj.layer_id = "Human".to_string();
            }
            ChartCommand::SetSymbol { symbol } => {
                self.state.symbol = symbol.clone();
            }
            ChartCommand::SetTimeframe { timeframe } => {
                self.state.timeframe = *timeframe;
            }
            ChartCommand::SetChartType { chart_type } => {
                self.state.chart_type = *chart_type;
            }
            ChartCommand::SetViewport { .. } => {}
            ChartCommand::AddIndicator { spec } => {
                self.state.indicators.insert(spec.id.clone(), spec.clone());
            }
            ChartCommand::RemoveIndicator { id } => {
                self.state.indicators.remove(id);
            }
            ChartCommand::CreateAlert { .. } => {}
            ChartCommand::StartBarReplay { from_timestamp_ns } => {
                self.state.replay_timestamp_ns = Some(*from_timestamp_ns);
            }
            ChartCommand::StepBarReplay { bars } => {
                if let Some(ts) = self.state.replay_timestamp_ns.as_mut() {
                    *ts += (*bars as i64) * 60_000_000_000;
                }
            }
            ChartCommand::StopBarReplay => {
                self.state.replay_timestamp_ns = None;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{AnchorPoint, DrawingStyle, DrawingTool};

    #[test]
    fn ai_and_human_share_command_bus_with_undo_redo() {
        let mut bus = CommandBus::default();
        let obj = DrawingObject::new(
            "AI: Structure",
            Actor::Ai {
                agent_id: "structure-agent".into(),
                rationale: Some("4H bullish order block".into()),
            },
            DrawingTool::Rectangle,
            vec![
                AnchorPoint {
                    timestamp_ns: 1_700_000_000_000_000_000,
                    price: Price::from_f64(94_500.0),
                },
                AnchorPoint {
                    timestamp_ns: 1_700_003_600_000_000_000,
                    price: Price::from_f64(95_200.0),
                },
            ],
            DrawingStyle::default(),
        );
        let obj_id = obj.id;

        bus.dispatch(CommandEnvelope::new(
            obj.author.clone(),
            ChartCommand::DrawObject { object: obj },
        ))
        .unwrap();

        assert_eq!(bus.state().drawings.len(), 1);
        bus.undo().unwrap();
        assert_eq!(bus.state().drawings.len(), 0);
        bus.redo().unwrap();
        assert_eq!(bus.state().drawings.len(), 1);

        bus.dispatch(CommandEnvelope::new(
            Actor::Human,
            ChartCommand::PromoteAiObjectToHuman { id: obj_id },
        ))
        .unwrap();
        assert_eq!(bus.state().drawings[&obj_id].author, Actor::Human);
    }

    #[test]
    fn exports_valid_ai_tool_schema() {
        let schema = CommandBus::export_ai_tool_schema();
        assert!(schema.is_object());
        assert!(schema.get("oneOf").is_some() || schema.get("anyOf").is_some());
    }
}
