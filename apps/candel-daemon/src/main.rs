// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
mod mcp;

// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, Request, State,
    },
    http::{header, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use candel_ai::{
    build_market_context, deterministic_structure_plan, AiProvider, ChartCopilot, CopilotPlan,
    CopilotRequest, CouncilVerdict, EnvKeyStore, KeyStore, MarketCouncil, ProviderConfig,
    StrategyLab, StrategyLabConfig, StrategyLabReport,
};
use candel_alpha::{run_alpha_research_suite, AlphaSuiteReport, AlphaSuiteRequest};
use candel_auth::{send_mailcow_verification_email, AccountManager, AuthError, PublicUserProfile};
use candel_backtest::{BacktestConfig, BacktestEngine, BacktestReport};
use candel_core::{Candle, ChartState, CommandBus, Symbol, Timeframe};
use candel_exec::{simulate_execution_plan, ExecAlgoRequest, ExecSimulationReport};
use candel_feed::{BinanceFeed, FeedEvent, MarketRouter};
use candel_fix::{run_fix_prop_gateway_suite, FixGatewayReport, FixGatewayRequest};
use candel_lake::{
    compute_vpin_series, run_tiled_3d_sweep, synthesize_mbo_session_from_candles, CubeSweepReport,
    CubeSweepRequest,
};
use candel_macro::{run_macro_intelligence_suite, MacroSuiteReport, MacroSuiteRequest};
use candel_options::{calibrate_vol_surface, evaluate_multileg_strategy, MultiLegRequest};
use candel_script::{SandboxLimits, ScriptEngine, ScriptOutput};
use candel_store::LocalCandleStore;
use candel_stream::{
    expand_candles_to_intrabar_ticks, pack_webgl2_viewport_instances, parse_exchange_ws_frame,
    IntrabarReplayTickDto, NormalizedTickDto, WebGl2ViewportPackDto,
};
use candel_sync::{EncryptedSyncEnvelope, QuantHubPackage, QuantHubRegistry};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
};

const MOBILE_HTML: &str = include_str!("../../candel-site/mobile/index.html");
const DOCS_HTML: &str = include_str!("../../candel-site/docs/index.html");
const MOBILE_MANIFEST: &str = include_str!("../../candel-site/mobile/manifest.webmanifest");

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct DaemonRelayStore {
    /// Keyed by blinded `channel_id` (`ch_<20 hex>`). Daemon never knows passphrase or plaintext.
    channels: HashMap<String, Vec<EncryptedSyncEnvelope>>,
    emergency_kill_locked: bool,
    kill_lock_reason: String,
}
use tokio::sync::broadcast;
use tracing::info;

#[derive(Clone)]
struct AppState {
    cmd_tx: broadcast::Sender<String>,
    feed_tx: broadcast::Sender<FeedEvent>,
    command_schema: Arc<serde_json::Value>,
    store: Arc<LocalCandleStore>,
    router: MarketRouter,
    copilot: ChartCopilot,
    council: MarketCouncil,
    accounts: AccountManager,
    relay: Arc<Mutex<DaemonRelayStore>>,
    quant_hub: Arc<Mutex<QuantHubRegistry>>,
    data_dir: PathBuf,
}

#[derive(Serialize)]
struct HealthResponse {
    service: &'static str,
    version: &'static str,
    status: &'static str,
    license: &'static str,
    author: &'static str,
    feed_subscribers: usize,
}

#[derive(Serialize)]
struct ProviderInfo {
    id: &'static str,
    name: &'static str,
    default_model: &'static str,
    requires_api_key: bool,
    env_key_configured: bool,
}

