// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Built-in Model Context Protocol (MCP) JSON-RPC 2.0 server for external AI agents.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
pub struct McpRequest {
    #[allow(dead_code)]
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
pub struct McpResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}

impl McpResponse {
    pub fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Value, code: i64, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(json!({
                "code": code,
                "message": message.into(),
            })),
        }
    }
}

pub fn server_capabilities() -> Value {
    json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {
            "tools": {}
        },
        "serverInfo": {
            "name": "candel-mcp",
            "version": env!("CARGO_PKG_VERSION")
        }
    })
}

pub fn tool_definitions() -> Value {
    json!({
        "tools": [
            {
                "name": "candel_get_command_schema",
                "description": "Returns the JSON schema for all Human-AI ChartCommand drawing and indicator operations.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "candel_council_convene",
                "description": "Convenes the 4-agent Candel Market Council (Technical Structure, Orderflow, Macro/Volatility, Devil's Advocate) on a symbol.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "exchange": { "type": "string", "default": "BINANCE" },
                        "ticker": { "type": "string", "default": "BTCUSDT" },
                        "tf": { "type": "string", "default": "15m" },
                        "prompt": { "type": "string" }
                    },
                    "required": ["prompt"]
                }
            },
            {
                "name": "candel_strategy_lab",
                "description": "Runs Candel Strategy Lab with 70/30 walk-forward validation to discover the highest-scoring non-overfit strategy on a symbol.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "exchange": { "type": "string", "default": "BINANCE" },
                        "ticker": { "type": "string", "default": "BTCUSDT" },
                        "tf": { "type": "string", "default": "15m" },
                        "limit": { "type": "integer", "default": 300 }
                    }
                }
            },
            {
                "name": "candel_run_backtest",
                "description": "Compiles and executes a Candel Script strategy with deterministic zero-lookahead fills and Monte Carlo tear sheets.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "exchange": { "type": "string", "default": "BINANCE" },
                        "ticker": { "type": "string", "default": "BTCUSDT" },
                        "tf": { "type": "string", "default": "15m" },
                        "source": { "type": "string" }
                    },
                    "required": ["source"]
                }
            }
        ]
    })
}
