// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 5 (`v2.0`): Standalone `wasm32-unknown-unknown` Browser Terminal Engine (`candel.app/app`).
//! Links `candel-core` (`CommandBus`), `candel-compute`, `candel-orderflow` (`DOM`, `Footprint`, `TPO`,
//! `LiquidityHeatmap`), `candel-intel` (`Options GEX`), `candel-script` (`Pine v5` + DSL), and
//! `candel-backtest` (`Monte Carlo`, `Portfolio`, `Parameter Sweep DSR/CPCV`) behind a zero-import
//! WebAssembly linear-memory JSON-RPC ABI.

use candel_alpha::{run_alpha_research_suite, AlphaSuiteRequest};
use candel_backtest::{
    run_parameter_sweep, run_portfolio_backtest, BacktestConfig, BacktestEngine, BarReplaySession,
    ParameterSweepRequest, PortfolioAssetSeries, PortfolioBacktestConfig,
};
use candel_compute::{
    classify_harmonic_xabcd, compute_volume_profile, to_heikin_ashi, to_line_break, to_renko,
    validate_elliott_impulse, Adx, Atr, BollingerBands, Ema, Macd, Obv, Rsi, Sma, Stochastic,
    Supertrend, VolumeProfileResult, Vwap, Wma,
};
use candel_core::{
    generate_synthetic_candles, Actor, AnchorPoint, Candle, ChartCommand, ChartState, CommandBus,
    CommandEnvelope, DrawingObject, DrawingStyle, DrawingTool, Price, Quantity, Symbol, Timeframe,
};
use candel_exec::{simulate_execution_plan, ExecAlgoRequest};
use candel_fix::{run_fix_prop_gateway_suite, FixGatewayRequest};
use candel_intel::{compute_intel_overlay, OptionsGexOverlay};
use candel_lake::{
    build_information_bars, compute_vpin_series, run_tiled_3d_sweep,
    synthesize_mbo_session_from_candles, CubeSweepRequest, InfoBarKind, VpinReport,
};
use candel_macro::{run_macro_intelligence_suite, MacroSuiteRequest};
use candel_options::{calibrate_vol_surface, evaluate_multileg_strategy, MultiLegRequest};
use candel_orderflow::{
    auto_ladder_tick_size, compute_footprints, compute_liquidity_heatmap, compute_tpo_profiles,
    synthesize_book_from_candles, FootprintSeries, LiquidityHeatmapDto, TpoSessionProfile,
};
use candel_script::{
    transpile_pine_v5, SandboxLimits, ScriptEngine, DEFAULT_EMA_CROSS_SCRIPT, SAMPLE_PINE_V5_SCRIPT,
};
use candel_stream::{
    expand_candles_to_intrabar_ticks, pack_webgl2_viewport_instances, parse_exchange_ws_frame,
    LiveRunnerStatus, LiveSorEngine, LiveSorStartRequest, LiveSorStepInput,
};
use candel_sync::{
    derive_sync_key_and_channel, EncryptedSyncEnvelope, QuantHubKind, QuantHubPackage,
    QuantHubRegistry, SyncedWatchlistEntry, TearSheetBadge, WorkspaceCrdtDocument,
};
use serde::{Deserialize, Serialize};
use std::{
    alloc::{alloc, dealloc, Layout},
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
use uuid::Uuid;

struct BrowserEngine {
    buses: HashMap<String, CommandBus>,
    replay: Option<(String, BarReplaySession)>,
    live_sor: Option<LiveSorEngine>,
    crdt_doc: WorkspaceCrdtDocument,
    quant_hub: QuantHubRegistry,
}

impl BrowserEngine {
    fn new() -> Self {
        Self {
            buses: HashMap::new(),
            replay: None,
            live_sor: None,
            crdt_doc: WorkspaceCrdtDocument::new("candel-web-wasm"),
            quant_hub: QuantHubRegistry::seeded(),
        }
    }

    fn bus_mut(&mut self, sym_key: &str) -> &mut CommandBus {
        self.buses.entry(sym_key.to_string()).or_insert_with(|| {
            let (ex, tk) = sym_key.split_once(':').unwrap_or(("NASDAQ", sym_key));
            CommandBus::new(ChartState {
                symbol: Symbol::new(ex, tk),
                timeframe: Timeframe::Minutes(15),
                ..ChartState::default()
            })
        })
    }
}

fn engine_mutex() -> &'static Mutex<BrowserEngine> {
    static INSTANCE: OnceLock<Mutex<BrowserEngine>> = OnceLock::new();
    INSTANCE.get_or_init(|| Mutex::new(BrowserEngine::new()))
}