#[derive(Deserialize)]
struct CandlesQuery {
    #[serde(default = "default_exchange")]
    exchange: String,
    #[serde(default = "default_ticker")]
    ticker: String,
    #[serde(default = "default_tf")]
    tf: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

#[derive(Deserialize)]
struct AiAnalyzeRequest {
    #[serde(default = "default_exchange")]
    exchange: String,
    #[serde(default = "default_ticker")]
    ticker: String,
    #[serde(default = "default_tf")]
    tf: String,
    #[serde(default = "default_limit")]
    limit: usize,
    prompt: String,
    /// Optional BYOK provider (`openai`, `anthropic`, `gemini`, `openrouter`, `ollama`).
    /// If omitted, runs the deterministic offline structure analyzer.
    provider: Option<AiProvider>,
    model: Option<String>,
    api_key: Option<String>,
    base_url: Option<String>,
    chart_image_png_base64: Option<String>,
    #[serde(default = "default_true")]
    broadcast_commands: bool,
}

#[derive(Deserialize)]
struct ScriptRunRequest {
    #[serde(default = "default_exchange")]
    exchange: String,
    #[serde(default = "default_ticker")]
    ticker: String,
    #[serde(default = "default_tf")]
    tf: String,
    #[serde(default = "default_limit")]
    limit: usize,
    source: String,
    #[serde(default)]
    limits: SandboxLimits,
}

#[derive(Deserialize)]
struct BacktestRunRequest {
    #[serde(default = "default_exchange")]
    exchange: String,
    #[serde(default = "default_ticker")]
    ticker: String,
    #[serde(default = "default_tf")]
    tf: String,
    #[serde(default = "default_limit")]
    limit: usize,
    source: String,
    #[serde(default)]
    limits: SandboxLimits,
    #[serde(default)]
    config: BacktestConfig,
}

#[derive(Deserialize)]
struct StrategyLabRequest {
    #[serde(default = "default_exchange")]
    exchange: String,
    #[serde(default = "default_ticker")]
    ticker: String,
    #[serde(default = "default_tf")]
    tf: String,
    #[serde(default = "default_limit")]
    limit: usize,
    #[serde(default)]
    config: StrategyLabConfig,
}

fn default_exchange() -> String {
    "BINANCE".into()
}
fn default_ticker() -> String {
    "BTCUSDT".into()
}
fn default_tf() -> String {
    "15m".into()
}
fn default_limit() -> usize {
    250
}
fn default_true() -> bool {
    true
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "candel_daemon=info,candel_feed=info,candel_ai=info".into()),
        )
        .init();

    let data_dir: PathBuf = std::env::var("CANDEL_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./candel_data"));
    let store = Arc::new(LocalCandleStore::new(&data_dir).expect("failed to init local store"));

    let (cmd_tx, _cmd_rx) = broadcast::channel::<String>(256);
    let (feed_tx, _feed_rx) = broadcast::channel::<FeedEvent>(1024);

    // Optional shared upstream symbol stream on startup (e.g. CANDEL_UPSTREAM_SYMBOL=BTCUSDT)
    if let Some(symbol) = std::env::var("CANDEL_UPSTREAM_SYMBOL")
        .ok()
        .filter(|s| !s.trim().is_empty())
    {
        let tx_clone = feed_tx.clone();
        tokio::spawn(async move {
            BinanceFeed::stream_trades(symbol, tx_clone).await;
        });
    }

    let relay_init: DaemonRelayStore = std::fs::read_to_string(data_dir.join("e2ee_relay_v3.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let hub_init: QuantHubRegistry = std::fs::read_to_string(data_dir.join("quant_hub_v3.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(QuantHubRegistry::seeded);

    let state = AppState {
        cmd_tx,
        feed_tx,
        command_schema: Arc::new(CommandBus::export_ai_tool_schema()),
        store,
        router: MarketRouter::new(),
        copilot: ChartCopilot::new(),
        council: MarketCouncil::new(),
        accounts: AccountManager::new(data_dir.join("accounts_v1.json")),
        relay: Arc::new(Mutex::new(relay_init)),
        quant_hub: Arc::new(Mutex::new(hub_init)),
        data_dir: data_dir.clone(),
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/api/v1/schema/commands", get(command_schema))
        .route("/api/v1/candles", get(get_candles))
        .route("/api/v1/ai/providers", get(list_ai_providers))
        .route("/api/v1/ai/analyze", post(ai_analyze))
        .route("/api/v1/script/run", post(run_script))
        .route("/api/v1/backtest/run", post(run_backtest))
        .route("/api/v1/ai/council", post(ai_council))
        .route("/api/v1/ai/strategy-lab", post(ai_strategy_lab))
        .route("/api/v1/auth/register", post(daemon_auth_register))
        .route("/api/v1/auth/verify", post(daemon_auth_verify))
        .route("/api/v1/auth/login", post(daemon_auth_login))
        .route("/api/v1/cluster/sweep", post(daemon_cluster_sweep))
        .route(
            "/api/v1/cluster/cube-sweep",
            post(daemon_cluster_cube_sweep),
        )
        .route("/api/v1/cluster/portfolio", post(daemon_cluster_portfolio))
        .route("/api/v1/lake/benchmark", post(daemon_lake_benchmark))
        .route("/api/v1/options/analyze", post(daemon_options_analyze))
        .route("/api/v1/exec/simulate", post(daemon_exec_simulate))
        .route("/api/v1/alpha/run", post(daemon_alpha_run))
        .route("/api/v1/macro/analyze", post(daemon_macro_analyze))
        .route("/api/v1/fix/simulate", post(daemon_fix_simulate))
        .route("/api/v1/stream/normalize", post(daemon_stream_normalize))
        .route(
            "/api/v1/stream/webgl2-pack",
            post(daemon_stream_webgl2_pack),
        )
        .route(
            "/api/v1/stream/intrabar-ticks",
            post(daemon_stream_intrabar),
        )
        .route("/api/v1/sync/push", post(daemon_sync_push))
        .route("/api/v1/sync/pull", post(daemon_sync_pull))
        .route(
            "/api/v1/hub/packages",
            get(daemon_hub_list).post(daemon_hub_publish),
        )
        .route("/api/v1/hub/publish", post(daemon_hub_publish))
        .route("/api/v1/mobile/status", get(daemon_mobile_status))
        .route("/api/v1/mobile/kill-switch", post(daemon_mobile_kill))
        .route("/mobile", get(serve_mobile_html))
        .route("/mobile/", get(serve_mobile_html))
        .route("/docs", get(serve_docs_html))
        .route("/docs/", get(serve_docs_html))
        .route("/mobile/manifest.webmanifest", get(serve_mobile_manifest))
        .route("/manifest.webmanifest", get(serve_mobile_manifest))
        .route("/mcp", post(mcp_handler))
        .route("/api/v1/ws", get(ws_handler))
        .layer(middleware::from_fn(cors_layer))
        .with_state(state);

    let port: u16 = std::env::var("CANDEL_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8787);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    info!(
        "candel-daemon v{} listening on http://{addr} (data_dir={})",
        env!("CARGO_PKG_VERSION"),
        data_dir.display()
    );

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server exited with error");
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        service: "candel-daemon",
        version: env!("CARGO_PKG_VERSION"),
        status: "ok",
        license: "AGPL-3.0-or-later",
        author: "MahanYTT",
        feed_subscribers: state.feed_tx.receiver_count(),
    })
}

