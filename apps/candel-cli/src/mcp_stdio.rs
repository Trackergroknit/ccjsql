// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Native `stdio` Model Context Protocol (`MCP`) JSON-RPC 2.0 Server (`candel mcp`).
//!
//! Reads line-delimited JSON-RPC 2.0 messages from `stdin`, ignores notifications without `"id"`
//! (such as `"notifications/initialized"`), and flushes single-line JSON-RPC 2.0 responses to `stdout`.

use crate::quant_cmd::{
    parse_exec_algo, parse_exec_side, run_headless_alpha, run_headless_backtest, run_headless_exec,
    run_headless_fix, run_headless_lake_benchmark, run_headless_macro, run_headless_options,
    BacktestCliOptions,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";
pub const MCP_SERVER_NAME: &str = "candel-mcp";
pub const MCP_SERVER_VERSION: &str = "6.1.0";

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

impl JsonRpcResponse {
    fn ok(id: Value, result: Value) -> String {
        serde_json::to_string(&Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        })
        .unwrap_or_else(|_| {
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"serialization error"}}"#
                .to_string()
        })
    }

    fn err(id: Value, code: i64, message: impl Into<String>) -> String {
        serde_json::to_string(&Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(json!({
                "code": code,
                "message": message.into(),
            })),
        })
        .unwrap_or_else(|_| {
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"serialization error"}}"#
                .to_string()
        })
    }
}