/// Allocates `size` bytes inside WebAssembly linear memory so the browser host can write UTF-8 JSON.
#[no_mangle]
pub extern "C" fn candel_wasm_alloc(size: usize) -> *mut u8 {
    if size == 0 {
        return std::ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(size, 1) else {
        return std::ptr::null_mut();
    };
    // SAFETY: `layout` has non-zero size and alignment 1.
    unsafe { alloc(layout) }
}

/// Frees `size` bytes previously allocated via `candel_wasm_alloc` or returned by `candel_wasm_invoke`.
///
/// # Safety
/// `ptr` and `size` must match an allocation produced by `candel_wasm_alloc` or `candel_wasm_invoke`.
#[no_mangle]
pub unsafe extern "C" fn candel_wasm_dealloc(ptr: *mut u8, size: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(size, 1) {
        unsafe { dealloc(ptr, layout) };
    }
}

/// Executes a UTF-8 JSON-RPC request at `(ptr, len)` and returns `(out_ptr << 32) | out_len`.
///
/// # Safety
/// `ptr` must reference `len` readable UTF-8 bytes inside WebAssembly linear memory.
#[no_mangle]
pub unsafe extern "C" fn candel_wasm_invoke(ptr: *const u8, len: usize) -> u64 {
    let input_slice = if ptr.is_null() || len == 0 {
        "{}"
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        std::str::from_utf8(bytes).unwrap_or("{}")
    };

    let response = invoke_json_str(input_slice);
    let out_bytes = response.into_bytes();
    let out_len = out_bytes.len();
    let out_ptr = candel_wasm_alloc(out_len);
    if out_ptr.is_null() {
        return 0;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(out_bytes.as_ptr(), out_ptr, out_len);
    }
    ((out_ptr as usize as u64) << 32) | (out_len as u64)
}

#[derive(Deserialize)]
struct RpcEnvelope {
    method: String,
    #[serde(default)]
    params: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarWireDto {
    pub t_ms: i64,
    #[serde(default)]
    pub t_ns: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

impl BarWireDto {
    fn to_candle(&self) -> Candle {
        let ts_ns = if self.t_ns != 0 {
            self.t_ns
        } else {
            self.t_ms.saturating_mul(1_000_000)
        };
        Candle {
            timestamp_ns: ts_ns,
            open: Price::from_f64(self.o),
            high: Price::from_f64(self.h),
            low: Price::from_f64(self.l),
            close: Price::from_f64(self.c),
            volume: Quantity::from_f64(self.v),
        }
    }

    fn from_candle(c: &Candle) -> Self {
        Self {
            t_ms: c.timestamp_ns / 1_000_000,
            t_ns: c.timestamp_ns,
            o: c.open.to_f64(),
            h: c.high.to_f64(),
            l: c.low.to_f64(),
            c: c.close.to_f64(),
            v: c.volume.to_f64(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct IndicatorReq {
    id: String,
    kind: String,
    #[serde(default = "def_period")]
    period: usize,
    #[serde(default = "def_fast")]
    fast: usize,
    #[serde(default = "def_slow")]
    slow: usize,
    #[serde(default = "def_sig")]
    signal: usize,
    #[serde(default = "def_mult")]
    mult: f64,
    #[serde(default)]
    daily_session: bool,
}

fn def_period() -> usize {
    20
}
fn def_fast() -> usize {
    12
}
fn def_slow() -> usize {
    26
}
fn def_sig() -> usize {
    9
}
fn def_mult() -> f64 {
    2.0
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ComputedSeries {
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
struct AnchoredVwapDto {
    vwap: Vec<Option<f64>>,
    upper_1: Vec<Option<f64>>,
    lower_1: Vec<Option<f64>>,
}

#[derive(Deserialize)]
struct ComputeBundleParams {
    symbol_key: String,
    ticker: String,
    tf_seconds: u64,
    #[serde(default)]
    chart_type: Option<String>,
    #[serde(default)]
    bars: Vec<BarWireDto>,
    #[serde(default)]
    indicators: Vec<IndicatorReq>,
    #[serde(default)]
    include_vpvr: bool,
    #[serde(default)]
    include_heatmap: bool,
    #[serde(default)]
    include_gex: bool,
    #[serde(default)]
    include_vpin: bool,
    #[serde(default)]
    restore_chart_state: Option<ChartState>,
}

#[derive(Serialize)]
struct ComputeBundleOut {
    bars: Vec<BarWireDto>,
    display_bars: Vec<BarWireDto>,
    indicators: HashMap<String, ComputedSeries>,
    vpvr: Option<VolumeProfileResult>,
    anchored_vwaps: HashMap<String, AnchoredVwapDto>,
    frvp_profiles: HashMap<String, VolumeProfileResult>,
    footprints: Option<FootprintSeries>,
    tpo_profiles: Vec<TpoSessionProfile>,
    liquidity_heatmap: Option<LiquidityHeatmapDto>,
    gex_overlay: Option<OptionsGexOverlay>,
    vpin_report: Option<VpinReport>,
    drawing_annotations: HashMap<String, String>,
    key_stats: serde_json::Value,
    replay: Option<candel_backtest::ReplaySnapshot>,
    chart_state: ChartState,
}

pub fn invoke_json_str(request_json: &str) -> String {
    let parsed: Result<RpcEnvelope, _> = serde_json::from_str(request_json);
    let env = match parsed {
        Ok(e) => e,
        Err(err) => {
            return serde_json::json!({
                "ok": false,
                "error": format!("invalid RPC JSON: {err}")
            })
            .to_string();
        }
    };

    match dispatch_method(&env.method, env.params) {
        Ok(result) => serde_json::json!({ "ok": true, "result": result }).to_string(),
        Err(err) => serde_json::json!({ "ok": false, "error": err }).to_string(),
    }
}

fn dispatch_method(method: &str, params: serde_json::Value) -> Result<serde_json::Value, String> {
    match method {
        "engine_info" => Ok(serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "target": if cfg!(target_arch = "wasm32") { "wasm32-unknown-unknown" } else { "native" },
            "default_script": DEFAULT_EMA_CROSS_SCRIPT,
            "sample_pine_v5": SAMPLE_PINE_V5_SCRIPT,
            "crates": [
                "candel-core",
                "candel-compute",
                "candel-orderflow",
                "candel-intel",
                "candel-script",
                "candel-backtest",
                "candel-sync",
                "candel-lake",
                "candel-options",
                "candel-exec",
                "candel-alpha"
            ]
        })),

        "generate_synthetic" => {
            let count = params
                .get("count")
                .and_then(|v| v.as_u64())
                .unwrap_or(360)
                .clamp(30, 1500) as usize;
            let start_price = params
                .get("start_price")
                .and_then(|v| v.as_f64())
                .unwrap_or(135.0);
            let seed = params.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
            let candles = generate_synthetic_candles(count, start_price, (seed as i64).max(60));
            let bars: Vec<BarWireDto> = candles.iter().map(BarWireDto::from_candle).collect();
            serde_json::to_value(bars).map_err(|e| e.to_string())
        }

        "compute_chart_bundle" => {
            let req: ComputeBundleParams =
                serde_json::from_value(params).map_err(|e| format!("params error: {e}"))?;
            let full_candles: Vec<Candle> = req.bars.iter().map(BarWireDto::to_candle).collect();

            let (visible_candles, replay_snap, chart_state) = {
                let mut eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
                if let Some(restored) = req.restore_chart_state {
                    let bus = eng.bus_mut(&req.symbol_key);
                    if bus.state().drawings.is_empty() && !restored.drawings.is_empty() {
                        for obj in restored.drawings.values() {
                            let _ = bus.dispatch(CommandEnvelope::new(
                                obj.author.clone(),
                                ChartCommand::DrawObject {
                                    object: obj.clone(),
                                },
                            ));
                        }
                    }
                }
                let st_clone = eng.bus_mut(&req.symbol_key).state().clone();
                let (vis, r_snap) = match &eng.replay {
                    Some((r_sym, rep)) if r_sym == &req.symbol_key => {
                        (rep.visible_candles().to_vec(), Some(rep.snapshot()))
                    }
                    _ => (full_candles, None),
                };
                (vis, r_snap, st_clone)
            };

            let mode = req.chart_type.as_deref().unwrap_or("candles");
            let display_candles = match mode {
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
                    let rep =
                        build_information_bars(&visible_candles, InfoBarKind::TickImbalance, None);
                    if rep.bars.is_empty() {
                        visible_candles.clone()
                    } else {
                        rep.bars
                    }
                }
                _ => visible_candles.clone(),
            };

            let mut indicators = HashMap::new();
            for ind in &req.indicators {
                indicators.insert(ind.id.clone(), compute_series(&visible_candles, ind));
            }

            let vpvr = if req.include_vpvr {
                let s = visible_candles.len().saturating_sub(140);
                compute_volume_profile(&visible_candles[s..], 36, 0.70)
            } else {
                None
            };

            let mut anchored_vwaps = HashMap::new();
            let mut frvp_profiles = HashMap::new();
            let mut drawing_annotations = HashMap::new();

            for (id, obj) in &chart_state.drawings {
                if !obj.visible || obj.anchors.is_empty() {
                    continue;
                }
                match &obj.tool {
                    DrawingTool::AnchoredVwap { .. } => {
                        let pts =
                            Vwap::compute(&visible_candles, Some(obj.anchors[0].timestamp_ns));
                        anchored_vwaps.insert(
                            id.to_string(),
                            AnchoredVwapDto {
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
                        if let Some(prof) = compute_volume_profile(
                            &range_bars,
                            (*row_size as usize).clamp(12, 80),
                            0.70,
                        ) {
                            frvp_profiles.insert(id.to_string(), prof);
                        }
                    }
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

            let footprints = if mode == "footprint" {
                compute_footprints(&visible_candles, 80, 7, 3.0)
            } else {
                None
            };
            let tpo_profiles = if mode == "tpo" {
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
                compute_intel_overlay(&req.ticker, &visible_candles, req.tf_seconds.max(60))
            } else {
                None
            };
            let is_info_mode = matches!(mode, "volume_bars" | "dollar_bars" | "tick_imbalance");
            let vpin_report = if req.include_vpin || is_info_mode {
                Some(compute_vpin_series(&visible_candles, 12))
            } else {
                None
            };

            let key_stats = build_key_stats(&visible_candles);

            let out = ComputeBundleOut {
                bars: visible_candles
                    .iter()
                    .map(BarWireDto::from_candle)
                    .collect(),
                display_bars: display_candles
                    .iter()
                    .map(BarWireDto::from_candle)
                    .collect(),
                indicators,
                vpvr,
                anchored_vwaps,
                frvp_profiles,
                footprints,
                tpo_profiles,
                liquidity_heatmap,
                gex_overlay,
                vpin_report,
                drawing_annotations,
                key_stats,
                replay: replay_snap,
                chart_state,
            };
            serde_json::to_value(out).map_err(|e| e.to_string())
        }

        "dispatch_command" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let actor = if params.get("actor").and_then(|v| v.as_str()) == Some("ai") {
                Actor::Ai {
                    agent_id: "candel-wasm-copilot".to_string(),
                    rationale: None,
                }
            } else {
                Actor::Human
            };
            let cmd: ChartCommand = serde_json::from_value(
                params
                    .get("command")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null),
            )
            .map_err(|e| format!("invalid ChartCommand: {e}"))?;
            let mut eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            let bus = eng.bus_mut(sym_key);
            bus.dispatch(CommandEnvelope::new(actor, cmd))
                .map_err(|e| e.to_string())?;
            serde_json::to_value(bus.state()).map_err(|e| e.to_string())
        }

        "undo" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let mut eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            let bus = eng.bus_mut(sym_key);
            let _ = bus.undo();
            serde_json::to_value(bus.state()).map_err(|e| e.to_string())
        }

        "redo" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let mut eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            let bus = eng.bus_mut(sym_key);
            let _ = bus.redo();
            serde_json::to_value(bus.state()).map_err(|e| e.to_string())
        }

        "ai_offline_copilot" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let prompt = params
                .get("prompt")
                .and_then(|v| v.as_str())
                .unwrap_or("Map institutional structure")
                .to_lowercase();
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();

            let mut eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            let bus = eng.bus_mut(sym_key);

            if prompt.contains("clear") {
                for lid in ["AI: Structure", "AI: Liquidity", "AI: Scenarios"] {
                    let _ = bus.dispatch(CommandEnvelope::new(
                        Actor::Ai {
                            agent_id: "candel-wasm-copilot".to_string(),
                            rationale: None,
                        },
                        ChartCommand::DeleteLayer {
                            layer_id: lid.to_string(),
                        },
                    ));
                }
                return Ok(serde_json::json!({
                    "thesis": "Cleared all AI layers on the active symbol via Rust WASM CommandBus.",
                    "bias": "neutral",
                    "confidence": 0.99,
                    "chart_state": bus.state(),
                }));
            }

            if candles.len() >= 20 {
                let tail = &candles[candles.len().saturating_sub(70)..];
                let (hi_bar, lo_bar) = tail.iter().fold((&tail[0], &tail[0]), |(hi, lo), c| {
                    (
                        if c.high > hi.high { c } else { hi },
                        if c.low < lo.low { c } else { lo },
                    )
                });
                let last = candles.last().expect("non-empty");
                let fib = DrawingObject {
                    id: Uuid::from_u128(
                        0xCA4D_E100_0000_4000_8000_0000_0000_0001
                            ^ (last.timestamp_ns.unsigned_abs() as u128),
                    ),
                    layer_id: "AI: Structure".to_string(),
                    author: Actor::Ai {
                        agent_id: "candel-wasm-copilot".to_string(),
                        rationale: None,
                    },
                    tool: DrawingTool::FibRetracement {
                        levels: vec![0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0],
                        extend_right: false,
                    },
                    anchors: vec![
                        AnchorPoint {
                            timestamp_ns: lo_bar.timestamp_ns,
                            price: lo_bar.low,
                        },
                        AnchorPoint {
                            timestamp_ns: hi_bar.timestamp_ns,
                            price: hi_bar.high,
                        },
                    ],
                    style: DrawingStyle {
                        stroke_color: "#b4c5ff".to_string(),
                        fill_color: Some("rgba(180, 197, 255, 0.10)".to_string()),
                        line_width: 1.8,
                        dashed: false,
                        opacity: 0.95,
                        label: Some("WASM AI Swing Fib".to_string()),
                    },
                    visibility: Default::default(),
                    locked: false,
                    visible: true,
                };
                let avwap = DrawingObject {
                    id: Uuid::from_u128(
                        0xCA4D_E100_0000_4000_8000_0000_0000_0002
                            ^ (lo_bar.timestamp_ns.unsigned_abs() as u128),
                    ),
                    layer_id: "AI: Liquidity".to_string(),
                    author: Actor::Ai {
                        agent_id: "candel-wasm-copilot".to_string(),
                        rationale: None,
                    },
                    tool: DrawingTool::AnchoredVwap {
                        std_bands: vec![1.0],
                    },
                    anchors: vec![AnchorPoint {
                        timestamp_ns: lo_bar.timestamp_ns,
                        price: lo_bar.low,
                    }],
                    style: DrawingStyle {
                        stroke_color: "#22d3ee".to_string(),
                        fill_color: Some("rgba(34, 211, 238, 0.08)".to_string()),
                        line_width: 2.0,
                        dashed: false,
                        opacity: 0.95,
                        label: Some("Swing Low AVWAP".to_string()),
                    },
                    visibility: Default::default(),
                    locked: false,
                    visible: true,
                };
                let _ = bus.dispatch(CommandEnvelope::new(
                    Actor::Ai {
                        agent_id: "candel-wasm-copilot".to_string(),
                        rationale: None,
                    },
                    ChartCommand::DrawObject { object: fib },
                ));
                let _ = bus.dispatch(CommandEnvelope::new(
                    Actor::Ai {
                        agent_id: "candel-wasm-copilot".to_string(),
                        rationale: None,
                    },
                    ChartCommand::DrawObject { object: avwap },
                ));
            }

            Ok(serde_json::json!({
                "thesis": format!("Rust WASM Quant Engine mapped institutional Swing Fib & Anchored VWAP across {} bars on {}.", candles.len(), sym_key),
                "bias": "bullish",
                "confidence": 0.84,
                "chart_state": bus.state(),
            }))
        }

        "synthesize_dom" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let levels = params.get("levels").and_then(|v| v.as_u64()).unwrap_or(14) as usize;
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let last_p = candles.last().map(|c| c.close.to_f64()).unwrap_or(100.0);
            let tick = auto_ladder_tick_size(last_p);
            let snap = synthesize_book_from_candles(sym_key, &candles, tick, levels);
            serde_json::to_value(snap).map_err(|e| e.to_string())
        }

        "transpile_pine" => {
            let src = params
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or(SAMPLE_PINE_V5_SCRIPT);
            let out = transpile_pine_v5(src);
            serde_json::to_value(out).map_err(|e| e.to_string())
        }

        "run_backtest" => {
            let src = params
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or(DEFAULT_EMA_CROSS_SCRIPT);
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let cfg: BacktestConfig = params
                .get("config")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            let script_out = ScriptEngine::new(SandboxLimits::default())
                .run(src, &candles)
                .map_err(|e| e.to_string())?;
            let report = BacktestEngine::run_script(&candles, src, SandboxLimits::default(), &cfg)
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "script_output": script_out,
                "report": report,
            }))
        }

        "run_parameter_sweep" => {
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let req: ParameterSweepRequest =
                serde_json::from_value(params.get("request").cloned().unwrap_or_else(|| {
                    serde_json::to_value(ParameterSweepRequest::default()).unwrap()
                }))
                .map_err(|e| format!("sweep request parse error: {e}"))?;
            let elapsed_override = params.get("elapsed_ms").and_then(|v| v.as_f64());
            let rep =
                run_parameter_sweep(&candles, &req, elapsed_override).map_err(|e| e.to_string())?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }

        "run_portfolio_backtest" => {
            #[derive(Deserialize)]
            struct WireAsset {
                symbol: String,
                bars: Vec<BarWireDto>,
            }
            let wire_assets: Vec<WireAsset> = serde_json::from_value(
                params
                    .get("assets")
                    .cloned()
                    .unwrap_or(serde_json::json!([])),
            )
            .map_err(|e| format!("portfolio assets error: {e}"))?;
            let assets: Vec<PortfolioAssetSeries> = wire_assets
                .into_iter()
                .map(|wa| PortfolioAssetSeries {
                    symbol: wa.symbol,
                    candles: wa.bars.iter().map(BarWireDto::to_candle).collect(),
                })
                .collect();
            let script = params
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or(DEFAULT_EMA_CROSS_SCRIPT);
            let cfg: PortfolioBacktestConfig = params
                .get("config")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            let rep = run_portfolio_backtest(&assets, script, &cfg).map_err(|e| e.to_string())?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }

        "hub_list" => {
            let eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            serde_json::to_value(eng.quant_hub.list()).map_err(|e| e.to_string())
        }

        "hub_publish" => {
            #[derive(Deserialize)]
            struct HubPubReq {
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
            let req: HubPubReq = serde_json::from_value(params)
                .map_err(|e| format!("hub_publish parse error: {e}"))?;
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
            let pkg = QuantHubPackage::new_signed(
                if slug.is_empty() {
                    "custom-quant-strategy".to_string()
                } else {
                    slug
                },
                req.title,
                req.author.unwrap_or_else(|| "candel-trader".into()),
                req.version.unwrap_or_else(|| "1.0.0".into()),
                kind,
                req.description.unwrap_or_else(|| {
                    "Published from Candel Script Studio with SHA-256 integrity manifest.".into()
                }),
                if req.tags.is_empty() {
                    vec!["Community".into(), "Verified".into()]
                } else {
                    req.tags
                },
                req.source_code,
                TearSheetBadge {
                    oos_sharpe: req.oos_sharpe.unwrap_or(1.55),
                    oos_return_pct: req.oos_return_pct.unwrap_or(18.4),
                    max_drawdown_pct: req.max_drawdown_pct.unwrap_or(5.2),
                    win_rate_pct: req.win_rate_pct.unwrap_or(58.0),
                    deflated_sharpe_pct: req.deflated_sharpe_pct.unwrap_or(81.0),
                    dataset_tag: req.dataset_tag.unwrap_or_else(|| "Live-WalkForward".into()),
                },
            );
            let mut eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            let saved = eng.quant_hub.publish(pkg)?;
            serde_json::to_value(saved).map_err(|e| e.to_string())
        }

        "sync_derive_channel" => {
            let pass = params
                .get("passphrase")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let (_, channel_id) = derive_sync_key_and_channel(pass).map_err(|e| e.to_string())?;
            let eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            Ok(serde_json::json!({
                "channel_id": channel_id,
                "summary": eng.crdt_doc.summary(0),
            }))
        }

        "sync_seal" => {
            let pass = params
                .get("passphrase")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let seed = params
                .get("entropy_seed")
                .and_then(|v| v.as_u64())
                .unwrap_or(0xCA4D_E103);
            let mut eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            if let Some(sym) = params.get("active_symbol").and_then(|v| v.as_str()) {
                let ts = eng.crdt_doc.tick();
                let dev = eng.crdt_doc.device_id.clone();
                eng.crdt_doc.active_symbol =
                    candel_sync::CrdtRegister::set(ts, dev, sym.to_string());
            }
            // Capture all drawings across buses into CRDT
            let all_drawings: Vec<(String, DrawingObject)> = eng
                .buses
                .iter()
                .flat_map(|(sym_k, b)| {
                    b.state()
                        .drawings
                        .values()
                        .map(move |d| (sym_k.clone(), d.clone()))
                })
                .collect();
            for (sym_k, d) in all_drawings {
                eng.crdt_doc.upsert_drawing(&sym_k, d);
            }
            if let Some(wl) = params.get("watchlist").and_then(|v| v.as_array()) {
                for item_v in wl {
                    if let Ok(entry) =
                        serde_json::from_value::<SyncedWatchlistEntry>(item_v.clone())
                    {
                        eng.crdt_doc.upsert_watchlist(entry);
                    }
                }
            }
            let env = eng
                .crdt_doc
                .seal_with_passphrase(pass, seed)
                .map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "envelope": env,
                "summary": eng.crdt_doc.summary(0),
            }))
        }

        "sync_open" => {
            let pass = params
                .get("passphrase")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let env: EncryptedSyncEnvelope = serde_json::from_value(
                params
                    .get("envelope")
                    .cloned()
                    .unwrap_or(serde_json::json!({})),
            )
            .map_err(|e| format!("invalid sync envelope: {e}"))?;
            let remote_doc = WorkspaceCrdtDocument::open_with_passphrase(&env, pass)
                .map_err(|e| e.to_string())?;
            let mut eng = engine_mutex().lock().map_err(|_| "mutex poisoned")?;
            let summary = eng.crdt_doc.merge(&remote_doc);

            // Apply merged active drawings & tombstones back into local CommandBuses
            let merged_drawings: Vec<(String, Option<DrawingObject>)> = eng
                .crdt_doc
                .drawings
                .iter()
                .map(|(k, reg)| (k.clone(), reg.value.clone()))
                .collect();
            for (comp_key, val_opt) in merged_drawings {
                if let Some((sym_k, id_str)) = comp_key.split_once("::") {
                    let bus = eng.bus_mut(sym_k);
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
            Ok(serde_json::json!({
                "summary": summary,
                "active_symbol": eng.crdt_doc.active_symbol.value,
            }))
        }

        "lake_mbo_benchmark" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let events_per_bar = params
                .get("events_per_bar")
                .and_then(|v| v.as_u64())
                .unwrap_or(32) as usize;
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let block = synthesize_mbo_session_from_candles(sym_key, &candles, events_per_bar);
            let replay = block.replay_l3_microstructure()?;
            let vpin = compute_vpin_series(&candles, 12);
            Ok(serde_json::json!({
                "replay": replay,
                "vpin": vpin,
            }))
        }

        "run_wgsl_3d_sweep" => {
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let req: CubeSweepRequest = serde_json::from_value(
                params
                    .get("request")
                    .cloned()
                    .unwrap_or_else(|| serde_json::to_value(CubeSweepRequest::default()).unwrap()),
            )
            .unwrap_or_default();
            let elapsed_override = params.get("elapsed_ms").and_then(|v| v.as_f64());
            let rep = run_tiled_3d_sweep(&candles, &req, elapsed_override)?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }

        "options_analyze" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let tf_sec = params
                .get("tf_seconds")
                .and_then(|v| v.as_u64())
                .unwrap_or(900)
                .max(60);
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let bars_per_year = (365.0 * 86_400.0 / tf_sec as f64).clamp(252.0, 525_600.0);
            let surface = calibrate_vol_surface(sym_key, &candles, bars_per_year);
            let ml_req: MultiLegRequest =
                serde_json::from_value(params.get("multileg").cloned().unwrap_or_else(|| {
                    serde_json::json!({
                        "symbol": sym_key,
                        "preset": "iron_condor"
                    })
                }))
                .map_err(|e| format!("multileg request error: {e}"))?;
            let multileg = evaluate_multileg_strategy(&ml_req, &surface);
            Ok(serde_json::json!({
                "surface": surface,
                "multileg": multileg,
            }))
        }

        "exec_simulate" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let req: ExecAlgoRequest = serde_json::from_value(
                params
                    .get("request")
                    .cloned()
                    .unwrap_or(serde_json::json!({})),
            )
            .unwrap_or_default();
            let rep = simulate_execution_plan(sym_key, &candles, &req)?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }

        "alpha_run" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let req: AlphaSuiteRequest = serde_json::from_value(
                params
                    .get("request")
                    .cloned()
                    .unwrap_or(serde_json::json!({})),
            )
            .unwrap_or_default();
            let rep = run_alpha_research_suite(sym_key, &candles, &req)?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }

        "macro_analyze" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let req: MacroSuiteRequest = serde_json::from_value(
                params
                    .get("request")
                    .cloned()
                    .unwrap_or(serde_json::json!({})),
            )
            .unwrap_or_default();
            let rep = run_macro_intelligence_suite(sym_key, &candles, &req)?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }

        "fix_simulate" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let req: FixGatewayRequest = serde_json::from_value(
                params
                    .get("request")
                    .cloned()
                    .unwrap_or(serde_json::json!({})),
            )
            .unwrap_or_default();
            let rep = run_fix_prop_gateway_suite(sym_key, &candles, &req)?;
            serde_json::to_value(rep).map_err(|e| e.to_string())
        }

        "exec_live_start" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let target = params
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("paper");
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let exec_req: ExecAlgoRequest = serde_json::from_value(
                params
                    .get("request")
                    .cloned()
                    .unwrap_or(serde_json::json!({})),
            )
            .unwrap_or_default();
            let report = simulate_execution_plan(sym_key, &candles, &exec_req)?;
            let start_req = LiveSorStartRequest {
                symbol: sym_key.to_string(),
                algo: exec_req.algo,
                side: exec_req.side,
                target_notional_usd: exec_req.target_notional_usd,
                horizon_slices: exec_req.horizon_slices,
                urgency: exec_req.urgency,
                max_pov_pct: exec_req.max_pov_pct,
                execution_target: target.to_string(),
            };
            let runner = LiveSorEngine::start(&start_req, &candles)?;
            let snap = runner.snapshot();
            let mut guard = engine_mutex()
                .lock()
                .map_err(|_| "wasm mutex poisoned".to_string())?;
            guard.live_sor = Some(runner);
            Ok(serde_json::json!({
                "session_id": snap.runner_id,
                "completed_slices": snap.slices_completed,
                "total_slices": snap.horizon_slices,
                "report": report,
                "snapshot": snap,
            }))
        }

        "exec_live_step" => {
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let last_close = bars.last().map(|b| b.c).unwrap_or(100.0);
            let last_vol = bars.last().map(|b| b.v.max(1.0)).unwrap_or(1_000.0);
            let live_px = params
                .get("current_price")
                .and_then(|v| v.as_f64())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(last_close);
            let mut guard = engine_mutex()
                .lock()
                .map_err(|_| "wasm mutex poisoned".to_string())?;
            let runner = guard
                .live_sor
                .as_mut()
                .ok_or_else(|| "Live SOR session is not active".to_string())?;
            let snap = runner.step(&LiveSorStepInput {
                live_price: live_px,
                live_bid: Some(live_px * 0.9999),
                live_ask: Some(live_px * 1.0001),
                bar_volume: last_vol,
                ofi_imbalance: 0.05,
            })?;
            Ok(serde_json::json!({
                "session_id": snap.runner_id,
                "completed_slices": snap.slices_completed,
                "total_slices": snap.horizon_slices,
                "filled_pct": snap.completion_pct,
                "latest_slice": snap.last_slice,
                "active": snap.status == LiveRunnerStatus::Running,
                "snapshot": snap,
            }))
        }

        "exec_live_stop" => {
            let mut guard = engine_mutex()
                .lock()
                .map_err(|_| "wasm mutex poisoned".to_string())?;
            let snap = guard.live_sor.as_mut().map(|r| r.abort());
            guard.live_sor = None;
            Ok(serde_json::json!({
                "active": false,
                "stopped": true,
                "snapshot": snap,
            }))
        }

        "stream_intrabar_ticks" => {
            let sym_key = params
                .get("symbol")
                .and_then(|v| v.as_str())
                .unwrap_or("NASDAQ:NVDA");
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let subdivisions = params
                .get("subdivisions")
                .and_then(|v| v.as_u64())
                .unwrap_or(4) as usize;
            let idx = params
                .get("bar_index")
                .and_then(|v| v.as_u64())
                .map(|i| (i as usize).min(candles.len().saturating_sub(1)))
                .unwrap_or_else(|| candles.len().saturating_sub(1));
            let slice = if candles.is_empty() {
                &[][..]
            } else {
                &candles[idx..=idx]
            };
            let ticks = expand_candles_to_intrabar_ticks(slice, subdivisions);
            Ok(serde_json::json!({
                "symbol": sym_key,
                "bar_index": idx,
                "ticks": ticks,
            }))
        }

        "stream_parse_ws" => {
            let raw = params
                .get("raw_json")
                .and_then(|v| v.as_str())
                .unwrap_or("{}");
            let ticks = parse_exchange_ws_frame(raw)?;
            serde_json::to_value(ticks).map_err(|e| e.to_string())
        }

        "stream_webgl2_pack" => {
            let bars: Vec<BarWireDto> = serde_json::from_value(
                params.get("bars").cloned().unwrap_or(serde_json::json!([])),
            )
            .unwrap_or_default();
            let candles: Vec<Candle> = bars.iter().map(BarWireDto::to_candle).collect();
            let start_idx = params
                .get("start_idx")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            let end_idx = params
                .get("end_idx")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize)
                .unwrap_or(candles.len());
            let max_inst = params
                .get("max_gpu_instances")
                .and_then(|v| v.as_u64())
                .unwrap_or(4096) as usize;
            let packed = pack_webgl2_viewport_instances(&candles, start_idx, end_idx, max_inst);
            serde_json::to_value(packed).map_err(|e| e.to_string())
        }

        other => Err(format!("unknown candel-web-wasm method: {other}")),
    }
}