async fn command_schema(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json((*state.command_schema).clone())
}

async fn list_ai_providers() -> Json<Vec<ProviderInfo>> {
    let ks = EnvKeyStore;
    let items = AiProvider::ALL
        .iter()
        .map(|&p| ProviderInfo {
            id: p.id(),
            name: p.display_name(),
            default_model: p.default_model(),
            requires_api_key: p.requires_api_key(),
            env_key_configured: ks.get_key(p).is_some(),
        })
        .collect();
    Json(items)
}

async fn fetch_or_load_candles(
    state: &AppState,
    symbol: &Symbol,
    tf: Timeframe,
    limit: usize,
) -> Result<Vec<Candle>, (StatusCode, String)> {
    if let Some(cached) = state
        .store
        .load_recent(symbol, tf, limit)
        .ok()
        .filter(|c| c.len() >= limit)
    {
        return Ok(cached);
    }

    let loaded = state
        .router
        .fetch_candles(symbol, tf, limit)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;

    let _ = state.store.upsert(symbol, tf, &loaded.candles);
    Ok(loaded.candles)
}

async fn get_candles(
    State(state): State<AppState>,
    Query(q): Query<CandlesQuery>,
) -> Result<Json<Vec<Candle>>, (StatusCode, String)> {
    let tf = parse_timeframe(&q.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, format!("unsupported tf: {}", q.tf)))?;
    let symbol = Symbol::new(q.exchange.to_uppercase(), q.ticker.to_uppercase());
    let limit = q.limit.clamp(1, 2000);
    let candles = fetch_or_load_candles(&state, &symbol, tf, limit).await?;
    Ok(Json(candles))
}

async fn ai_analyze(
    State(state): State<AppState>,
    Json(req): Json<AiAnalyzeRequest>,
) -> Result<Json<CopilotPlan>, (StatusCode, String)> {
    let tf = parse_timeframe(&req.tf).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("unsupported tf: {}", req.tf),
        )
    })?;
    let symbol = Symbol::new(req.exchange.to_uppercase(), req.ticker.to_uppercase());
    let limit = req.limit.clamp(30, 1000);
    let candles = fetch_or_load_candles(&state, &symbol, tf, limit).await?;

    let chart_state = ChartState {
        symbol,
        timeframe: tf,
        ..Default::default()
    };
    let ctx = build_market_context(&chart_state, &candles, 80, req.chart_image_png_base64);

    let plan = match req.provider {
        Some(provider) => {
            let api_key = req.api_key.or_else(|| EnvKeyStore.get_key(provider));
            let mut cfg = ProviderConfig::new(provider, api_key);
            if let Some(m) = req.model.filter(|s| !s.trim().is_empty()) {
                cfg.model = m;
            }
            cfg.base_url = req.base_url;
            let copilot_req = CopilotRequest {
                prompt: req.prompt,
                context: ctx,
                provider_config: cfg,
            };
            state
                .copilot
                .run(&copilot_req)
                .await
                .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?
        }
        None => deterministic_structure_plan(&ctx, &req.prompt),
    };

    if req.broadcast_commands {
        for env in &plan.envelopes {
            if let Ok(serialized) = serde_json::to_string(env) {
                let _ = state.cmd_tx.send(serialized);
            }
        }
    }

    Ok(Json(plan))
}

fn parse_timeframe(raw: &str) -> Option<Timeframe> {
    match raw {
        "1s" => Some(Timeframe::Seconds(1)),
        "1m" => Some(Timeframe::Minutes(1)),
        "5m" => Some(Timeframe::Minutes(5)),
        "15m" => Some(Timeframe::Minutes(15)),
        "30m" => Some(Timeframe::Minutes(30)),
        "1h" | "1H" => Some(Timeframe::Hours(1)),
        "4h" | "4H" => Some(Timeframe::Hours(4)),
        "1D" | "1d" => Some(Timeframe::Days(1)),
        "1W" | "1w" => Some(Timeframe::Weeks(1)),
        _ => None,
    }
}

