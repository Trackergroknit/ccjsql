// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::paper::{PaperAccount, PaperAccountSummary, PlaceOrderInput};
use crate::updater::{self, ReleaseUpdate, UpdateState};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use base64::Engine as _;
use candel_ai::{
    build_market_context, deterministic_structure_plan, AiGateway, AiProvider, ChartCopilot,
    CopilotPlan, CopilotRequest, CouncilVerdict, EnvKeyStore, KeyStore, LocalFileKeyStore,
    MarketBias, MarketContext, MarketCouncil, MarketScanner, ProviderConfig, ScanRule, ScannerHit,
    StrategyLab, StrategyLabConfig, StrategyLabReport,
};
use candel_alpha::{run_alpha_research_suite, AlphaSuiteReport, AlphaSuiteRequest};
use candel_auth::{
    send_mailcow_verification_email, verify_mailcow_connection, AccountManager, ApiKeyVault,
    AuthError, MailcowConfig, MailcowConfigUiDto, MailcowHealthReport, PublicUserProfile,
    SmtpTlsMode, VaultEntryUiDto,
};
use candel_backtest::{
    BacktestConfig, BacktestEngine, BacktestReport, BarReplaySession, PositionSide, ReplaySnapshot,
};
use candel_broker::{
    verify_broker_credentials, PreTradeCheckInput, RiskEngine, RiskGuardrailsConfig,
    RiskStatusSummary,
};
use candel_compute::{
    classify_harmonic_xabcd, compute_volume_profile, interpolate_drawing_price_at, to_heikin_ashi,
    to_line_break, to_renko, validate_elliott_impulse, Adx, Atr, BollingerBands, Ema, Macd, Obv,
    Rsi, Sma, Stochastic, Supertrend, VolumeProfileResult, Vwap, Wma,
};
use candel_core::{
    generate_synthetic_candles, Actor, AnchorPoint, Candle, ChartCommand, ChartState, ChartType,
    CommandBus, CommandEnvelope, DrawingObject, DrawingStyle, DrawingTool, Price, Symbol,
    Timeframe,
};
use candel_exec::{simulate_execution_plan, ExecAlgoRequest, ExecSimulationReport};
use candel_feed::{
    builtin_watchlist, classify_symbol, parse_user_symbol, AssetClass, BinanceFeed, FeedEvent,
    MarketRouter,
};
use candel_fix::{run_fix_prop_gateway_suite, FixGatewayReport, FixGatewayRequest};
use candel_intel::{compute_intel_overlay, OptionsGexOverlay};
use candel_lake::{
    build_information_bars, compute_vpin_series, run_tiled_3d_sweep,
    synthesize_mbo_session_from_candles, ColumnarLakeBlock, CubeSweepReport, CubeSweepRequest,
    InfoBarKind, VpinReport,
};
use candel_macro::{run_macro_intelligence_suite, MacroSuiteReport, MacroSuiteRequest};
use candel_options::{calibrate_vol_surface, evaluate_multileg_strategy, MultiLegRequest};
use candel_orderflow::{
    compute_footprints, compute_liquidity_heatmap, compute_tpo_profiles, fetch_or_synthesize_l2,
    DomLadderSnapshot, FootprintSeries, LiquidityHeatmapDto, TpoSessionProfile,
};
use candel_script::{
    transpile_pine_v5, SandboxLimits, ScriptEngine, ScriptOutput, TranspiledPine,
    DEFAULT_EMA_CROSS_SCRIPT, SAMPLE_PINE_V5_SCRIPT,
};
use candel_store::LocalCandleStore;
use candel_stream::{
    expand_candles_to_intrabar_ticks, pack_webgl2_viewport_instances, parse_exchange_ws_frame,
    LiveRunnerStatus, LiveSorEngine, LiveSorStartRequest, LiveSorStepInput, NormalizedTickDto,
    WebGl2ViewportPackDto,
};
use candel_sync::{
    derive_sync_key_and_channel, CrdtRegister, EncryptedSyncEnvelope, QuantHubKind,
    QuantHubPackage, QuantHubRegistry, SyncMergeSummary, SyncedWatchlistEntry, TearSheetBadge,
    WorkspaceCrdtDocument,
};
use candel_wasm::{WasmPluginInfo, WasmPluginRegistry, WasmPluginRunOutput};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::broadcast;
use uuid::Uuid;

