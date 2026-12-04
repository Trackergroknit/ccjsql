// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 10 (`v4.0`) Autonomous Multi-Agent Quant Research Lab, Barra 6-Factor Risk Model,
//! and Pure-Rust `HMM` / `BOCPD` / `GELU`-`tanh` Tensor Regime Inference.
//!
//! 100% pure Rust (`candel-core`, `serde`, `serde_json` only) — compiles identically on native
//! multi-core servers, ARM64 edge nodes, and standalone `wasm32-unknown-unknown`.

pub mod discovery;
pub mod factors;
pub mod regime_ml;

use candel_core::Candle;
use serde::{Deserialize, Serialize};

/// Configuration payload for the 5-agent autonomous alpha discovery and risk/regime suite.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AlphaSuiteRequest {
    pub symbol: String,
    pub generations: usize,
    pub max_pbo_pct: f64,
    pub spread_stress_mult: f64,
}

impl Default for AlphaSuiteRequest {
    fn default() -> Self {
        Self {
            symbol: "NASDAQ:NVDA".to_string(),
            generations: 4,
            max_pbo_pct: 25.0,
            spread_stress_mult: 3.0,
        }
    }
}

/// Telemetry snapshot for one stage of the 5-Agent Closed-Loop Alpha Pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlphaAgentStageDto {
    pub stage_num: usize,
    pub agent_name: String,
    pub candidates_in: usize,
    pub candidates_out: usize,
    pub status_summary: String,
}

/// Concrete symbolic AST alpha candidate audited via Purged/Embargoed CPCV, DSR, and 3x L2 stress.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredAlphaCandidate {
    pub id: String,
    pub name: String,
    pub formula_expr: String,
    pub oos_sharpe: f64,
    pub deflated_sharpe_pct: f64,
    pub pbo_pct: f64,
    pub stressed_3x_sharpe: f64,
    pub annual_return_pct: f64,
    pub max_drawdown_pct: f64,
    pub promoted_shadow_paper: bool,
    pub candel_script: String,
}

/// Barra-style multi-factor OLS loading, t-statistic, annualized return attribution, and
/// post-Gram-Schmidt neutralized exposure.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactorExposureDto {
    pub factor_name: String,
    pub beta_loading: f64,
    pub t_stat: f64,
    pub return_contribution_pct: f64,
    pub neutralized_loading: f64,
}

/// Real-time 3-state Gaussian HMM, Adams & MacKay (2007) BOCPD, and 2-layer GELU/tanh Tensor MLP
/// directional conviction & position-sizing recommendation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegimeInferenceDto {
    pub current_regime: String,
    pub prob_low_vol_bull: f64,
    pub prob_balanced_mean_rev: f64,
    pub prob_high_vol_crisis: f64,
    pub bocpd_changepoint_prob: f64,
    pub tensor_mlp_conviction: f64,
    pub recommended_sizing_mult: f64,
}

/// Complete Phase 10 (`v4.0`) Autonomous Quant Research Lab output report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlphaSuiteReport {
    pub symbol: String,
    pub pipeline_stages: Vec<AlphaAgentStageDto>,
    pub candidates: Vec<DiscoveredAlphaCandidate>,
    pub winning_alpha: DiscoveredAlphaCandidate,
    pub factor_exposures: Vec<FactorExposureDto>,
    pub idiosyncratic_alpha_annual_pct: f64,
    pub information_ratio: f64,
    pub regime: RegimeInferenceDto,
}