async fn run_script(
    State(state): State<AppState>,
    Json(req): Json<ScriptRunRequest>,
) -> Result<Json<ScriptOutput>, (StatusCode, String)> {
    let tf = parse_timeframe(&req.tf).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("unsupported tf: {}", req.tf),
        )
    })?;
    let symbol = Symbol::new(req.exchange.to_uppercase(), req.ticker.to_uppercase());
    let limit = req.limit.clamp(20, 2000);
    let candles = fetch_or_load_candles(&state, &symbol, tf, limit).await?;
    let engine = ScriptEngine::new(req.limits);
    let output = engine
        .run(&req.source, &candles)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(output))
}

async fn run_backtest(
    State(state): State<AppState>,
    Json(req): Json<BacktestRunRequest>,
) -> Result<Json<BacktestReport>, (StatusCode, String)> {
    let tf = parse_timeframe(&req.tf).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("unsupported tf: {}", req.tf),
        )
    })?;
    let symbol = Symbol::new(req.exchange.to_uppercase(), req.ticker.to_uppercase());
    let limit = req.limit.clamp(30, 2000);
    let candles = fetch_or_load_candles(&state, &symbol, tf, limit).await?;
    let report = BacktestEngine::run_script(&candles, &req.source, req.limits, &req.config)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(report))
}

async fn ai_council(
    State(state): State<AppState>,
    Json(req): Json<AiAnalyzeRequest>,
) -> Result<Json<CouncilVerdict>, (StatusCode, String)> {
    let tf = parse_timeframe(&req.tf).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("unsupported tf: {}", req.tf),
        )
    })?;
    let symbol = Symbol::new(req.exchange.to_uppercase(), req.ticker.to_uppercase());
    let limit = req.limit.clamp(40, 1000);
    let candles = fetch_or_load_candles(&state, &symbol, tf, limit).await?;
    let chart_state = ChartState {
        symbol,
        timeframe: tf,
        ..Default::default()
    };
    let ctx = build_market_context(&chart_state, &candles, 80, req.chart_image_png_base64);

    let cfg_opt = req.provider.map(|provider| {
        let api_key = req.api_key.or_else(|| EnvKeyStore.get_key(provider));
        let mut cfg = ProviderConfig::new(provider, api_key);
        if let Some(m) = req.model.filter(|s| !s.trim().is_empty()) {
            cfg.model = m;
        }
        cfg.base_url = req.base_url;
        cfg
    });

    let verdict = state
        .council
        .convene(&ctx, &req.prompt, cfg_opt.as_ref())
        .await;

    if req.broadcast_commands {
        for env in &verdict.envelopes {
            if let Ok(serialized) = serde_json::to_string(env) {
                let _ = state.cmd_tx.send(serialized);
            }
        }
    }
    Ok(Json(verdict))
}

async fn ai_strategy_lab(
    State(state): State<AppState>,
    Json(req): Json<StrategyLabRequest>,
) -> Result<Json<StrategyLabReport>, (StatusCode, String)> {
    let tf = parse_timeframe(&req.tf).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("unsupported tf: {}", req.tf),
        )
    })?;
    let symbol = Symbol::new(req.exchange.to_uppercase(), req.ticker.to_uppercase());
    let limit = req.limit.clamp(60, 2000);
    let candles = fetch_or_load_candles(&state, &symbol, tf, limit).await?;
    Ok(Json(StrategyLab::evolve(&candles, &req.config)))
}

