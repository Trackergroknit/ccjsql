// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::context::{build_market_context, MarketRegime};
use candel_core::{Candle, ChartState, Symbol, Timeframe};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanRule {
    Breakout,
    OversoldReversal,
    SqueezeExpansion,
    TrendPullback,
    HighMomentum,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannerHit {
    pub symbol: String,
    pub rule: ScanRule,
    pub score: f32,
    pub last_price: f64,
    pub reason: String,
}

/// 24/7 Semantic Market Scanner evaluating structured price/volatility regimes across symbols.
pub struct MarketScanner;

impl MarketScanner {
    pub fn scan(universe: &[(Symbol, Timeframe, Vec<Candle>)], rule: ScanRule) -> Vec<ScannerHit> {
        let mut hits = Vec::new();
        for (symbol, tf, candles) in universe {
            if candles.len() < 30 {
                continue;
            }
            let state = ChartState {
                symbol: symbol.clone(),
                timeframe: *tf,
                ..Default::default()
            };
            let ctx = build_market_context(&state, candles, 60, None);
            let ind = &ctx.indicators;
            let last = ctx.last_price;

            let matched: Option<(f32, String)> = match rule {
                ScanRule::Breakout => {
                    if last >= ctx.window_high * 0.996 {
                        Some((
                            0.85,
                            format!("Trading at/above 60-bar high ({:.2})", ctx.window_high),
                        ))
                    } else {
                        None
                    }
                }
                ScanRule::OversoldReversal => {
                    let rsi = ind.rsi14.unwrap_or(50.0);
                    if rsi <= 34.0 {
                        Some((0.82, format!("Oversold RSI ({rsi:.1}) near swing support")))
                    } else {
                        None
                    }
                }
                ScanRule::SqueezeExpansion => {
                    if let (Some(u), Some(l), Some(m)) = (ind.bb_upper, ind.bb_lower, ind.bb_middle)
                    {
                        let width = if m > 0.0 { (u - l) / m } else { 1.0 };
                        if width < 0.035 {
                            Some((
                                0.78,
                                format!(
                                    "Tight Bollinger squeeze ({:.2}% bandwidth)",
                                    width * 100.0
                                ),
                            ))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                ScanRule::TrendPullback => {
                    if let (Some(e20), Some(e50)) = (ind.ema20, ind.ema50) {
                        if e20 > e50 && ((last - e20).abs() / last.max(1e-9)) < 0.008 {
                            Some((0.80, "Uptrend pullback directly into EMA20 support".into()))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                ScanRule::HighMomentum => {
                    if matches!(ind.regime, Some(MarketRegime::StrongTrend))
                        && ctx.window_change_pct.abs() > 1.5
                    {
                        Some((
                            0.84,
                            format!(
                                "Strong trend regime ({:+.2}% window move)",
                                ctx.window_change_pct
                            ),
                        ))
                    } else {
                        None
                    }
                }
            };

            if let Some((score, reason)) = matched {
                hits.push(ScannerHit {
                    symbol: format!("{}:{}", symbol.exchange, symbol.ticker),
                    rule,
                    score,
                    last_price: last,
                    reason,
                });
            }
        }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Price, Quantity};

    #[test]
    fn scanner_detects_breakout_symbol() {
        let candles: Vec<Candle> = (0..60)
            .map(|i| {
                let p = 100.0 + (i as f64) * 0.5;
                Candle {
                    timestamp_ns: (i as i64) * 60_000_000_000,
                    open: Price::from_f64(p - 0.1),
                    high: Price::from_f64(p + 0.2),
                    low: Price::from_f64(p - 0.2),
                    close: Price::from_f64(p),
                    volume: Quantity::from_f64(500.0),
                }
            })
            .collect();
        let sym = Symbol::new("BINANCE", "BTCUSDT");
        let hits = MarketScanner::scan(
            &[(sym, Timeframe::Minutes(15), candles)],
            ScanRule::Breakout,
        );
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].symbol, "BINANCE:BTCUSDT");
    }
}