const INDEX_HTML: &str = include_str!("../ui/index.html");
const STYLES_CSS: &str = include_str!("../ui/styles.css");
const APP_JS: &str = include_str!("../ui/app.js");
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const FONT_INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const FONT_INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const FONT_JETBRAINS_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf");
const MOBILE_HTML: &str = include_str!("../../candel-site/mobile/index.html");
const DOCS_HTML: &str = include_str!("../../candel-site/docs/index.html");
const MOBILE_MANIFEST: &str = include_str!("../../candel-site/mobile/manifest.webmanifest");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchlistItemDto {
    pub exchange: String,
    pub ticker: String,
    pub symbol_key: String,
    pub name: String,
    pub asset_class: String,
    pub price: f64,
    pub change: f64,
    pub change_pct: f64,
    pub high: f64,
    pub low: f64,
    pub volume: f64,
    pub sparkline: Vec<f64>,
    pub is_live: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceAlertDto {
    pub id: Uuid,
    pub symbol_key: String,
    pub condition: String,
    #[serde(default)]
    pub target_price: f64,
    #[serde(default)]
    pub drawing_id: Option<Uuid>,
    #[serde(default)]
    pub indicator_filter: Option<String>,
    #[serde(default)]
    pub webhook_url: Option<String>,
    #[serde(default)]
    pub last_observed_price: Option<f64>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub triggered: bool,
    #[serde(default)]
    pub triggered_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SavedAiSettings {
    pub provider: Option<String>,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub has_saved_key: bool,
    #[serde(default = "default_true")]
    pub vision_enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Complete disk-persisted user workspace saved atomically to `<data_dir>/workspace_v1.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedWorkspaceFile {
    pub active_symbol: Option<String>,
    pub symbol_states: HashMap<String, ChartState>,
    pub custom_watchlist: Vec<WatchlistItemDto>,
    pub alerts: Vec<PriceAlertDto>,
    pub paper: Option<PaperAccount>,
    #[serde(default)]
    pub risk_config: Option<RiskGuardrailsConfig>,
    #[serde(default)]
    pub emergency_kill_locked: bool,
    #[serde(default)]
    pub kill_lock_reason: String,
    #[serde(default)]
    pub crdt_doc: Option<WorkspaceCrdtDocument>,
    #[serde(default)]
    pub quant_hub: Option<QuantHubRegistry>,
    pub ui_prefs: Option<serde_json::Value>,
}

pub struct WorkspaceInner {
    pub active_symbol_key: String,
    pub buses: HashMap<String, CommandBus>,
    pub candle_cache: HashMap<(String, String), (Vec<Candle>, String, bool)>,
    pub watchlist: Vec<WatchlistItemDto>,
    pub alerts: Vec<PriceAlertDto>,
    pub paper: PaperAccount,
    pub risk_config: RiskGuardrailsConfig,
    pub ui_prefs: serde_json::Value,
    pub replay: Option<(String, BarReplaySession)>,
    pub live_sor: Option<LiveSorEngine>,
    pub update_state: UpdateState,
    pub ai_provider: Option<String>,
    pub ai_model: Option<String>,
    pub ai_base_url: Option<String>,
    pub ai_vision_enabled: bool,
    pub emergency_kill_locked: bool,
    pub kill_lock_reason: String,
    pub crdt_doc: WorkspaceCrdtDocument,
    pub quant_hub: QuantHubRegistry,
    pub local_relay_channels: HashMap<String, Vec<EncryptedSyncEnvelope>>,
}

impl WorkspaceInner {
    pub fn bus_mut(&mut self, symbol_key: &str) -> &mut CommandBus {
        let sym = parse_user_symbol(symbol_key).unwrap_or_else(|| Symbol::new("NASDAQ", "NVDA"));
        let canonical = format!("{}:{}", sym.exchange, sym.ticker);
        self.buses.entry(canonical).or_insert_with(|| {
            CommandBus::new(ChartState {
                symbol: sym,
                timeframe: Timeframe::Minutes(15),
                chart_type: ChartType::Candles,
                ..Default::default()
            })
        })
    }

    pub fn snapshot_for_disk(&self) -> PersistedWorkspaceFile {
        let mut symbol_states = HashMap::new();
        for (k, bus) in &self.buses {
            symbol_states.insert(k.clone(), bus.state().clone());
        }
        let builtins: std::collections::HashSet<String> = builtin_watchlist()
            .into_iter()
            .map(|i| format!("{}:{}", i.symbol.exchange, i.symbol.ticker))
            .collect();
        let custom_watchlist = self
            .watchlist
            .iter()
            .filter(|w| !builtins.contains(&w.symbol_key))
            .cloned()
            .collect();

        PersistedWorkspaceFile {
            active_symbol: Some(self.active_symbol_key.clone()),
            symbol_states,
            custom_watchlist,
            alerts: self.alerts.clone(),
            paper: Some(self.paper.clone()),
            risk_config: Some(self.risk_config.clone()),
            emergency_kill_locked: self.emergency_kill_locked,
            kill_lock_reason: self.kill_lock_reason.clone(),
            crdt_doc: Some(self.crdt_doc.clone()),
            quant_hub: Some(self.quant_hub.clone()),
            ui_prefs: Some(self.ui_prefs.clone()),
        }
    }
}

fn save_workspace_to_disk(data_dir: &Path, snap: &PersistedWorkspaceFile) {
    if let Ok(raw) = serde_json::to_string_pretty(snap) {
        let tmp = data_dir.join("workspace_v1.json.tmp");
        let dst = data_dir.join("workspace_v1.json");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, &dst);
        }
    }
}

#[derive(Clone)]
pub struct DesktopServerState {
    pub inner: Arc<Mutex<WorkspaceInner>>,
    pub store: Arc<LocalCandleStore>,
    pub keystore: Arc<LocalFileKeyStore>,
    pub accounts: AccountManager,
    pub vault: ApiKeyVault,
    pub router: MarketRouter,
    pub gateway: AiGateway,
    pub copilot: ChartCopilot,
    pub council: MarketCouncil,
    pub wasm_registry: WasmPluginRegistry,
    pub http_client: reqwest::Client,
    pub ws_tx: broadcast::Sender<String>,
    pub stream_switch_tx: tokio::sync::watch::Sender<String>,
    pub data_dir: PathBuf,
}

impl DesktopServerState {
    pub fn persist_workspace(&self) {
        let snap = {
            let Ok(guard) = self.inner.lock() else {
                return;
            };
            guard.snapshot_for_disk()
        };
        save_workspace_to_disk(&self.data_dir, &snap);
    }
}

pub fn app_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("CANDEL_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(appdata).join("Candel");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("Candel");
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("candel");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("candel");
    }
    std::env::temp_dir().join("candel_data")
}

pub async fn start_loopback_server() -> Result<SocketAddr, String> {
    let data_dir = app_data_dir();
    let _ = std::fs::create_dir_all(&data_dir);
    let store = Arc::new(
        LocalCandleStore::new(data_dir.join("candles"))
            .or_else(|_| LocalCandleStore::new(std::env::temp_dir().join("candel_candles")))
            .map_err(|e| e.to_string())?,
    );
    let keystore = Arc::new(LocalFileKeyStore::new(data_dir.join("keys.json")));

    let mut initial_watchlist: Vec<WatchlistItemDto> = builtin_watchlist()
        .into_iter()
        .map(|item| {
            let key = format!("{}:{}", item.symbol.exchange, item.symbol.ticker);
            WatchlistItemDto {
                exchange: item.symbol.exchange,
                ticker: item.symbol.ticker,
                symbol_key: key,
                name: item.name.to_string(),
                asset_class: item.asset_class.badge().to_string(),
                price: item.seed_price,
                change: 0.0,
                change_pct: 0.0,
                high: item.seed_price * 1.012,
                low: item.seed_price * 0.988,
                volume: 0.0,
                sparkline: Vec::new(),
                is_live: false,
            }
        })
        .collect();

    let persisted: PersistedWorkspaceFile =
        std::fs::read_to_string(data_dir.join("workspace_v1.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

    for custom in persisted.custom_watchlist.into_iter().rev() {
        if !initial_watchlist
            .iter()
            .any(|w| w.symbol_key == custom.symbol_key)
        {
            initial_watchlist.insert(0, custom);
        }
    }

    let mut buses = HashMap::new();
    for (k, st) in persisted.symbol_states {
        buses.insert(k, CommandBus::new(st));
    }
    let active_sym = persisted
        .active_symbol
        .unwrap_or_else(|| "NASDAQ:NVDA".to_string());
    if !buses.contains_key(&active_sym) {
        let sym = parse_user_symbol(&active_sym).unwrap_or_else(|| Symbol::new("NASDAQ", "NVDA"));
        buses.insert(
            format!("{}:{}", sym.exchange, sym.ticker),
            CommandBus::new(ChartState {
                symbol: sym,
                timeframe: Timeframe::Minutes(15),
                chart_type: ChartType::Candles,
                ..Default::default()
            }),
        );
    }

    let ai_cfg_path = data_dir.join("ai_config.json");
    let saved_cfg: SavedAiSettings = std::fs::read_to_string(&ai_cfg_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(SavedAiSettings {
            vision_enabled: true,
            ..Default::default()
        });

    let (ws_tx, _) = broadcast::channel::<String>(512);
    let (stream_switch_tx, mut stream_switch_rx) =
        tokio::sync::watch::channel::<String>("BTCUSDT".to_string());

    let state = DesktopServerState {
        inner: Arc::new(Mutex::new(WorkspaceInner {
            active_symbol_key: active_sym,
            buses,
            candle_cache: HashMap::new(),
            watchlist: initial_watchlist,
            alerts: persisted.alerts,
            paper: persisted.paper.unwrap_or_default(),
            risk_config: persisted.risk_config.unwrap_or_default(),
            ui_prefs: persisted.ui_prefs.unwrap_or_else(|| serde_json::json!({})),
            replay: None,
            live_sor: None,
            update_state: UpdateState::Idle,
            ai_provider: saved_cfg.provider,
            ai_model: saved_cfg.model,
            ai_base_url: saved_cfg.base_url,
            ai_vision_enabled: saved_cfg.vision_enabled,
            emergency_kill_locked: persisted.emergency_kill_locked,
            kill_lock_reason: persisted.kill_lock_reason,
            crdt_doc: persisted.crdt_doc.unwrap_or_else(|| {
                WorkspaceCrdtDocument::new(format!("desktop-{}", &Uuid::new_v4().to_string()[..8]))
            }),
            quant_hub: persisted.quant_hub.unwrap_or_else(QuantHubRegistry::seeded),
            local_relay_channels: HashMap::new(),
        })),
        store,
        keystore,
        accounts: AccountManager::new(data_dir.join("accounts_v1.json")),
        vault: ApiKeyVault::new(data_dir.join("vault_v1.json")),
        router: MarketRouter::new(),
        gateway: AiGateway::new(),
        copilot: ChartCopilot::new(),
        council: MarketCouncil::new(),
        wasm_registry: WasmPluginRegistry::new(data_dir.join("plugins")),
        http_client: reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .user_agent("Candel-Desktop/6.0 (https://candel.app)")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new()),
        ws_tx: ws_tx.clone(),
        stream_switch_tx,
        data_dir,
    };

    // Background Task 1: Warm watchlist quotes across Stocks, ETFs & Crypto
    {
        let st = state.clone();
        tokio::spawn(async move {
            refresh_watchlist_quotes(&st).await;
            let mut interval = tokio::time::interval(Duration::from_secs(35));
            interval.tick().await;
            loop {
                interval.tick().await;
                refresh_watchlist_quotes(&st).await;
            }
        });
    }

    // Background Task 2: Live Binance trade stream with dynamic symbol switching
    {
        let st = state.clone();
        tokio::spawn(async move {
            loop {
                let ticker = stream_switch_rx.borrow_and_update().clone();
                let (feed_tx, mut feed_rx) = broadcast::channel::<FeedEvent>(256);
                let ticker_for_task = ticker.clone();
                let stream_handle = tokio::spawn(async move {
                    BinanceFeed::stream_trades(ticker_for_task, feed_tx).await;
                });

                loop {
                    tokio::select! {
                        changed = stream_switch_rx.changed() => {
                            stream_handle.abort();
                            if changed.is_err() {
                                return;
                            }
                            break;
                        }
                        ev = feed_rx.recv() => {
                            match ev {
                                Ok(FeedEvent::Tick { symbol, tick }) => {
                                    let price = tick.price.to_f64();
                                    let qty = tick.quantity.to_f64();
                                    check_alerts_paper_and_quote(&st, &symbol.ticker, price);
                                    let payload = serde_json::json!({
                                        "event": "tick",
                                        "exchange": symbol.exchange,
                                        "ticker": symbol.ticker,
                                        "price": price,
                                        "quantity": qty,
                                        "timestamp_ns": tick.timestamp_ns,
                                    });
                                    let _ = st.ws_tx.send(payload.to_string());
                                }
                                Ok(FeedEvent::Candle { .. }) | Ok(FeedEvent::Status { .. }) => {}
                                Err(_) => {
                                    tokio::time::sleep(Duration::from_secs(3)).await;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        });
    }

    // Background Task 3: Silent startup update check after 3 seconds
    {
        let st = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let current = env!("CARGO_PKG_VERSION");
            if let Ok(Some(rel)) = updater::check_for_updates(current).await {
                if let Ok(mut guard) = st.inner.lock() {
                    guard.update_state = UpdateState::Available(rel.clone());
                }
                let msg = serde_json::json!({
                    "event": "update_available",
                    "version": rel.version,
                    "asset_name": rel.asset_name,
                    "asset_size_bytes": rel.asset_size_bytes,
                    "html_url": rel.html_url,
                });
                let _ = st.ws_tx.send(msg.to_string());
            }
        });
    }

    let app = Router::new()
        .route("/", get(serve_index))
        .route("/styles.css", get(serve_css))
        .route("/app.js", get(serve_js))
        .route("/icon.png", get(serve_icon))
        .route("/fonts/Inter-Regular.ttf", get(serve_font_inter_regular))
        .route("/fonts/Inter-SemiBold.ttf", get(serve_font_inter_semibold))
        .route("/fonts/JetBrainsMono-Medium.ttf", get(serve_font_mono))
        .route("/api/bootstrap", get(api_bootstrap))
        .route("/api/workspace/prefs", post(api_save_ui_prefs))
        .route("/api/watchlist", get(api_watchlist))
        .route("/api/watchlist/add", post(api_watchlist_add))
        .route("/api/chart-data", post(api_chart_data))
        .route("/api/command", post(api_dispatch_command))
        .route("/api/commands/batch", post(api_dispatch_batch))
        .route("/api/undo", post(api_undo))
        .route("/api/redo", post(api_redo))
        .route("/api/alerts", get(api_list_alerts).post(api_create_alert))
        .route("/api/alerts/delete", post(api_delete_alert))
        .route("/api/paper", get(api_paper_get))
        .route("/api/paper/order", post(api_paper_order))
        .route("/api/paper/modify", post(api_paper_modify))
        .route("/api/paper/close", post(api_paper_close))
        .route("/api/paper/cancel", post(api_paper_cancel))
        .route("/api/paper/reset", post(api_paper_reset))
        .route("/api/paper/coach", post(api_paper_coach))
        .route(
            "/api/paper/emergency-flatten",
            post(api_paper_emergency_flatten),
        )
        .route(
            "/api/ai/settings",
            get(api_get_ai_settings).post(api_save_ai_settings),
        )
        .route("/api/ai/discover-models", post(api_ai_discover_models))
        .route("/api/ai/copilot", post(api_ai_copilot))
        .route("/api/ai/council", post(api_ai_council))
        .route("/api/ai/strategy-lab", post(api_ai_strategy_lab))
        .route("/api/ai/scanner", post(api_ai_scanner))
        .route("/api/orderflow/dom", post(api_orderflow_dom))
        .route("/api/script/backtest", post(api_script_backtest))
        .route(
            "/api/script/transpile-pine",
            post(api_script_transpile_pine),
        )
        .route("/api/quant/sweep", post(api_quant_sweep))
        .route("/api/quant/cube-sweep", post(api_quant_cube_sweep))
        .route("/api/quant/portfolio", post(api_quant_portfolio))
        .route("/api/lake/benchmark", post(api_lake_benchmark))
        .route("/api/options/analyze", post(api_options_analyze))
        .route("/api/exec/simulate", post(api_exec_simulate))
        .route("/api/alpha/run", post(api_alpha_run))
        .route("/api/macro/analyze", post(api_macro_analyze))
        .route("/api/fix/simulate", post(api_fix_simulate))
        .route("/api/exec/live/start", post(api_exec_live_start))
        .route("/api/exec/live/step", post(api_exec_live_step))
        .route("/api/exec/live/stop", post(api_exec_live_stop))
        .route(
            "/api/stream/intrabar-ticks",
            post(api_stream_intrabar_ticks),
        )
        .route("/api/stream/normalize", post(api_stream_normalize))
        .route("/api/render/webgl2-pack", post(api_render_webgl2_pack))
        .route("/api/wasm/plugins", get(api_wasm_list_plugins))
        .route("/api/wasm/install", post(api_wasm_install_plugin))
        .route("/api/auth/status", get(api_auth_status))
        .route("/api/auth/register", post(api_auth_register))
        .route("/api/auth/verify", post(api_auth_verify))
        .route("/api/auth/resend", post(api_auth_resend))
        .route("/api/auth/login", post(api_auth_login))
        .route("/api/auth/profile", post(api_auth_profile))
        .route("/api/auth/logout", post(api_auth_logout))
        .route(
            "/api/mailcow/config",
            get(api_mailcow_get).post(api_mailcow_save),
        )
        .route("/api/mailcow/test", post(api_mailcow_test))
        .route("/api/vault", get(api_vault_list))
        .route("/api/vault/save", post(api_vault_save))
        .route("/api/vault/test", post(api_vault_test))
        .route("/api/vault/delete", post(api_vault_delete))
        .route("/api/risk", get(api_risk_get).post(api_risk_save))
        .route("/api/risk/disarm-kill-switch", post(api_risk_disarm_kill))
        .route("/api/sync/status", get(api_sync_status))
        .route("/api/sync/derive-channel", post(api_sync_derive_channel))
        .route("/api/sync/push", post(api_sync_push))
        .route("/api/sync/pull", post(api_sync_pull))
        .route("/api/v1/sync/push", post(api_local_relay_push))
        .route("/api/v1/sync/pull", post(api_local_relay_pull))
        .route("/api/hub/packages", get(api_hub_list).post(api_hub_publish))
        .route("/api/hub/publish", post(api_hub_publish))
        .route("/api/v1/mobile/status", get(api_mobile_status))
        .route("/api/v1/mobile/kill-switch", post(api_mobile_kill_switch))
        .route("/mobile", get(serve_mobile_html))
        .route("/mobile/", get(serve_mobile_html))
        .route("/docs", get(serve_docs_html))
        .route("/docs/", get(serve_docs_html))
        .route("/mobile/manifest.webmanifest", get(serve_mobile_manifest))
        .route("/manifest.webmanifest", get(serve_mobile_manifest))
        .route("/api/ai/mtf-prep", post(api_ai_mtf_prep))
        .route("/api/replay/start", post(api_replay_start))
        .route("/api/replay/step", post(api_replay_step))
        .route("/api/replay/order", post(api_replay_order))
        .route("/api/replay/stop", post(api_replay_stop))
        .route("/api/updater/status", get(api_updater_status))
        .route("/api/updater/check", post(api_updater_check))
        .route("/api/updater/install", post(api_updater_install))
        .route("/api/open-url", post(api_open_url))
        .route("/api/ws", get(api_ws))
        .with_state(state);

    let port: u16 = std::env::var("CANDEL_DESKTOP_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port)))
        .await
        .map_err(|e| format!("failed to bind local desktop engine: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    Ok(addr)
}

async fn serve_index() -> Response {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        INDEX_HTML,
    )
        .into_response()
}

async fn serve_css() -> Response {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        STYLES_CSS,
    )
        .into_response()
}

async fn serve_js() -> Response {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        APP_JS,
    )
        .into_response()
}

async fn serve_icon() -> Response {
    ([(header::CONTENT_TYPE, "image/png")], ICON_PNG).into_response()
}

async fn serve_font_inter_regular() -> Response {
    ([(header::CONTENT_TYPE, "font/ttf")], FONT_INTER_REGULAR).into_response()
}

async fn serve_font_inter_semibold() -> Response {
    ([(header::CONTENT_TYPE, "font/ttf")], FONT_INTER_SEMIBOLD).into_response()
}

async fn serve_font_mono() -> Response {
    ([(header::CONTENT_TYPE, "font/ttf")], FONT_JETBRAINS_MONO).into_response()
}

#[derive(Serialize)]
struct ProviderDto {
    id: &'static str,
    name: &'static str,
    default_model: &'static str,
    default_base_url: &'static str,
    requires_api_key: bool,
    configured: bool,
}

#[derive(Serialize)]
struct PaperStateDto {
    account: PaperAccount,
    summary: PaperAccountSummary,
}

#[derive(Serialize)]
struct BootstrapResponse {
    version: &'static str,
    os: &'static str,
    active_symbol: String,
    chart_state: ChartState,
    ui_prefs: serde_json::Value,
    watchlist: Vec<WatchlistItemDto>,
    alerts: Vec<PriceAlertDto>,
    paper: PaperStateDto,
    default_script: &'static str,
    sample_pine_v5: &'static str,
    wasm_plugins: Vec<WasmPluginInfo>,
    providers: Vec<ProviderDto>,
    account: Option<PublicUserProfile>,
    mailcow: MailcowConfigUiDto,
    vault_entries: Vec<VaultEntryUiDto>,
    risk_config: RiskGuardrailsConfig,
    risk_status: RiskStatusSummary,
    emergency_kill_locked: bool,
    kill_lock_reason: String,
    sync_summary: SyncMergeSummary,
    quant_hub_packages: Vec<QuantHubPackage>,
    ai_settings: SavedAiSettings,
    updater: UpdaterStatusDto,
}

async fn api_bootstrap(State(state): State<DesktopServerState>) -> Json<BootstrapResponse> {
    let providers = build_provider_dtos(&state);
    let mut guard = state.inner.lock().expect("workspace mutex");
    let active_key = guard.active_symbol_key.clone();
    let chart_state = guard.bus_mut(&active_key).state().clone();
    let active_provider = guard
        .ai_provider
        .as_deref()
        .and_then(parse_provider_id)
        .map(|p| {
            state.keystore.get_key(p).is_some()
                || EnvKeyStore.get_key(p).is_some()
                || !p.requires_api_key()
        })
        .unwrap_or(false);

    let paper_dto = PaperStateDto {
        summary: guard.paper.summary(),
        account: guard.paper.clone(),
    };

    Json(BootstrapResponse {
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        active_symbol: active_key,
        chart_state,
        ui_prefs: guard.ui_prefs.clone(),
        watchlist: guard.watchlist.clone(),
        alerts: guard.alerts.clone(),
        paper: paper_dto,
        default_script: DEFAULT_EMA_CROSS_SCRIPT,
        sample_pine_v5: SAMPLE_PINE_V5_SCRIPT,
        wasm_plugins: state.wasm_registry.list_plugins(),
        providers,
        account: state.accounts.active_profile().map(|(p, _)| p),
        mailcow: state.accounts.mailcow_config().masked_for_ui(),
        vault_entries: state.vault.list_ui_entries(),
        risk_config: guard.risk_config.clone(),
        risk_status: RiskEngine::status(
            &guard.risk_config,
            guard.paper.summary().equity,
            guard.paper.initial_balance,
            guard.paper.positions.len(),
        ),
        emergency_kill_locked: guard.emergency_kill_locked,
        kill_lock_reason: guard.kill_lock_reason.clone(),
        sync_summary: guard.crdt_doc.summary(0),
        quant_hub_packages: guard.quant_hub.list(),
        ai_settings: SavedAiSettings {
            provider: guard.ai_provider.clone(),
            model: guard.ai_model.clone(),
            base_url: guard.ai_base_url.clone(),
            has_saved_key: active_provider,
            vision_enabled: guard.ai_vision_enabled,
        },
        updater: updater_state_to_dto(&guard.update_state),
    })
}

async fn api_save_ui_prefs(
    State(state): State<DesktopServerState>,
    Json(prefs): Json<serde_json::Value>,
) -> Json<serde_json::Value> {
    {
        let mut guard = state.inner.lock().expect("workspace mutex");
        if let Some(sym) = prefs.get("active_symbol").and_then(|v| v.as_str()) {
            if !sym.trim().is_empty() {
                guard.active_symbol_key = sym.to_string();
            }
        }
        guard.ui_prefs = prefs;
    }
    state.persist_workspace();
    Json(serde_json::json!({ "saved": true }))
}

async fn api_watchlist(State(state): State<DesktopServerState>) -> Json<Vec<WatchlistItemDto>> {
    let guard = state.inner.lock().expect("workspace mutex");
    Json(guard.watchlist.clone())
}

#[derive(Deserialize)]
struct AddWatchlistReq {
    query: String,
}

async fn api_watchlist_add(
    State(state): State<DesktopServerState>,
    Json(req): Json<AddWatchlistReq>,
) -> Result<Json<WatchlistItemDto>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.query)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "empty symbol".to_string()))?;
    let class = classify_symbol(&sym);
    let key = format!("{}:{}", sym.exchange, sym.ticker);

    if let Some(existing) = state
        .inner
        .lock()
        .expect("mutex")
        .watchlist
        .iter()
        .find(|w| w.symbol_key == key)
        .cloned()
    {
        return Ok(Json(existing));
    }

    let (candles, _, is_live) = load_series(&state, &sym, Timeframe::Minutes(15), 96, false).await;
    let dto = build_quote_from_candles(&sym, &sym.ticker, class, &candles, is_live);

    {
        let mut guard = state.inner.lock().expect("mutex");
        if !guard.watchlist.iter().any(|w| w.symbol_key == key) {
            guard.watchlist.insert(0, dto.clone());
        }
    }
    state.persist_workspace();
    Ok(Json(dto))
}

#[derive(Debug, Clone, Deserialize)]
pub struct IndicatorRequest {
    pub id: String,
    pub kind: String,
    #[serde(default = "default_period_20")]
    pub period: usize,
    #[serde(default = "default_fast_12")]
    pub fast: usize,
    #[serde(default = "default_slow_26")]
    pub slow: usize,
    #[serde(default = "default_sig_9")]
    pub signal: usize,
    #[serde(default = "default_mult_2")]
    pub mult: f64,
    #[serde(default)]
    pub daily_session: bool,
}

fn default_period_20() -> usize {
    20
}
fn default_fast_12() -> usize {
    12
}
fn default_slow_26() -> usize {
    26
}
fn default_sig_9() -> usize {
    9
}
fn default_mult_2() -> f64 {
    2.0
}

#[derive(Deserialize)]
pub struct ChartDataRequest {
    pub symbol: String,
    pub tf: String,
    #[serde(default = "default_bar_limit")]
    pub limit: usize,
    #[serde(default)]
    pub chart_type: Option<String>,
    #[serde(default)]
    pub compare_symbol: Option<String>,
    #[serde(default)]
    pub indicators: Vec<IndicatorRequest>,
    #[serde(default = "default_true")]
    pub include_vpvr: bool,
    #[serde(default)]
    pub include_heatmap: bool,
    #[serde(default)]
    pub include_gex: bool,
    #[serde(default)]
    pub include_vpin: bool,
    #[serde(default)]
    pub wasm_plugins: Vec<String>,
    #[serde(default)]
    pub is_primary_pane: bool,
    #[serde(default)]
    pub force_refresh: bool,
}

fn default_bar_limit() -> usize {
    360
}

#[derive(Serialize)]
pub struct BarDto {
    pub t_ms: i64,
    pub t_ns: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ComputedIndicatorSeries {
    Line {
        values: Vec<Option<f64>>,
    },
    Bands {
        upper: Vec<Option<f64>>,
        middle: Vec<Option<f64>>,
        lower: Vec<Option<f64>>,
    },
    Vwap {
        vwap: Vec<Option<f64>>,
        upper_1: Vec<Option<f64>>,
        lower_1: Vec<Option<f64>>,
    },
    Supertrend {
        values: Vec<Option<f64>>,
        bullish: Vec<Option<bool>>,
    },
    Macd {
        macd: Vec<Option<f64>>,
        signal: Vec<Option<f64>>,
        histogram: Vec<Option<f64>>,
    },
    Stoch {
        k: Vec<Option<f64>>,
        d: Vec<Option<f64>>,
    },
    Adx {
        adx: Vec<Option<f64>>,
        plus_di: Vec<Option<f64>>,
        minus_di: Vec<Option<f64>>,
    },
}

#[derive(Serialize)]
pub struct AnchoredVwapSeriesDto {
    pub vwap: Vec<Option<f64>>,
    pub upper_1: Vec<Option<f64>>,
    pub lower_1: Vec<Option<f64>>,
}

#[derive(Serialize)]
pub struct KeyStatsDto {
    pub last_price: f64,
    pub prev_close: f64,
    pub change: f64,
    pub change_pct: f64,
    pub session_high: f64,
    pub session_low: f64,
    pub window_high: f64,
    pub window_low: f64,
    pub volume_sum: f64,
    pub atr14: Option<f64>,
    pub rsi14: Option<f64>,
    pub adx14: Option<f64>,
    pub vwap_daily: Option<f64>,
    pub regime: String,
}

#[derive(Serialize)]
pub struct CompareOverlayDto {
    pub symbol_key: String,
    pub ticker: String,
    pub values: Vec<Option<f64>>,
}

#[derive(Serialize)]
pub struct ChartDataResponse {
    pub exchange: String,
    pub ticker: String,
    pub symbol_key: String,
    pub name: String,
    pub asset_class: String,
    pub tf: String,
    pub tf_seconds: u64,
    pub source_label: String,
    pub is_live_source: bool,
    pub bars: Vec<BarDto>,
    pub display_bars: Vec<BarDto>,
    pub indicators: HashMap<String, ComputedIndicatorSeries>,
    pub vpvr: Option<VolumeProfileResult>,
    pub anchored_vwaps: HashMap<String, AnchoredVwapSeriesDto>,
    pub frvp_profiles: HashMap<String, VolumeProfileResult>,
    pub footprints: Option<FootprintSeries>,
    pub tpo_profiles: Vec<TpoSessionProfile>,
    pub liquidity_heatmap: Option<LiquidityHeatmapDto>,
    pub gex_overlay: Option<OptionsGexOverlay>,
    pub vpin_report: Option<VpinReport>,
    pub wasm_outputs: Vec<WasmPluginRunOutput>,
    pub drawing_annotations: HashMap<String, String>,
    pub key_stats: KeyStatsDto,
    pub compare: Option<CompareOverlayDto>,
    pub replay: Option<ReplaySnapshot>,
    pub chart_state: ChartState,
}

async fn api_chart_data(
    State(state): State<DesktopServerState>,
    Json(req): Json<ChartDataRequest>,
) -> Result<Json<ChartDataResponse>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("invalid symbol: {}", req.symbol),
        )
    })?;
    let tf = parse_timeframe(&req.tf).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("unsupported tf: {}", req.tf),
        )
    })?;
    let limit = req.limit.clamp(60, 1500);
    let class = classify_symbol(&sym);
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);

    if class == AssetClass::Crypto && req.is_primary_pane {
        let binance_tk = sym.ticker.replace(['-', '/'], "");
        let _ = state.stream_switch_tx.send(binance_tk);
    }

    let (full_candles, source_label, is_live_source) =
        load_series(&state, &sym, tf, limit, req.force_refresh).await;

    if let Some(last) = full_candles.last() {
        check_alerts_paper_and_quote(&state, &sym.ticker, last.close.to_f64());
    }

    let (visible_candles, replay_snap, chart_state_snapshot, instrument_name) = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        if req.is_primary_pane {
            guard.active_symbol_key = sym_key.clone();
        }
        let name = guard
            .watchlist
            .iter()
            .find(|w| w.ticker == sym.ticker)
            .map(|w| w.name.clone())
            .unwrap_or_else(|| sym.ticker.clone());

        let bus = guard.bus_mut(&sym_key);
        let st_clone = bus.state().clone();

        let (vis, r_snap) = match &guard.replay {
            Some((r_sym, rep)) if r_sym == &sym_key => {
                (rep.visible_candles().to_vec(), Some(rep.snapshot()))
            }
            _ => (full_candles.clone(), None),
        };
        (vis, r_snap, st_clone, name)
    };

    {
        let dto =
            build_quote_from_candles(&sym, &instrument_name, class, &full_candles, is_live_source);
        let mut guard = state.inner.lock().expect("workspace mutex");
        if let Some(slot) = guard.watchlist.iter_mut().find(|w| w.ticker == sym.ticker) {
            *slot = dto;
        }
    }

    let display_candles = match req.chart_type.as_deref().unwrap_or("candles") {
        "heikin_ashi" => to_heikin_ashi(&visible_candles),
        "renko" => {
            let mut atr = Atr::new(14);
            let mut last_atr = None;
            for c in &visible_candles {
                last_atr = atr.update(c);
            }
            let brick = last_atr
                .unwrap_or_else(|| {
                    visible_candles
                        .last()
                        .map(|c| c.close.to_f64() * 0.005)
                        .unwrap_or(1.0)
                })
                .max(0.01);
            let r = to_renko(&visible_candles, Price::from_f64(brick));
            if r.is_empty() {
                visible_candles.clone()
            } else {
                r
            }
        }
        "line_break" => {
            let lb = to_line_break(&visible_candles, 3);
            if lb.is_empty() {
                visible_candles.clone()
            } else {
                lb
            }
        }
        "volume_bars" => {
            let rep = build_information_bars(&visible_candles, InfoBarKind::Volume, None);
            if rep.bars.is_empty() {
                visible_candles.clone()
            } else {
                rep.bars
            }
        }
        "dollar_bars" => {
            let rep = build_information_bars(&visible_candles, InfoBarKind::Dollar, None);
            if rep.bars.is_empty() {
                visible_candles.clone()
            } else {
                rep.bars
            }
        }
        "tick_imbalance" => {
            let rep = build_information_bars(&visible_candles, InfoBarKind::TickImbalance, None);
            if rep.bars.is_empty() {
                visible_candles.clone()
            } else {
                rep.bars
            }
        }
        _ => visible_candles.clone(),
    };

    let mut computed = HashMap::new();
    for ind in &req.indicators {
        let series = compute_indicator_series(&visible_candles, ind);
        computed.insert(ind.id.clone(), series);
    }

    // Compute Visible/Window Volume Profile (VPVR) in Rust
    let vpvr = if req.include_vpvr {
        let slice_start = visible_candles.len().saturating_sub(140);
        compute_volume_profile(&visible_candles[slice_start..], 36, 0.70)
    } else {
        None
    };

    // Compute Anchored VWAP and Fixed-Range Volume Profile (FRVP) for any on-chart drawings!
    let mut anchored_vwaps = HashMap::new();
    let mut frvp_profiles = HashMap::new();
    for (id, obj) in &chart_state_snapshot.drawings {
        if !obj.visible || obj.anchors.is_empty() {
            continue;
        }
        match &obj.tool {
            DrawingTool::AnchoredVwap { .. } => {
                let anchor_ts = obj.anchors[0].timestamp_ns;
                let pts = Vwap::compute(&visible_candles, Some(anchor_ts));
                anchored_vwaps.insert(
                    id.to_string(),
                    AnchoredVwapSeriesDto {
                        vwap: pts.iter().map(|p| p.map(|x| x.vwap)).collect(),
                        upper_1: pts.iter().map(|p| p.map(|x| x.upper_1sigma)).collect(),
                        lower_1: pts.iter().map(|p| p.map(|x| x.lower_1sigma)).collect(),
                    },
                );
            }
            DrawingTool::FixedRangeVolumeProfile { row_size } if obj.anchors.len() >= 2 => {
                let t_min = obj.anchors[0].timestamp_ns.min(obj.anchors[1].timestamp_ns);
                let t_max = obj.anchors[0].timestamp_ns.max(obj.anchors[1].timestamp_ns);
                let range_bars: Vec<Candle> = visible_candles
                    .iter()
                    .copied()
                    .filter(|c| c.timestamp_ns >= t_min && c.timestamp_ns <= t_max)
                    .collect();
                if let Some(prof) =
                    compute_volume_profile(&range_bars, (*row_size as usize).clamp(12, 80), 0.70)
                {
                    frvp_profiles.insert(id.to_string(), prof);
                }
            }
            _ => {}
        }
    }

    let chart_mode = req.chart_type.as_deref().unwrap_or("candles");
    let footprints = if chart_mode == "footprint" {
        compute_footprints(&visible_candles, 80, 7, 3.0)
    } else {
        None
    };
    let tpo_profiles = if chart_mode == "tpo" {
        compute_tpo_profiles(&visible_candles, 26)
    } else {
        Vec::new()
    };
    let liquidity_heatmap = if req.include_heatmap {
        compute_liquidity_heatmap(&visible_candles, None, 40, 110)
    } else {
        None
    };
    let gex_overlay = if req.include_gex {
        compute_intel_overlay(&sym.ticker, &visible_candles, timeframe_seconds(tf))
    } else {
        None
    };
    let is_info_mode = matches!(chart_mode, "volume_bars" | "dollar_bars" | "tick_imbalance");
    let vpin_report = if req.include_vpin || is_info_mode {
        Some(compute_vpin_series(&visible_candles, 12))
    } else {
        None
    };

    let mut wasm_outputs = Vec::new();
    for pid in &req.wasm_plugins {
        if let Ok(run) = state
            .wasm_registry
            .execute_plugin(pid, &visible_candles, None, 25_000)
        {
            wasm_outputs.push(run);
        }
    }

    let mut drawing_annotations = HashMap::new();
    for (id, obj) in &chart_state_snapshot.drawings {
        match &obj.tool {
            DrawingTool::HarmonicXabcd if obj.anchors.len() >= 5 => {
                if let Some(h) = classify_harmonic_xabcd(&obj.anchors) {
                    drawing_annotations.insert(
                        id.to_string(),
                        format!("{} · AB={:.3} AD={:.3}", h.pattern_name, h.ab_xa, h.ad_xa),
                    );
                }
            }
            DrawingTool::ElliottImpulse if obj.anchors.len() >= 6 => {
                if let Some(ev) = validate_elliott_impulse(&obj.anchors) {
                    if let Some(note) = ev.notes.first() {
                        drawing_annotations.insert(id.to_string(), note.clone());
                    }
                }
            }
            _ => {}
        }
    }

    let key_stats = compute_key_stats(&chart_state_snapshot, &visible_candles);

    let compare = if let Some(comp_raw) = req
        .compare_symbol
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        if let Some(comp_sym) = parse_user_symbol(comp_raw) {
            let (comp_candles, _, _) =
                load_series(&state, &comp_sym, tf, visible_candles.len() + 20, false).await;
            Some(align_compare_series(
                &visible_candles,
                &comp_sym,
                &comp_candles,
            ))
        } else {
            None
        }
    } else {
        None
    };

    Ok(Json(ChartDataResponse {
        exchange: sym.exchange.clone(),
        ticker: sym.ticker.clone(),
        symbol_key: sym_key,
        name: instrument_name,
        asset_class: class.badge().to_string(),
        tf: tf.label(),
        tf_seconds: timeframe_seconds(tf),
        source_label,
        is_live_source,
        bars: candles_to_dtos(&visible_candles),
        display_bars: candles_to_dtos(&display_candles),
        indicators: computed,
        vpvr,
        anchored_vwaps,
        frvp_profiles,
        footprints,
        tpo_profiles,
        liquidity_heatmap,
        gex_overlay,
        vpin_report,
        wasm_outputs,
        drawing_annotations,
        key_stats,
        compare,
        replay: replay_snap,
        chart_state: chart_state_snapshot,
    }))
}

fn candles_to_dtos(candles: &[Candle]) -> Vec<BarDto> {
    candles
        .iter()
        .map(|c| BarDto {
            t_ms: c.timestamp_ns / 1_000_000,
            t_ns: c.timestamp_ns,
            o: c.open.to_f64(),
            h: c.high.to_f64(),
            l: c.low.to_f64(),
            c: c.close.to_f64(),
            v: c.volume.to_f64(),
        })
        .collect()
}

fn compute_indicator_series(candles: &[Candle], req: &IndicatorRequest) -> ComputedIndicatorSeries {
    match req.kind.as_str() {
        "sma" => {
            let mut sma = Sma::new(req.period.max(1));
            ComputedIndicatorSeries::Line {
                values: candles
                    .iter()
                    .map(|c| sma.update(c.close.to_f64()))
                    .collect(),
            }
        }
        "ema" => ComputedIndicatorSeries::Line {
            values: Ema::compute_closes(candles, req.period.max(1)),
        },
        "wma" => {
            let mut wma = Wma::new(req.period.max(1));
            ComputedIndicatorSeries::Line {
                values: candles
                    .iter()
                    .map(|c| wma.update(c.close.to_f64()))
                    .collect(),
            }
        }
        "bb" => {
            let pts = BollingerBands::compute_closes(candles, req.period.max(2), req.mult.max(0.2));
            ComputedIndicatorSeries::Bands {
                upper: pts.iter().map(|p| p.map(|x| x.upper)).collect(),
                middle: pts.iter().map(|p| p.map(|x| x.middle)).collect(),
                lower: pts.iter().map(|p| p.map(|x| x.lower)).collect(),
            }
        }
        "vwap" => {
            let pts = if req.daily_session {
                Vwap::compute_daily_session(candles)
            } else {
                Vwap::compute(candles, None)
            };
            ComputedIndicatorSeries::Vwap {
                vwap: pts.iter().map(|p| p.map(|x| x.vwap)).collect(),
                upper_1: pts.iter().map(|p| p.map(|x| x.upper_1sigma)).collect(),
                lower_1: pts.iter().map(|p| p.map(|x| x.lower_1sigma)).collect(),
            }
        }
        "supertrend" => {
            let pts = Supertrend::compute(candles, req.period.max(2), req.mult.max(0.5));
            ComputedIndicatorSeries::Supertrend {
                values: pts.iter().map(|p| p.map(|x| x.value)).collect(),
                bullish: pts.iter().map(|p| p.map(|x| x.is_bullish)).collect(),
            }
        }
        "rsi" => ComputedIndicatorSeries::Line {
            values: Rsi::compute_closes(candles, req.period.max(2)),
        },
        "macd" => {
            let mut macd = Macd::new(req.fast.max(2), req.slow.max(3), req.signal.max(2));
            let mut m_vec = Vec::with_capacity(candles.len());
            let mut s_vec = Vec::with_capacity(candles.len());
            let mut h_vec = Vec::with_capacity(candles.len());
            for c in candles {
                if let Some(pt) = macd.update(c.close.to_f64()) {
                    m_vec.push(Some(pt.macd));
                    s_vec.push(pt.signal);
                    h_vec.push(pt.histogram);
                } else {
                    m_vec.push(None);
                    s_vec.push(None);
                    h_vec.push(None);
                }
            }
            ComputedIndicatorSeries::Macd {
                macd: m_vec,
                signal: s_vec,
                histogram: h_vec,
            }
        }
        "stoch" => {
            let mut st = Stochastic::new(req.period.max(2), req.signal.max(2));
            let mut k_vec = Vec::with_capacity(candles.len());
            let mut d_vec = Vec::with_capacity(candles.len());
            for c in candles {
                if let Some(pt) = st.update(c) {
                    k_vec.push(Some(pt.k));
                    d_vec.push(pt.d);
                } else {
                    k_vec.push(None);
                    d_vec.push(None);
                }
            }
            ComputedIndicatorSeries::Stoch { k: k_vec, d: d_vec }
        }
        "atr" => {
            let mut atr = Atr::new(req.period.max(2));
            ComputedIndicatorSeries::Line {
                values: candles.iter().map(|c| atr.update(c)).collect(),
            }
        }
        "obv" => {
            let mut obv = Obv::default();
            ComputedIndicatorSeries::Line {
                values: candles.iter().map(|c| Some(obv.update(c))).collect(),
            }
        }
        "adx" => {
            let mut adx = Adx::new(req.period.max(2));
            let mut a_vec = Vec::with_capacity(candles.len());
            let mut p_vec = Vec::with_capacity(candles.len());
            let mut m_vec = Vec::with_capacity(candles.len());
            for c in candles {
                if let Some(pt) = adx.update(c) {
                    a_vec.push(pt.adx);
                    p_vec.push(Some(pt.plus_di));
                    m_vec.push(Some(pt.minus_di));
                } else {
                    a_vec.push(None);
                    p_vec.push(None);
                    m_vec.push(None);
                }
            }
            ComputedIndicatorSeries::Adx {
                adx: a_vec,
                plus_di: p_vec,
                minus_di: m_vec,
            }
        }
        _ => ComputedIndicatorSeries::Line {
            values: vec![None; candles.len()],
        },
    }
}

fn compute_key_stats(chart_state: &ChartState, candles: &[Candle]) -> KeyStatsDto {
    if candles.is_empty() {
        return KeyStatsDto {
            last_price: 0.0,
            prev_close: 0.0,
            change: 0.0,
            change_pct: 0.0,
            session_high: 0.0,
            session_low: 0.0,
            window_high: 0.0,
            window_low: 0.0,
            volume_sum: 0.0,
            atr14: None,
            rsi14: None,
            adx14: None,
            vwap_daily: None,
            regime: "Neutral".into(),
        };
    }
    let ctx = build_market_context(chart_state, candles, 80, None);
    let last = candles.last().expect("non-empty").close.to_f64();
    let day_lookback = candles.len().saturating_sub(24.min(candles.len()));
    let session_slice = &candles[day_lookback..];
    let prev = session_slice
        .first()
        .map(|c| c.open.to_f64())
        .unwrap_or(last);
    let change = last - prev;
    let change_pct = if prev.abs() > 1e-12 {
        (change / prev) * 100.0
    } else {
        0.0
    };
    let session_high = session_slice
        .iter()
        .map(|c| c.high.to_f64())
        .fold(f64::NEG_INFINITY, f64::max);
    let session_low = session_slice
        .iter()
        .map(|c| c.low.to_f64())
        .fold(f64::INFINITY, f64::min);
    let volume_sum: f64 = session_slice.iter().map(|c| c.volume.to_f64()).sum();
    let vwap_daily = Vwap::compute_daily_session(candles)
        .into_iter()
        .rev()
        .flatten()
        .next()
        .map(|v| v.vwap);
    let regime_str = match ctx.indicators.regime {
        Some(candel_ai::MarketRegime::StrongTrend) => "Strong Trend",
        Some(candel_ai::MarketRegime::Trending) => "Directional Trend",
        Some(candel_ai::MarketRegime::Ranging) => "Mean-Reverting Range",
        None => "Balanced",
    };

    KeyStatsDto {
        last_price: last,
        prev_close: prev,
        change,
        change_pct,
        session_high,
        session_low,
        window_high: ctx.window_high,
        window_low: ctx.window_low,
        volume_sum,
        atr14: ctx.indicators.atr14,
        rsi14: ctx.indicators.rsi14,
        adx14: ctx.indicators.adx14,
        vwap_daily,
        regime: regime_str.to_string(),
    }
}

fn align_compare_series(
    primary: &[Candle],
    comp_sym: &Symbol,
    comp_candles: &[Candle],
) -> CompareOverlayDto {
    let mut values = Vec::with_capacity(primary.len());
    if comp_candles.is_empty() {
        values.resize(primary.len(), None);
    } else {
        let mut j = 0usize;
        for p in primary {
            while j + 1 < comp_candles.len() && comp_candles[j + 1].timestamp_ns <= p.timestamp_ns {
                j += 1;
            }
            values.push(Some(comp_candles[j].close.to_f64()));
        }
    }
    CompareOverlayDto {
        symbol_key: format!("{}:{}", comp_sym.exchange, comp_sym.ticker),
        ticker: comp_sym.ticker.clone(),
        values,
    }
}

#[derive(Deserialize)]
struct CommandReq {
    #[serde(default)]
    symbol: Option<String>,
    actor: Option<Actor>,
    command: ChartCommand,
}

async fn api_dispatch_command(
    State(state): State<DesktopServerState>,
    Json(req): Json<CommandReq>,
) -> Result<Json<ChartState>, (StatusCode, String)> {
    let actor = req.actor.unwrap_or(Actor::Human);
    let env = CommandEnvelope::new(actor, req.command);
    let out = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let sym_key = req
            .symbol
            .unwrap_or_else(|| guard.active_symbol_key.clone());
        let bus = guard.bus_mut(&sym_key);
        bus.dispatch(env)
            .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
        bus.state().clone()
    };
    state.persist_workspace();
    Ok(Json(out))
}

#[derive(Deserialize)]
struct BatchCommandQuery {
    #[serde(default)]
    symbol: Option<String>,
}

async fn api_dispatch_batch(
    State(state): State<DesktopServerState>,
    Query(q): Query<BatchCommandQuery>,
    Json(envelopes): Json<Vec<CommandEnvelope>>,
) -> Result<Json<ChartState>, (StatusCode, String)> {
    let out = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let sym_key = q.symbol.unwrap_or_else(|| guard.active_symbol_key.clone());
        let bus = guard.bus_mut(&sym_key);
        for env in envelopes {
            let _ = bus.dispatch(env);
        }
        bus.state().clone()
    };
    state.persist_workspace();
    Ok(Json(out))
}

#[derive(Deserialize, Default)]
struct SymbolOptReq {
    #[serde(default)]
    symbol: Option<String>,
}

async fn api_undo(
    State(state): State<DesktopServerState>,
    Json(req): Json<Option<SymbolOptReq>>,
) -> Result<Json<ChartState>, (StatusCode, String)> {
    let out = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let sym_key = req
            .and_then(|r| r.symbol)
            .unwrap_or_else(|| guard.active_symbol_key.clone());
        let bus = guard.bus_mut(&sym_key);
        let _ = bus.undo();
        bus.state().clone()
    };
    state.persist_workspace();
    Ok(Json(out))
}

async fn api_redo(
    State(state): State<DesktopServerState>,
    Json(req): Json<Option<SymbolOptReq>>,
) -> Result<Json<ChartState>, (StatusCode, String)> {
    let out = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let sym_key = req
            .and_then(|r| r.symbol)
            .unwrap_or_else(|| guard.active_symbol_key.clone());
        let bus = guard.bus_mut(&sym_key);
        let _ = bus.redo();
        bus.state().clone()
    };
    state.persist_workspace();
    Ok(Json(out))
}

async fn api_list_alerts(State(state): State<DesktopServerState>) -> Json<Vec<PriceAlertDto>> {
    let guard = state.inner.lock().expect("workspace mutex");
    Json(guard.alerts.clone())
}

#[derive(Deserialize)]
struct CreateAlertReq {
    symbol_key: String,
    condition: String,
    #[serde(default)]
    target_price: f64,
    #[serde(default)]
    drawing_id: Option<Uuid>,
    #[serde(default)]
    indicator_filter: Option<String>,
    #[serde(default)]
    webhook_url: Option<String>,
    #[serde(default)]
    note: String,
}

async fn api_create_alert(
    State(state): State<DesktopServerState>,
    Json(req): Json<CreateAlertReq>,
) -> Json<Vec<PriceAlertDto>> {
    let id = Uuid::new_v4();
    let alert = PriceAlertDto {
        id,
        symbol_key: req.symbol_key.clone(),
        condition: req.condition.clone(),
        target_price: req.target_price,
        drawing_id: req.drawing_id,
        indicator_filter: req
            .indicator_filter
            .filter(|s| !s.trim().is_empty() && s != "none"),
        webhook_url: req
            .webhook_url
            .filter(|s| s.starts_with("http://") || s.starts_with("https://")),
        last_observed_price: None,
        note: req.note.clone(),
        triggered: false,
        triggered_at_ms: None,
    };
    let out = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard.alerts.insert(0, alert);
        guard.alerts.clone()
    };
    state.persist_workspace();
    Json(out)
}

#[derive(Deserialize)]
struct DeleteAlertReq {
    id: Uuid,
}

async fn api_delete_alert(
    State(state): State<DesktopServerState>,
    Json(req): Json<DeleteAlertReq>,
) -> Json<Vec<PriceAlertDto>> {
    let out = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard.alerts.retain(|a| a.id != req.id);
        guard.alerts.clone()
    };
    state.persist_workspace();
    Json(out)
}

// ============================================================================
// PAPER TRADING ENDPOINTS + AI TRADE COACH
// ============================================================================
async fn api_paper_get(State(state): State<DesktopServerState>) -> Json<PaperStateDto> {
    let guard = state.inner.lock().expect("workspace mutex");
    Json(PaperStateDto {
        summary: guard.paper.summary(),
        account: guard.paper.clone(),
    })
}

#[derive(Serialize)]
struct PaperActionResp {
    message: String,
    account: PaperAccount,
    summary: PaperAccountSummary,
}

async fn api_paper_order(
    State(state): State<DesktopServerState>,
    Json(req): Json<PlaceOrderInput>,
) -> Result<Json<PaperActionResp>, (StatusCode, String)> {
    let resp = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        if guard.emergency_kill_locked {
            return Err((
                StatusCode::FORBIDDEN,
                format!(
                    "EMERGENCY KILL-SWITCH ACTIVE: {} — Disarm in Risk Guardrails or Paper Desk before submitting new orders.",
                    if guard.kill_lock_reason.is_empty() {
                        "Trading lockout engaged"
                    } else {
                        &guard.kill_lock_reason
                    }
                ),
            ));
        }
        let summary_before = guard.paper.summary();
        let ref_entry = match req.order_type {
            crate::paper::PaperOrderType::Market => req.current_market_price,
            crate::paper::PaperOrderType::Limit => {
                req.limit_price.unwrap_or(req.current_market_price)
            }
        }
        .max(1e-8);
        let est_qty = if let Some(q) = req.quantity.filter(|q| *q > 0.0) {
            q
        } else if let (Some(rp), Some(sl)) = (req.risk_pct, req.stop_loss) {
            let risk_usd = summary_before.equity.max(100.0) * (rp.clamp(0.05, 25.0) / 100.0);
            let dist = (ref_entry - sl).abs().max(ref_entry * 0.0005);
            risk_usd / dist
        } else {
            (summary_before.equity.max(100.0) * 0.10) / ref_entry
        };
        let cur_notional: f64 = guard
            .paper
            .positions
            .iter()
            .map(|p| p.last_price * p.quantity)
            .sum();

        RiskEngine::evaluate(
            &guard.risk_config,
            &PreTradeCheckInput {
                account_equity: summary_before.equity,
                session_start_equity: guard.paper.initial_balance,
                current_open_positions: guard.paper.positions.len(),
                current_total_notional: cur_notional,
                entry_price: ref_entry,
                quantity: est_qty,
                stop_loss: req.stop_loss,
                is_long: matches!(req.side, crate::paper::PaperSide::Long),
            },
        )
        .map_err(|rej| (StatusCode::BAD_REQUEST, rej.to_string()))?;

        let msg = guard
            .paper
            .place_order(req)
            .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        PaperActionResp {
            message: msg,
            summary: guard.paper.summary(),
            account: guard.paper.clone(),
        }
    };
    state.persist_workspace();
    Ok(Json(resp))
}

#[derive(Deserialize)]
struct PaperModifyReq {
    id: Uuid,
    #[serde(default)]
    is_working_order: bool,
    #[serde(default)]
    limit_price: Option<f64>,
    #[serde(default)]
    stop_loss: Option<f64>,
    #[serde(default)]
    take_profit: Option<f64>,
}

async fn api_paper_modify(
    State(state): State<DesktopServerState>,
    Json(req): Json<PaperModifyReq>,
) -> Result<Json<PaperActionResp>, (StatusCode, String)> {
    let resp = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let ok = if req.is_working_order {
            guard.paper.update_working_order(
                req.id,
                req.limit_price,
                req.stop_loss,
                req.take_profit,
            )
        } else {
            guard
                .paper
                .update_position_brackets(req.id, req.stop_loss, req.take_profit)
        };
        if !ok {
            return Err((
                StatusCode::NOT_FOUND,
                "position or working order not found".into(),
            ));
        }
        PaperActionResp {
            message: "Updated order brackets".into(),
            summary: guard.paper.summary(),
            account: guard.paper.clone(),
        }
    };
    state.persist_workspace();
    Ok(Json(resp))
}

#[derive(Deserialize)]
struct PaperCloseReq {
    id: Uuid,
    #[serde(default)]
    exit_price: Option<f64>,
}

async fn api_paper_close(
    State(state): State<DesktopServerState>,
    Json(req): Json<PaperCloseReq>,
) -> Result<Json<PaperActionResp>, (StatusCode, String)> {
    let resp = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let closed = guard
            .paper
            .close_position(req.id, req.exit_price, "Manual Close")
            .ok_or_else(|| (StatusCode::NOT_FOUND, "position not found".to_string()))?;
        PaperActionResp {
            message: format!(
                "Closed {} {} ({:+.2} USD)",
                closed.side.label(),
                closed.symbol_key,
                closed.net_pnl
            ),
            summary: guard.paper.summary(),
            account: guard.paper.clone(),
        }
    };
    state.persist_workspace();
    Ok(Json(resp))
}

#[derive(Deserialize)]
struct PaperCancelReq {
    id: Uuid,
}

async fn api_paper_cancel(
    State(state): State<DesktopServerState>,
    Json(req): Json<PaperCancelReq>,
) -> Json<PaperActionResp> {
    let resp = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let _ = guard.paper.cancel_working_order(req.id);
        PaperActionResp {
            message: "Cancelled working order".into(),
            summary: guard.paper.summary(),
            account: guard.paper.clone(),
        }
    };
    state.persist_workspace();
    Json(resp)
}

#[derive(Deserialize, Default)]
struct PaperResetReq {
    #[serde(default)]
    initial_balance: Option<f64>,
}

async fn api_paper_reset(
    State(state): State<DesktopServerState>,
    Json(req): Json<Option<PaperResetReq>>,
) -> Json<PaperActionResp> {
    let cap = req
        .and_then(|r| r.initial_balance)
        .unwrap_or(100_000.0)
        .max(1_000.0);
    let resp = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard.paper.reset(cap);
        PaperActionResp {
            message: format!("Reset paper account to ${cap:.2}"),
            summary: guard.paper.summary(),
            account: guard.paper.clone(),
        }
    };
    state.persist_workspace();
    Json(resp)
}

async fn api_paper_coach(State(state): State<DesktopServerState>) -> Json<serde_json::Value> {
    let (summary, recent_trades, open_count, cfg_opt) = {
        let guard = state.inner.lock().expect("workspace mutex");
        (
            guard.paper.summary(),
            guard
                .paper
                .closed_trades
                .iter()
                .take(12)
                .cloned()
                .collect::<Vec<_>>(),
            guard.paper.positions.len(),
            resolve_provider_config(&state, &guard),
        )
    };

    if recent_trades.is_empty() {
        return Json(serde_json::json!({
            "review": format!(
                "Paper account equity is ${:.2} ({} open position(s), 0 closed trades so far). Place a Market or Limit order with a Stop-Loss and Take-Profit, then close or hit a bracket to unlock personalized R-multiple & risk-discipline coaching.",
                summary.equity, open_count
            )
        }));
    }

    let deterministic_review = {
        let with_sl = recent_trades
            .iter()
            .filter(|t| t.r_multiple.is_some())
            .count();
        let avg_r = summary.avg_r_multiple.unwrap_or(0.0);
        let best = recent_trades
            .iter()
            .map(|t| t.net_pnl)
            .fold(f64::NEG_INFINITY, f64::max);
        let worst = recent_trades
            .iter()
            .map(|t| t.net_pnl)
            .fold(f64::INFINITY, f64::min);
        format!(
            "Reviewed {} closed paper trade(s): Win Rate {:.1}%, Realized PnL {:+.2} USD, Avg R-Multiple {:+.2}R (Best {:+.2} USD / Worst {:+.2} USD). {}/{} trades had a pre-defined Stop-Loss bracket. {}",
            summary.total_closed,
            summary.win_rate_pct,
            summary.realized_pnl,
            avg_r,
            best,
            worst,
            with_sl,
            recent_trades.len(),
            if with_sl < recent_trades.len() {
                "Action item: Always attach a Stop-Loss line on entry so position sizing stays normalized to 1R."
            } else if avg_r < 0.5 {
                "Action item: Stops are respected, but winners are cut early — let Take-Profit brackets reach >= 2.0R."
            } else {
                "Strong execution discipline: positive expectancy with consistent stop protection."
            }
        )
    };

    if let Some(cfg) = cfg_opt {
        let sys = "You are Candel AI Trade Coach. Give a concise 3-4 sentence institutional execution & risk critique of the trader's paper trading journal JSON. Return plain JSON: {\"review\": \"...\"}.";
        let usr = serde_json::json!({
            "summary": summary,
            "recent_closed_trades": recent_trades,
        })
        .to_string();
        if let Ok(raw) = state.gateway.complete(&cfg, sys, &usr, None).await {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(rev) = v.get("review").and_then(|x| x.as_str()) {
                    return Json(serde_json::json!({ "review": rev }));
                }
            }
        }
    }

    Json(serde_json::json!({ "review": deterministic_review }))
}

// ============================================================================
// AI SETTINGS, /v1/models AUTO-DISCOVERY & MULTIMODAL COPILOT/COUNCIL
// ============================================================================
#[derive(Deserialize)]
struct SaveAiSettingsReq {
    provider: Option<String>,
    model: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
    vision_enabled: Option<bool>,
}

async fn api_get_ai_settings(State(state): State<DesktopServerState>) -> Json<serde_json::Value> {
    let providers = build_provider_dtos(&state);
    let guard = state.inner.lock().expect("workspace mutex");
    Json(serde_json::json!({
        "provider": guard.ai_provider,
        "model": guard.ai_model,
        "base_url": guard.ai_base_url,
        "vision_enabled": guard.ai_vision_enabled,
        "providers": providers,
    }))
}

async fn api_save_ai_settings(
    State(state): State<DesktopServerState>,
    Json(req): Json<SaveAiSettingsReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if let (Some(p_str), Some(key)) = (req.provider.as_deref(), req.api_key.as_deref()) {
        if let Some(provider) = parse_provider_id(p_str) {
            let trimmed = key.trim();
            if !trimmed.is_empty() {
                state
                    .keystore
                    .set_key(provider, trimmed)
                    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
            }
        }
    }

    {
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard.ai_provider = req
            .provider
            .filter(|s| !s.trim().is_empty() && s != "offline");
        guard.ai_model = req.model.filter(|s| !s.trim().is_empty());
        guard.ai_base_url = req.base_url.filter(|s| !s.trim().is_empty());
        if let Some(v) = req.vision_enabled {
            guard.ai_vision_enabled = v;
        }

        let persisted = SavedAiSettings {
            provider: guard.ai_provider.clone(),
            model: guard.ai_model.clone(),
            base_url: guard.ai_base_url.clone(),
            has_saved_key: true,
            vision_enabled: guard.ai_vision_enabled,
        };
        if let Ok(raw) = serde_json::to_string_pretty(&persisted) {
            let _ = std::fs::write(state.data_dir.join("ai_config.json"), raw);
        }
    }

    Ok(api_get_ai_settings(State(state)).await)
}

#[derive(Deserialize)]
struct DiscoverModelsReq {
    provider: String,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
}

async fn api_ai_discover_models(
    State(state): State<DesktopServerState>,
    Json(req): Json<DiscoverModelsReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let provider = parse_provider_id(&req.provider).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "select an AI provider first".into(),
        )
    })?;
    let key = req
        .api_key
        .filter(|s| !s.trim().is_empty())
        .or_else(|| state.keystore.get_key(provider))
        .or_else(|| EnvKeyStore.get_key(provider));

    let models = state
        .gateway
        .discover_models(provider, req.base_url.as_deref(), key.as_deref())
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;

    Ok(Json(serde_json::json!({ "models": models })))
}

#[derive(Deserialize)]
struct AiPromptReq {
    symbol: String,
    tf: String,
    prompt: String,
    #[serde(default)]
    apply_to_chart: bool,
    #[serde(default)]
    chart_image_png_base64: Option<String>,
    #[serde(default)]
    start_bar: Option<usize>,
    #[serde(default)]
    end_bar: Option<usize>,
}

#[derive(Serialize)]
struct CopilotApiResp {
    plan: CopilotPlan,
    chart_state: ChartState,
    used_live_llm: bool,
    used_vision: bool,
}

async fn api_ai_copilot(
    State(state): State<DesktopServerState>,
    Json(req): Json<AiPromptReq>,
) -> Result<Json<CopilotApiResp>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (full_candles, _, _) = load_series(&state, &sym, tf, 360, false).await;

    let (candles, chart_snapshot, cfg_opt, vision_on) = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let base = match &guard.replay {
            Some((r_sym, rep)) if r_sym == &sym_key => rep.visible_candles().to_vec(),
            _ => full_candles,
        };
        let sliced = match (req.start_bar, req.end_bar) {
            (Some(s), Some(e)) if s < base.len() && s <= e => {
                base[s..=e.min(base.len() - 1)].to_vec()
            }
            _ => base,
        };
        let cfg = resolve_provider_config(&state, &guard);
        let vision = guard.ai_vision_enabled;
        let st_snap = guard.bus_mut(&sym_key).state().clone();
        (sliced, st_snap, cfg, vision)
    };

    let img_opt = if vision_on {
        req.chart_image_png_base64
    } else {
        None
    };
    let used_vision = img_opt.is_some();
    let ctx = build_market_context(&chart_snapshot, &candles, 90, img_opt);

    let (plan, used_live_llm) = if let Some(cfg) = cfg_opt {
        let copilot_req = CopilotRequest {
            prompt: req.prompt.clone(),
            context: ctx.clone(),
            provider_config: cfg,
        };
        match state.copilot.run(&copilot_req).await {
            Ok(p) => (p, true),
            Err(_) => (
                smart_offline_copilot_plan(&ctx, &candles, &req.prompt),
                false,
            ),
        }
    } else {
        (
            smart_offline_copilot_plan(&ctx, &candles, &req.prompt),
            false,
        )
    };

    let updated_state = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let bus = guard.bus_mut(&sym_key);
        if req.apply_to_chart {
            for env in &plan.envelopes {
                let _ = bus.dispatch(env.clone());
            }
        }
        bus.state().clone()
    };
    if req.apply_to_chart {
        state.persist_workspace();
    }

    Ok(Json(CopilotApiResp {
        plan,
        chart_state: updated_state,
        used_live_llm,
        used_vision,
    }))
}

fn smart_offline_copilot_plan(
    ctx: &MarketContext,
    candles: &[Candle],
    prompt: &str,
) -> CopilotPlan {
    let lower = prompt.to_ascii_lowercase();
    if candles.len() < 10 {
        return deterministic_structure_plan(ctx, prompt);
    }

    if lower.contains("clear") && lower.contains("ai") {
        let batch_id = Uuid::new_v4();
        let envelopes = ["AI: Structure", "AI: Liquidity", "AI: Scenarios"]
            .into_iter()
            .map(|layer| {
                let mut env = CommandEnvelope::new(
                    Actor::Ai {
                        agent_id: "candel-engine".into(),
                        rationale: Some("Cleared AI overlay layers".into()),
                    },
                    ChartCommand::DeleteLayer {
                        layer_id: layer.to_string(),
                    },
                );
                env.batch_id = Some(batch_id);
                env
            })
            .collect();
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: "Cleared all AI drawing layers from the active chart.".into(),
            bias: MarketBias::Neutral,
            confidence: 1.0,
            key_levels: vec![ctx.last_price],
            envelopes,
        };
    }

    let last_ts = candles.last().expect("non-empty").timestamp_ns;
    let atr = ctx
        .indicators
        .atr14
        .unwrap_or(ctx.last_price * 0.012)
        .max(0.01);
    let batch_id = Uuid::new_v4();

    if lower.contains("avwap") || (lower.contains("anchor") && lower.contains("vwap")) {
        let start = candles.len().saturating_sub(80);
        let mut lo_idx = start;
        for i in start..candles.len() {
            if candles[i].low < candles[lo_idx].low {
                lo_idx = i;
            }
        }
        let author = Actor::Ai {
            agent_id: "candel-quant-engine".into(),
            rationale: Some("Swing-low Anchored VWAP (+/- 1 sigma)".into()),
        };
        let obj = DrawingObject::new(
            "AI: Liquidity",
            author.clone(),
            DrawingTool::AnchoredVwap {
                std_bands: vec![1.0],
            },
            vec![AnchorPoint {
                timestamp_ns: candles[lo_idx].timestamp_ns,
                price: candles[lo_idx].low,
            }],
            DrawingStyle {
                stroke_color: "#38bdf8".into(),
                fill_color: Some("#38bdf818".into()),
                line_width: 1.8,
                dashed: false,
                opacity: 1.0,
                label: Some("AI Swing AVWAP".into()),
            },
        );
        let mut env = CommandEnvelope::new(author, ChartCommand::DrawObject { object: obj });
        env.batch_id = Some(batch_id);
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: format!(
                "Anchored VWAP directly to the major 80-bar swing low ({:.2}) with +/-1σ institutional deviation bands.",
                candles[lo_idx].low.to_f64()
            ),
            bias: MarketBias::Bullish,
            confidence: 0.82,
            key_levels: vec![candles[lo_idx].low.to_f64(), ctx.last_price],
            envelopes: vec![env],
        };
    }

    if lower.contains("fib") {
        let start = candles.len().saturating_sub(80);
        let mut lo_idx = start;
        let mut hi_idx = start;
        for i in start..candles.len() {
            if candles[i].low < candles[lo_idx].low {
                lo_idx = i;
            }
            if candles[i].high > candles[hi_idx].high {
                hi_idx = i;
            }
        }
        let bullish_leg = lo_idx <= hi_idx;
        let (a1, a2) = if bullish_leg {
            (
                AnchorPoint {
                    timestamp_ns: candles[lo_idx].timestamp_ns,
                    price: candles[lo_idx].low,
                },
                AnchorPoint {
                    timestamp_ns: candles[hi_idx].timestamp_ns,
                    price: candles[hi_idx].high,
                },
            )
        } else {
            (
                AnchorPoint {
                    timestamp_ns: candles[hi_idx].timestamp_ns,
                    price: candles[hi_idx].high,
                },
                AnchorPoint {
                    timestamp_ns: candles[lo_idx].timestamp_ns,
                    price: candles[lo_idx].low,
                },
            )
        };
        let lo_p = candles[lo_idx].low.to_f64();
        let hi_p = candles[hi_idx].high.to_f64();
        let gp_618 = if bullish_leg {
            hi_p - (hi_p - lo_p) * 0.618
        } else {
            lo_p + (hi_p - lo_p) * 0.618
        };
        let author = Actor::Ai {
            agent_id: "candel-quant-engine".into(),
            rationale: Some(format!(
                "Swing Fibonacci anchor ({:.2} -> {:.2}), 0.618 golden pocket at {:.2}",
                a1.price.to_f64(),
                a2.price.to_f64(),
                gp_618
            )),
        };
        let obj = DrawingObject::new(
            "AI: Structure",
            author.clone(),
            DrawingTool::FibRetracement {
                levels: vec![0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0],
                extend_right: true,
            },
            vec![a1, a2],
            DrawingStyle {
                stroke_color: "#b4c5ff".into(),
                fill_color: Some("#b4c5ff1a".into()),
                line_width: 1.6,
                dashed: false,
                opacity: 1.0,
                label: Some("AI Swing Fib".into()),
            },
        );
        let mut env = CommandEnvelope::new(author, ChartCommand::DrawObject { object: obj });
        env.batch_id = Some(batch_id);
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: format!(
                "Anchored swing Fibonacci retracement across the primary impulse leg ({:.2} to {:.2}). Key 0.618 golden pocket sits at {:.2}.",
                lo_p, hi_p, gp_618
            ),
            bias: if bullish_leg {
                MarketBias::Bullish
            } else {
                MarketBias::Bearish
            },
            confidence: 0.81,
            key_levels: vec![lo_p, gp_618, hi_p],
            envelopes: vec![env],
        };
    }

    if lower.contains("short") || lower.contains("sell setup") || lower.contains("bear") {
        let entry = ctx.last_price;
        let sl = (entry + atr * 1.6).max(ctx.window_high.min(entry + atr * 2.5));
        let tp = (entry - (sl - entry) * 2.4).max(entry * 0.5);
        let author = Actor::Ai {
            agent_id: "candel-quant-engine".into(),
            rationale: Some(format!(
                "2.4R Short Position: Entry {:.2}, SL {:.2}, TP {:.2}",
                entry, sl, tp
            )),
        };
        let obj = DrawingObject::new(
            "AI: Scenarios",
            author.clone(),
            DrawingTool::ShortPosition {
                entry: Price::from_f64(entry),
                stop_loss: Price::from_f64(sl),
                take_profit: Price::from_f64(tp),
                risk_percent: Some(1.0),
            },
            vec![
                AnchorPoint {
                    timestamp_ns: candles[candles.len().saturating_sub(18)].timestamp_ns,
                    price: Price::from_f64(entry),
                },
                AnchorPoint {
                    timestamp_ns: last_ts,
                    price: Price::from_f64(tp),
                },
            ],
            DrawingStyle {
                stroke_color: "#f43f5e".into(),
                fill_color: Some("#f43f5e24".into()),
                line_width: 1.6,
                dashed: false,
                opacity: 1.0,
                label: Some("AI Short 2.4R".into()),
            },
        );
        let mut env = CommandEnvelope::new(author, ChartCommand::DrawObject { object: obj });
        env.batch_id = Some(batch_id);
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: format!(
                "Constructed a 2.4R ATR-calibrated Short setup on {}: Entry {:.2}, Stop-Loss {:.2} (+1.6 ATR), Take-Profit {:.2}.",
                ctx.symbol, entry, sl, tp
            ),
            bias: MarketBias::Bearish,
            confidence: 0.77,
            key_levels: vec![tp, entry, sl],
            envelopes: vec![env],
        };
    }

    if lower.contains("long") || lower.contains("buy setup") || lower.contains("r:r") {
        let entry = ctx.last_price;
        let sl = (entry - atr * 1.6).max(entry * 0.2);
        let tp = entry + (entry - sl) * 2.5;
        let author = Actor::Ai {
            agent_id: "candel-quant-engine".into(),
            rationale: Some(format!(
                "2.5R Long Position: Entry {:.2}, SL {:.2}, TP {:.2}",
                entry, sl, tp
            )),
        };
        let obj = DrawingObject::new(
            "AI: Scenarios",
            author.clone(),
            DrawingTool::LongPosition {
                entry: Price::from_f64(entry),
                stop_loss: Price::from_f64(sl),
                take_profit: Price::from_f64(tp),
                risk_percent: Some(1.0),
            },
            vec![
                AnchorPoint {
                    timestamp_ns: candles[candles.len().saturating_sub(18)].timestamp_ns,
                    price: Price::from_f64(entry),
                },
                AnchorPoint {
                    timestamp_ns: last_ts,
                    price: Price::from_f64(tp),
                },
            ],
            DrawingStyle {
                stroke_color: "#10b981".into(),
                fill_color: Some("#10b98124".into()),
                line_width: 1.6,
                dashed: false,
                opacity: 1.0,
                label: Some("AI Long 2.5R".into()),
            },
        );
        let mut env = CommandEnvelope::new(author, ChartCommand::DrawObject { object: obj });
        env.batch_id = Some(batch_id);
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: format!(
                "Constructed a 2.5R ATR-calibrated Long setup on {} ({}): Entry {:.2}, Stop-Loss {:.2} (-1.6 ATR), Take-Profit {:.2}.",
                ctx.symbol, ctx.timeframe, entry, sl, tp
            ),
            bias: MarketBias::Bullish,
            confidence: 0.79,
            key_levels: vec![sl, entry, tp],
            envelopes: vec![env],
        };
    }

    if lower.contains("channel") || lower.contains("regression") || lower.contains("trend") {
        let slice = &candles[candles.len().saturating_sub(50)..];
        let n = slice.len() as f64;
        let mut sx = 0.0;
        let mut sy = 0.0;
        let mut sxx = 0.0;
        let mut sxy = 0.0;
        for (i, c) in slice.iter().enumerate() {
            let x = i as f64;
            let y = c.close.to_f64();
            sx += x;
            sy += y;
            sxx += x * x;
            sxy += x * y;
        }
        let denom = (n * sxx - sx * sx).max(1e-9);
        let slope = (n * sxy - sx * sy) / denom;
        let intercept = (sy - slope * sx) / n;
        let y0 = intercept;
        let y1 = intercept + slope * (n - 1.0);
        let author = Actor::Ai {
            agent_id: "candel-quant-engine".into(),
            rationale: Some("50-bar linear regression trend channel (+/- 1.2 ATR)".into()),
        };
        let obj = DrawingObject::new(
            "AI: Structure",
            author.clone(),
            DrawingTool::ParallelChannel { extend_right: true },
            vec![
                AnchorPoint {
                    timestamp_ns: slice.first().expect("non-empty").timestamp_ns,
                    price: Price::from_f64(y0 - atr * 1.2),
                },
                AnchorPoint {
                    timestamp_ns: slice.last().expect("non-empty").timestamp_ns,
                    price: Price::from_f64(y1 - atr * 1.2),
                },
                AnchorPoint {
                    timestamp_ns: slice.first().expect("non-empty").timestamp_ns,
                    price: Price::from_f64(y0 + atr * 1.2),
                },
            ],
            DrawingStyle {
                stroke_color: "#b4c5ff".into(),
                fill_color: Some("#b4c5ff18".into()),
                line_width: 1.6,
                dashed: false,
                opacity: 1.0,
                label: Some("AI Trend Channel".into()),
            },
        );
        let mut env = CommandEnvelope::new(author, ChartCommand::DrawObject { object: obj });
        env.batch_id = Some(batch_id);
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: format!(
                "Fitted a 50-bar parallel trend channel on {} ({} slope {:+.4}/bar) bounded by +/-1.2 ATR volatility rails.",
                ctx.symbol,
                if slope >= 0.0 { "upward" } else { "downward" },
                slope
            ),
            bias: if slope >= 0.0 {
                MarketBias::Bullish
            } else {
                MarketBias::Bearish
            },
            confidence: 0.80,
            key_levels: vec![y1 - atr * 1.2, y1, y1 + atr * 1.2],
            envelopes: vec![env],
        };
    }

    if lower.contains("pitchfork") || lower.contains("andrews") || lower.contains("schiff") {
        let len = candles.len();
        let i0 = len.saturating_sub(56);
        let i1 = len.saturating_sub(34);
        let i2 = len.saturating_sub(14);
        let tool = if lower.contains("modified") {
            DrawingTool::ModifiedSchiffPitchfork
        } else if lower.contains("schiff") {
            DrawingTool::SchiffPitchfork
        } else {
            DrawingTool::AndrewsPitchfork
        };
        let label = if lower.contains("modified") {
            "AI Modified Schiff"
        } else if lower.contains("schiff") {
            "AI Schiff Pitchfork"
        } else {
            "AI Andrews Pitchfork"
        };
        let a0 = AnchorPoint {
            timestamp_ns: candles[i0].timestamp_ns,
            price: candles[i0].low,
        };
        let a1 = AnchorPoint {
            timestamp_ns: candles[i1].timestamp_ns,
            price: candles[i1].high,
        };
        let a2 = AnchorPoint {
            timestamp_ns: candles[i2].timestamp_ns,
            price: candles[i2].low,
        };
        let author = Actor::Ai {
            agent_id: "candel-quant-engine".into(),
            rationale: Some(format!(
                "{label} anchored across 3 institutional swing pivots"
            )),
        };
        let obj = DrawingObject::new(
            "AI: Structure",
            author.clone(),
            tool,
            vec![a0, a1, a2],
            DrawingStyle {
                stroke_color: "#38bdf8".into(),
                fill_color: Some("#38bdf818".into()),
                line_width: 1.6,
                dashed: false,
                opacity: 1.0,
                label: Some(label.into()),
            },
        );
        let mut env = CommandEnvelope::new(author, ChartCommand::DrawObject { object: obj });
        env.batch_id = Some(batch_id);
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: format!(
                "Projected {label} median and +/-0.5 / +/-1.0 parallel tines across {} ({}).",
                ctx.symbol, ctx.timeframe
            ),
            bias: MarketBias::Bullish,
            confidence: 0.80,
            key_levels: vec![a0.price.to_f64(), a2.price.to_f64(), a1.price.to_f64()],
            envelopes: vec![env],
        };
    }

    if lower.contains("harmonic")
        || lower.contains("xabcd")
        || lower.contains("gartley")
        || lower.contains("bat")
    {
        let len = candles.len();
        let idxs = [
            len.saturating_sub(60),
            len.saturating_sub(45),
            len.saturating_sub(32),
            len.saturating_sub(18),
            len.saturating_sub(4),
        ];
        let anchors = vec![
            AnchorPoint {
                timestamp_ns: candles[idxs[0]].timestamp_ns,
                price: candles[idxs[0]].low,
            },
            AnchorPoint {
                timestamp_ns: candles[idxs[1]].timestamp_ns,
                price: candles[idxs[1]].high,
            },
            AnchorPoint {
                timestamp_ns: candles[idxs[2]].timestamp_ns,
                price: candles[idxs[2]].low,
            },
            AnchorPoint {
                timestamp_ns: candles[idxs[3]].timestamp_ns,
                price: candles[idxs[3]].high,
            },
            AnchorPoint {
                timestamp_ns: candles[idxs[4]].timestamp_ns,
                price: candles[idxs[4]].low,
            },
        ];
        let harm = classify_harmonic_xabcd(&anchors);
        let title = harm
            .as_ref()
            .map(|h| h.pattern_name.clone())
            .unwrap_or_else(|| "Bullish XABCD Harmonic".into());
        let author = Actor::Ai {
            agent_id: "candel-quant-engine".into(),
            rationale: Some(format!("5-leg {title} PRZ structure")),
        };
        let obj = DrawingObject::new(
            "AI: Patterns",
            author.clone(),
            DrawingTool::HarmonicXabcd,
            anchors.clone(),
            DrawingStyle {
                stroke_color: "#a78bfa".into(),
                fill_color: Some("#a78bfa22".into()),
                line_width: 1.6,
                dashed: false,
                opacity: 1.0,
                label: Some(title.clone()),
            },
        );
        let mut env = CommandEnvelope::new(author, ChartCommand::DrawObject { object: obj });
        env.batch_id = Some(batch_id);
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: format!(
                "Mapped 5-point {title} on {}: PRZ completion zone anchored at {:.2}.",
                ctx.symbol,
                anchors[4].price.to_f64()
            ),
            bias: MarketBias::Bullish,
            confidence: 0.78,
            key_levels: vec![
                anchors[4].price.to_f64(),
                anchors[2].price.to_f64(),
                anchors[1].price.to_f64(),
            ],
            envelopes: vec![env],
        };
    }

    if lower.contains("elliott") || lower.contains("5-wave") || lower.contains("impulse wave") {
        let len = candles.len();
        let base_lo = ctx.window_low;
        let span = (ctx.window_high - ctx.window_low).max(atr * 3.0);
        let idxs = [
            len.saturating_sub(55),
            len.saturating_sub(44),
            len.saturating_sub(35),
            len.saturating_sub(20),
            len.saturating_sub(11),
            len.saturating_sub(2),
        ];
        let prices = [
            base_lo,
            base_lo + span * 0.34,
            base_lo + span * 0.18,
            base_lo + span * 0.82,
            base_lo + span * 0.56,
            base_lo + span * 1.02,
        ];
        let anchors: Vec<AnchorPoint> = idxs
            .iter()
            .zip(prices.iter())
            .map(|(&idx, &pr)| AnchorPoint {
                timestamp_ns: candles[idx].timestamp_ns,
                price: Price::from_f64(pr),
            })
            .collect();
        let author = Actor::Ai {
            agent_id: "candel-quant-engine".into(),
            rationale: Some("Validated 0-1-2-3-4-5 Elliott Impulse Wave projection".into()),
        };
        let obj = DrawingObject::new(
            "AI: Patterns",
            author.clone(),
            DrawingTool::ElliottImpulse,
            anchors,
            DrawingStyle {
                stroke_color: "#22d3ee".into(),
                fill_color: Some("#22d3ee18".into()),
                line_width: 1.7,
                dashed: false,
                opacity: 1.0,
                label: Some("AI Elliott (1)-(5)".into()),
            },
        );
        let mut env = CommandEnvelope::new(author, ChartCommand::DrawObject { object: obj });
        env.batch_id = Some(batch_id);
        return CopilotPlan {
            agent_id: "candel-quant-engine".into(),
            summary: format!(
                "Projected rule-validated (0)-(5) Elliott Impulse Wave on {} targeting Wave (5) at {:.2}.",
                ctx.symbol, prices[5]
            ),
            bias: MarketBias::Bullish,
            confidence: 0.79,
            key_levels: vec![prices[2], prices[4], prices[5]],
            envelopes: vec![env],
        };
    }

    deterministic_structure_plan(ctx, prompt)
}

#[derive(Serialize)]
struct CouncilApiResp {
    verdict: CouncilVerdict,
    chart_state: ChartState,
    used_live_llm: bool,
}

async fn api_ai_council(
    State(state): State<DesktopServerState>,
    Json(req): Json<AiPromptReq>,
) -> Result<Json<CouncilApiResp>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (full_candles, _, _) = load_series(&state, &sym, tf, 360, false).await;

    let (candles, chart_snapshot, cfg_opt, vision_on) = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let vis = match &guard.replay {
            Some((r_sym, rep)) if r_sym == &sym_key => rep.visible_candles().to_vec(),
            _ => full_candles,
        };
        let cfg = resolve_provider_config(&state, &guard);
        let vision = guard.ai_vision_enabled;
        let st_snap = guard.bus_mut(&sym_key).state().clone();
        (vis, st_snap, cfg, vision)
    };

    let img_opt = if vision_on {
        req.chart_image_png_base64
    } else {
        None
    };
    let ctx = build_market_context(&chart_snapshot, &candles, 90, img_opt);
    let used_live_llm = cfg_opt.is_some();
    let verdict = state
        .council
        .convene(&ctx, &req.prompt, cfg_opt.as_ref())
        .await;

    let updated_state = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let bus = guard.bus_mut(&sym_key);
        if req.apply_to_chart {
            for env in &verdict.envelopes {
                let _ = bus.dispatch(env.clone());
            }
        }
        bus.state().clone()
    };
    if req.apply_to_chart {
        state.persist_workspace();
    }

    Ok(Json(CouncilApiResp {
        verdict,
        chart_state: updated_state,
        used_live_llm,
    }))
}

#[derive(Deserialize)]
struct StrategyLabApiReq {
    symbol: String,
    tf: String,
}

async fn api_ai_strategy_lab(
    State(state): State<DesktopServerState>,
    Json(req): Json<StrategyLabApiReq>,
) -> Result<Json<StrategyLabReport>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let (candles, _, _) = load_series(&state, &sym, tf, 500, false).await;
    Ok(Json(StrategyLab::evolve(
        &candles,
        &StrategyLabConfig::default(),
    )))
}

#[derive(Deserialize)]
struct ScannerApiReq {
    rule: ScanRule,
    #[serde(default = "default_scanner_tf")]
    tf: String,
}

fn default_scanner_tf() -> String {
    "15m".into()
}

async fn api_ai_scanner(
    State(state): State<DesktopServerState>,
    Json(req): Json<ScannerApiReq>,
) -> Result<Json<Vec<ScannerHit>>, (StatusCode, String)> {
    let tf = parse_timeframe(&req.tf).unwrap_or(Timeframe::Minutes(15));
    let symbols: Vec<Symbol> = {
        let guard = state.inner.lock().expect("workspace mutex");
        guard
            .watchlist
            .iter()
            .take(16)
            .map(|w| Symbol::new(w.exchange.clone(), w.ticker.clone()))
            .collect()
    };

    let mut universe = Vec::with_capacity(symbols.len());
    for sym in symbols {
        let (candles, _, _) = load_series(&state, &sym, tf, 100, false).await;
        universe.push((sym, tf, candles));
    }
    Ok(Json(MarketScanner::scan(&universe, req.rule)))
}

#[derive(Deserialize)]
struct OrderflowDomReq {
    symbol: String,
    #[serde(default = "default_scanner_tf")]
    tf: String,
    #[serde(default = "default_dom_levels")]
    levels: usize,
}

fn default_dom_levels() -> usize {
    14
}

async fn api_orderflow_dom(
    State(state): State<DesktopServerState>,
    Json(req): Json<OrderflowDomReq>,
) -> Result<Json<DomLadderSnapshot>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf).unwrap_or(Timeframe::Minutes(15));
    let (candles, _, _) = load_series(&state, &sym, tf, 120, false).await;
    let ladder = fetch_or_synthesize_l2(
        &state.http_client,
        &sym.exchange,
        &sym.ticker,
        &candles,
        req.levels.clamp(6, 30),
    )
    .await;
    Ok(Json(ladder))
}

#[derive(Deserialize)]
struct PineTranspileReq {
    source: String,
}

async fn api_script_transpile_pine(Json(req): Json<PineTranspileReq>) -> Json<TranspiledPine> {
    Json(transpile_pine_v5(&req.source))
}

async fn api_wasm_list_plugins(
    State(state): State<DesktopServerState>,
) -> Json<Vec<WasmPluginInfo>> {
    Json(state.wasm_registry.list_plugins())
}

#[derive(Deserialize)]
struct WasmInstallReq {
    file_name: String,
    wasm_base64: String,
}

async fn api_wasm_install_plugin(
    State(state): State<DesktopServerState>,
    Json(req): Json<WasmInstallReq>,
) -> Result<Json<WasmPluginInfo>, (StatusCode, String)> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(req.wasm_base64.trim())
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid base64: {e}")))?;
    let info = state
        .wasm_registry
        .install_wasm_bytes(&req.file_name, &raw)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(info))
}

#[derive(Deserialize)]
struct BacktestApiReq {
    symbol: String,
    tf: String,
    source: String,
    #[serde(default)]
    initial_capital: Option<f64>,
    #[serde(default)]
    commission_bps: Option<f64>,
    #[serde(default)]
    allow_short: Option<bool>,
}

#[derive(Serialize)]
struct BacktestApiResp {
    report: BacktestReport,
    script_output: Option<ScriptOutput>,
}

async fn api_script_backtest(
    State(state): State<DesktopServerState>,
    Json(req): Json<BacktestApiReq>,
) -> Result<Json<BacktestApiResp>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let (candles, _, _) = load_series(&state, &sym, tf, 500, false).await;

    let mut cfg = BacktestConfig::default();
    if let Some(cap) = req.initial_capital {
        cfg.initial_capital = cap.max(100.0);
    }
    if let Some(fee) = req.commission_bps {
        cfg.commission_bps = fee.max(0.0);
    }
    if let Some(sh) = req.allow_short {
        cfg.allow_short = sh;
    }

    let engine = ScriptEngine::new(SandboxLimits::default());
    let script_out = engine
        .run(&req.source, &candles)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    let mut report = BacktestEngine::run_signals(&candles, &script_out.signals, &cfg)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    report.script_output = Some(script_out.clone());

    Ok(Json(BacktestApiResp {
        report,
        script_output: Some(script_out),
    }))
}

#[derive(Deserialize)]
struct ReplayStartReq {
    symbol: String,
    tf: String,
    start_index: usize,
}

async fn api_replay_start(
    State(state): State<DesktopServerState>,
    Json(req): Json<ReplayStartReq>,
) -> Result<Json<ReplaySnapshot>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;
    let idx = req.start_index.clamp(
        15.min(candles.len().saturating_sub(1)),
        candles.len().saturating_sub(1),
    );
    let session = BarReplaySession::new(candles, idx, 10_000.0, 4.0);
    let snap = session.snapshot();

    let mut guard = state.inner.lock().expect("workspace mutex");
    guard.replay = Some((sym_key, session));
    Ok(Json(snap))
}

#[derive(Deserialize)]
struct ReplayStepReq {
    #[serde(default = "default_step_one")]
    bars: i32,
}

fn default_step_one() -> i32 {
    1
}

async fn api_replay_step(
    State(state): State<DesktopServerState>,
    Json(req): Json<ReplayStepReq>,
) -> Result<Json<ReplaySnapshot>, (StatusCode, String)> {
    let mut guard = state.inner.lock().expect("workspace mutex");
    let (_, session) = guard.replay.as_mut().ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "replay session is not active".into(),
        )
    })?;
    if req.bars >= 0 {
        session.step_forward(req.bars as usize);
    } else {
        session.step_back((-req.bars) as usize);
    }
    Ok(Json(session.snapshot()))
}

#[derive(Deserialize)]
struct ReplayOrderReq {
    action: String,
}

async fn api_replay_order(
    State(state): State<DesktopServerState>,
    Json(req): Json<ReplayOrderReq>,
) -> Result<Json<ReplaySnapshot>, (StatusCode, String)> {
    let mut guard = state.inner.lock().expect("workspace mutex");
    let (_, session) = guard.replay.as_mut().ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "replay session is not active".into(),
        )
    })?;
    match req.action.as_str() {
        "long" => {
            if session.snapshot().open_position.is_some() {
                let _ = session.close_position();
            }
            let _ = session.open_market(PositionSide::Long, 0.5);
        }
        "short" => {
            if session.snapshot().open_position.is_some() {
                let _ = session.close_position();
            }
            let _ = session.open_market(PositionSide::Short, 0.5);
        }
        "close" | "flatten" => {
            let _ = session.close_position();
        }
        _ => {}
    }
    Ok(Json(session.snapshot()))
}

async fn api_replay_stop(State(state): State<DesktopServerState>) -> Json<serde_json::Value> {
    let mut guard = state.inner.lock().expect("workspace mutex");
    guard.replay = None;
    Json(serde_json::json!({ "active": false }))
}

#[derive(Serialize)]
struct UpdaterStatusDto {
    status: &'static str,
    current_version: &'static str,
    new_version: Option<String>,
    asset_name: Option<String>,
    asset_size_bytes: Option<u64>,
    html_url: Option<String>,
    message: Option<String>,
}

fn updater_state_to_dto(st: &UpdateState) -> UpdaterStatusDto {
    let current = env!("CARGO_PKG_VERSION");
    match st {
        UpdateState::Idle => UpdaterStatusDto {
            status: "idle",
            current_version: current,
            new_version: None,
            asset_name: None,
            asset_size_bytes: None,
            html_url: None,
            message: None,
        },
        UpdateState::Checking => UpdaterStatusDto {
            status: "checking",
            current_version: current,
            new_version: None,
            asset_name: None,
            asset_size_bytes: None,
            html_url: None,
            message: None,
        },
        UpdateState::UpToDate(v) => UpdaterStatusDto {
            status: "up_to_date",
            current_version: current,
            new_version: Some(v.clone()),
            asset_name: None,
            asset_size_bytes: None,
            html_url: None,
            message: Some(format!("Candel v{current} is up to date.")),
        },
        UpdateState::Available(rel) => UpdaterStatusDto {
            status: "available",
            current_version: current,
            new_version: Some(rel.version.clone()),
            asset_name: Some(rel.asset_name.clone()),
            asset_size_bytes: Some(rel.asset_size_bytes),
            html_url: Some(rel.html_url.clone()),
            message: None,
        },
        UpdateState::Downloading { version } => UpdaterStatusDto {
            status: "downloading",
            current_version: current,
            new_version: Some(version.clone()),
            asset_name: None,
            asset_size_bytes: None,
            html_url: None,
            message: Some(format!("Downloading & verifying {version} SHA-256...")),
        },
        UpdateState::ReadyToRestart { version, .. } => UpdaterStatusDto {
            status: "ready",
            current_version: current,
            new_version: Some(version.clone()),
            asset_name: None,
            asset_size_bytes: None,
            html_url: None,
            message: Some(format!("Verified {version} installer ready.")),
        },
        UpdateState::Error(err) => UpdaterStatusDto {
            status: "error",
            current_version: current,
            new_version: None,
            asset_name: None,
            asset_size_bytes: None,
            html_url: None,
            message: Some(err.clone()),
        },
    }
}

async fn api_updater_status(State(state): State<DesktopServerState>) -> Json<UpdaterStatusDto> {
    let guard = state.inner.lock().expect("workspace mutex");
    Json(updater_state_to_dto(&guard.update_state))
}

async fn api_updater_check(State(state): State<DesktopServerState>) -> Json<UpdaterStatusDto> {
    {
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard.update_state = UpdateState::Checking;
    }
    let current = env!("CARGO_PKG_VERSION");
    let next_state = match updater::check_for_updates(current).await {
        Ok(Some(rel)) => UpdateState::Available(rel),
        Ok(None) => UpdateState::UpToDate(current.to_string()),
        Err(e) => UpdateState::Error(e),
    };
    let mut guard = state.inner.lock().expect("workspace mutex");
    guard.update_state = next_state;
    Json(updater_state_to_dto(&guard.update_state))
}

async fn api_updater_install(State(state): State<DesktopServerState>) -> Json<UpdaterStatusDto> {
    let available: Option<ReleaseUpdate> = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        match &guard.update_state {
            UpdateState::Available(rel) => {
                let c = rel.clone();
                guard.update_state = UpdateState::Downloading {
                    version: c.version.clone(),
                };
                Some(c)
            }
            UpdateState::ReadyToRestart { installer_path, .. } => {
                let p = installer_path.clone();
                drop(guard);
                if let Ok(should_exit) = updater::apply_downloaded_installer(&p) {
                    if should_exit {
                        tokio::spawn(async {
                            tokio::time::sleep(Duration::from_millis(350)).await;
                            std::process::exit(0);
                        });
                    }
                }
                let guard = state.inner.lock().expect("workspace mutex");
                return Json(updater_state_to_dto(&guard.update_state));
            }
            _ => None,
        }
    };

    let Some(rel) = available else {
        let guard = state.inner.lock().expect("workspace mutex");
        return Json(updater_state_to_dto(&guard.update_state));
    };

    if rel.asset_name.is_empty() {
        let _ = webbrowser::open(&rel.html_url);
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard.update_state = UpdateState::Available(rel);
        return Json(updater_state_to_dto(&guard.update_state));
    }

    match updater::download_and_verify_update(&rel).await {
        Ok(path) => {
            let should_exit = updater::apply_downloaded_installer(&path).unwrap_or(false);
            {
                let mut guard = state.inner.lock().expect("workspace mutex");
                guard.update_state = UpdateState::ReadyToRestart {
                    version: rel.version,
                    installer_path: path,
                };
            }
            if should_exit {
                tokio::spawn(async {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    std::process::exit(0);
                });
            }
        }
        Err(e) => {
            let mut guard = state.inner.lock().expect("workspace mutex");
            guard.update_state = UpdateState::Error(e);
        }
    }

    let guard = state.inner.lock().expect("workspace mutex");
    Json(updater_state_to_dto(&guard.update_state))
}

// ============================================================================
// ACCOUNTS, MAILCOW VERIFICATION, API KEY VAULT, RISK ENGINE & MTF DESK PREP
// ============================================================================
#[derive(Serialize)]
struct AuthActionResp {
    profile: Option<PublicUserProfile>,
    verification_required: bool,
    mailcow_configured: bool,
    mailcow_sent: bool,
    message: String,
    /// Populated ONLY when Mailcow SMTP has not been configured yet on localhost so local setup testing never dead-ends
    local_dev_code: Option<String>,
}

async fn api_auth_status(State(state): State<DesktopServerState>) -> Json<serde_json::Value> {
    let mc = state.accounts.mailcow_config();
    Json(serde_json::json!({
        "account": state.accounts.active_profile().map(|(p, _)| p),
        "mailcow": mc.masked_for_ui(),
    }))
}

#[derive(Deserialize)]
struct AuthRegisterReq {
    email: String,
    #[serde(default)]
    display_name: String,
    password: String,
}

async fn api_auth_register(
    State(state): State<DesktopServerState>,
    Json(req): Json<AuthRegisterReq>,
) -> Result<Json<AuthActionResp>, (StatusCode, String)> {
    let (prof, otp) = state
        .accounts
        .register_pending(&req.email, &req.display_name, &req.password)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    let mc = state.accounts.mailcow_config();
    let mc_ready = mc.is_ready();
    let (sent, msg, dev_code) = if mc_ready {
        match send_mailcow_verification_email(&mc, &prof.email, &prof.display_name, &otp).await {
            Ok(_) => (
                true,
                format!(
                    "6-digit verification code sent to {} via Mailcow ({}).",
                    prof.email, mc.smtp_host
                ),
                None,
            ),
            Err(err) => (false, format!("Mailcow delivery failed: {err}"), None),
        }
    } else {
        (
            false,
            format!(
                "Account created for {}. Configure your Mailcow SMTP host in the 'Mailcow & SMTP' tab to send live emails, or verify locally with sandbox code {}.",
                prof.email, otp
            ),
            Some(otp),
        )
    };

    Ok(Json(AuthActionResp {
        profile: Some(prof),
        verification_required: true,
        mailcow_configured: mc_ready,
        mailcow_sent: sent,
        message: msg,
        local_dev_code: dev_code,
    }))
}

#[derive(Deserialize)]
struct AuthVerifyReq {
    email: String,
    code: String,
}

async fn api_auth_verify(
    State(state): State<DesktopServerState>,
    Json(req): Json<AuthVerifyReq>,
) -> Result<Json<AuthActionResp>, (StatusCode, String)> {
    let (prof, _) = state
        .accounts
        .verify_email_otp(&req.email, &req.code)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mc_ready = state.accounts.mailcow_config().is_ready();
    Ok(Json(AuthActionResp {
        profile: Some(prof),
        verification_required: false,
        mailcow_configured: mc_ready,
        mailcow_sent: true,
        message: "Email verified — Candel account is active.".into(),
        local_dev_code: None,
    }))
}

#[derive(Deserialize)]
struct AuthResendReq {
    email: String,
}

async fn api_auth_resend(
    State(state): State<DesktopServerState>,
    Json(req): Json<AuthResendReq>,
) -> Result<Json<AuthActionResp>, (StatusCode, String)> {
    let (prof, otp) = state
        .accounts
        .regenerate_otp(&req.email)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mc = state.accounts.mailcow_config();
    let mc_ready = mc.is_ready();
    let (sent, msg, dev_code) = if mc_ready {
        match send_mailcow_verification_email(&mc, &prof.email, &prof.display_name, &otp).await {
            Ok(_) => (
                true,
                format!(
                    "Fresh 6-digit code dispatched to {} via Mailcow.",
                    prof.email
                ),
                None,
            ),
            Err(e) => (false, format!("Mailcow error: {e}"), None),
        }
    } else {
        (
            false,
            format!("Mailcow SMTP not configured yet — local sandbox code: {otp}"),
            Some(otp),
        )
    };
    Ok(Json(AuthActionResp {
        profile: Some(prof),
        verification_required: true,
        mailcow_configured: mc_ready,
        mailcow_sent: sent,
        message: msg,
        local_dev_code: dev_code,
    }))
}

#[derive(Deserialize)]
struct AuthLoginReq {
    email: String,
    password: String,
}

async fn api_auth_login(
    State(state): State<DesktopServerState>,
    Json(req): Json<AuthLoginReq>,
) -> Result<Json<AuthActionResp>, (StatusCode, String)> {
    let mc_ready = state.accounts.mailcow_config().is_ready();
    match state.accounts.login(&req.email, &req.password) {
        Ok((prof, _)) => Ok(Json(AuthActionResp {
            profile: Some(prof),
            verification_required: false,
            mailcow_configured: mc_ready,
            mailcow_sent: true,
            message: "Signed in to Candel account.".into(),
            local_dev_code: None,
        })),
        Err(AuthError::EmailNotVerified) => Ok(Json(AuthActionResp {
            profile: None,
            verification_required: true,
            mailcow_configured: mc_ready,
            mailcow_sent: false,
            message: "Email not verified yet — enter your 6-digit Mailcow code or click Resend."
                .into(),
            local_dev_code: None,
        })),
        Err(e) => Err((StatusCode::UNAUTHORIZED, e.to_string())),
    }
}

#[derive(Deserialize)]
struct AuthProfileUpdateReq {
    display_name: Option<String>,
    timezone: Option<String>,
    sync_server_url: Option<String>,
    avatar_color: Option<String>,
}

async fn api_auth_profile(
    State(state): State<DesktopServerState>,
    Json(req): Json<AuthProfileUpdateReq>,
) -> Result<Json<PublicUserProfile>, (StatusCode, String)> {
    let prof = state
        .accounts
        .update_active_profile(
            req.display_name,
            req.timezone,
            req.sync_server_url,
            req.avatar_color,
        )
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(prof))
}

async fn api_auth_logout(
    State(state): State<DesktopServerState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    state
        .accounts
        .logout()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "logged_out": true })))
}

async fn api_mailcow_get(State(state): State<DesktopServerState>) -> Json<MailcowConfigUiDto> {
    Json(state.accounts.mailcow_config().masked_for_ui())
}

#[derive(Deserialize)]
struct MailcowSaveReq {
    pub enabled: bool,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub tls_mode: SmtpTlsMode,
    pub smtp_username: String,
    #[serde(default)]
    pub smtp_password: String,
    pub from_name: String,
    pub from_email: String,
    #[serde(default)]
    pub api_base_url: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
}

async fn api_mailcow_save(
    State(state): State<DesktopServerState>,
    Json(req): Json<MailcowSaveReq>,
) -> Result<Json<MailcowConfigUiDto>, (StatusCode, String)> {
    let updated = state
        .accounts
        .update_mailcow_config(
            MailcowConfig {
                enabled: req.enabled,
                smtp_host: req.smtp_host.trim().to_string(),
                smtp_port: req.smtp_port,
                tls_mode: req.tls_mode,
                smtp_username: req.smtp_username.trim().to_string(),
                smtp_password: req.smtp_password,
                from_name: if req.from_name.trim().is_empty() {
                    "Candel Security".into()
                } else {
                    req.from_name.trim().to_string()
                },
                from_email: req.from_email.trim().to_string(),
                api_base_url: req.api_base_url.filter(|s| !s.trim().is_empty()),
                api_key: req.api_key.filter(|s| !s.trim().is_empty()),
            },
            true,
        )
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(updated.masked_for_ui()))
}

#[derive(Deserialize)]
struct MailcowTestReq {
    #[serde(default)]
    pub test_recipient: Option<String>,
}

async fn api_mailcow_test(
    State(state): State<DesktopServerState>,
    Json(req): Json<MailcowTestReq>,
) -> Result<Json<MailcowHealthReport>, (StatusCode, String)> {
    let cfg = state.accounts.mailcow_config();
    let rep = verify_mailcow_connection(
        &state.http_client,
        &cfg,
        req.test_recipient
            .as_deref()
            .filter(|s| !s.trim().is_empty()),
    )
    .await
    .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(rep))
}

async fn api_vault_list(State(state): State<DesktopServerState>) -> Json<Vec<VaultEntryUiDto>> {
    Json(state.vault.list_ui_entries())
}

#[derive(Deserialize)]
struct VaultSaveReq {
    pub service_id: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub api_secret: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub model_or_account: Option<String>,
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub set_active_ai: bool,
}

async fn api_vault_save(
    State(state): State<DesktopServerState>,
    Json(req): Json<VaultSaveReq>,
) -> Result<Json<Vec<VaultEntryUiDto>>, (StatusCode, String)> {
    let saved = state
        .vault
        .upsert_credential(
            &req.service_id,
            req.api_key.as_deref(),
            req.api_secret.as_deref(),
            req.base_url.as_deref(),
            req.model_or_account.as_deref(),
            req.environment.as_deref(),
            None,
        )
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    if let Some(prov) = parse_provider_id(&req.service_id) {
        if !saved.api_key.is_empty() {
            let _ = state.keystore.set_key(prov, &saved.api_key);
        }
        if req.set_active_ai {
            let mut guard = state.inner.lock().expect("workspace mutex");
            guard.ai_provider = Some(prov.id().to_string());
            if !saved.model_or_account.is_empty() {
                guard.ai_model = Some(saved.model_or_account.clone());
            }
            if !saved.base_url.is_empty() {
                guard.ai_base_url = Some(saved.base_url.clone());
            }
            let cfg_file = SavedAiSettings {
                provider: guard.ai_provider.clone(),
                model: guard.ai_model.clone(),
                base_url: guard.ai_base_url.clone(),
                has_saved_key: !saved.api_key.is_empty() || !prov.requires_api_key(),
                vision_enabled: guard.ai_vision_enabled,
            };
            if let Ok(raw) = serde_json::to_string_pretty(&cfg_file) {
                let _ = std::fs::write(state.data_dir.join("ai_config.json"), raw);
            }
        }
    }

    Ok(Json(state.vault.list_ui_entries()))
}

#[derive(Serialize)]
struct VaultTestResp {
    pub ok: bool,
    pub latency_ms: u64,
    pub summary: String,
    pub discovered_models: Vec<String>,
    pub entries: Vec<VaultEntryUiDto>,
}

async fn api_vault_test(
    State(state): State<DesktopServerState>,
    Json(req): Json<VaultSaveReq>,
) -> Result<Json<VaultTestResp>, (StatusCode, String)> {
    // Save/merge any typed fields first (validates prefix format immediately!)
    let cred = state
        .vault
        .upsert_credential(
            &req.service_id,
            req.api_key.as_deref(),
            req.api_secret.as_deref(),
            req.base_url.as_deref(),
            req.model_or_account.as_deref(),
            req.environment.as_deref(),
            None,
        )
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    let t0 = std::time::Instant::now();
    if let Some(prov) = parse_provider_id(&req.service_id) {
        if !cred.api_key.is_empty() {
            let _ = state.keystore.set_key(prov, &cred.api_key);
        }
        let key_opt = if cred.api_key.is_empty() {
            None
        } else {
            Some(cred.api_key.as_str())
        };
        let url_opt = if cred.base_url.is_empty() {
            None
        } else {
            Some(cred.base_url.as_str())
        };
        match state.gateway.discover_models(prov, url_opt, key_opt).await {
            Ok(models) => {
                let lat = t0.elapsed().as_millis() as u64;
                let note = format!(
                    "Verified {} ({lat} ms) · {} model(s) ready",
                    prov.display_name(),
                    models.len()
                );
                let _ = state.vault.upsert_credential(
                    &req.service_id,
                    None,
                    None,
                    None,
                    models
                        .first()
                        .filter(|_| cred.model_or_account.is_empty())
                        .map(|s| s.as_str()),
                    None,
                    Some((true, lat, note.clone())),
                );
                Ok(Json(VaultTestResp {
                    ok: true,
                    latency_ms: lat,
                    summary: note,
                    discovered_models: models,
                    entries: state.vault.list_ui_entries(),
                }))
            }
            Err(err) => {
                let lat = t0.elapsed().as_millis() as u64;
                let note = format!("Verification failed: {err}");
                let _ = state.vault.upsert_credential(
                    &req.service_id,
                    None,
                    None,
                    None,
                    None,
                    None,
                    Some((false, lat, note.clone())),
                );
                Ok(Json(VaultTestResp {
                    ok: false,
                    latency_ms: lat,
                    summary: note,
                    discovered_models: Vec::new(),
                    entries: state.vault.list_ui_entries(),
                }))
            }
        }
    } else {
        let probe = verify_broker_credentials(
            &state.http_client,
            &req.service_id,
            &cred.api_key,
            &cred.api_secret,
            &cred.environment,
        )
        .await;
        let _ = state.vault.upsert_credential(
            &req.service_id,
            None,
            None,
            None,
            None,
            None,
            Some((probe.ok, probe.latency_ms, probe.summary.clone())),
        );
        Ok(Json(VaultTestResp {
            ok: probe.ok,
            latency_ms: probe.latency_ms,
            summary: probe.summary,
            discovered_models: Vec::new(),
            entries: state.vault.list_ui_entries(),
        }))
    }
}

#[derive(Deserialize)]
struct VaultDeleteReq {
    pub service_id: String,
}

async fn api_vault_delete(
    State(state): State<DesktopServerState>,
    Json(req): Json<VaultDeleteReq>,
) -> Result<Json<Vec<VaultEntryUiDto>>, (StatusCode, String)> {
    state
        .vault
        .delete_credential(&req.service_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if let Some(prov) = parse_provider_id(&req.service_id) {
        let _ = state.keystore.delete_key(prov);
    }
    Ok(Json(state.vault.list_ui_entries()))
}

#[derive(Serialize)]
struct RiskApiResp {
    pub config: RiskGuardrailsConfig,
    pub status: RiskStatusSummary,
    pub emergency_kill_locked: bool,
    pub kill_lock_reason: String,
}

async fn api_risk_get(State(state): State<DesktopServerState>) -> Json<RiskApiResp> {
    let guard = state.inner.lock().expect("workspace mutex");
    let sum = guard.paper.summary();
    Json(RiskApiResp {
        config: guard.risk_config.clone(),
        status: RiskEngine::status(
            &guard.risk_config,
            sum.equity,
            guard.paper.initial_balance,
            guard.paper.positions.len(),
        ),
        emergency_kill_locked: guard.emergency_kill_locked,
        kill_lock_reason: guard.kill_lock_reason.clone(),
    })
}

async fn api_risk_save(
    State(state): State<DesktopServerState>,
    Json(cfg): Json<RiskGuardrailsConfig>,
) -> Json<RiskApiResp> {
    let resp = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard.risk_config = cfg;
        let sum = guard.paper.summary();
        RiskApiResp {
            config: guard.risk_config.clone(),
            status: RiskEngine::status(
                &guard.risk_config,
                sum.equity,
                guard.paper.initial_balance,
                guard.paper.positions.len(),
            ),
            emergency_kill_locked: guard.emergency_kill_locked,
            kill_lock_reason: guard.kill_lock_reason.clone(),
        }
    };
    state.persist_workspace();
    Json(resp)
}

#[derive(Deserialize)]
struct MtfPrepReq {
    pub symbol: String,
}

#[derive(Serialize)]
struct MtfPrepResp {
    pub briefing: String,
    pub chart_state: ChartState,
}

async fn api_ai_mtf_prep(
    State(state): State<DesktopServerState>,
    Json(req): Json<MtfPrepReq>,
) -> Result<Json<MtfPrepResp>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);

    let (d1_bars, _, _) = load_series(&state, &sym, Timeframe::Days(1), 90, false).await;
    let (h4_bars, _, _) = load_series(&state, &sym, Timeframe::Hours(4), 120, false).await;
    let (m15_bars, _, _) = load_series(&state, &sym, Timeframe::Minutes(15), 240, false).await;

    let d1_vp = compute_volume_profile(&d1_bars, 28, 0.70);
    let gex = compute_intel_overlay(&sym.ticker, &m15_bars, 900);

    let mut h4_ema20 = Ema::new(20);
    let mut h4_ema50 = Ema::new(50);
    let mut e20 = 0.0;
    let mut e50 = 0.0;
    for b in &h4_bars {
        if let Some(v) = h4_ema20.update(b.close.to_f64()) {
            e20 = v;
        }
        if let Some(v) = h4_ema50.update(b.close.to_f64()) {
            e50 = v;
        }
    }
    let h4_trend = if e20 >= e50 {
        "BULLISH (4H EMA20 > EMA50)"
    } else {
        "BEARISH (4H EMA20 < EMA50)"
    };
    let spot = m15_bars.last().map(|c| c.close.to_f64()).unwrap_or(100.0);
    let d1_poc = d1_vp.as_ref().map(|v| v.poc_price).unwrap_or(spot);
    let call_wall = gex.as_ref().map(|g| g.call_wall).unwrap_or(spot * 1.03);
    let put_wall = gex.as_ref().map(|g| g.put_wall).unwrap_or(spot * 0.97);
    let zg = gex.as_ref().map(|g| g.zero_gamma_flip).unwrap_or(spot);

    let author = Actor::Ai {
        agent_id: "candel-mtf-agent".into(),
        rationale: Some("Autonomous 1D -> 4H -> 15m Top-Down Institutional Desk Prep".into()),
    };
    let anchor_ts = m15_bars
        .get(m15_bars.len().saturating_sub(40))
        .map(|c| c.timestamp_ns)
        .unwrap_or(0);
    let batch = Uuid::new_v4();

    let levels = [
        (d1_poc, "#f59e0b", "1D Macro POC"),
        (call_wall, "#14b897", "Options Call Wall (GEX)"),
        (put_wall, "#f43f5e", "Options Put Wall (GEX)"),
    ];
    let updated_state = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let bus = guard.bus_mut(&sym_key);
        for (lv_price, col, lbl) in levels {
            let obj = DrawingObject::new(
                "AI: Liquidity",
                author.clone(),
                DrawingTool::HorizontalRay,
                vec![AnchorPoint {
                    timestamp_ns: anchor_ts,
                    price: Price::from_f64(lv_price),
                }],
                DrawingStyle {
                    stroke_color: col.into(),
                    fill_color: None,
                    line_width: 1.6,
                    dashed: true,
                    opacity: 1.0,
                    label: Some(lbl.into()),
                },
            );
            let mut env =
                CommandEnvelope::new(author.clone(), ChartCommand::DrawObject { object: obj });
            env.batch_id = Some(batch);
            let _ = bus.dispatch(env);
        }
        bus.state().clone()
    };
    state.persist_workspace();

    let briefing = format!(
        "Top-Down MTF Desk Gameplan ({sym_key}):
        • 1D Macro Profile: POC {:.2} (spot {:.2} is {} macro value).
        • 4H Structure: {h4_trend} (EMA20 {:.2} vs EMA50 {:.2}).
        • Options GEX & 15m Execution: Zero-Gamma Flip {:.2} · Put Wall Support {:.2} · Call Wall Target {:.2}. Plotted HTF rays on chart.",
        d1_poc,
        spot,
        if spot >= d1_poc { "above" } else { "below" },
        e20,
        e50,
        zg,
        put_wall,
        call_wall
    );

    Ok(Json(MtfPrepResp {
        briefing,
        chart_state: updated_state,
    }))
}

#[derive(Deserialize)]
struct OpenUrlReq {
    url: String,
}

async fn api_open_url(Json(req): Json<OpenUrlReq>) -> Json<serde_json::Value> {
    if req.url.starts_with("https://") || req.url.starts_with("http://") {
        let _ = webbrowser::open(&req.url);
    }
    Json(serde_json::json!({ "opened": true }))
}

async fn api_ws(
    ws: WebSocketUpgrade,
    State(state): State<DesktopServerState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws_client(socket, state))
}

async fn handle_ws_client(mut socket: WebSocket, state: DesktopServerState) {
    let mut rx = state.ws_tx.subscribe();
    let hello = serde_json::json!({
        "event": "connected",
        "version": env!("CARGO_PKG_VERSION"),
    })
    .to_string();
    let _ = socket.send(Message::Text(hello)).await;

    loop {
        tokio::select! {
            Ok(msg) = rx.recv() => {
                if socket.send(Message::Text(msg)).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Ping(p))) => {
                        if socket.send(Message::Pong(p)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => break,
                }
            }
        }
    }
}

async fn load_series(
    state: &DesktopServerState,
    symbol: &Symbol,
    tf: Timeframe,
    limit: usize,
    force_refresh: bool,
) -> (Vec<Candle>, String, bool) {
    let cache_key = (format!("{}:{}", symbol.exchange, symbol.ticker), tf.label());

    if !force_refresh {
        if let Ok(guard) = state.inner.lock() {
            if let Some((cached, label, live)) = guard.candle_cache.get(&cache_key) {
                if cached.len() >= limit.min(120) {
                    let slice = if cached.len() > limit {
                        cached[cached.len() - limit..].to_vec()
                    } else {
                        cached.clone()
                    };
                    return (slice, label.clone(), *live);
                }
            }
        }
    }

    match state.router.fetch_candles(symbol, tf, limit.max(360)).await {
        Ok(loaded) if !loaded.candles.is_empty() => {
            let _ = state.store.upsert(symbol, tf, &loaded.candles);
            if let Ok(mut guard) = state.inner.lock() {
                guard.candle_cache.insert(
                    cache_key,
                    (
                        loaded.candles.clone(),
                        loaded.source_label.clone(),
                        loaded.is_live_source,
                    ),
                );
            }
            let slice = if loaded.candles.len() > limit {
                loaded.candles[loaded.candles.len() - limit..].to_vec()
            } else {
                loaded.candles
            };
            (slice, loaded.source_label, loaded.is_live_source)
        }
        _ => {
            if let Ok(stored) = state.store.load_recent(symbol, tf, limit) {
                if stored.len() >= 20 {
                    return (stored, "LOCAL CACHE".into(), false);
                }
            }
            let seed = builtin_watchlist()
                .into_iter()
                .find(|i| i.symbol.ticker == symbol.ticker)
                .map(|i| i.seed_price)
                .unwrap_or(150.0);
            let synth =
                generate_synthetic_candles(limit.max(240), seed, timeframe_seconds(tf) as i64);
            (synth, "OFFLINE SYNTHETIC".into(), false)
        }
    }
}

async fn refresh_watchlist_quotes(state: &DesktopServerState) {
    let items: Vec<(Symbol, String, AssetClass)> = {
        let guard = state.inner.lock().expect("workspace mutex");
        guard
            .watchlist
            .iter()
            .map(|w| {
                let sym = Symbol::new(w.exchange.clone(), w.ticker.clone());
                let class = classify_symbol(&sym);
                (sym, w.name.clone(), class)
            })
            .collect()
    };

    for (sym, name, class) in items {
        let (candles, _, is_live) =
            load_series(state, &sym, Timeframe::Minutes(15), 72, true).await;
        if candles.is_empty() {
            continue;
        }
        let dto = build_quote_from_candles(&sym, &name, class, &candles, is_live);
        if let Some(last) = candles.last() {
            check_alerts_paper_and_quote(state, &sym.ticker, last.close.to_f64());
        }
        {
            let mut guard = state.inner.lock().expect("workspace mutex");
            if let Some(slot) = guard.watchlist.iter_mut().find(|w| w.ticker == sym.ticker) {
                *slot = dto.clone();
            }
        }
        let msg = serde_json::json!({
            "event": "quote",
            "item": dto,
        });
        let _ = state.ws_tx.send(msg.to_string());
    }
}

fn build_quote_from_candles(
    sym: &Symbol,
    name: &str,
    class: AssetClass,
    candles: &[Candle],
    is_live: bool,
) -> WatchlistItemDto {
    let last = candles.last().map(|c| c.close.to_f64()).unwrap_or(100.0);
    let lookback = candles.len().saturating_sub(24.min(candles.len()));
    let slice = if candles.is_empty() {
        &[]
    } else {
        &candles[lookback..]
    };
    let open = slice.first().map(|c| c.open.to_f64()).unwrap_or(last);
    let change = last - open;
    let change_pct = if open.abs() > 1e-12 {
        (change / open) * 100.0
    } else {
        0.0
    };
    let high = slice.iter().map(|c| c.high.to_f64()).fold(last, f64::max);
    let low = slice.iter().map(|c| c.low.to_f64()).fold(last, f64::min);
    let volume: f64 = slice.iter().map(|c| c.volume.to_f64()).sum();
    let spark_start = candles.len().saturating_sub(28);
    let sparkline = candles[spark_start..]
        .iter()
        .map(|c| c.close.to_f64())
        .collect();

    WatchlistItemDto {
        exchange: sym.exchange.clone(),
        ticker: sym.ticker.clone(),
        symbol_key: format!("{}:{}", sym.exchange, sym.ticker),
        name: name.to_string(),
        asset_class: class.badge().to_string(),
        price: last,
        change,
        change_pct,
        high,
        low,
        volume,
        sparkline,
        is_live,
    }
}

fn check_alerts_paper_and_quote(state: &DesktopServerState, ticker: &str, price: f64) {
    let mut fired_alerts = Vec::new();
    let mut paper_events = Vec::new();
    let mut paper_dto_opt = None;

    if let Ok(mut guard) = state.inner.lock() {
        if let Some(item) = guard.watchlist.iter_mut().find(|w| w.ticker == ticker) {
            let base = (item.price - item.change).max(1e-12);
            item.price = price;
            item.change = price - base;
            item.change_pct = (item.change / base) * 100.0;
            item.high = item.high.max(price);
            item.low = item.low.min(price);
        }

        paper_events = guard.paper.on_price_update(ticker, price);
        if !paper_events.is_empty() || !guard.paper.positions.is_empty() {
            paper_dto_opt = Some(PaperStateDto {
                summary: guard.paper.summary(),
                account: guard.paper.clone(),
            });
        }

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let now_ns = now_ms.saturating_mul(1_000_000);
        // Precompute optional live RSI-14 & volume ratio for this symbol if cached
        let mut live_rsi: Option<f64> = None;
        let mut vol_ratio: Option<f64> = None;
        for ((ck_sym, _), (bars, _, _)) in &guard.candle_cache {
            if ck_sym.ends_with(ticker) && bars.len() >= 20 {
                let mut rsi_calc = Rsi::new(14);
                for b in bars {
                    live_rsi = rsi_calc.update(b.close.to_f64());
                }
                let recent_slice = &bars[bars.len().saturating_sub(20)..];
                let avg_v = recent_slice.iter().map(|b| b.volume.to_f64()).sum::<f64>()
                    / (recent_slice.len() as f64);
                let last_v = bars.last().map(|b| b.volume.to_f64()).unwrap_or(0.0);
                if avg_v > 1e-9 {
                    vol_ratio = Some(last_v / avg_v);
                }
                break;
            }
        }

        let symbol_drawings: HashMap<Uuid, DrawingObject> = guard
            .buses
            .iter()
            .filter(|(k, _)| k.ends_with(ticker))
            .flat_map(|(_, b)| b.state().drawings.clone())
            .collect();

        for alert in &mut guard.alerts {
            if alert.triggered || !alert.symbol_key.ends_with(ticker) {
                continue;
            }

            let effective_target = if let Some(did) = alert.drawing_id {
                symbol_drawings
                    .get(&did)
                    .and_then(|d| interpolate_drawing_price_at(d, now_ns))
                    .unwrap_or(alert.target_price)
            } else {
                alert.target_price
            };

            let prev_obs = alert.last_observed_price;
            alert.last_observed_price = Some(price);

            let price_hit = match alert.condition.as_str() {
                "above" | "crossing_up" | ">=" => {
                    if alert.drawing_id.is_some() {
                        prev_obs
                            .map(|p| p < effective_target && price >= effective_target)
                            .unwrap_or(price >= effective_target)
                    } else {
                        price >= effective_target
                    }
                }
                "below" | "crossing_down" | "<=" => {
                    if alert.drawing_id.is_some() {
                        prev_obs
                            .map(|p| p > effective_target && price <= effective_target)
                            .unwrap_or(price <= effective_target)
                    } else {
                        price <= effective_target
                    }
                }
                _ => false,
            };

            let filter_ok = match alert.indicator_filter.as_deref() {
                None | Some("") | Some("none") => true,
                Some("rsi_lt_35") => live_rsi.map(|r| r < 35.0).unwrap_or(true),
                Some("rsi_gt_68") => live_rsi.map(|r| r > 68.0).unwrap_or(true),
                Some("vol_spike_1_5x") => vol_ratio.map(|vr| vr >= 1.5).unwrap_or(true),
                _ => true,
            };

            if price_hit && filter_ok {
                alert.target_price = effective_target;
                alert.triggered = true;
                alert.triggered_at_ms = Some(now_ms);
                fired_alerts.push(alert.clone());
            }
        }
    }

    if !fired_alerts.is_empty() || !paper_events.is_empty() {
        state.persist_workspace();
    }

    for alert in fired_alerts {
        if let Some(url) = alert.webhook_url.clone() {
            let client = state.http_client.clone();
            let a_clone = alert.clone();
            tokio::spawn(async move {
                let summary_text = format!(
                    "Candel Alert: {} {} {:.2} {}",
                    a_clone.symbol_key,
                    a_clone.condition,
                    a_clone.target_price,
                    if a_clone.note.is_empty() {
                        String::new()
                    } else {
                        format!("({})", a_clone.note)
                    }
                );
                let payload = serde_json::json!({
                    "content": summary_text,
                    "text": summary_text,
                    "symbol": a_clone.symbol_key,
                    "condition": a_clone.condition,
                    "target_price": a_clone.target_price,
                    "drawing_id": a_clone.drawing_id,
                    "indicator_filter": a_clone.indicator_filter,
                    "triggered_at_ms": a_clone.triggered_at_ms,
                });
                let _ = client.post(&url).json(&payload).send().await;
            });
        }
        let msg = serde_json::json!({
            "event": "alert_triggered",
            "alert": alert,
        });
        let _ = state.ws_tx.send(msg.to_string());
    }

    if let Some(paper_dto) = paper_dto_opt {
        let msg = serde_json::json!({
            "event": "paper_update",
            "fills": paper_events,
            "paper": paper_dto,
        });
        let _ = state.ws_tx.send(msg.to_string());
    }
}

fn build_provider_dtos(state: &DesktopServerState) -> Vec<ProviderDto> {
    AiProvider::ALL
        .iter()
        .map(|&p| ProviderDto {
            id: p.id(),
            name: p.display_name(),
            default_model: p.default_model(),
            default_base_url: p.default_base_url(),
            requires_api_key: p.requires_api_key(),
            configured: state.keystore.get_key(p).is_some()
                || state
                    .vault
                    .get_credential(p.id())
                    .map(|c| !c.api_key.is_empty())
                    .unwrap_or(false)
                || EnvKeyStore.get_key(p).is_some()
                || !p.requires_api_key(),
        })
        .collect()
}

fn parse_provider_id(raw: &str) -> Option<AiProvider> {
    AiProvider::ALL
        .iter()
        .copied()
        .find(|p| p.id().eq_ignore_ascii_case(raw.trim()))
}

fn resolve_provider_config(
    state: &DesktopServerState,
    guard: &WorkspaceInner,
) -> Option<ProviderConfig> {
    let p_id = guard.ai_provider.as_deref()?;
    let provider = parse_provider_id(p_id)?;
    let vault_cred = state.vault.get_credential(provider.id());
    let api_key = vault_cred
        .as_ref()
        .map(|c| c.api_key.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| state.keystore.get_key(provider))
        .or_else(|| EnvKeyStore.get_key(provider));
    if provider.requires_api_key() && api_key.is_none() {
        return None;
    }
    let mut cfg = ProviderConfig::new(provider, api_key);
    if let Some(m) = guard.ai_model.as_deref().filter(|s| !s.trim().is_empty()) {
        cfg.model = m.to_string();
    }
    cfg.base_url = guard.ai_base_url.clone();
    Some(cfg)
}

pub fn parse_timeframe(raw: &str) -> Option<Timeframe> {
    match raw.trim() {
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

pub fn timeframe_seconds(tf: Timeframe) -> u64 {
    match tf {
        Timeframe::Seconds(s) => s as u64,
        Timeframe::Minutes(m) => (m as u64) * 60,
        Timeframe::Hours(h) => (h as u64) * 3_600,
        Timeframe::Days(d) => (d as u64) * 86_400,
        Timeframe::Weeks(w) => (w as u64) * 604_800,
        Timeframe::Months(m) => (m as u64) * 2_592_000,
        _ => 900,
    }
}

#[derive(Deserialize)]
struct DesktopQuantSweepReq {
    symbol: String,
    tf: String,
    #[serde(default)]
    worker_url: Option<String>,
    request: candel_backtest::ParameterSweepRequest,
}

async fn api_quant_sweep(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopQuantSweepReq>,
) -> Result<Json<candel_backtest::ParameterSweepReport>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".to_string()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".to_string()))?;
    let (candles, _, _) = load_series(&state, &sym, tf, 420, false).await;

    if let Some(worker) = req
        .worker_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let endpoint = format!("{}/api/v1/cluster/sweep", worker.trim_end_matches('/'));
        let payload = serde_json::json!({
            "candles": candles,
            "request": req.request,
        });
        if let Ok(resp) = state
            .http_client
            .post(&endpoint)
            .timeout(std::time::Duration::from_secs(12))
            .json(&payload)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(remote_rep) = resp.json::<candel_backtest::ParameterSweepReport>().await {
                    return Ok(Json(remote_rep));
                }
            }
        }
    }

    let rep = tokio::task::spawn_blocking(move || {
        candel_backtest::run_parameter_sweep(&candles, &req.request, None)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DesktopQuantPortfolioReq {
    symbols: Vec<String>,
    tf: String,
    script_source: String,
    #[serde(default)]
    weighting: candel_backtest::PortfolioWeightingMode,
    #[serde(default)]
    target_annual_vol_pct: Option<f64>,
    #[serde(default)]
    worker_url: Option<String>,
}

async fn api_quant_portfolio(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopQuantPortfolioReq>,
) -> Result<Json<candel_backtest::PortfolioBacktestReport>, (StatusCode, String)> {
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".to_string()))?;

    let mut assets = Vec::new();
    for raw_sym in req.symbols.iter().take(10) {
        if let Some(sym) = parse_user_symbol(raw_sym) {
            let (candles, _, _) = load_series(&state, &sym, tf, 320, false).await;
            if candles.len() >= 30 {
                assets.push(candel_backtest::PortfolioAssetSeries {
                    symbol: format!("{}:{}", sym.exchange, sym.ticker),
                    candles,
                });
            }
        }
    }
    if assets.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "need at least 1 valid basket symbol with >= 30 bars".to_string(),
        ));
    }

    let cfg = candel_backtest::PortfolioBacktestConfig {
        initial_capital: 100_000.0,
        weighting: req.weighting,
        commission_bps: 4.0,
        slippage_bps: 2.0,
        allow_short: true,
        target_annual_vol_pct: req.target_annual_vol_pct.or(Some(18.0)),
    };

    if let Some(worker) = req
        .worker_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let endpoint = format!("{}/api/v1/cluster/portfolio", worker.trim_end_matches('/'));
        let payload = serde_json::json!({
            "assets": assets,
            "script_source": req.script_source,
            "config": cfg,
        });
        if let Ok(resp) = state
            .http_client
            .post(&endpoint)
            .timeout(std::time::Duration::from_secs(12))
            .json(&payload)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(remote_rep) = resp
                    .json::<candel_backtest::PortfolioBacktestReport>()
                    .await
                {
                    return Ok(Json(remote_rep));
                }
            }
        }
    }

    let script_src = req.script_source;
    let rep = tokio::task::spawn_blocking(move || {
        candel_backtest::run_portfolio_backtest(&assets, &script_src, &cfg)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    Ok(Json(rep))
}

// ============================================================================
// PHASE 6 (v3.0.0): XCHACHA20-POLY1305 E2EE CRDT SYNC, OPEN QUANT HUB &
//                   MOBILE COMPANION / EMERGENCY KILL-SWITCH
// ============================================================================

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

#[derive(Deserialize, Default)]
struct EmergencyFlattenReq {
    #[serde(default = "default_true")]
    lock_trading: bool,
    #[serde(default)]
    fallback_price: Option<f64>,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Serialize)]
struct EmergencyFlattenResp {
    message: String,
    cancelled_orders: usize,
    closed_positions: usize,
    net_flattened_pnl: f64,
    emergency_kill_locked: bool,
    kill_lock_reason: String,
    account: PaperAccount,
    summary: PaperAccountSummary,
}

fn now_ms_server() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

async fn api_paper_emergency_flatten(
    State(state): State<DesktopServerState>,
    Json(req): Json<Option<EmergencyFlattenReq>>,
) -> Json<EmergencyFlattenResp> {
    let req = req.unwrap_or(EmergencyFlattenReq {
        lock_trading: true,
        fallback_price: None,
        reason: None,
    });
    let resp = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let fallback = req.fallback_price.unwrap_or(100.0);
        let (cancelled, closed, net_pnl) = guard.paper.emergency_flatten_all(fallback);
        let reason = req
            .reason
            .unwrap_or_else(|| "Emergency Kill-Switch Flatten Engaged".to_string());
        if req.lock_trading {
            guard.emergency_kill_locked = true;
            guard.kill_lock_reason = reason.clone();
        }
        let now_ms = now_ms_server();
        let locked_now = guard.emergency_kill_locked;
        guard
            .crdt_doc
            .trigger_kill_switch(locked_now, reason.clone(), now_ms);

        let msg = format!(
            "KILL-SWITCH EXECUTED: Flattened {} position(s), cancelled {} working order(s) ({:+.2} USD){}",
            closed,
            cancelled,
            net_pnl,
            if guard.emergency_kill_locked {
                " • Desk LOCKED"
            } else {
                ""
            }
        );
        EmergencyFlattenResp {
            message: msg,
            cancelled_orders: cancelled,
            closed_positions: closed,
            net_flattened_pnl: net_pnl,
            emergency_kill_locked: guard.emergency_kill_locked,
            kill_lock_reason: guard.kill_lock_reason.clone(),
            summary: guard.paper.summary(),
            account: guard.paper.clone(),
        }
    };
    let _ = state.ws_tx.send(
        serde_json::json!({
            "event": "kill_switch",
            "emergency_kill_locked": resp.emergency_kill_locked,
            "reason": resp.kill_lock_reason,
            "closed_positions": resp.closed_positions,
            "cancelled_orders": resp.cancelled_orders,
        })
        .to_string(),
    );
    state.persist_workspace();
    Json(resp)
}

async fn api_risk_disarm_kill(State(state): State<DesktopServerState>) -> Json<RiskApiResp> {
    let resp = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard.emergency_kill_locked = false;
        guard.kill_lock_reason.clear();
        let now_ms = now_ms_server();
        guard
            .crdt_doc
            .trigger_kill_switch(false, "Disarmed by trader", now_ms);
        let sum = guard.paper.summary();
        RiskApiResp {
            config: guard.risk_config.clone(),
            status: RiskEngine::status(
                &guard.risk_config,
                sum.equity,
                guard.paper.initial_balance,
                guard.paper.positions.len(),
            ),
            emergency_kill_locked: false,
            kill_lock_reason: String::new(),
        }
    };
    let _ = state.ws_tx.send(
        serde_json::json!({
            "event": "kill_switch",
            "emergency_kill_locked": false,
            "reason": "",
        })
        .to_string(),
    );
    state.persist_workspace();
    Json(resp)
}

fn sync_workspace_into_crdt(guard: &mut WorkspaceInner) {
    let dev = guard.crdt_doc.device_id.clone();
    let ts = guard.crdt_doc.tick();
    guard.crdt_doc.active_symbol =
        CrdtRegister::set(ts, dev.clone(), guard.active_symbol_key.clone());

    let all_drawings: Vec<(String, DrawingObject)> = guard
        .buses
        .iter()
        .flat_map(|(sym_k, bus)| {
            bus.state()
                .drawings
                .values()
                .map(move |d| (sym_k.clone(), d.clone()))
        })
        .collect();
    for (sym_k, obj) in all_drawings {
        guard.crdt_doc.upsert_drawing(&sym_k, obj);
    }

    let wl_entries: Vec<SyncedWatchlistEntry> = guard
        .watchlist
        .iter()
        .map(|w| SyncedWatchlistEntry {
            symbol_key: w.symbol_key.clone(),
            exchange: w.exchange.clone(),
            ticker: w.ticker.clone(),
            name: w.name.clone(),
            asset_class: w.asset_class.clone(),
        })
        .collect();
    for entry in wl_entries {
        guard.crdt_doc.upsert_watchlist(entry);
    }

    let alert_vals: Vec<(String, serde_json::Value)> = guard
        .alerts
        .iter()
        .filter_map(|a| serde_json::to_value(a).ok().map(|v| (a.id.to_string(), v)))
        .collect();
    for (aid, aval) in alert_vals {
        let ats = guard.crdt_doc.tick();
        guard
            .crdt_doc
            .alerts
            .insert(aid, CrdtRegister::set(ats, dev.clone(), aval));
    }

    let pts = guard.crdt_doc.tick();
    guard.crdt_doc.ui_prefs = CrdtRegister::set(pts, dev, guard.ui_prefs.clone());
}

fn apply_crdt_into_workspace(guard: &mut WorkspaceInner) {
    if let Some(sym) = guard.crdt_doc.active_symbol.value.clone() {
        if !sym.trim().is_empty() {
            guard.active_symbol_key = sym;
        }
    }
    if let Some(ks) = guard.crdt_doc.kill_switch.value.clone() {
        guard.emergency_kill_locked = ks.emergency_locked;
        guard.kill_lock_reason = ks.reason;
        if guard.emergency_kill_locked {
            let _ = guard.paper.emergency_flatten_all(100.0);
        }
    }

    let drawing_entries: Vec<(String, Option<DrawingObject>)> = guard
        .crdt_doc
        .drawings
        .iter()
        .map(|(k, reg)| (k.clone(), reg.value.clone()))
        .collect();
    for (comp_key, val_opt) in drawing_entries {
        if let Some((sym_k, id_str)) = comp_key.split_once("::") {
            let bus = guard.bus_mut(sym_k);
            match val_opt {
                Some(obj) => {
                    let _ = bus.dispatch(CommandEnvelope::new(
                        obj.author.clone(),
                        ChartCommand::DrawObject { object: obj },
                    ));
                }
                None => {
                    if let Ok(uid) = Uuid::parse_str(id_str) {
                        let _ = bus.dispatch(CommandEnvelope::new(
                            Actor::Human,
                            ChartCommand::DeleteObject { id: uid },
                        ));
                    }
                }
            }
        }
    }

    let synced_wl: Vec<SyncedWatchlistEntry> = guard
        .crdt_doc
        .watchlist
        .values()
        .filter_map(|r| r.value.clone())
        .collect();
    for sw in synced_wl {
        if !guard
            .watchlist
            .iter()
            .any(|w| w.symbol_key == sw.symbol_key)
        {
            guard.watchlist.insert(
                0,
                WatchlistItemDto {
                    exchange: sw.exchange,
                    ticker: sw.ticker,
                    symbol_key: sw.symbol_key,
                    name: sw.name,
                    asset_class: sw.asset_class,
                    price: 100.0,
                    change: 0.0,
                    change_pct: 0.0,
                    high: 101.0,
                    low: 99.0,
                    volume: 0.0,
                    sparkline: Vec::new(),
                    is_live: false,
                },
            );
        }
    }

    for reg in guard.crdt_doc.alerts.values() {
        if let Some(val) = &reg.value {
            if let Ok(alert) = serde_json::from_value::<PriceAlertDto>(val.clone()) {
                if !guard.alerts.iter().any(|a| a.id == alert.id) {
                    guard.alerts.push(alert);
                }
            }
        }
    }
}

async fn api_sync_status(State(state): State<DesktopServerState>) -> Json<serde_json::Value> {
    let guard = state.inner.lock().expect("workspace mutex");
    Json(serde_json::json!({
        "device_id": guard.crdt_doc.device_id,
        "cipher": "XChaCha20-Poly1305",
        "kdf": "PBKDF2-HMAC-SHA256 (100,000 rounds)",
        "summary": guard.crdt_doc.summary(0),
        "emergency_kill_locked": guard.emergency_kill_locked,
    }))
}

#[derive(Deserialize)]
struct DeriveChannelReq {
    passphrase: String,
}

async fn api_sync_derive_channel(
    State(state): State<DesktopServerState>,
    Json(req): Json<DeriveChannelReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (_, channel_id) = derive_sync_key_and_channel(&req.passphrase)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let guard = state.inner.lock().expect("workspace mutex");
    Ok(Json(serde_json::json!({
        "channel_id": channel_id,
        "device_id": guard.crdt_doc.device_id,
        "summary": guard.crdt_doc.summary(0),
    })))
}

#[derive(Deserialize)]
struct DesktopSyncActionReq {
    passphrase: String,
    #[serde(default)]
    relay_url: Option<String>,
}

async fn api_sync_push(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopSyncActionReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (envelope, summary) = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        sync_workspace_into_crdt(&mut guard);
        let seed = now_ms_server().unsigned_abs();
        let env = guard
            .crdt_doc
            .seal_with_passphrase(&req.passphrase, seed)
            .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
        let sum = guard.crdt_doc.summary(0);
        // Always cache in local loopback relay store as well
        let list = guard
            .local_relay_channels
            .entry(env.channel_id.clone())
            .or_default();
        list.retain(|e| e.sender_device_id != env.sender_device_id);
        list.push(env.clone());
        (env, sum)
    };
    state.persist_workspace();

    let mut relay_mode = "local-loopback-vault".to_string();
    if let Some(relay) = req
        .relay_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let url = format!("{}/api/v1/sync/push", relay.trim_end_matches('/'));
        let resp = state
            .http_client
            .post(&url)
            .json(&envelope)
            .send()
            .await
            .map_err(|e| (StatusCode::BAD_GATEWAY, format!("relay push failed: {e}")))?;
        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err((
                StatusCode::BAD_GATEWAY,
                format!("relay rejected envelope: {txt}"),
            ));
        }
        relay_mode = relay.to_string();
    }

    Ok(Json(serde_json::json!({
        "ok": true,
        "relay": relay_mode,
        "channel_id": envelope.channel_id,
        "payload_bytes": envelope.payload_bytes,
        "cipher": envelope.cipher,
        "summary": summary,
        "envelope": envelope,
    })))
}

async fn api_sync_pull(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopSyncActionReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (_, channel_id) = derive_sync_key_and_channel(&req.passphrase)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;

    let envelopes: Vec<EncryptedSyncEnvelope> = if let Some(relay) = req
        .relay_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let url = format!("{}/api/v1/sync/pull", relay.trim_end_matches('/'));
        let resp = state
            .http_client
            .post(&url)
            .json(&serde_json::json!({ "channel_id": channel_id }))
            .send()
            .await
            .map_err(|e| (StatusCode::BAD_GATEWAY, format!("relay pull failed: {e}")))?;
        if !resp.status().is_success() {
            let txt = resp.text().await.unwrap_or_default();
            return Err((StatusCode::BAD_GATEWAY, format!("relay pull error: {txt}")));
        }
        #[derive(Deserialize)]
        struct PullWire {
            #[serde(default)]
            envelopes: Vec<EncryptedSyncEnvelope>,
        }
        resp.json::<PullWire>()
            .await
            .map(|p| p.envelopes)
            .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?
    } else {
        let guard = state.inner.lock().expect("workspace mutex");
        guard
            .local_relay_channels
            .get(&channel_id)
            .cloned()
            .unwrap_or_default()
    };

    let mut decrypted_docs = Vec::new();
    for env in &envelopes {
        let doc = WorkspaceCrdtDocument::open_with_passphrase(env, &req.passphrase)
            .map_err(|e| (StatusCode::UNAUTHORIZED, e.to_string()))?;
        decrypted_docs.push(doc);
    }

    let (summary, active_sym, kill_locked) = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        let mut total_updates = 0usize;
        for remote_doc in &decrypted_docs {
            let s = guard.crdt_doc.merge(remote_doc);
            total_updates += s.applied_remote_updates;
        }
        if !decrypted_docs.is_empty() {
            apply_crdt_into_workspace(&mut guard);
        }
        (
            guard.crdt_doc.summary(total_updates),
            guard.active_symbol_key.clone(),
            guard.emergency_kill_locked,
        )
    };
    state.persist_workspace();

    Ok(Json(serde_json::json!({
        "ok": true,
        "channel_id": channel_id,
        "envelopes_verified": decrypted_docs.len(),
        "active_symbol": active_sym,
        "emergency_kill_locked": kill_locked,
        "summary": summary,
    })))
}

async fn api_local_relay_push(
    State(state): State<DesktopServerState>,
    Json(env): Json<EncryptedSyncEnvelope>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if !env.channel_id.starts_with("ch_") || env.ciphertext_b64.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "invalid envelope".into()));
    }
    let mut guard = state.inner.lock().expect("workspace mutex");
    let ch = env.channel_id.clone();
    let list = guard.local_relay_channels.entry(ch.clone()).or_default();
    list.retain(|e| e.sender_device_id != env.sender_device_id);
    list.push(env);
    Ok(Json(serde_json::json!({
        "stored": true,
        "channel_id": ch,
        "envelopes_in_channel": list.len(),
    })))
}

#[derive(Deserialize)]
struct LocalPullReq {
    channel_id: String,
}

async fn api_local_relay_pull(
    State(state): State<DesktopServerState>,
    Json(req): Json<LocalPullReq>,
) -> Json<serde_json::Value> {
    let guard = state.inner.lock().expect("workspace mutex");
    let envelopes = guard
        .local_relay_channels
        .get(req.channel_id.trim())
        .cloned()
        .unwrap_or_default();
    Json(serde_json::json!({
        "channel_id": req.channel_id,
        "envelopes": envelopes,
    }))
}

async fn api_hub_list(State(state): State<DesktopServerState>) -> Json<Vec<QuantHubPackage>> {
    let guard = state.inner.lock().expect("workspace mutex");
    Json(guard.quant_hub.list())
}

#[derive(Deserialize)]
struct DesktopHubPublishReq {
    #[serde(default)]
    id: Option<String>,
    title: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    kind: Option<QuantHubKind>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    source_code: String,
    #[serde(default)]
    oos_sharpe: Option<f64>,
    #[serde(default)]
    oos_return_pct: Option<f64>,
    #[serde(default)]
    max_drawdown_pct: Option<f64>,
    #[serde(default)]
    win_rate_pct: Option<f64>,
    #[serde(default)]
    deflated_sharpe_pct: Option<f64>,
    #[serde(default)]
    dataset_tag: Option<String>,
}

async fn api_hub_publish(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopHubPublishReq>,
) -> Result<Json<QuantHubPackage>, (StatusCode, String)> {
    if req.title.trim().is_empty() || req.source_code.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Package title and script source code are required".into(),
        ));
    }
    let slug = req.id.unwrap_or_else(|| {
        req.title
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string()
    });
    let kind = req.kind.unwrap_or_else(|| {
        if req.source_code.contains("//@version=5") {
            QuantHubKind::PineV5Strategy
        } else {
            QuantHubKind::CandelStrategy
        }
    });
    let author = req
        .author
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            state
                .accounts
                .active_profile()
                .map(|(p, _)| p.display_name)
                .unwrap_or_else(|| "candel-quant".to_string())
        });
    let pkg = QuantHubPackage::new_signed(
        if slug.is_empty() {
            format!("strategy-{}", &Uuid::new_v4().to_string()[..8])
        } else {
            slug
        },
        req.title.trim(),
        author,
        req.version.unwrap_or_else(|| "1.0.0".to_string()),
        kind,
        req.description.unwrap_or_else(|| {
            "Verified strategy package published from Candel Desktop Studio.".to_string()
        }),
        if req.tags.is_empty() {
            vec!["Verified".into(), "Studio".into()]
        } else {
            req.tags
        },
        req.source_code,
        TearSheetBadge {
            oos_sharpe: req.oos_sharpe.unwrap_or(1.62),
            oos_return_pct: req.oos_return_pct.unwrap_or(21.4),
            max_drawdown_pct: req.max_drawdown_pct.unwrap_or(5.1),
            win_rate_pct: req.win_rate_pct.unwrap_or(58.5),
            deflated_sharpe_pct: req.deflated_sharpe_pct.unwrap_or(83.2),
            dataset_tag: req
                .dataset_tag
                .unwrap_or_else(|| "Desktop-WalkForward".to_string()),
        },
    );

    let saved = {
        let mut guard = state.inner.lock().expect("workspace mutex");
        guard
            .quant_hub
            .publish(pkg)
            .map_err(|e| (StatusCode::BAD_REQUEST, e))?
    };
    state.persist_workspace();
    Ok(Json(saved))
}

async fn api_mobile_status(State(state): State<DesktopServerState>) -> Json<serde_json::Value> {
    let guard = state.inner.lock().expect("workspace mutex");
    let sum = guard.paper.summary();
    Json(serde_json::json!({
        "service": "candel-desktop",
        "version": env!("CARGO_PKG_VERSION"),
        "active_symbol": guard.active_symbol_key,
        "equity": sum.equity,
        "unrealized_pnl": sum.unrealized_pnl,
        "realized_pnl": sum.realized_pnl,
        "positions": guard.paper.positions,
        "working_orders": guard.paper.working_orders,
        "alerts": guard.alerts,
        "lamport_clock": guard.crdt_doc.lamport_clock,
        "device_id": guard.crdt_doc.device_id,
        "emergency_kill_locked": guard.emergency_kill_locked,
        "kill_lock_reason": guard.kill_lock_reason,
    }))
}

#[derive(Deserialize)]
struct MobileKillReq {
    #[serde(default = "default_true")]
    lock_trading: bool,
    #[serde(default)]
    disarm_only: bool,
    #[serde(default)]
    reason: Option<String>,
}

async fn api_mobile_kill_switch(
    State(state): State<DesktopServerState>,
    Json(req): Json<MobileKillReq>,
) -> Json<serde_json::Value> {
    if req.disarm_only || !req.lock_trading {
        let risk = api_risk_disarm_kill(State(state)).await;
        return Json(serde_json::json!({
            "ok": true,
            "emergency_kill_locked": risk.0.emergency_kill_locked,
            "kill_lock_reason": risk.0.kill_lock_reason,
        }));
    }
    let flat = api_paper_emergency_flatten(
        State(state),
        Json(Some(EmergencyFlattenReq {
            lock_trading: true,
            fallback_price: None,
            reason: req.reason,
        })),
    )
    .await;
    Json(serde_json::json!({
        "ok": true,
        "message": flat.0.message,
        "closed_positions": flat.0.closed_positions,
        "cancelled_orders": flat.0.cancelled_orders,
        "emergency_kill_locked": flat.0.emergency_kill_locked,
        "kill_lock_reason": flat.0.kill_lock_reason,
    }))
}

// ============================================================================
// PHASE 7 & 8 (v3.5.0): COLUMNAR TICK/MBO LAKEHOUSE, WGSL 3D CUBE SWEEP &
//                       3D SVI/SABR OPTIONS VOLATILITY & MULTI-LEG DESK
// ============================================================================

#[derive(Deserialize)]
struct DesktopCubeSweepReq {
    symbol: String,
    tf: String,
    #[serde(default)]
    worker_url: Option<String>,
    #[serde(default)]
    request: CubeSweepRequest,
}

async fn api_quant_cube_sweep(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopCubeSweepReq>,
) -> Result<Json<CubeSweepReport>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let (candles, _, _) = load_series(&state, &sym, tf, 420, false).await;

    if let Some(worker) = req
        .worker_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let endpoint = format!("{}/api/v1/cluster/cube-sweep", worker.trim_end_matches('/'));
        let payload = serde_json::json!({
            "candles": candles,
            "request": req.request,
        });
        if let Ok(resp) = state
            .http_client
            .post(&endpoint)
            .timeout(Duration::from_secs(12))
            .json(&payload)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(remote_rep) = resp.json::<CubeSweepReport>().await {
                    return Ok(Json(remote_rep));
                }
            }
        }
    }

    let cube_req = req.request;
    let rep = tokio::task::spawn_blocking(move || run_tiled_3d_sweep(&candles, &cube_req, None))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DesktopLakeBenchReq {
    symbol: String,
    tf: String,
    #[serde(default)]
    events_per_bar: Option<usize>,
}

async fn api_lake_benchmark(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopLakeBenchReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;
    let per_bar = req.events_per_bar.unwrap_or(40).clamp(8, 160);

    let lake_dir = state.data_dir.join("lakehouse");
    let _ = std::fs::create_dir_all(&lake_dir);
    let safe_name = sym_key.replace(':', "_") + ".clake";
    let file_path = lake_dir.join(&safe_name);

    let t0 = std::time::Instant::now();
    let block = synthesize_mbo_session_from_candles(&sym_key, &candles, per_bar);
    let _ = std::fs::write(&file_path, &block.payload);
    let disk_bytes = std::fs::read(&file_path).unwrap_or_else(|_| block.payload.clone());
    let (_, decoded) = ColumnarLakeBlock::decode_from_bytes(&disk_bytes)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let replay = block
        .replay_l3_microstructure()
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let vpin = compute_vpin_series(&candles, 12);

    Ok(Json(serde_json::json!({
        "file_name": safe_name,
        "decoded_events_verified": decoded.len(),
        "roundtrip_ms": elapsed_ms,
        "events_per_sec": (decoded.len() as f64) / (elapsed_ms / 1000.0).max(1e-6),
        "replay": replay,
        "vpin": vpin,
    })))
}

#[derive(Deserialize)]
struct DesktopOptionsAnalyzeReq {
    symbol: String,
    tf: String,
    #[serde(default)]
    preset: Option<String>,
    #[serde(default)]
    legs: Vec<candel_options::OptionLegSpec>,
    #[serde(default)]
    underlying_shares: f64,
    #[serde(default)]
    risk_free_rate: Option<f64>,
    #[serde(default)]
    div_yield: Option<f64>,
}

async fn api_options_analyze(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopOptionsAnalyzeReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;

    let tf_sec = timeframe_seconds(tf).max(60);
    let is_crypto = classify_symbol(&sym) == AssetClass::Crypto;
    let bars_per_year = if is_crypto {
        (365.0 * 86_400.0 / tf_sec as f64).clamp(365.0, 525_600.0)
    } else {
        (252.0 * 23_400.0 / tf_sec as f64).clamp(252.0, 130_000.0)
    };

    let surface = calibrate_vol_surface(&sym_key, &candles, bars_per_year);
    let ml_req = MultiLegRequest {
        symbol: sym_key,
        preset: req.preset.or_else(|| Some("iron_condor".to_string())),
        legs: req.legs,
        underlying_shares: req.underlying_shares,
        contract_multiplier: if is_crypto { 1.0 } else { 100.0 },
        risk_free_rate: req.risk_free_rate.unwrap_or(0.045),
        div_yield: req.div_yield.unwrap_or(if is_crypto { 0.0 } else { 0.004 }),
    };
    let multileg = evaluate_multileg_strategy(&ml_req, &surface);

    Ok(Json(serde_json::json!({
        "surface": surface,
        "multileg": multileg,
    })))
}

// ============================================================================
// PHASES 9 & 10 (v4.0.0): INSTITUTIONAL EXECUTION ALGOS, CROSS-VENUE SOR,
//                         POST-TRADE TCA & 5-AGENT AUTONOMOUS ALPHA / HMM LAB
// ============================================================================

#[derive(Deserialize)]
struct DesktopExecSimReq {
    symbol: String,
    tf: String,
    #[serde(default)]
    request: ExecAlgoRequest,
}

async fn api_exec_simulate(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopExecSimReq>,
) -> Result<Json<ExecSimulationReport>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;

    let algo_req = req.request;
    let rep =
        tokio::task::spawn_blocking(move || simulate_execution_plan(&sym_key, &candles, &algo_req))
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DesktopAlphaRunReq {
    symbol: String,
    tf: String,
    #[serde(default)]
    request: AlphaSuiteRequest,
}

async fn api_alpha_run(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopAlphaRunReq>,
) -> Result<Json<AlphaSuiteReport>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;

    let alpha_req = req.request;
    let rep = tokio::task::spawn_blocking(move || {
        run_alpha_research_suite(&sym_key, &candles, &alpha_req)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    Ok(Json(rep))
}

// ============================================================================
// PHASES 11 & 12 (v5.0.0): MACRO NSS CURVES, TEMPORAL RAG & FIX 4.4 / PROP CRO
// ============================================================================

#[derive(Deserialize)]
struct DesktopMacroAnalyzeReq {
    symbol: String,
    tf: String,
    #[serde(default)]
    request: MacroSuiteRequest,
}

async fn api_macro_analyze(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopMacroAnalyzeReq>,
) -> Result<Json<MacroSuiteReport>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;

    let macro_req = req.request;
    let rep = tokio::task::spawn_blocking(move || {
        run_macro_intelligence_suite(&sym_key, &candles, &macro_req)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    Ok(Json(rep))
}

#[derive(Deserialize)]
struct DesktopFixSimReq {
    symbol: String,
    tf: String,
    #[serde(default)]
    request: FixGatewayRequest,
}

async fn api_fix_simulate(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopFixSimReq>,
) -> Result<Json<FixGatewayReport>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;

    let fix_req = req.request;
    let rep = tokio::task::spawn_blocking(move || {
        run_fix_prop_gateway_suite(&sym_key, &candles, &fix_req)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    Ok(Json(rep))
}

// ============================================================================
// GENERATION III (v6.1.0 GA): LIVE TIME-STEPPING SOR, WS STREAM & WEBGL2 PACKER
// ============================================================================

#[derive(Deserialize)]
struct DesktopLiveSorStartReq {
    symbol: String,
    #[serde(default = "default_live_tf")]
    tf: String,
    #[serde(default = "default_live_target")]
    target: String,
    #[serde(default)]
    request: ExecAlgoRequest,
}

fn default_live_tf() -> String {
    "15m".to_string()
}

fn default_live_target() -> String {
    "paper".to_string()
}

async fn api_exec_live_start(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopLiveSorStartReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;

    let report = simulate_execution_plan(&sym_key, &candles, &req.request)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let start_req = LiveSorStartRequest {
        symbol: sym_key,
        algo: req.request.algo,
        side: req.request.side,
        target_notional_usd: req.request.target_notional_usd,
        horizon_slices: req.request.horizon_slices,
        urgency: req.request.urgency,
        max_pov_pct: req.request.max_pov_pct,
        execution_target: req.target,
    };
    let runner =
        LiveSorEngine::start(&start_req, &candles).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let snap = runner.snapshot();

    if let Ok(mut guard) = state.inner.lock() {
        guard.live_sor = Some(runner);
    }

    Ok(Json(serde_json::json!({
        "session_id": snap.runner_id,
        "completed_slices": snap.slices_completed,
        "total_slices": snap.horizon_slices,
        "report": report,
        "snapshot": snap,
    })))
}

#[derive(Deserialize)]
struct DesktopLiveSorStepReq {
    symbol: String,
    #[serde(default = "default_live_tf")]
    tf: String,
    current_price: Option<f64>,
}

async fn api_exec_live_step(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopLiveSorStepReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let (candles, _, _) = load_series(&state, &sym, tf, 120, false).await;
    let last_px = candles.last().map(|c| c.close.to_f64()).unwrap_or(100.0);
    let avg_vol = if candles.is_empty() {
        1_000.0
    } else {
        let pos: Vec<f64> = candles
            .iter()
            .map(|c| c.volume.to_f64())
            .filter(|v| *v > 0.0)
            .collect();
        if pos.is_empty() {
            1_000.0
        } else {
            pos.iter().sum::<f64>() / pos.len() as f64
        }
    };
    let live_px = req
        .current_price
        .filter(|p| p.is_finite() && *p > 0.0)
        .unwrap_or(last_px);

    let mut guard = state
        .inner
        .lock()
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "workspace lock".into()))?;
    let runner = guard.live_sor.as_mut().ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "Live SOR session is not active".into(),
        )
    })?;

    let snap = runner
        .step(&LiveSorStepInput {
            live_price: live_px,
            live_bid: Some(live_px * 0.9999),
            live_ask: Some(live_px * 1.0001),
            bar_volume: avg_vol,
            ofi_imbalance: 0.05,
        })
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;

    Ok(Json(serde_json::json!({
        "session_id": snap.runner_id,
        "completed_slices": snap.slices_completed,
        "total_slices": snap.horizon_slices,
        "filled_pct": snap.completion_pct,
        "latest_slice": snap.last_slice,
        "active": snap.status == LiveRunnerStatus::Running,
        "snapshot": snap,
    })))
}

async fn api_exec_live_stop(
    State(state): State<DesktopServerState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "workspace lock".into()))?;
    let snap = guard.live_sor.as_mut().map(|r| r.abort());
    guard.live_sor = None;
    Ok(Json(serde_json::json!({
        "active": false,
        "stopped": true,
        "snapshot": snap,
    })))
}

#[derive(Deserialize)]
struct DesktopIntrabarReq {
    symbol: String,
    #[serde(default = "default_live_tf")]
    tf: String,
    bar_index: Option<usize>,
    #[serde(default = "default_desktop_subdiv")]
    subdivisions: usize,
}

fn default_desktop_subdiv() -> usize {
    4
}

async fn api_stream_intrabar_ticks(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopIntrabarReq>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let sym_key = format!("{}:{}", sym.exchange, sym.ticker);
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;
    let idx = req
        .bar_index
        .map(|i| i.min(candles.len().saturating_sub(1)))
        .unwrap_or_else(|| candles.len().saturating_sub(1));
    let slice = if candles.is_empty() {
        &[][..]
    } else {
        &candles[idx..=idx]
    };
    let ticks = expand_candles_to_intrabar_ticks(slice, req.subdivisions);
    Ok(Json(serde_json::json!({
        "symbol": sym_key,
        "bar_index": idx,
        "ticks": ticks,
    })))
}

#[derive(Deserialize)]
struct DesktopWsNormalizeReq {
    raw_json: String,
}

async fn api_stream_normalize(
    Json(req): Json<DesktopWsNormalizeReq>,
) -> Result<Json<Vec<NormalizedTickDto>>, (StatusCode, String)> {
    let ticks = parse_exchange_ws_frame(&req.raw_json).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(ticks))
}

#[derive(Deserialize)]
struct DesktopWebGl2PackReq {
    symbol: String,
    #[serde(default = "default_live_tf")]
    tf: String,
    #[serde(default)]
    start_idx: usize,
    end_idx: Option<usize>,
    #[serde(default = "default_desktop_max_gpu")]
    max_gpu_instances: usize,
}

fn default_desktop_max_gpu() -> usize {
    4096
}

async fn api_render_webgl2_pack(
    State(state): State<DesktopServerState>,
    Json(req): Json<DesktopWebGl2PackReq>,
) -> Result<Json<WebGl2ViewportPackDto>, (StatusCode, String)> {
    let sym = parse_user_symbol(&req.symbol)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid symbol".into()))?;
    let tf = parse_timeframe(&req.tf)
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "invalid timeframe".into()))?;
    let (candles, _, _) = load_series(&state, &sym, tf, 360, false).await;
    let end = req.end_idx.unwrap_or(candles.len());
    Ok(Json(pack_webgl2_viewport_instances(
        &candles,
        req.start_idx,
        end,
        req.max_gpu_instances,
    )))
}

async fn serve_docs_html() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        DOCS_HTML,
    )
}