async fn mcp_handler(
    State(state): State<AppState>,
    Json(req): Json<mcp::McpRequest>,
) -> Json<mcp::McpResponse> {
    let id = req.id.unwrap_or(serde_json::Value::Null);
    match req.method.as_str() {
        "initialize" => Json(mcp::McpResponse::ok(id, mcp::server_capabilities())),
        "tools/list" => Json(mcp::McpResponse::ok(id, mcp::tool_definitions())),
        "tools/call" => {
            let name = req
                .params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let args = req
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            match name {
                "candel_get_command_schema" => Json(mcp::McpResponse::ok(
                    id,
                    serde_json::json!({
                        "content": [{ "type": "text", "text": state.command_schema.to_string() }]
                    }),
                )),
                "candel_council_convene" => {
                    let exchange = args
                        .get("exchange")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BINANCE");
                    let ticker = args
                        .get("ticker")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BTCUSDT");
                    let tf_str = args.get("tf").and_then(|v| v.as_str()).unwrap_or("15m");
                    let prompt = args
                        .get("prompt")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Evaluate structure and risk");
                    let Some(tf) = parse_timeframe(tf_str) else {
                        return Json(mcp::McpResponse::err(id, -32602, "invalid timeframe"));
                    };
                    let symbol = Symbol::new(exchange.to_uppercase(), ticker.to_uppercase());
                    match fetch_or_load_candles(&state, &symbol, tf, 150).await {
                        Ok(candles) => {
                            let ctx = build_market_context(
                                &ChartState {
                                    symbol,
                                    timeframe: tf,
                                    ..Default::default()
                                },
                                &candles,
                                80,
                                None,
                            );
                            let verdict = state.council.convene(&ctx, prompt, None).await;
                            let text = serde_json::to_string_pretty(&verdict).unwrap_or_default();
                            Json(mcp::McpResponse::ok(
                                id,
                                serde_json::json!({ "content": [{ "type": "text", "text": text }] }),
                            ))
                        }
                        Err((_, e)) => Json(mcp::McpResponse::err(id, -32000, e)),
                    }
                }
                "candel_strategy_lab" => {
                    let exchange = args
                        .get("exchange")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BINANCE");
                    let ticker = args
                        .get("ticker")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BTCUSDT");
                    let tf_str = args.get("tf").and_then(|v| v.as_str()).unwrap_or("15m");
                    let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(300) as usize;
                    let Some(tf) = parse_timeframe(tf_str) else {
                        return Json(mcp::McpResponse::err(id, -32602, "invalid timeframe"));
                    };
                    let symbol = Symbol::new(exchange.to_uppercase(), ticker.to_uppercase());
                    match fetch_or_load_candles(&state, &symbol, tf, limit.clamp(60, 1500)).await {
                        Ok(candles) => {
                            let rep = StrategyLab::evolve(&candles, &StrategyLabConfig::default());
                            let text = serde_json::to_string_pretty(&rep).unwrap_or_default();
                            Json(mcp::McpResponse::ok(
                                id,
                                serde_json::json!({ "content": [{ "type": "text", "text": text }] }),
                            ))
                        }
                        Err((_, e)) => Json(mcp::McpResponse::err(id, -32000, e)),
                    }
                }
                "candel_run_backtest" => {
                    let exchange = args
                        .get("exchange")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BINANCE");
                    let ticker = args
                        .get("ticker")
                        .and_then(|v| v.as_str())
                        .unwrap_or("BTCUSDT");
                    let tf_str = args.get("tf").and_then(|v| v.as_str()).unwrap_or("15m");
                    let source = args.get("source").and_then(|v| v.as_str()).unwrap_or("");
                    let Some(tf) = parse_timeframe(tf_str) else {
                        return Json(mcp::McpResponse::err(id, -32602, "invalid timeframe"));
                    };
                    let symbol = Symbol::new(exchange.to_uppercase(), ticker.to_uppercase());
                    match fetch_or_load_candles(&state, &symbol, tf, 300).await {
                        Ok(candles) => match BacktestEngine::run_script(
                            &candles,
                            source,
                            SandboxLimits::default(),
                            &BacktestConfig::default(),
                        ) {
                            Ok(rep) => {
                                let text = serde_json::to_string_pretty(&rep).unwrap_or_default();
                                Json(mcp::McpResponse::ok(
                                    id,
                                    serde_json::json!({ "content": [{ "type": "text", "text": text }] }),
                                ))
                            }
                            Err(e) => Json(mcp::McpResponse::err(id, -32000, e.to_string())),
                        },
                        Err((_, e)) => Json(mcp::McpResponse::err(id, -32000, e)),
                    }
                }
                other => Json(mcp::McpResponse::err(
                    id,
                    -32601,
                    format!("unknown MCP tool: {other}"),
                )),
            }
        }
        other => Json(mcp::McpResponse::err(
            id,
            -32601,
            format!("unsupported MCP method: {other}"),
        )),
    }
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(mut socket: WebSocket, state: AppState) {
    let mut cmd_rx = state.cmd_tx.subscribe();
    let mut feed_rx = state.feed_tx.subscribe();

    let hello = serde_json::json!({
        "event": "connected",
        "service": "candel-daemon",
        "version": env!("CARGO_PKG_VERSION")
    })
    .to_string();
    let _ = socket.send(Message::Text(hello)).await;

    loop {
        tokio::select! {
            Ok(msg) = cmd_rx.recv() => {
                if socket.send(Message::Text(msg)).await.is_err() {
                    break;
                }
            }
            Ok(ev) = feed_rx.recv() => {
                let Ok(json) = serde_json::to_string(&ev) else {
                    continue;
                };
                if socket.send(Message::Text(json)).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        let _ = state.cmd_tx.send(txt);
                    }
                    Some(Ok(Message::Ping(p))) => {
                        if socket.send(Message::Pong(p)).await.is_err() {
                            break;
                        }
                    }
                    _ => break,
                }
            }
        }
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    info!("candel-daemon shutting down cleanly");
}

#[derive(Deserialize)]
struct DaemonRegisterReq {
    email: String,
    #[serde(default)]
    display_name: String,
    password: String,
}

#[derive(Serialize)]
struct DaemonAuthResp {
    profile: PublicUserProfile,
    session_token: Option<String>,
    mailcow_sent: bool,
    message: String,
}

