// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Headless institutional quant engine runners for `candel` CLI & `stdio` MCP tools:
//! - Zero-lookahead Candel Script & Pine Script v5 + 500-path Monte Carlo (`candel-backtest`)
//! - 5-Agent Alpha Discovery + Barra 6-Factor + 3-State HMM/BOCPD (`candel-alpha`)
//! - Institutional Algo Execution (`TWAP`/`VWAP`/`POV`/`Iceberg`/Almgren-Chriss `SOR` + Perold `TCA`) (`candel-exec`)
//! - 119-Node Arbitrage-Free `SVI`+`SABR` 3D Vol Surface & Multi-Leg 1st–3rd Order Greeks (`candel-options`)
//! - Svensson (`NSS`) Sovereign Yield Curves + Zero-Lookahead Candle-Pinned Temporal Vector RAG (`candel-macro`)
//! - `FIX 4.4` Wire Session + `FIDO2`/`TPM 2.0`/`Secure Enclave` Attestation + Prop-Desk `CRO` Crossing (`candel-fix`)
//! - `.clake` Columnar L3 `MBO` Lakehouse Compression + `WGSL` `@compute` 3D Parameter Cube Sweep (`candel-lake`)

use candel_alpha::{run_alpha_research_suite, AlphaSuiteReport, AlphaSuiteRequest};
use candel_backtest::{
    BacktestConfig, BacktestEngine, ClosedTrade, MonteCarloSummary, PerformanceMetrics,
};
use candel_core::{generate_synthetic_candles, load_ohlcv_csv, Candle};
use candel_exec::{
    simulate_execution_plan, ExecAlgoKind, ExecAlgoRequest, ExecSide, ExecSimulationReport,
};
use candel_fix::{run_fix_prop_gateway_suite, FixGatewayReport, FixGatewayRequest};
use candel_lake::{
    generate_wgsl_sweep_shader, run_tiled_3d_sweep, synthesize_mbo_session_from_candles,
    CubeSweepReport, CubeSweepRequest, MboReplaySummary,
};
use candel_macro::{run_macro_intelligence_suite, MacroSuiteReport, MacroSuiteRequest};
use candel_options::{
    calibrate_vol_surface, evaluate_multileg_strategy, MultiLegReport, MultiLegRequest,
    VolSurfaceReport,
};
use candel_script::{transpile_pine_v5, SandboxLimits, DEFAULT_EMA_CROSS_SCRIPT};
use serde::{Deserialize, Serialize};
use std::{fs, io::BufReader, path::Path};

pub fn default_price_for_symbol(symbol: &str) -> f64 {
    let upper = symbol.to_ascii_uppercase();
    if upper.contains("BTC") {
        96_500.0
    } else if upper.contains("ETH") {
        3_450.0
    } else if upper.contains("SOL") {
        195.0
    } else if upper.contains("SPY") {
        585.0
    } else if upper.contains("AAPL") {
        228.0
    } else {
        142.50
    }
}

pub fn load_or_generate_candles(
    symbol: &str,
    bars: usize,
    step_secs: i64,
    csv_path: Option<&Path>,
) -> Result<Vec<Candle>, String> {
    if let Some(path) = csv_path {
        let file = fs::File::open(path)
            .map_err(|e| format!("failed to open OHLCV CSV '{}': {e}", path.display()))?;
        let candles = load_ohlcv_csv(BufReader::new(file))?;
        if candles.len() < 2 {
            return Err(format!(
                "CSV '{}' contains fewer than 2 candles",
                path.display()
            ));
        }
        return Ok(candles);
    }

    let count = bars.max(24);
    Ok(generate_synthetic_candles(
        count,
        default_price_for_symbol(symbol),
        step_secs.max(1),
    ))
}

pub fn parse_exec_algo(raw: &str) -> Result<ExecAlgoKind, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "twap" => Ok(ExecAlgoKind::Twap),
        "vwap" => Ok(ExecAlgoKind::Vwap),
        "pov" => Ok(ExecAlgoKind::Pov),
        "iceberg" => Ok(ExecAlgoKind::Iceberg),
        "almgren_chriss" | "almgren-chriss" | "ac" | "is" => Ok(ExecAlgoKind::AlmgrenChriss),
        other => Err(format!(
            "unsupported execution algo '{other}' (expected twap, vwap, pov, iceberg, or almgren_chriss)"
        )),
    }
}