/// Returns the 7 institutional Candel MCP tools with full JSON Schema `inputSchema` definitions.
pub fn mcp_tool_definitions() -> Value {
    json!({
        "tools": [
            {
                "name": "candel_backtest_strategy",
                "description": "Runs a zero-lookahead Candel Script strategy (or auto-transpiles TradingView Pine Script v5) with adverse spread/slippage/fees and a 500-path Monte Carlo tear sheet.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "symbol": {
                            "type": "string",
                            "description": "Canonical exchange:ticker instrument (e.g. NASDAQ:NVDA, BINANCE:BTCUSDT).",
                            "default": "NASDAQ:NVDA"
                        },
                        "script": {
                            "type": "string",
                            "description": "Optional Candel Script strategy source code."
                        },
                        "pine_v5": {
                            "type": "string",
                            "description": "Optional TradingView Pine Script v5 source code to auto-transpile and backtest."
                        },
                        "bars": {
                            "type": "integer",
                            "description": "Number of historical OHLCV bars to evaluate.",
                            "default": 500,
                            "minimum": 20
                        },
                        "initial_capital": {
                            "type": "number",
                            "description": "Starting account equity in USD.",
                            "default": 10000.0
                        },
                        "monte_carlo_runs": {
                            "type": "integer",
                            "description": "Number of seeded Monte Carlo bootstrap paths.",
                            "default": 500
                        }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "candel_discover_alpha_hmm",
                "description": "Executes the 5-Agent Autonomous Alpha Discovery pipeline (CPCV, Deflated Sharpe, 3x spread stress), Barra 6-Factor Gram-Schmidt neutralization, and 3-State Gaussian HMM / BOCPD regime inference.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "symbol": {
                            "type": "string",
                            "description": "Instrument identifier (e.g. NASDAQ:NVDA, BINANCE:BTCUSDT).",
                            "default": "NASDAQ:NVDA"
                        },
                        "generations": {
                            "type": "integer",
                            "description": "Evolutionary AST alpha search generations.",
                            "default": 4,
                            "minimum": 1
                        },
                        "max_pbo_pct": {
                            "type": "number",
                            "description": "Maximum allowed Probability of Backtest Overfitting (%).",
                            "default": 25.0
                        },
                        "spread_stress_mult": {
                            "type": "number",
                            "description": "Adverse L2 spread multiplier for execution stress testing.",
                            "default": 3.0
                        },
                        "bars": {
                            "type": "integer",
                            "description": "Number of bars for factor and regime estimation.",
                            "default": 360,
                            "minimum": 32
                        }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "candel_simulate_algo_sor",
                "description": "Simulates parent-to-child institutional execution algorithms (TWAP, VWAP, POV, Iceberg, Almgren-Chriss Optimal IS), multi-venue Smart Order Routing (SOR), OFI toxicity guards, and Perold Post-Trade TCA.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "symbol": {
                            "type": "string",
                            "description": "Target equity or crypto instrument (routes across NASDAQ/Arca/BZX/IEX or Binance/Bybit/Coinbase/Hyperliquid/OKX).",
                            "default": "NASDAQ:NVDA"
                        },
                        "algo": {
                            "type": "string",
                            "enum": ["twap", "vwap", "pov", "iceberg", "almgren_chriss"],
                            "description": "Parent execution schedule algorithm.",
                            "default": "almgren_chriss"
                        },
                        "side": {
                            "type": "string",
                            "enum": ["buy", "sell"],
                            "description": "Parent order direction.",
                            "default": "buy"
                        },
                        "target_notional_usd": {
                            "type": "number",
                            "description": "Parent order target notional size in USD.",
                            "default": 250000.0
                        },
                        "horizon_slices": {
                            "type": "integer",
                            "description": "Number of child execution intervals.",
                            "default": 16,
                            "minimum": 1
                        },
                        "urgency": {
                            "type": "number",
                            "description": "Almgren-Chriss risk-aversion urgency parameter (0.1..=5.0).",
                            "default": 1.0
                        },
                        "max_pov_pct": {
                            "type": "number",
                            "description": "Maximum Percentage-of-Volume participation cap (%).",
                            "default": 12.0
                        },
                        "bars": {
                            "type": "integer",
                            "description": "Number of microstructure candles.",
                            "default": 180
                        }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "candel_calibrate_options_3d",
                "description": "Calibrates an arbitrage-free 119-node Gatheral SVI + Hagan SABR 3D implied volatility surface and evaluates multi-leg option structures with 1st, 2nd & 3rd-order portfolio Greeks and Spot x IV stress matrices.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "symbol": {
                            "type": "string",
                            "description": "Underlying equity or crypto symbol.",
                            "default": "NASDAQ:NVDA"
                        },
                        "preset": {
                            "type": "string",
                            "enum": [
                                "iron_condor",
                                "broken_wing_butterfly",
                                "long_straddle",
                                "bull_call_spread",
                                "calendar_spread",
                                "gamma_scalp_0dte"
                            ],
                            "description": "Institutional multi-leg option strategy preset.",
                            "default": "iron_condor"
                        },
                        "risk_free_rate": {
                            "type": "number",
                            "description": "Annualized risk-free interest rate (decimal, e.g. 0.045 = 4.5%).",
                            "default": 0.045
                        },
                        "bars": {
                            "type": "integer",
                            "description": "Historical bars for Parkinson realized volatility & skew calibration.",
                            "default": 180
                        }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "candel_macro_temporal_rag",
                "description": "Builds Svensson (NSS) 6-parameter US Treasury & ECB German Bund yield curves with scenario shocks, Fed Net Liquidity telemetry, and Zero-Lookahead Candle-Pinned Temporal Vector RAG causal synthesis.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "symbol": {
                            "type": "string",
                            "description": "Equity (SEC EDGAR 10-Q/8-K/13F/Form 4) or crypto (Hyperliquid/CEX+DEX OI) symbol.",
                            "default": "NASDAQ:NVDA"
                        },
                        "curve_shock_bps": {
                            "type": "number",
                            "description": "Parallel/front-end sovereign yield curve shock in basis points (e.g. +100 or -75).",
                            "default": 0.0
                        },
                        "query_bar_index": {
                            "type": "integer",
                            "description": "Optional candle index to pin the hard zero-lookahead RAG timestamp gate."
                        },
                        "rag_query": {
                            "type": "string",
                            "description": "Semantic causal query for point-in-time disclosures.",
                            "default": ""
                        },
                        "bars": {
                            "type": "integer",
                            "description": "Number of bars in the macro window.",
                            "default": 180
                        }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "candel_fix44_prop_cro",
                "description": "Executes a verified FIX 4.4 Prime/ECN wire session (Logon, Gap/ResendRequest, NewOrderSingle, Drop-Copy ExecReport), FIDO2/TPM2/Secure Enclave HMAC-SHA256 order attestation, and Prop-Desk CRO internal dark mid crossing.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "symbol": {
                            "type": "string",
                            "description": "Instrument routed through the Prop CRO mesh and FIX 4.4 ECN.",
                            "default": "NASDAQ:NVDA"
                        },
                        "order_side": {
                            "type": "string",
                            "enum": ["buy", "sell"],
                            "description": "Order side.",
                            "default": "buy"
                        },
                        "order_qty": {
                            "type": "number",
                            "description": "Order quantity in shares or contracts.",
                            "default": 500.0
                        },
                        "limit_price": {
                            "type": "number",
                            "description": "Optional explicit limit price for residual external FIX 35=D routing."
                        },
                        "hardware_enclave_mode": {
                            "type": "string",
                            "enum": ["fido2_yubikey", "tpm2_win_hello", "macos_secure_enclave"],
                            "description": "Hardware security enclave attestation provider.",
                            "default": "fido2_yubikey"
                        },
                        "internal_crossing_enabled": {
                            "type": "boolean",
                            "description": "Enable consolidated-mid internal dark crossing across opposite prop pods before external ECN routing.",
                            "default": true
                        },
                        "sender_comp_id": {
                            "type": "string",
                            "default": "CANDEL_PROP_01"
                        },
                        "target_comp_id": {
                            "type": "string",
                            "default": "PRIME_ECN_NY4"
                        },
                        "bars": {
                            "type": "integer",
                            "default": 180
                        }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "candel_lake_benchmark",
                "description": "Benchmarks `.clake` (CLK1) columnar delta-varint L3 Market-By-Order compression, orderbook OFI microstructure replay, and wgpu WGSL @compute 3D parameter cube sweeps.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "symbol": {
                            "type": "string",
                            "description": "Instrument for L3 MBO synthesis and 3D parameter sweep.",
                            "default": "BINANCE:BTCUSDT"
                        },
                        "bars": {
                            "type": "integer",
                            "description": "Number of OHLCV bars to synthesize and sweep.",
                            "default": 240,
                            "minimum": 24
                        },
                        "events_per_bar": {
                            "type": "integer",
                            "description": "L3 Market-By-Order events synthesized per bar (8..=256).",
                            "default": 32
                        },
                        "workgroup_size": {
                            "type": "integer",
                            "description": "WGSL @compute @workgroup_size(N, 1, 1) kernel width.",
                            "default": 64
                        }
                    },
                    "additionalProperties": false
                }
            }
        ]
    })
}