async fn daemon_auth_register(
    State(state): State<AppState>,
    Json(req): Json<DaemonRegisterReq>,
) -> Result<Json<DaemonAuthResp>, (StatusCode, String)> {
    let (prof, otp) = state
        .accounts
        .register_pending(&req.email, &req.display_name, &req.password)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mc = state.accounts.mailcow_config();
    let (sent, msg) =
        match send_mailcow_verification_email(&mc, &prof.email, &prof.display_name, &otp).await {
            Ok(_) => (
                true,
                format!(
                    "Verification email dispatched via Mailcow ({})",
                    mc.smtp_host
                ),
            ),
            Err(err) => (false, err.to_string()),
        };
    Ok(Json(DaemonAuthResp {
        profile: prof,
        session_token: None,
        mailcow_sent: sent,
        message: msg,
    }))
}

#[derive(Deserialize)]
struct DaemonVerifyReq {
    email: String,
    code: String,
}

async fn daemon_auth_verify(
    State(state): State<AppState>,
    Json(req): Json<DaemonVerifyReq>,
) -> Result<Json<DaemonAuthResp>, (StatusCode, String)> {
    let (prof, tok) = state
        .accounts
        .verify_email_otp(&req.email, &req.code)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(DaemonAuthResp {
        profile: prof,
        session_token: Some(tok),
        mailcow_sent: true,
        message: "Account email verified".into(),
    }))
}

#[derive(Deserialize)]
struct DaemonLoginReq {
    email: String,
    password: String,
}

async fn daemon_auth_login(
    State(state): State<AppState>,
    Json(req): Json<DaemonLoginReq>,
) -> Result<Json<DaemonAuthResp>, (StatusCode, String)> {
    let (prof, tok) = state
        .accounts
        .login(&req.email, &req.password)
        .map_err(|e| {
            let code = if matches!(e, AuthError::EmailNotVerified) {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::UNAUTHORIZED
            };
            (code, e.to_string())
        })?;
    Ok(Json(DaemonAuthResp {
        profile: prof,
        session_token: Some(tok),
        mailcow_sent: true,
        message: "Signed in".into(),
    }))
}

#[derive(Deserialize)]
struct DaemonClusterSweepReq {
    candles: Vec<Candle>,
    request: candel_backtest::ParameterSweepRequest,
}

async fn daemon_cluster_sweep(
    Json(req): Json<DaemonClusterSweepReq>,
) -> Result<Json<candel_backtest::ParameterSweepReport>, (StatusCode, String)> {
    let mut report = candel_backtest::run_parameter_sweep(&req.candles, &req.request, None)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    report.execution_backend = format!("lan-daemon-rayon ({} threads)", report.worker_threads);
    Ok(Json(report))
}

#[derive(Deserialize)]
struct DaemonClusterPortfolioReq {
    assets: Vec<candel_backtest::PortfolioAssetSeries>,
    script_source: String,
    #[serde(default)]
    config: candel_backtest::PortfolioBacktestConfig,
}

async fn daemon_cluster_portfolio(
    Json(req): Json<DaemonClusterPortfolioReq>,
) -> Result<Json<candel_backtest::PortfolioBacktestReport>, (StatusCode, String)> {
    let report =
        candel_backtest::run_portfolio_backtest(&req.assets, &req.script_source, &req.config)
            .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(report))
}

async fn cors_layer(req: Request, next: Next) -> Response {
    if req.method() == Method::OPTIONS {
        return (
            StatusCode::NO_CONTENT,
            [
                (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
                (header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, OPTIONS"),
                (
                    header::ACCESS_CONTROL_ALLOW_HEADERS,
                    "Content-Type, Authorization",
                ),
            ],
        )
            .into_response();
    }
    let mut res = next.run(req).await;
    let headers = res.headers_mut();
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        header::HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        header::HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        header::HeaderValue::from_static("Content-Type, Authorization"),
    );
    res
}

async fn serve_mobile_html() -> Response {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        MOBILE_HTML,
    )
        .into_response()
}

async fn serve_mobile_manifest() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            "application/manifest+json; charset=utf-8",
        )],
        MOBILE_MANIFEST,
    )
        .into_response()
}

#[derive(Serialize)]
struct SyncRelayPushResp {
    stored: bool,
    channel_id: String,
    envelopes_in_channel: usize,
}

async fn daemon_sync_push(
    State(state): State<AppState>,
    Json(env): Json<EncryptedSyncEnvelope>,
) -> Result<Json<SyncRelayPushResp>, (StatusCode, String)> {
    if !env.channel_id.starts_with("ch_") || env.ciphertext_b64.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "invalid blinded XChaCha20-Poly1305 sync envelope".into(),
        ));
    }
    let (ch, count, raw_opt) = {
        let mut guard = state
            .relay
            .lock()
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "relay mutex".into()))?;
        let ch = env.channel_id.clone();
        let list = guard.channels.entry(ch.clone()).or_default();
        // Replace older snapshot from same sender device, retain up to 16 peer envelopes
        list.retain(|e| e.sender_device_id != env.sender_device_id);
        list.push(env);
        if list.len() > 16 {
            let drain = list.len() - 16;
            list.drain(0..drain);
        }
        let count = list.len();
        let raw = serde_json::to_string_pretty(&*guard).ok();
        (ch, count, raw)
    };
    if let Some(raw) = raw_opt {
        let _ = std::fs::write(state.data_dir.join("e2ee_relay_v3.json"), raw);
    }
    Ok(Json(SyncRelayPushResp {
        stored: true,
        channel_id: ch,
        envelopes_in_channel: count,
    }))
}