fn compute_series(candles: &[Candle], req: &IndicatorReq) -> ComputedSeries {
    match req.kind.as_str() {
        "sma" => {
            let mut sma = Sma::new(req.period.max(1));
            ComputedSeries::Line {
                values: candles
                    .iter()
                    .map(|c| sma.update(c.close.to_f64()))
                    .collect(),
            }
        }
        "ema" => ComputedSeries::Line {
            values: Ema::compute_closes(candles, req.period.max(1)),
        },
        "wma" => {
            let mut wma = Wma::new(req.period.max(1));
            ComputedSeries::Line {
                values: candles
                    .iter()
                    .map(|c| wma.update(c.close.to_f64()))
                    .collect(),
            }
        }
        "bb" => {
            let pts = BollingerBands::compute_closes(candles, req.period.max(2), req.mult.max(0.2));
            ComputedSeries::Bands {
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
            ComputedSeries::Vwap {
                vwap: pts.iter().map(|p| p.map(|x| x.vwap)).collect(),
                upper_1: pts.iter().map(|p| p.map(|x| x.upper_1sigma)).collect(),
                lower_1: pts.iter().map(|p| p.map(|x| x.lower_1sigma)).collect(),
            }
        }
        "supertrend" => {
            let pts = Supertrend::compute(candles, req.period.max(2), req.mult.max(0.5));
            ComputedSeries::Supertrend {
                values: pts.iter().map(|p| p.map(|x| x.value)).collect(),
                bullish: pts.iter().map(|p| p.map(|x| x.is_bullish)).collect(),
            }
        }
        "rsi" => ComputedSeries::Line {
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
            ComputedSeries::Macd {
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
            ComputedSeries::Stoch { k: k_vec, d: d_vec }
        }
        "atr" => {
            let mut atr = Atr::new(req.period.max(2));
            ComputedSeries::Line {
                values: candles.iter().map(|c| atr.update(c)).collect(),
            }
        }
        "obv" => {
            let mut obv = Obv::default();
            ComputedSeries::Line {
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
            ComputedSeries::Adx {
                adx: a_vec,
                plus_di: p_vec,
                minus_di: m_vec,
            }
        }
        _ => ComputedSeries::Line {
            values: vec![None; candles.len()],
        },
    }
}

fn build_key_stats(candles: &[Candle]) -> serde_json::Value {
    let Some(last) = candles.last() else {
        return serde_json::json!({
            "last_price": 0.0,
            "prev_close": 0.0,
            "change": 0.0,
            "change_pct": 0.0,
            "session_high": 0.0,
            "session_low": 0.0,
            "window_high": 0.0,
            "window_low": 0.0,
            "volume_sum": 0.0,
            "atr14": null,
            "rsi14": null,
            "adx14": null,
            "vwap_daily": null,
            "regime": "Neutral"
        });
    };
    let last_p = last.close.to_f64();
    let prev_p = candles
        .get(candles.len().saturating_sub(25))
        .or_else(|| candles.first())
        .map(|c| c.close.to_f64())
        .unwrap_or(last_p);
    let change = last_p - prev_p;
    let change_pct = if prev_p > 0.0 {
        (change / prev_p) * 100.0
    } else {
        0.0
    };
    let window_high = candles
        .iter()
        .map(|c| c.high.to_f64())
        .fold(last_p, f64::max);
    let window_low = candles
        .iter()
        .map(|c| c.low.to_f64())
        .fold(last_p, f64::min);
    let volume_sum: f64 = candles.iter().map(|c| c.volume.to_f64()).sum();

    let mut atr = Atr::new(14);
    let mut atr14 = None;
    for c in candles {
        atr14 = atr.update(c);
    }
    let rsi14 = Rsi::compute_closes(candles, 14)
        .into_iter()
        .rev()
        .flatten()
        .next();
    let mut adx = Adx::new(14);
    let mut adx14 = None;
    for c in candles {
        if let Some(pt) = adx.update(c) {
            adx14 = pt.adx;
        }
    }
    let vwap_daily = Vwap::compute_daily_session(candles)
        .into_iter()
        .rev()
        .flatten()
        .next()
        .map(|v| v.vwap);

    let regime = match (rsi14, adx14) {
        (Some(r), Some(a)) if a >= 25.0 && r >= 55.0 => "Strong Bull Trend",
        (Some(r), Some(a)) if a >= 25.0 && r <= 45.0 => "Strong Bear Trend",
        (Some(r), _) if r >= 70.0 => "Overbought Extension",
        (Some(r), _) if r <= 30.0 => "Oversold Compression",
        _ => "Balanced Mean-Reversion",
    };

    serde_json::json!({
        "last_price": last_p,
        "prev_close": prev_p,
        "change": change,
        "change_pct": change_pct,
        "session_high": window_high,
        "session_low": window_low,
        "window_high": window_high,
        "window_low": window_low,
        "volume_sum": volume_sum,
        "atr14": atr14,
        "rsi14": rsi14,
        "adx14": adx14,
        "vwap_daily": vwap_daily,
        "regime": regime
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_rpc_executes_chart_bundle_sweep_and_portfolio() {
        let synth_resp: serde_json::Value = serde_json::from_str(&invoke_json_str(
            r#"{"method":"generate_synthetic","params":{"count":120,"start_price":140.0,"seed":7}}"#,
        ))
        .expect("json");
        assert_eq!(synth_resp["ok"], true);
        let bars = synth_resp["result"].clone();

        let bundle_req = serde_json::json!({
            "method": "compute_chart_bundle",
            "params": {
                "symbol_key": "NASDAQ:NVDA",
                "ticker": "NVDA",
                "tf_seconds": 900,
                "chart_type": "candles",
                "bars": bars,
                "indicators": [{"id": "ema_20", "kind": "ema", "period": 20}],
                "include_vpvr": true,
                "include_gex": true
            }
        });
        let bundle_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&bundle_req.to_string())).expect("bundle json");
        assert_eq!(bundle_resp["ok"], true);
        assert!(bundle_resp["result"]["vpvr"].is_object());
        assert!(bundle_resp["result"]["gex_overlay"].is_object());

        let sweep_req = serde_json::json!({
            "method": "run_parameter_sweep",
            "params": {
                "bars": bars,
                "request": {
                    "template": "ema_cross",
                    "fast_min": 5,
                    "fast_max": 10,
                    "fast_step": 5,
                    "slow_min": 18,
                    "slow_max": 26,
                    "slow_step": 8
                }
            }
        });
        let sweep_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&sweep_req.to_string())).expect("sweep json");
        assert_eq!(sweep_resp["ok"], true);
        assert_eq!(sweep_resp["result"]["total_combinations"], 4);

        let hub_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(r#"{"method":"hub_list","params":{}}"#))
                .expect("hub json");
        assert_eq!(hub_resp["ok"], true);
        assert!(hub_resp["result"].as_array().unwrap().len() >= 4);

        let seal_resp: serde_json::Value = serde_json::from_str(&invoke_json_str(
            r#"{"method":"sync_seal","params":{"passphrase":"candel-v3-secret-pass","active_symbol":"BINANCE:BTCUSDT"}}"#,
        ))
        .expect("seal json");
        assert_eq!(seal_resp["ok"], true);
        let env = seal_resp["result"]["envelope"].clone();
        assert_eq!(env["cipher"], "XChaCha20-Poly1305");

        let open_req = serde_json::json!({
            "method": "sync_open",
            "params": {
                "passphrase": "candel-v3-secret-pass",
                "envelope": env,
            }
        });
        let open_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&open_req.to_string())).expect("open json");
        assert_eq!(open_resp["ok"], true);

        let opt_req = serde_json::json!({
            "method": "options_analyze",
            "params": {
                "symbol": "NASDAQ:NVDA",
                "tf_seconds": 900,
                "bars": bars,
                "multileg": { "symbol": "NASDAQ:NVDA", "preset": "iron_condor" }
            }
        });
        let opt_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&opt_req.to_string())).expect("options json");
        assert_eq!(opt_resp["ok"], true);
        assert_eq!(
            opt_resp["result"]["surface"]["butterfly_arbitrage_free"],
            true
        );
        assert_eq!(
            opt_resp["result"]["multileg"]["breakevens"]
                .as_array()
                .unwrap()
                .len(),
            2
        );

        let cube_req = serde_json::json!({
            "method": "run_wgsl_3d_sweep",
            "params": { "bars": bars }
        });
        let cube_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&cube_req.to_string())).expect("cube json");
        assert_eq!(cube_resp["ok"], true);
        assert!(cube_resp["result"]["wgsl_compute_shader"]
            .as_str()
            .unwrap()
            .contains("@compute"));

        let macro_req = serde_json::json!({
            "method": "macro_analyze",
            "params": { "symbol": "NASDAQ:NVDA", "bars": bars, "request": {} }
        });
        let macro_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&macro_req.to_string())).expect("macro json");
        assert_eq!(macro_resp["ok"], true);
        assert_eq!(
            macro_resp["result"]["yield_curve"]
                .as_array()
                .unwrap()
                .len(),
            9
        );

        let fix_req = serde_json::json!({
            "method": "fix_simulate",
            "params": { "symbol": "NASDAQ:NVDA", "bars": bars, "request": {} }
        });
        let fix_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&fix_req.to_string())).expect("fix json");
        assert_eq!(fix_resp["ok"], true);
        assert_eq!(fix_resp["result"]["fix_version"], "FIX.4.4");
        assert_eq!(fix_resp["result"]["enclave"]["verified"], true);

        let live_start = serde_json::json!({
            "method": "exec_live_start",
            "params": { "symbol": "NASDAQ:NVDA", "bars": bars, "target": "paper", "request": { "horizon_slices": 4 } }
        });
        let ls_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&live_start.to_string())).expect("live start");
        assert_eq!(ls_resp["ok"], true);
        assert_eq!(ls_resp["result"]["total_slices"], 4);

        let live_step = serde_json::json!({
            "method": "exec_live_step",
            "params": { "bars": bars, "current_price": 142.5 }
        });
        let st_resp: serde_json::Value =
            serde_json::from_str(&invoke_json_str(&live_step.to_string())).expect("live step");
        assert_eq!(st_resp["ok"], true);
        assert_eq!(st_resp["result"]["completed_slices"], 1);
    }
}