enum ToolDispatchOutcome {
    Success(Value),
    DomainError(String),
    UnknownTool(String),
}

fn dispatch_mcp_tool(tool_name: &str, args: &Value) -> ToolDispatchOutcome {
    let str_arg = |key: &str, default: &str| -> String {
        args.get(key)
            .and_then(Value::as_str)
            .unwrap_or(default)
            .to_string()
    };
    let usize_arg = |key: &str, default: usize| -> usize {
        args.get(key)
            .and_then(Value::as_u64)
            .map_or(default, |v| v as usize)
    };
    let f64_arg = |key: &str, default: f64| -> f64 {
        args.get(key).and_then(Value::as_f64).unwrap_or(default)
    };

    match tool_name {
        "candel_backtest_strategy" => {
            let opts = BacktestCliOptions {
                symbol: str_arg("symbol", "NASDAQ:NVDA"),
                script_source: args
                    .get("script")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(ToString::to_string),
                pine_source: args
                    .get("pine_v5")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(ToString::to_string),
                bars: usize_arg("bars", 500),
                initial_capital: f64_arg("initial_capital", 10_000.0),
                monte_carlo_runs: usize_arg("monte_carlo_runs", 500),
                csv_path: None,
            };
            match run_headless_backtest(&opts) {
                Ok(rep) => match serde_json::to_value(rep) {
                    Ok(v) => ToolDispatchOutcome::Success(v),
                    Err(e) => ToolDispatchOutcome::DomainError(e.to_string()),
                },
                Err(e) => ToolDispatchOutcome::DomainError(e),
            }
        }
        "candel_discover_alpha_hmm" => {
            let sym = str_arg("symbol", "NASDAQ:NVDA");
            let gens = usize_arg("generations", 4);
            let max_pbo = f64_arg("max_pbo_pct", 25.0);
            let stress = f64_arg("spread_stress_mult", 3.0);
            let bars = usize_arg("bars", 360);
            match run_headless_alpha(&sym, gens, max_pbo, stress, bars) {
                Ok(rep) => match serde_json::to_value(rep) {
                    Ok(v) => ToolDispatchOutcome::Success(v),
                    Err(e) => ToolDispatchOutcome::DomainError(e.to_string()),
                },
                Err(e) => ToolDispatchOutcome::DomainError(e),
            }
        }
        "candel_simulate_algo_sor" => {
            let sym = str_arg("symbol", "NASDAQ:NVDA");
            let algo = match parse_exec_algo(&str_arg("algo", "almgren_chriss")) {
                Ok(a) => a,
                Err(e) => return ToolDispatchOutcome::DomainError(e),
            };
            let side = match parse_exec_side(&str_arg("side", "buy")) {
                Ok(s) => s,
                Err(e) => return ToolDispatchOutcome::DomainError(e),
            };
            let notional = f64_arg("target_notional_usd", 250_000.0);
            let slices = usize_arg("horizon_slices", 16);
            let urgency = f64_arg("urgency", 1.0);
            let max_pov = f64_arg("max_pov_pct", 12.0);
            let bars = usize_arg("bars", 180);

            match run_headless_exec(&sym, algo, side, notional, slices, urgency, max_pov, bars) {
                Ok(rep) => match serde_json::to_value(rep) {
                    Ok(v) => ToolDispatchOutcome::Success(v),
                    Err(e) => ToolDispatchOutcome::DomainError(e.to_string()),
                },
                Err(e) => ToolDispatchOutcome::DomainError(e),
            }
        }
        "candel_calibrate_options_3d" => {
            let sym = str_arg("symbol", "NASDAQ:NVDA");
            let preset = str_arg("preset", "iron_condor");
            let rfr = f64_arg("risk_free_rate", 0.045);
            let bars = usize_arg("bars", 180);
            match run_headless_options(&sym, &preset, rfr, bars) {
                Ok(rep) => match serde_json::to_value(rep) {
                    Ok(v) => ToolDispatchOutcome::Success(v),
                    Err(e) => ToolDispatchOutcome::DomainError(e.to_string()),
                },
                Err(e) => ToolDispatchOutcome::DomainError(e),
            }
        }
        "candel_macro_temporal_rag" => {
            let sym = str_arg("symbol", "NASDAQ:NVDA");
            let shock = f64_arg("curve_shock_bps", 0.0);
            let pin_bar = args
                .get("query_bar_index")
                .and_then(Value::as_u64)
                .map(|v| v as usize);
            let query = str_arg("rag_query", "");
            let bars = usize_arg("bars", 180);
            match run_headless_macro(&sym, shock, pin_bar, &query, bars) {
                Ok(rep) => match serde_json::to_value(rep) {
                    Ok(v) => ToolDispatchOutcome::Success(v),
                    Err(e) => ToolDispatchOutcome::DomainError(e.to_string()),
                },
                Err(e) => ToolDispatchOutcome::DomainError(e),
            }
        }
        "candel_fix44_prop_cro" => {
            let sym = str_arg("symbol", "NASDAQ:NVDA");
            let side = str_arg("order_side", "buy");
            let qty = f64_arg("order_qty", 500.0);
            let limit_price = args.get("limit_price").and_then(Value::as_f64);
            let enclave = str_arg("hardware_enclave_mode", "fido2_yubikey");
            let crossing = args
                .get("internal_crossing_enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            let sender = str_arg("sender_comp_id", "CANDEL_PROP_01");
            let target = str_arg("target_comp_id", "PRIME_ECN_NY4");
            let bars = usize_arg("bars", 180);

            match run_headless_fix(
                &sym,
                &side,
                qty,
                limit_price,
                &enclave,
                crossing,
                &sender,
                &target,
                bars,
            ) {
                Ok(rep) => match serde_json::to_value(rep) {
                    Ok(v) => ToolDispatchOutcome::Success(v),
                    Err(e) => ToolDispatchOutcome::DomainError(e.to_string()),
                },
                Err(e) => ToolDispatchOutcome::DomainError(e),
            }
        }
        "candel_lake_benchmark" => {
            let sym = str_arg("symbol", "BINANCE:BTCUSDT");
            let bars = usize_arg("bars", 240);
            let events_per_bar = usize_arg("events_per_bar", 32);
            let wg = usize_arg("workgroup_size", 64) as u32;
            match run_headless_lake_benchmark(&sym, bars, events_per_bar, wg) {
                Ok(rep) => match serde_json::to_value(rep) {
                    Ok(v) => ToolDispatchOutcome::Success(v),
                    Err(e) => ToolDispatchOutcome::DomainError(e.to_string()),
                },
                Err(e) => ToolDispatchOutcome::DomainError(e),
            }
        }
        other => ToolDispatchOutcome::UnknownTool(other.to_string()),
    }
}

/// Processes a single JSON-RPC 2.0 `stdio` line.
/// Returns `None` for blank lines or JSON-RPC notifications lacking an `"id"` field.
pub fn handle_mcp_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let parsed: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => {
            return Some(JsonRpcResponse::err(
                Value::Null,
                -32700,
                format!("Parse error: {e}"),
            ));
        }
    };

    let Some(obj) = parsed.as_object() else {
        return Some(JsonRpcResponse::err(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON-RPC object",
        ));
    };

    // JSON-RPC 2.0 notifications omit `"id"` (e.g. `notifications/initialized`) and MUST NOT
    // trigger any response frame on stdout.
    let id = obj.get("id")?.clone();

    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        return Some(JsonRpcResponse::err(
            id,
            -32600,
            "Invalid Request: missing string `method`",
        ));
    };

    let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));

    match method {
        "initialize" => Some(JsonRpcResponse::ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": MCP_SERVER_NAME,
                    "version": MCP_SERVER_VERSION
                }
            }),
        )),
        "ping" => Some(JsonRpcResponse::ok(id, json!({}))),
        "tools/list" => Some(JsonRpcResponse::ok(id, mcp_tool_definitions())),
        "tools/call" => {
            let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
                return Some(JsonRpcResponse::err(
                    id,
                    -32602,
                    "Invalid params: `tools/call` requires string `params.name`",
                ));
            };
            let arguments = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            match dispatch_mcp_tool(tool_name, &arguments) {
                ToolDispatchOutcome::Success(payload) => {
                    let pretty = serde_json::to_string_pretty(&payload)
                        .unwrap_or_else(|_| payload.to_string());
                    Some(JsonRpcResponse::ok(
                        id,
                        json!({
                            "content": [
                                {
                                    "type": "text",
                                    "text": pretty
                                }
                            ],
                            "isError": false
                        }),
                    ))
                }
                ToolDispatchOutcome::DomainError(err_msg) => Some(JsonRpcResponse::ok(
                    id,
                    json!({
                        "content": [
                            {
                                "type": "text",
                                "text": format!("{{\"error\": {:?}}}", err_msg)
                            }
                        ],
                        "isError": true
                    }),
                )),
                ToolDispatchOutcome::UnknownTool(unknown) => Some(JsonRpcResponse::err(
                    id,
                    -32602,
                    format!("Unknown MCP tool: '{unknown}'"),
                )),
            }
        }
        other => Some(JsonRpcResponse::err(
            id,
            -32601,
            format!("Method not found: '{other}'"),
        )),
    }
}

/// Runs the blocking line-delimited JSON-RPC 2.0 `stdio` MCP loop until `stdin` reaches EOF.
pub fn run_mcp_stdio_loop() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    let mut line = String::new();

    loop {
        line.clear();
        let bytes_read = reader
            .read_line(&mut line)
            .map_err(|e| format!("stdin read error: {e}"))?;
        if bytes_read == 0 {
            break;
        }
        if let Some(resp) = handle_mcp_line(&line) {
            writeln!(writer, "{resp}").map_err(|e| format!("stdout write error: {e}"))?;
            writer
                .flush()
                .map_err(|e| format!("stdout flush error: {e}"))?;
        }
    }

    Ok(())
}