/// Executes the closed-loop 5-agent alpha discovery lab, Barra 6-factor OLS + Gram-Schmidt
/// neutralization model, and 3-state Gaussian HMM / BOCPD / Tensor MLP regime inference over `candles`.
pub fn run_alpha_research_suite(
    symbol: &str,
    candles: &[Candle],
    req: &AlphaSuiteRequest,
) -> Result<AlphaSuiteReport, String> {
    let resolved_symbol = if !symbol.trim().is_empty() {
        symbol.trim().to_string()
    } else if !req.symbol.trim().is_empty() {
        req.symbol.trim().to_string()
    } else {
        "NASDAQ:NVDA".to_string()
    };

    let disc = discovery::run_discovery_pipeline(&resolved_symbol, candles, req)?;
    let barra = factors::analyze_barra_factors(candles, &disc.winning_returns)?;
    let regime = regime_ml::infer_market_regime(candles)?;

    Ok(AlphaSuiteReport {
        symbol: resolved_symbol,
        pipeline_stages: disc.stages,
        candidates: disc.candidates,
        winning_alpha: disc.winning_alpha,
        factor_exposures: barra.exposures,
        idiosyncratic_alpha_annual_pct: barra.idiosyncratic_alpha_annual_pct,
        information_ratio: barra.information_ratio,
        regime,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{generate_synthetic_candles, Price, Quantity};

    fn build_regime_candles(
        count: usize,
        drift_per_bar: f64,
        range_pct: f64,
        shock_at_tail: bool,
    ) -> Vec<Candle> {
        let mut out = Vec::with_capacity(count);
        let mut price = 140.0_f64;
        let base_ts = 1_765_000_000_000_000_000_i64;

        for i in 0..count {
            let cyc = ((i as f64) * 0.37).sin() * range_pct * 0.35;
            let (step_ret, bar_range) = if shock_at_tail && i + 4 >= count {
                (-0.045, range_pct * 5.5)
            } else {
                (drift_per_bar + cyc, range_pct)
            };
            let open = price;
            let close = (open * (1.0 + step_ret)).max(1.0);
            let hi = open.max(close) * (1.0 + 0.5 * bar_range);
            let lo = open.min(close) * (1.0 - 0.5 * bar_range);
            let vol = if shock_at_tail && i + 4 >= count {
                9_500.0
            } else {
                1_200.0 + ((i % 7) as f64) * 180.0
            };

            out.push(Candle {
                timestamp_ns: base_ts + (i as i64) * 3_600_000_000_000,
                open: Price::from_f64(open),
                high: Price::from_f64(hi),
                low: Price::from_f64(lo),
                close: Price::from_f64(close),
                volume: Quantity::from_f64(vol),
            });
            price = close;
        }
        out
    }

    fn assert_valid_candel_script_syntax(script: &str) {
        assert!(
            script.contains("let "),
            "emitted Candel Script must bind indicator series with `let`: {script}"
        );
        assert!(
            script.contains("plot("),
            "emitted Candel Script must contain `plot(...)`: {script}"
        );
        assert!(
            script.contains("signal_long("),
            "emitted Candel Script must contain `signal_long(...)`: {script}"
        );
        assert!(
            script.contains("signal_short("),
            "emitted Candel Script must contain `signal_short(...)`: {script}"
        );
        assert!(
            script.contains("\"#"),
            "emitted Candel Script plots must include hex color strings: {script}"
        );

        // Verify balanced parentheses and double quotes on every non-comment line
        let mut paren_depth = 0isize;
        for (line_idx, raw_line) in script.lines().enumerate() {
            let code = raw_line.split("//").next().unwrap_or("");
            let mut in_str = false;
            for ch in code.chars() {
                if ch == '"' {
                    in_str = !in_str;
                } else if !in_str {
                    if ch == '(' {
                        paren_depth += 1;
                    } else if ch == ')' {
                        paren_depth -= 1;
                        assert!(
                            paren_depth >= 0,
                            "unbalanced closing paren on line {}: {}",
                            line_idx + 1,
                            raw_line
                        );
                    }
                }
            }
            assert!(
                !in_str,
                "unterminated string literal on line {}: {}",
                line_idx + 1,
                raw_line
            );
        }
        assert_eq!(paren_depth, 0, "unbalanced parentheses in script: {script}");
    }

    #[test]
    fn request_defaults_and_serde_roundtrip() {
        let req: AlphaSuiteRequest = serde_json::from_str("{}").expect("empty JSON uses defaults");
        assert_eq!(req.symbol, "NASDAQ:NVDA");
        assert_eq!(req.generations, 4);
        assert!((req.max_pbo_pct - 25.0).abs() < 1e-12);
        assert!((req.spread_stress_mult - 3.0).abs() < 1e-12);
    }

    #[test]
    fn rejects_insufficient_candle_history() {
        let tiny = generate_synthetic_candles(10, 140.0, 60);
        let req = AlphaSuiteRequest::default();
        let err = run_alpha_research_suite("NASDAQ:NVDA", &tiny, &req)
            .expect_err("must reject < 24 candles");
        assert!(err.contains("insufficient"));
    }

    #[test]
    fn full_five_agent_pipeline_and_candel_script_emission() {
        let candles = generate_synthetic_candles(360, 145.0, 300);
        let req = AlphaSuiteRequest::default();
        let report =
            run_alpha_research_suite("NASDAQ:NVDA", &candles, &req).expect("suite succeeds");

        assert_eq!(report.symbol, "NASDAQ:NVDA");
        assert_eq!(report.pipeline_stages.len(), 5);
        for (idx, stage) in report.pipeline_stages.iter().enumerate() {
            assert_eq!(stage.stage_num, idx + 1);
            assert!(!stage.agent_name.is_empty());
            assert!(stage.candidates_in >= 1);
            assert!(stage.candidates_out >= 1);
            assert!(!stage.status_summary.is_empty());
        }

        // Stage 2 must evaluate 12+ concrete symbolic AST alpha candidates
        assert!(
            report.pipeline_stages[1].candidates_out >= 12,
            "expected >= 12 evolved AST candidates, got {}",
            report.pipeline_stages[1].candidates_out
        );
        assert!(report.candidates.len() >= 12);

        // Verify winning alpha and all candidates have finite metrics + valid Candel Script
        assert!(report.winning_alpha.promoted_shadow_paper);
        assert_eq!(report.winning_alpha.id, report.candidates[0].id);

        let promoted_count = report
            .candidates
            .iter()
            .filter(|c| c.promoted_shadow_paper)
            .count();
        assert!((1..=3).contains(&promoted_count));

        for cand in &report.candidates {
            assert!(cand.oos_sharpe.is_finite());
            assert!((0.0..=100.0).contains(&cand.deflated_sharpe_pct));
            assert!((0.0..=100.0).contains(&cand.pbo_pct));
            assert!(cand.stressed_3x_sharpe.is_finite());
            assert!(cand.annual_return_pct.is_finite());
            assert!(cand.max_drawdown_pct >= 0.0 && cand.max_drawdown_pct <= 100.0);
            // 3x spread stress cannot improve Sharpe relative to 1x spread on active strategies
            assert!(
                cand.stressed_3x_sharpe <= cand.oos_sharpe + 0.35,
                "3x stressed sharpe ({}) unexpectedly exceeded base OOS sharpe ({})",
                cand.stressed_3x_sharpe,
                cand.oos_sharpe
            );
            assert_valid_candel_script_syntax(&cand.candel_script);
        }

        // Full report must serialize & deserialize cleanly via serde_json
        let encoded = serde_json::to_string(&report).expect("serialize AlphaSuiteReport");
        let decoded: AlphaSuiteReport =
            serde_json::from_str(&encoded).expect("deserialize AlphaSuiteReport");
        assert_eq!(decoded.winning_alpha.id, report.winning_alpha.id);
    }

    #[test]
    fn barra_six_factor_regression_and_gram_schmidt_neutralization() {
        let candles = generate_synthetic_candles(320, 95_000.0, 60);
        let req = AlphaSuiteRequest {
            symbol: "BINANCE:BTCUSDT".to_string(),
            generations: 3,
            max_pbo_pct: 30.0,
            spread_stress_mult: 3.0,
        };
        let report =
            run_alpha_research_suite("BINANCE:BTCUSDT", &candles, &req).expect("suite succeeds");

        let expected_names = [
            "Market Beta",
            "Medium-Term Momentum",
            "Short-Term Reversal",
            "Residual Volatility",
            "Volume/Liquidity Turnover",
            "Carry / Drift",
        ];
        assert_eq!(report.factor_exposures.len(), 6);

        for (dto, &expected) in report.factor_exposures.iter().zip(expected_names.iter()) {
            assert_eq!(dto.factor_name, expected);
            assert!(dto.beta_loading.is_finite());
            assert!(dto.t_stat.is_finite());
            assert!(dto.return_contribution_pct.is_finite());
            assert!(
                dto.neutralized_loading.abs() <= 1e-6,
                "factor {} not neutralized via Gram-Schmidt: {}",
                dto.factor_name,
                dto.neutralized_loading
            );
        }

        assert!(report.idiosyncratic_alpha_annual_pct.is_finite());
        assert!(report.information_ratio.is_finite());
    }

    #[test]
    fn hmm_probabilities_sum_to_one_and_bocpd_mlp_respond_to_regimes() {
        // 1. Steady Low-Vol Bull Expansion
        let bull_candles = build_regime_candles(160, 0.0045, 0.0030, false);
        let bull_reg = regime_ml::infer_market_regime(&bull_candles).expect("bull regime");
        let bull_sum = bull_reg.prob_low_vol_bull
            + bull_reg.prob_balanced_mean_rev
            + bull_reg.prob_high_vol_crisis;
        assert!(
            (bull_sum - 1.0).abs() <= 1e-6,
            "HMM probabilities must sum to 1.0 +/- 1e-6, got {bull_sum}"
        );
        assert_eq!(bull_reg.current_regime, "Low-Vol Bull Expansion");
        assert!((0.0..=1.0).contains(&bull_reg.bocpd_changepoint_prob));
        assert!((-1.0..=1.0).contains(&bull_reg.tensor_mlp_conviction));
        assert!(bull_reg.tensor_mlp_conviction > 0.0);
        assert!((0.25..=1.50).contains(&bull_reg.recommended_sizing_mult));

        // 1b. Balanced Mean-Reversion (zero drift, two-sided range oscillation)
        let bal_candles = build_regime_candles(160, 0.0, 0.0065, false);
        let bal_reg = regime_ml::infer_market_regime(&bal_candles).expect("balanced regime");
        let bal_sum = bal_reg.prob_low_vol_bull
            + bal_reg.prob_balanced_mean_rev
            + bal_reg.prob_high_vol_crisis;
        assert!(
            (bal_sum - 1.0).abs() <= 1e-6,
            "HMM probabilities must sum to 1.0 +/- 1e-6, got {bal_sum}"
        );
        assert_eq!(bal_reg.current_regime, "Balanced Mean-Reversion");

        // 2. Sudden High-Vol Crisis / Liquidation shock at tail
        let crisis_candles = build_regime_candles(160, 0.0010, 0.0040, true);
        let crisis_reg = regime_ml::infer_market_regime(&crisis_candles).expect("crisis regime");
        let crisis_sum = crisis_reg.prob_low_vol_bull
            + crisis_reg.prob_balanced_mean_rev
            + crisis_reg.prob_high_vol_crisis;
        assert!(
            (crisis_sum - 1.0).abs() <= 1e-6,
            "HMM probabilities must sum to 1.0 +/- 1e-6, got {crisis_sum}"
        );
        assert_eq!(crisis_reg.current_regime, "High-Vol Crisis / Liquidation");
        assert!((0.0..=1.0).contains(&crisis_reg.bocpd_changepoint_prob));
        assert!(
            crisis_reg.bocpd_changepoint_prob > bull_reg.bocpd_changepoint_prob,
            "BOCPD changepoint probability must spike on abrupt tail liquidation ({} vs {})",
            crisis_reg.bocpd_changepoint_prob,
            bull_reg.bocpd_changepoint_prob
        );
        assert!((-1.0..=1.0).contains(&crisis_reg.tensor_mlp_conviction));
        assert!((0.25..=1.50).contains(&crisis_reg.recommended_sizing_mult));
        assert!(
            crisis_reg.recommended_sizing_mult < bull_reg.recommended_sizing_mult,
            "crisis sizing ({}) must be defensive relative to low-vol bull ({})",
            crisis_reg.recommended_sizing_mult,
            bull_reg.recommended_sizing_mult
        );
    }

    #[test]
    fn emitted_candel_scripts_use_only_supported_studio_builtins() {
        let allowed_calls = [
            "sma",
            "ema",
            "wma",
            "rsi",
            "atr",
            "highest",
            "lowest",
            "crossover",
            "crossunder",
            "abs",
            "min",
            "max",
            "nz",
            "stdev",
            "bb_upper",
            "bb_lower",
            "vwap",
            "iff",
            "plot",
            "hline",
            "signal_long",
            "signal_short",
            "exit_position",
            "signal_exit",
            "alert",
        ];

        let candles = generate_synthetic_candles(240, 210.0, 60);
        let req = AlphaSuiteRequest::default();
        let report = run_alpha_research_suite("NASDAQ:NVDA", &candles, &req).expect("suite ok");

        for cand in &report.candidates {
            for raw_line in cand.candel_script.lines() {
                let code = raw_line.split("//").next().unwrap_or("");
                // Strip string literals before scanning `ident(` function invocations
                let mut stripped = String::new();
                let mut in_str = false;
                for ch in code.chars() {
                    if ch == '"' {
                        in_str = !in_str;
                    } else if !in_str {
                        stripped.push(ch);
                    }
                }
                let bytes = stripped.as_bytes();
                let mut idx = 0;
                while idx < bytes.len() {
                    if bytes[idx].is_ascii_alphabetic() || bytes[idx] == b'_' {
                        let start = idx;
                        while idx < bytes.len()
                            && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_')
                        {
                            idx += 1;
                        }
                        let ident = &stripped[start..idx];
                        let mut look = idx;
                        while look < bytes.len() && bytes[look].is_ascii_whitespace() {
                            look += 1;
                        }
                        let keywords = ["and", "or", "not", "if"];
                        if look < bytes.len() && bytes[look] == b'(' && !keywords.contains(&ident) {
                            assert!(
                                allowed_calls.contains(&ident),
                                "unsupported Candel Script function `{ident}` in candidate {}: {}",
                                cand.id,
                                cand.candel_script
                            );
                        }
                    } else {
                        idx += 1;
                    }
                }
            }
        }
    }

    #[test]
    fn deterministic_reproducibility_and_flat_series_numerical_stability() {
        let candles = generate_synthetic_candles(180, 132.5, 300);
        let req = AlphaSuiteRequest::default();
        let r1 = run_alpha_research_suite("", &candles, &req).expect("run 1");
        let r2 = run_alpha_research_suite("NASDAQ:NVDA", &candles, &req).expect("run 2");

        assert_eq!(r1.symbol, "NASDAQ:NVDA");
        assert_eq!(r1.winning_alpha.id, r2.winning_alpha.id);
        assert!((r1.winning_alpha.oos_sharpe - r2.winning_alpha.oos_sharpe).abs() < 1e-12);
        assert!((r1.regime.prob_low_vol_bull - r2.regime.prob_low_vol_bull).abs() < 1e-12);

        // Flat / zero-variance edge case (minimum 24 bars) must never emit NaN/Inf
        let flat: Vec<Candle> = (0..28)
            .map(|i| Candle {
                timestamp_ns: 1_765_000_000_000_000_000 + i * 60_000_000_000,
                open: Price::from_f64(100.0),
                high: Price::from_f64(100.0),
                low: Price::from_f64(100.0),
                close: Price::from_f64(100.0),
                volume: Quantity::from_f64(50.0),
            })
            .collect();
        let flat_rep = run_alpha_research_suite("NYSE:FLAT", &flat, &req).expect("flat bars ok");
        let prob_sum = flat_rep.regime.prob_low_vol_bull
            + flat_rep.regime.prob_balanced_mean_rev
            + flat_rep.regime.prob_high_vol_crisis;
        assert!((prob_sum - 1.0).abs() <= 1e-6);
        assert!(flat_rep.idiosyncratic_alpha_annual_pct.is_finite());
        assert!(flat_rep.information_ratio.is_finite());
        let json = serde_json::to_string(&flat_rep).expect("flat report must serialize cleanly");
        assert!(!json.contains("NaN") && !json.contains("null"));
    }
}