#[derive(Deserialize)]
struct SyncRelayPullReq {
    channel_id: String,
}

#[derive(Serialize)]
struct SyncRelayPullResp {
    channel_id: String,
    envelopes: Vec<EncryptedSyncEnvelope>,
}

async fn daemon_sync_pull(
    State(state): State<AppState>,
    Json(req): Json<SyncRelayPullReq>,
) -> Result<Json<SyncRelayPullResp>, (StatusCode, String)> {
    let envelopes = {
        let guard = state
            .relay
            .lock()
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "relay mutex".into()))?;
        guard
            .channels
            .get(req.channel_id.trim())
            .cloned()
            .unwrap_or_default()
    };
    Ok(Json(SyncRelayPullResp {
        channel_id: req.channel_id,
        envelopes,
    }))
}

async fn daemon_hub_list(
    State(state): State<AppState>,
) -> Result<Json<Vec<QuantHubPackage>>, (StatusCode, String)> {
    let guard = state
        .quant_hub
        .lock()
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "hub mutex".into()))?;
    Ok(Json(guard.list()))
}

async fn daemon_hub_publish(
    State(state): State<AppState>,
    Json(pkg): Json<QuantHubPackage>,
) -> Result<Json<QuantHubPackage>, (StatusCode, String)> {
    let (saved, raw_opt) = {
        let mut guard = state
            .quant_hub
            .lock()
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "hub mutex".into()))?;
        let saved = guard
            .publish(pkg)
            .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        let raw = serde_json::to_string_pretty(&*guard).ok();
        (saved, raw)
    };
    if let Some(raw) = raw_opt {
        let _ = std::fs::write(state.data_dir.join("quant_hub_v3.json"), raw);
    }
    Ok(Json(saved))
}

async fn daemon_mobile_status(State(state): State<AppState>) -> Json<serde_json::Value> {
    let (locked, reason, channel_count) = state
        .relay
        .lock()
        .map(|g| {
            (
                g.emergency_kill_locked,
                g.kill_lock_reason.clone(),
                g.channels.len(),
            )
        })
        .unwrap_or((false, String::new(), 0));
    Json(serde_json::json!({
        "service": "candel-daemon",
        "version": env!("CARGO_PKG_VERSION"),
        "equity": 100_000.0,
        "unrealized_pnl": 0.0,
        "realized_pnl": 0.0,
        "positions": [],
        "alerts": [],
        "relay_channels": channel_count,
        "emergency_kill_locked": locked,
        "kill_lock_reason": reason,
    }))
}

#[derive(Deserialize)]
struct DaemonMobileKillReq {
    #[serde(default = "default_true")]
    lock_trading: bool,
    #[serde(default)]
    disarm_only: bool,
    #[serde(default)]
    reason: Option<String>,
}

async fn daemon_mobile_kill(
    State(state): State<AppState>,
    Json(req): Json<DaemonMobileKillReq>,
) -> Json<serde_json::Value> {
    let (locked, reason, raw_opt) = {
        let mut guard = state.relay.lock().expect("relay mutex");
        if req.disarm_only || !req.lock_trading {
            guard.emergency_kill_locked = false;
            guard.kill_lock_reason.clear();
        } else {
            guard.emergency_kill_locked = true;
            guard.kill_lock_reason = req
                .reason
                .unwrap_or_else(|| "Daemon Emergency Kill-Switch Engaged".into());
        }
        let raw = serde_json::to_string_pretty(&*guard).ok();
        (
            guard.emergency_kill_locked,
            guard.kill_lock_reason.clone(),
            raw,
        )
    };
    if let Some(raw) = raw_opt {
        let _ = std::fs::write(state.data_dir.join("e2ee_relay_v3.json"), raw);
    }
    let _ = state.cmd_tx.send(
        serde_json::json!({
            "event": "kill_switch",
            "emergency_kill_locked": locked,
            "reason": reason,
        })
        .to_string(),
    );
    Json(serde_json::json!({
        "ok": true,
        "emergency_kill_locked": locked,
        "kill_lock_reason": reason,
    }))
}

#[derive(Deserialize)]
struct DaemonCubeSweepReq {
    candles: Vec<Candle>,
    #[serde(default)]
    request: CubeSweepRequest,
}

