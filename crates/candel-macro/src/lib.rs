// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 11 (`v4.1`–`v4.5`): Macro, Sovereign Yield Curves, Point-in-Time Filings & On-Chain
//! Microstructure, and Zero-Lookahead Candle-Pinned Temporal Vector RAG (`candel-macro`).

pub mod curves;
pub mod filings_onchain;
pub mod temporal_rag;

pub use curves::{
    apply_curve_shock_pct, build_curves_and_liquidity, svensson_yield_pct, BENCHMARK_TENORS,
};
pub use filings_onchain::is_crypto_symbol;

use candel_core::Candle;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroSuiteRequest {
    pub symbol: String,
    pub curve_shock_bps: f64,
    pub query_bar_index: Option<usize>,
    pub rag_query: String,
}

impl Default for MacroSuiteRequest {
    fn default() -> Self {
        Self {
            symbol: "NASDAQ:NVDA".to_string(),
            curve_shock_bps: 0.0,
            query_bar_index: None,
            rag_query: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YieldTenorPointDto {
    pub tenor_label: String,
    pub years: f64,
    pub ust_yield_pct: f64,
    pub shocked_yield_pct: f64,
    pub bund_yield_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetLiquidityTelemetryDto {
    pub fed_balance_sheet_trillions: f64,
    pub tga_balance_trillions: f64,
    pub rrp_facility_trillions: f64,
    pub net_liquidity_trillions: f64,
    pub net_liquidity_roc_30d_pct: f64,
    pub spread_2s10s_bps: f64,
    pub spread_3m10y_bps: f64,
    pub sofr_iorb_spread_bps: f64,
    pub macro_regime_bias: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointInTimeEventDto {
    pub timestamp_ns: i64,
    pub source_kind: String,
    pub headline: String,
    pub metric_badge: String,
    pub impact_zscore: f64,
    pub sentiment_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemporalRagCitationDto {
    pub doc_id: String,
    pub source_tag: String,
    pub published_ts_ns: i64,
    pub cosine_similarity: f64,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemporalRagExplainDto {
    pub pinned_bar_index: usize,
    pub pinned_timestamp_ns: i64,
    pub bar_return_pct: f64,
    pub bar_sigma_z: f64,
    pub future_docs_masked: usize,
    pub synthesis: String,
    pub citations: Vec<TemporalRagCitationDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MacroSuiteReport {
    pub symbol: String,
    pub nss_params: [f64; 6],
    pub yield_curve: Vec<YieldTenorPointDto>,
    pub liquidity: NetLiquidityTelemetryDto,
    pub pit_events: Vec<PointInTimeEventDto>,
    pub temporal_rag: TemporalRagExplainDto,
}

/// Runs the full Phase 11 Macro & Fundamental Intelligence Suite on `candles`:
/// 1. Svensson (`NSS`) 6-parameter US Treasury & ECB German Bund yield curves + scenario shock,
/// 2. Federal Reserve Net Liquidity (`Fed BS - TGA - ON RRP`) & money-market regime spreads,
/// 3. Point-in-Time (`as-reported`) SEC EDGAR or On-Chain Smart-Money event timeline,
/// 4. Zero-Lookahead Candle-Pinned Temporal Vector RAG causal synthesis & citations.
pub fn run_macro_intelligence_suite(
    symbol: &str,
    candles: &[Candle],
    req: &MacroSuiteRequest,
) -> Result<MacroSuiteReport, String> {
    if candles.is_empty() {
        return Err("candles slice must not be empty for macro intelligence suite".to_string());
    }
    if !req.curve_shock_bps.is_finite() {
        return Err("curve_shock_bps must be a finite number".to_string());
    }

    let resolved_symbol = if !symbol.trim().is_empty() {
        symbol.trim().to_string()
    } else if !req.symbol.trim().is_empty() {
        req.symbol.trim().to_string()
    } else {
        "NASDAQ:NVDA".to_string()
    };

    let (nss_params, yield_curve, liquidity) =
        curves::build_curves_and_liquidity(candles, req.curve_shock_bps);
    let (pit_events, corpus) =
        filings_onchain::build_pit_events_and_corpus(&resolved_symbol, candles);
    let temporal_rag = temporal_rag::run_temporal_vector_rag(
        &resolved_symbol,
        candles,
        &corpus,
        req.query_bar_index,
        &req.rag_query,
    );

    Ok(MacroSuiteReport {
        symbol: resolved_symbol,
        nss_params,
        yield_curve,
        liquidity,
        pit_events,
        temporal_rag,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{generate_synthetic_candles, Price, Quantity};

    fn sample_candles_with_spike(count: usize, spike_at: usize, spike_pct: f64) -> Vec<Candle> {
        let mut candles = generate_synthetic_candles(count, 135.0, 3_600);
        if spike_at < candles.len() {
            let base = candles[spike_at].open.to_f64();
            let spiked_close = base * (1.0 + spike_pct);
            candles[spike_at].close = Price::from_f64(spiked_close);
            candles[spike_at].high = Price::from_f64(base.max(spiked_close) * 1.005);
            candles[spike_at].low = Price::from_f64(base.min(spiked_close) * 0.995);
            candles[spike_at].volume = Quantity::from_f64(4_800.0);
        }
        candles
    }

    #[test]
    fn svensson_lhopital_limit_and_asymptotic_math_hold() {
        let params = [4.55, -0.20, -0.60, 0.28, 1.65, 7.40];
        let y_zero = svensson_yield_pct(0.0, &params);
        let expected_zero = params[0] + params[1];
        assert!(
            (y_zero - expected_zero).abs() < 1e-12,
            "exact L'Hopital limit y(0) = beta0 + beta1 failed: {y_zero} vs {expected_zero}"
        );

        // Continuity right above 0 via Maclaurin branch and standard branch
        let y_tiny = svensson_yield_pct(1e-9, &params);
        let y_small = svensson_yield_pct(1e-5, &params);
        assert!((y_tiny - expected_zero).abs() < 1e-7);
        assert!((y_small - expected_zero).abs() < 1e-4);

        // Long-maturity asymptote lim_{m -> inf} y(m) = beta0
        let y_very_long = svensson_yield_pct(5_000.0, &params);
        assert!((y_very_long - params[0]).abs() < 1e-3);
    }

    #[test]
    fn yield_curve_tenors_benchmarks_and_shock_steepening_work() {
        let candles = generate_synthetic_candles(120, 140.0, 3_600);
        let base_req = MacroSuiteRequest::default();
        let base_rep =
            run_macro_intelligence_suite("NASDAQ:NVDA", &candles, &base_req).expect("base suite");

        let expected_labels = ["1M", "3M", "6M", "1Y", "2Y", "5Y", "10Y", "20Y", "30Y"];
        let actual_labels: Vec<&str> = base_rep
            .yield_curve
            .iter()
            .map(|p| p.tenor_label.as_str())
            .collect();
        assert_eq!(actual_labels, expected_labels);

        for pt in &base_rep.yield_curve {
            assert!(
                (3.80..=5.10).contains(&pt.ust_yield_pct),
                "UST yield out of benchmark band: {}",
                pt.ust_yield_pct
            );
            assert!(
                (1.80..=3.00).contains(&pt.bund_yield_pct),
                "ECB Bund yield out of benchmark band: {}",
                pt.bund_yield_pct
            );
            assert!((pt.shocked_yield_pct - pt.ust_yield_pct).abs() < 1e-12);
        }

        // +150 bps hawkish shock shifts short end more than long end -> bear-flattening / inversion
        let hike_req = MacroSuiteRequest {
            curve_shock_bps: 150.0,
            ..MacroSuiteRequest::default()
        };
        let hike_rep =
            run_macro_intelligence_suite("NASDAQ:NVDA", &candles, &hike_req).expect("hike suite");
        let short_shift =
            hike_rep.yield_curve[0].shocked_yield_pct - hike_rep.yield_curve[0].ust_yield_pct;
        let long_shift =
            hike_rep.yield_curve[8].shocked_yield_pct - hike_rep.yield_curve[8].ust_yield_pct;
        assert!(short_shift > long_shift && long_shift > 0.90);
        assert!(hike_rep.liquidity.spread_2s10s_bps < base_rep.liquidity.spread_2s10s_bps);
        assert_eq!(
            hike_rep.liquidity.macro_regime_bias,
            "Inversion & Tightening"
        );
    }

    #[test]
    fn net_liquidity_identity_and_spread_formulas_are_exact() {
        let candles = generate_synthetic_candles(80, 520.0, 3_600);
        let req = MacroSuiteRequest {
            symbol: "NYSE:SPY".to_string(),
            curve_shock_bps: -125.0,
            query_bar_index: None,
            rag_query: String::new(),
        };
        let rep = run_macro_intelligence_suite("NYSE:SPY", &candles, &req).expect("spy suite");
        let liq = &rep.liquidity;

        let expected_net = liq.fed_balance_sheet_trillions
            - liq.tga_balance_trillions
            - liq.rrp_facility_trillions;
        assert!((liq.net_liquidity_trillions - expected_net).abs() < 1e-12);

        let y3m = rep
            .yield_curve
            .iter()
            .find(|p| p.tenor_label == "3M")
            .unwrap()
            .shocked_yield_pct;
        let y2y = rep
            .yield_curve
            .iter()
            .find(|p| p.tenor_label == "2Y")
            .unwrap()
            .shocked_yield_pct;
        let y10y = rep
            .yield_curve
            .iter()
            .find(|p| p.tenor_label == "10Y")
            .unwrap()
            .shocked_yield_pct;

        assert!((liq.spread_2s10s_bps - (y10y - y2y) * 100.0).abs() < 1e-9);
        assert!((liq.spread_3m10y_bps - (y10y - y3m) * 100.0).abs() < 1e-9);
        assert!(matches!(
            liq.macro_regime_bias.as_str(),
            "Liquidity Expansion" | "Neutral / QT Glide" | "Inversion & Tightening"
        ));
    }

    #[test]
    fn equities_vs_crypto_point_in_time_routing_emits_domain_events() {
        let candles = sample_candles_with_spike(100, 52, 0.065);
        let eq_rep =
            run_macro_intelligence_suite("NASDAQ:NVDA", &candles, &MacroSuiteRequest::default())
                .expect("equity suite");
        assert!(!is_crypto_symbol("NASDAQ:NVDA"));
        assert!(eq_rep
            .pit_events
            .iter()
            .any(|e| e.source_kind == "SEC 10-Q"));
        assert!(eq_rep.pit_events.iter().any(|e| e.source_kind == "SEC 8-K"));
        assert!(eq_rep
            .pit_events
            .iter()
            .any(|e| e.source_kind == "SEC Form 4"));
        assert!(eq_rep.pit_events.iter().any(|e| e.source_kind == "SEC 13F"));
        assert!(eq_rep
            .pit_events
            .iter()
            .all(|e| (-1.0..=1.0).contains(&e.sentiment_score)));

        let crypto_rep = run_macro_intelligence_suite(
            "HYPERLIQUID:SOL-PERP",
            &candles,
            &MacroSuiteRequest::default(),
        )
        .expect("crypto suite");
        assert!(is_crypto_symbol("HYPERLIQUID:SOL-PERP"));
        assert!(is_crypto_symbol("BINANCE:BTCUSDT"));
        assert!(crypto_rep
            .pit_events
            .iter()
            .any(|e| e.source_kind == "Hyperliquid Whale"));
        assert!(crypto_rep
            .pit_events
            .iter()
            .any(|e| e.source_kind == "CEX+DEX OI"));
        assert!(crypto_rep
            .pit_events
            .iter()
            .all(|e| (-1.0..=1.0).contains(&e.sentiment_score)));
    }

    #[test]
    fn temporal_rag_auto_pins_spike_and_enforces_hard_zero_lookahead_gate() {
        let candles = sample_candles_with_spike(100, 48, 0.085);
        let rep = run_macro_intelligence_suite(
            "NASDAQ:NVDA",
            &candles,
            &MacroSuiteRequest {
                rag_query: "10-Q XBRL revenue gross margin surprise".to_string(),
                ..MacroSuiteRequest::default()
            },
        )
        .expect("rag suite");

        assert_eq!(rep.temporal_rag.pinned_bar_index, 48);
        assert_eq!(
            rep.temporal_rag.pinned_timestamp_ns,
            candles[48].timestamp_ns
        );
        assert!(
            rep.temporal_rag.future_docs_masked > 0,
            "auto-pinned bar in first 80% must mask post-bar future documents"
        );
        assert!(!rep.temporal_rag.citations.is_empty());
        assert!(rep.temporal_rag.citations.len() <= 4);

        // STRICT ZERO-LOOKAHEAD INVARIANT: no citation may post-date pinned_timestamp_ns
        for cit in &rep.temporal_rag.citations {
            assert!(
                cit.published_ts_ns <= rep.temporal_rag.pinned_timestamp_ns,
                "LOOKAHEAD LEAK: citation {} ts {} > pinned ts {}",
                cit.doc_id,
                cit.published_ts_ns,
                rep.temporal_rag.pinned_timestamp_ns
            );
            assert!((0.0..=1.0).contains(&cit.cosine_similarity));
        }

        // Relevant 10-Q query should rank the 10-Q disclosure at the top
        assert_eq!(rep.temporal_rag.citations[0].source_tag, "SEC 10-Q");
        assert!(rep.temporal_rag.synthesis.contains("NASDAQ:NVDA"));
    }

    #[test]
    fn temporal_rag_monotonic_masking_across_early_mid_and_final_bars() {
        let candles = sample_candles_with_spike(60, 30, -0.072);

        let early = run_macro_intelligence_suite(
            "BINANCE:BTCUSDT",
            &candles,
            &MacroSuiteRequest {
                query_bar_index: Some(0),
                ..MacroSuiteRequest::default()
            },
        )
        .expect("early pin");
        assert_eq!(early.temporal_rag.pinned_bar_index, 0);
        assert!(early
            .temporal_rag
            .citations
            .iter()
            .all(|c| c.published_ts_ns <= candles[0].timestamp_ns));

        let mid = run_macro_intelligence_suite(
            "BINANCE:BTCUSDT",
            &candles,
            &MacroSuiteRequest {
                query_bar_index: Some(25),
                ..MacroSuiteRequest::default()
            },
        )
        .expect("mid pin");

        // Out-of-range query_bar_index clamps cleanly to candles.len() - 1 where 0 docs are future
        let late_clamped = run_macro_intelligence_suite(
            "BINANCE:BTCUSDT",
            &candles,
            &MacroSuiteRequest {
                query_bar_index: Some(9_999),
                ..MacroSuiteRequest::default()
            },
        )
        .expect("clamped pin");

        assert_eq!(late_clamped.temporal_rag.pinned_bar_index, 59);
        assert_eq!(late_clamped.temporal_rag.future_docs_masked, 0);
        assert!(early.temporal_rag.future_docs_masked > mid.temporal_rag.future_docs_masked);
        assert!(mid.temporal_rag.future_docs_masked > late_clamped.temporal_rag.future_docs_masked);
    }

    #[test]
    fn snake_case_json_contract_and_error_handling_roundtrip() {
        let empty_err =
            run_macro_intelligence_suite("NASDAQ:NVDA", &[], &MacroSuiteRequest::default());
        assert!(empty_err.is_err());

        let nan_err = run_macro_intelligence_suite(
            "NASDAQ:NVDA",
            &generate_synthetic_candles(12, 100.0, 60),
            &MacroSuiteRequest {
                curve_shock_bps: f64::NAN,
                ..MacroSuiteRequest::default()
            },
        );
        assert!(nan_err.is_err());

        // Partial JSON deserializes with #[serde(default)] defaults
        let req: MacroSuiteRequest = serde_json::from_str(r#"{"curve_shock_bps": -25.0}"#).unwrap();
        assert_eq!(req.symbol, "NASDAQ:NVDA");
        assert_eq!(req.curve_shock_bps, -25.0);
        assert_eq!(req.query_bar_index, None);
        assert!(req.rag_query.is_empty());

        let candles = sample_candles_with_spike(24, 10, 0.04);
        let rep = run_macro_intelligence_suite("", &candles, &req).expect("fallback symbol");
        assert_eq!(rep.symbol, "NASDAQ:NVDA");

        let json_val = serde_json::to_value(&rep).expect("serialize report");
        assert!(json_val.get("nss_params").is_some());
        assert!(json_val.get("yield_curve").is_some());
        assert!(json_val.get("liquidity").is_some());
        assert!(json_val.get("pit_events").is_some());
        assert!(json_val.get("temporal_rag").is_some());

        let roundtrip: MacroSuiteReport =
            serde_json::from_value(json_val).expect("deserialize report");
        assert_eq!(roundtrip.yield_curve.len(), 9);
    }

    #[test]
    fn single_candle_degenerate_slice_succeeds_without_panicking() {
        let single = generate_synthetic_candles(1, 250.0, 60);
        let rep = run_macro_intelligence_suite(
            "COINBASE:ETH-USD",
            &single,
            &MacroSuiteRequest::default(),
        )
        .expect("single candle suite");
        assert_eq!(rep.temporal_rag.pinned_bar_index, 0);
        assert_eq!(rep.temporal_rag.future_docs_masked, 0);
        assert!(!rep.pit_events.is_empty());
        assert!(!rep.temporal_rag.citations.is_empty());
    }
}