pub fn parse_exec_side(raw: &str) -> Result<ExecSide, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "buy" | "long" => Ok(ExecSide::Buy),
        "sell" | "short" => Ok(ExecSide::Sell),
        other => Err(format!(
            "unsupported execution side '{other}' (expected buy or sell)"
        )),
    }
}

#[derive(Debug, Clone, Default)]
pub struct BacktestCliOptions {
    pub symbol: String,
    pub script_source: Option<String>,
    pub pine_source: Option<String>,
    pub bars: usize,
    pub initial_capital: f64,
    pub monte_carlo_runs: usize,
    pub csv_path: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacktestCliReport {
    pub symbol: String,
    pub bars: usize,
    pub script_origin: String,
    pub transpiled_pine_title: Option<String>,
    pub transpiler_warnings: Vec<String>,
    pub signals_emitted: usize,
    pub alerts_emitted: usize,
    pub plots_emitted: usize,
    pub metrics: PerformanceMetrics,
    pub monte_carlo: MonteCarloSummary,
    pub recent_trades: Vec<ClosedTrade>,
}

pub fn run_headless_backtest(opts: &BacktestCliOptions) -> Result<BacktestCliReport, String> {
    if opts.script_source.is_some() && opts.pine_source.is_some() {
        return Err("specify at most one of `--script` or `--pine`, not both".to_string());
    }

    let symbol = if opts.symbol.trim().is_empty() {
        "NASDAQ:NVDA".to_string()
    } else {
        opts.symbol.trim().to_string()
    };
    let bars = if opts.bars == 0 {
        500
    } else {
        opts.bars.max(20)
    };
    let candles = load_or_generate_candles(&symbol, bars, 300, opts.csv_path.as_deref())?;

    let (script_origin, transpiled_pine_title, transpiler_warnings, resolved_source) =
        if let Some(pine_raw) = &opts.pine_source {
            let transpiled = transpile_pine_v5(pine_raw);
            (
                "pine_v5_transpiled".to_string(),
                Some(transpiled.title),
                transpiled.warnings,
                transpiled.candel_source,
            )
        } else if let Some(candel_src) = &opts.script_source {
            (
                "candel_script".to_string(),
                None,
                Vec::new(),
                candel_src.clone(),
            )
        } else {
            (
                "default_ema_cross".to_string(),
                None,
                Vec::new(),
                DEFAULT_EMA_CROSS_SCRIPT.to_string(),
            )
        };

    let cfg = BacktestConfig {
        initial_capital: if opts.initial_capital > 0.0 {
            opts.initial_capital
        } else {
            10_000.0
        },
        monte_carlo_runs: if opts.monte_carlo_runs == 0 {
            500
        } else {
            opts.monte_carlo_runs
        },
        ..BacktestConfig::default()
    };

    let report =
        BacktestEngine::run_script(&candles, &resolved_source, SandboxLimits::default(), &cfg)
            .map_err(|e| format!("backtest failed: {e}"))?;

    let (signals_emitted, alerts_emitted, plots_emitted) = match &report.script_output {
        Some(so) => (so.signals.len(), so.alerts.len(), so.plots.len()),
        None => (0, 0, 0),
    };

    let tail_start = report.trades.len().saturating_sub(10);
    let recent_trades = report.trades[tail_start..].to_vec();

    Ok(BacktestCliReport {
        symbol,
        bars: candles.len(),
        script_origin,
        transpiled_pine_title,
        transpiler_warnings,
        signals_emitted,
        alerts_emitted,
        plots_emitted,
        metrics: report.metrics,
        monte_carlo: report.monte_carlo,
        recent_trades,
    })
}

pub fn format_backtest_text(rep: &BacktestCliReport) -> String {
    let m = &rep.metrics;
    let mc = &rep.monte_carlo;
    format!(
        "Candel Zero-Lookahead Backtest — {} ({} bars, source: {})\n  Equity & Return : ${:.2} -> ${:.2} ({:+.2}%) | Fees: ${:.2}\n  Risk Ratios     : Sharpe {:.2} | Sortino {:.2} | Calmar {:.2} | Max DD {:.2}%\n  Trade Stats     : {} trades | Win Rate {:.1}% | Profit Factor {:.2} | Expectancy ${:.2}\n  Monte Carlo ({}x): P5 ${:.2} | P50 ${:.2} | P95 ${:.2} | P95 DD {:.2}% | PoP {:.1}%",
        rep.symbol,
        rep.bars,
        rep.script_origin,
        m.initial_capital,
        m.final_equity,
        m.total_return_pct,
        m.total_fees,
        m.sharpe_ratio,
        m.sortino_ratio,
        m.calmar_ratio,
        m.max_drawdown_pct,
        m.total_trades,
        m.win_rate_pct,
        m.profit_factor,
        m.expectancy,
        mc.runs,
        mc.p5_final_equity,
        mc.p50_final_equity,
        mc.p95_final_equity,
        mc.p95_max_drawdown_pct,
        mc.probability_of_profit_pct
    )
}

pub fn run_headless_alpha(
    symbol: &str,
    generations: usize,
    max_pbo_pct: f64,
    spread_stress_mult: f64,
    bars: usize,
) -> Result<AlphaSuiteReport, String> {
    let sym = if symbol.trim().is_empty() {
        "NASDAQ:NVDA"
    } else {
        symbol.trim()
    };
    let candles =
        load_or_generate_candles(sym, if bars == 0 { 360 } else { bars.max(32) }, 300, None)?;
    let req = AlphaSuiteRequest {
        symbol: sym.to_string(),
        generations: generations.max(1),
        max_pbo_pct: if max_pbo_pct > 0.0 { max_pbo_pct } else { 25.0 },
        spread_stress_mult: if spread_stress_mult > 0.0 {
            spread_stress_mult
        } else {
            3.0
        },
    };
    run_alpha_research_suite(sym, &candles, &req)
}

pub fn format_alpha_text(rep: &AlphaSuiteReport) -> String {
    let w = &rep.winning_alpha;
    let r = &rep.regime;
    format!(
        "Candel 5-Agent Alpha Lab & HMM Regime — {}\n  Winning Alpha : [{}] {} ({})\n  OOS Audit     : Sharpe {:.2} (3x Stress {:.2}) | DSR {:.1}% | PBO {:.1}% | Max DD {:.2}%\n  Barra 6-Factor: Idiosyncratic Alpha {:+.2}%/yr | Information Ratio {:.2} ({} neutralized factors)\n  HMM / BOCPD   : {} (Bull {:.1}%, MeanRev {:.1}%, Crisis {:.1}%) | Changepoint {:.1}% | Sizing {:.2}x",
        rep.symbol,
        w.id,
        w.name,
        w.formula_expr,
        w.oos_sharpe,
        w.stressed_3x_sharpe,
        w.deflated_sharpe_pct,
        w.pbo_pct,
        w.max_drawdown_pct,
        rep.idiosyncratic_alpha_annual_pct,
        rep.information_ratio,
        rep.factor_exposures.len(),
        r.current_regime,
        r.prob_low_vol_bull * 100.0,
        r.prob_balanced_mean_rev * 100.0,
        r.prob_high_vol_crisis * 100.0,
        r.bocpd_changepoint_prob * 100.0,
        r.recommended_sizing_mult
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_headless_exec(
    symbol: &str,
    algo: ExecAlgoKind,
    side: ExecSide,
    target_notional_usd: f64,
    horizon_slices: usize,
    urgency: f64,
    max_pov_pct: f64,
    bars: usize,
) -> Result<ExecSimulationReport, String> {
    let sym = if symbol.trim().is_empty() {
        "NASDAQ:NVDA"
    } else {
        symbol.trim()
    };
    let candles =
        load_or_generate_candles(sym, if bars == 0 { 180 } else { bars.max(24) }, 60, None)?;
    let req = ExecAlgoRequest {
        symbol: sym.to_string(),
        algo,
        side,
        target_notional_usd: if target_notional_usd > 0.0 {
            target_notional_usd
        } else {
            250_000.0
        },
        horizon_slices: if horizon_slices > 0 {
            horizon_slices
        } else {
            16
        },
        urgency: if urgency > 0.0 { urgency } else { 1.0 },
        max_pov_pct: if max_pov_pct > 0.0 { max_pov_pct } else { 12.0 },
    };
    simulate_execution_plan(sym, &candles, &req)
}

pub fn format_exec_text(rep: &ExecSimulationReport) -> String {
    let t = &rep.tca;
    let venues_summary: Vec<String> = rep
        .sor_venues
        .iter()
        .map(|v| format!("{} {:.1}%", v.venue, v.share_pct))
        .collect();
    format!(
        "Candel Institutional Algo Execution & SOR — {} ({:?} ${:.2})\n  Algorithm   : {} | Slices: {} | Kappa: {:.4}\n  SOR Routing : {}\n  Perold TCA  : Arrival {:.4} -> Fill {:.4} | IS {:+.2} bps (${:+.2}) | Impact {:.2} bps | Maker {:.1}% | OFI Cancels {}",
        rep.symbol,
        rep.side,
        rep.total_notional_usd,
        rep.algo_label,
        rep.slices.len(),
        rep.almgren_chriss_kappa,
        venues_summary.join(", "),
        t.arrival_mid_price,
        t.avg_fill_price,
        t.implementation_shortfall_bps,
        t.implementation_shortfall_usd,
        t.market_impact_bps,
        t.maker_fill_ratio_pct,
        t.toxicity_cancels_avoided
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionsCliReport {
    pub node_count: usize,
    pub surface: VolSurfaceReport,
    pub multileg: MultiLegReport,
}

pub fn run_headless_options(
    symbol: &str,
    preset: &str,
    risk_free_rate: f64,
    bars: usize,
) -> Result<OptionsCliReport, String> {
    let sym = if symbol.trim().is_empty() {
        "NASDAQ:NVDA"
    } else {
        symbol.trim()
    };
    let candles =
        load_or_generate_candles(sym, if bars == 0 { 180 } else { bars.max(30) }, 3_600, None)?;
    let surface = calibrate_vol_surface(sym, &candles, 252.0);
    let node_count = surface.nodes.len();
    let multileg_req = MultiLegRequest {
        symbol: sym.to_string(),
        preset: Some(if preset.trim().is_empty() {
            "iron_condor".to_string()
        } else {
            preset.trim().to_string()
        }),
        legs: Vec::new(),
        underlying_shares: 0.0,
        contract_multiplier: 100.0,
        risk_free_rate: if risk_free_rate.is_finite() && risk_free_rate >= 0.0 {
            risk_free_rate
        } else {
            0.045
        },
        div_yield: 0.0,
    };
    let multileg = evaluate_multileg_strategy(&multileg_req, &surface);
    Ok(OptionsCliReport {
        node_count,
        surface,
        multileg,
    })
}

pub fn format_options_text(rep: &OptionsCliReport) -> String {
    let s = &rep.surface;
    let ml = &rep.multileg;
    let g = &ml.net_greeks;
    format!(
        "Candel 3D SVI+SABR Surface & Multi-Leg Options — {} (Spot ${:.2})\n  Surface ({} nodes): 30D ATM IV {:.2}% | 20D RV {:.2}% | VRP {:+.2}% | Butterfly-Free={} | Calendar-Free={}\n  Structure        : {} | Net Debit ${:+.2} | PoP {:.1}% | Max Profit ${:.2} | Max Loss ${:.2}\n  Portfolio Greeks : Delta {:+.3} | Gamma {:+.4} | Theta/d {:+.3} | Vega/1% {:+.3} | Vanna {:+.4} | Vomma {:+.4}",
        s.symbol,
        s.spot,
        rep.node_count,
        s.atm_iv_30d_pct,
        s.realized_vol_20d_pct,
        s.variance_risk_premium_pct,
        s.butterfly_arbitrage_free,
        s.calendar_arbitrage_free,
        ml.strategy_name,
        ml.net_debit_usd,
        ml.probability_of_profit_pct,
        ml.max_profit_usd,
        ml.max_loss_usd,
        g.delta,
        g.gamma,
        g.theta_per_day,
        g.vega_per_1pct,
        g.vanna,
        g.vomma
    )
}

pub fn run_headless_macro(
    symbol: &str,
    curve_shock_bps: f64,
    query_bar_index: Option<usize>,
    rag_query: &str,
    bars: usize,
) -> Result<MacroSuiteReport, String> {
    let sym = if symbol.trim().is_empty() {
        "NASDAQ:NVDA"
    } else {
        symbol.trim()
    };
    let candles =
        load_or_generate_candles(sym, if bars == 0 { 180 } else { bars.max(24) }, 3_600, None)?;
    let req = MacroSuiteRequest {
        symbol: sym.to_string(),
        curve_shock_bps,
        query_bar_index,
        rag_query: rag_query.to_string(),
    };
    run_macro_intelligence_suite(sym, &candles, &req)
}

pub fn format_macro_text(rep: &MacroSuiteReport) -> String {
    let liq = &rep.liquidity;
    let rag = &rep.temporal_rag;
    let y2 = rep
        .yield_curve
        .iter()
        .find(|t| t.tenor_label == "2Y")
        .map_or(0.0, |t| t.shocked_yield_pct);
    let y10 = rep
        .yield_curve
        .iter()
        .find(|t| t.tenor_label == "10Y")
        .map_or(0.0, |t| t.shocked_yield_pct);
    format!(
        "Candel Svensson NSS Yield Curve & Zero-Lookahead Temporal RAG — {}\n  Sovereign Curve : UST 2Y {:.2}% | UST 10Y {:.2}% | 2s10s {:+.1} bps | 3m10y {:+.1} bps\n  Fed Liquidity   : Net ${:.2}T (30D {:+.2}%) | Regime: {}\n  Temporal RAG    : Pinned Bar #{} ({:+.2}%, {:.2}σ) | Masked {} future docs | {} verified citations\n  Causal Synthesis: {}",
        rep.symbol,
        y2,
        y10,
        liq.spread_2s10s_bps,
        liq.spread_3m10y_bps,
        liq.net_liquidity_trillions,
        liq.net_liquidity_roc_30d_pct,
        liq.macro_regime_bias,
        rag.pinned_bar_index,
        rag.bar_return_pct,
        rag.bar_sigma_z,
        rag.future_docs_masked,
        rag.citations.len(),
        rag.synthesis
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_headless_fix(
    symbol: &str,
    order_side: &str,
    order_qty: f64,
    limit_price: Option<f64>,
    hardware_enclave_mode: &str,
    internal_crossing_enabled: bool,
    sender_comp_id: &str,
    target_comp_id: &str,
    bars: usize,
) -> Result<FixGatewayReport, String> {
    let sym = if symbol.trim().is_empty() {
        "NASDAQ:NVDA"
    } else {
        symbol.trim()
    };
    let candles =
        load_or_generate_candles(sym, if bars == 0 { 180 } else { bars.max(24) }, 60, None)?;
    let req = FixGatewayRequest {
        symbol: sym.to_string(),
        sender_comp_id: if sender_comp_id.trim().is_empty() {
            "CANDEL_PROP_01".to_string()
        } else {
            sender_comp_id.trim().to_string()
        },
        target_comp_id: if target_comp_id.trim().is_empty() {
            "PRIME_ECN_NY4".to_string()
        } else {
            target_comp_id.trim().to_string()
        },
        order_side: if order_side.trim().is_empty() {
            "buy".to_string()
        } else {
            order_side.trim().to_string()
        },
        order_qty: if order_qty > 0.0 { order_qty } else { 500.0 },
        limit_price,
        internal_crossing_enabled,
        hardware_enclave_mode: if hardware_enclave_mode.trim().is_empty() {
            "fido2_yubikey".to_string()
        } else {
            hardware_enclave_mode.trim().to_string()
        },
    };
    run_fix_prop_gateway_suite(sym, &candles, &req)
}

pub fn format_fix_text(rep: &FixGatewayReport) -> String {
    let cro = &rep.cro_summary;
    let crossed_qty: f64 = cro.internal_crosses.iter().map(|c| c.crossed_qty).sum();
    let spread_saved: f64 = cro
        .internal_crosses
        .iter()
        .map(|c| c.spread_saved_usd)
        .sum();
    format!(
        "Candel FIX 4.4 Wire Session, Hardware Enclave & Prop CRO Mesh — {}\n  FIX Session : {} ({}) | {} verified Tag-10 frames\n  Enclave     : {} | Key {} | Verified={}\n  Prop CRO    : Netting {:.1}% | 99% VaR ${:.0} | 99% CVaR ${:.0} | Crossed {:.0} sh (${:.2} saved)",
        rep.symbol,
        rep.fix_version,
        rep.session_status,
        rep.wire_blotter.len(),
        rep.enclave.provider_label,
        rep.enclave.key_fingerprint_hex,
        rep.enclave.verified,
        cro.netting_efficiency_pct,
        cro.firm_var_99_usd,
        cro.firm_cvar_99_usd,
        crossed_qty,
        spread_saved
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LakeBenchmarkCliReport {
    pub symbol: String,
    pub bars: usize,
    pub mbo_replay: MboReplaySummary,
    pub cube_sweep: CubeSweepReport,
}

pub fn run_headless_lake_benchmark(
    symbol: &str,
    bars: usize,
    events_per_bar: usize,
    workgroup_size: u32,
) -> Result<LakeBenchmarkCliReport, String> {
    let sym = if symbol.trim().is_empty() {
        "BINANCE:BTCUSDT"
    } else {
        symbol.trim()
    };
    let eval_bars = if bars == 0 { 240 } else { bars.max(24) };
    let candles = load_or_generate_candles(sym, eval_bars, 60, None)?;

    let block = synthesize_mbo_session_from_candles(
        sym,
        &candles,
        if events_per_bar == 0 {
            32
        } else {
            events_per_bar
        },
    );
    let mbo_replay = block.replay_l3_microstructure()?;

    let mut cube_sweep = run_tiled_3d_sweep(&candles, &CubeSweepRequest::default(), None)?;
    let wg = if workgroup_size == 0 {
        64
    } else {
        workgroup_size
    };
    if wg != 64 {
        cube_sweep.wgsl_compute_shader = generate_wgsl_sweep_shader(wg);
    }

    Ok(LakeBenchmarkCliReport {
        symbol: sym.to_string(),
        bars: candles.len(),
        mbo_replay,
        cube_sweep,
    })
}

pub fn format_lake_text(rep: &LakeBenchmarkCliReport) -> String {
    let st = &rep.mbo_replay.stats;
    let sw = &rep.cube_sweep;
    let best_sharpe = sw.best_3d_plateau.as_ref().map_or(0.0, |c| c.sharpe_ratio);
    format!(
        "Candel .clake L3 MBO Lakehouse & WGSL 3D Cube Benchmark — {}\n  .clake Block : {} events | {} B -> {} B ({:.2}x ratio, {:.2} B/ev) | SHA256 {}...\n  L3 Replay    : Bid {:.2} / Ask {:.2} | OFI {:+.2} | Cancel/Fill {:.2}\n  3D WGSL Sweep: {} valid cells ({} bar evals) in {:.2} ms ({:.0} evals/s) | Best Plateau Sharpe {:.2}",
        rep.symbol,
        st.event_count,
        st.raw_struct_bytes,
        st.columnar_compressed_bytes,
        st.compression_ratio,
        st.bytes_per_event,
        &st.sha256_manifest[..16.min(st.sha256_manifest.len())],
        rep.mbo_replay.final_best_bid,
        rep.mbo_replay.final_best_ask,
        rep.mbo_replay.net_order_flow_imbalance,
        rep.mbo_replay.cancel_to_fill_ratio,
        sw.valid_cells,
        sw.total_bar_evaluations,
        sw.elapsed_ms,
        sw.bar_evaluations_per_sec,
        best_sharpe
    )
}