async fn daemon_cluster_cube_sweep(
    Json(req): Json<DaemonCubeSweepReq>,
) -> Result<Json<CubeSweepReport>, (StatusCode, String)> {
    let mut rep = run_tiled_3d_sweep(&req.candles, &req.request, None)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    rep.backend = "lan-daemon-SoA-rayon + WGSL".to_string();
    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DaemonLakeBenchReq {
    symbol: String,
    candles: Vec<Candle>,
    #[serde(default)]
    events_per_bar: Option<usize>,
}

async fn daemon_lake_benchmark(
    Json(req): Json<DaemonLakeBenchReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let block = synthesize_mbo_session_from_candles(
        &req.symbol,
        &req.candles,
        req.events_per_bar.unwrap_or(32),
    );
    let replay = block
        .replay_l3_microstructure()
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let vpin = compute_vpin_series(&req.candles, 12);
    Ok(Json(serde_json::json!({
        "replay": replay,
        "vpin": vpin,
    })))
}

#[derive(Deserialize)]
struct DaemonOptionsReq {
    symbol: String,
    candles: Vec<Candle>,
    #[serde(default)]
    bars_per_year: Option<f64>,
    multileg: MultiLegRequest,
}

async fn daemon_options_analyze(Json(req): Json<DaemonOptionsReq>) -> Json<serde_json::Value> {
    let surface = calibrate_vol_surface(
        &req.symbol,
        &req.candles,
        req.bars_per_year.unwrap_or(252.0 * 26.0),
    );
    let multileg = evaluate_multileg_strategy(&req.multileg, &surface);
    Json(serde_json::json!({
        "surface": surface,
        "multileg": multileg,
    }))
}

#[derive(Deserialize)]
struct DaemonExecSimReq {
    symbol: String,
    candles: Vec<Candle>,
    #[serde(default)]
    request: ExecAlgoRequest,
}

async fn daemon_exec_simulate(
    Json(req): Json<DaemonExecSimReq>,
) -> Result<Json<ExecSimulationReport>, (StatusCode, String)> {
    let rep = simulate_execution_plan(&req.symbol, &req.candles, &req.request)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DaemonAlphaRunReq {
    symbol: String,
    candles: Vec<Candle>,
    #[serde(default)]
    request: AlphaSuiteRequest,
}

async fn daemon_alpha_run(
    Json(req): Json<DaemonAlphaRunReq>,
) -> Result<Json<AlphaSuiteReport>, (StatusCode, String)> {
    let rep = run_alpha_research_suite(&req.symbol, &req.candles, &req.request)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DaemonMacroAnalyzeReq {
    symbol: String,
    candles: Vec<Candle>,
    #[serde(default)]
    request: MacroSuiteRequest,
}

async fn daemon_macro_analyze(
    Json(req): Json<DaemonMacroAnalyzeReq>,
) -> Result<Json<MacroSuiteReport>, (StatusCode, String)> {
    let rep = run_macro_intelligence_suite(&req.symbol, &req.candles, &req.request)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DaemonFixSimReq {
    symbol: String,
    candles: Vec<Candle>,
    #[serde(default)]
    request: FixGatewayRequest,
}

async fn daemon_fix_simulate(
    Json(req): Json<DaemonFixSimReq>,
) -> Result<Json<FixGatewayReport>, (StatusCode, String)> {
    let rep = run_fix_prop_gateway_suite(&req.symbol, &req.candles, &req.request)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DaemonWsFrameReq {
    raw_json: String,
}

async fn daemon_stream_normalize(
    Json(req): Json<DaemonWsFrameReq>,
) -> Result<Json<Vec<NormalizedTickDto>>, (StatusCode, String)> {
    let ticks = parse_exchange_ws_frame(&req.raw_json).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(ticks))
}

#[derive(Deserialize)]
struct DaemonWebGlPackReq {
    candles: Vec<Candle>,
    #[serde(default)]
    start_idx: usize,
    end_idx: Option<usize>,
    #[serde(default = "default_max_gpu_instances")]
    max_gpu_instances: usize,
}

fn default_max_gpu_instances() -> usize {
    4096
}

async fn daemon_stream_webgl2_pack(
    Json(req): Json<DaemonWebGlPackReq>,
) -> Json<WebGl2ViewportPackDto> {
    let end = req.end_idx.unwrap_or(req.candles.len());
    Json(pack_webgl2_viewport_instances(
        &req.candles,
        req.start_idx,
        end,
        req.max_gpu_instances,
    ))
}

#[derive(Deserialize)]
struct DaemonIntrabarReq {
    candles: Vec<Candle>,
    #[serde(default = "default_subdivisions")]
    subdivisions: usize,
}

fn default_subdivisions() -> usize {
    4
}

async fn daemon_stream_intrabar(
    Json(req): Json<DaemonIntrabarReq>,
) -> Json<Vec<IntrabarReplayTickDto>> {
    Json(expand_candles_to_intrabar_ticks(
        &req.candles,
        req.subdivisions,
    ))
}

async fn serve_docs_html() -> axum::response::Html<&'static str> {
    axum::response::Html(DOCS_HTML)
}
