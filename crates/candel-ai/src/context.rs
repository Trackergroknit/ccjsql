// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_compute::{Adx, Atr, BollingerBands, Ema, Macd, Rsi, Supertrend, Vwap};
use candel_core::{Actor, Candle, ChartState};
use serde::{Deserialize, Serialize};

/// Compact OHLCV bar representation for token-efficient LLM prompts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactCandle {
    pub ts: i64,
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
    pub v: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarketRegime {
    StrongTrend,
    Trending,
    Ranging,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwingPoint {
    pub kind: String,
    pub timestamp_ns: i64,
    pub price: f64,
    pub bar_index: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IndicatorSnapshot {
    pub ema20: Option<f64>,
    pub ema50: Option<f64>,
    pub rsi14: Option<f64>,
    pub macd: Option<f64>,
    pub macd_signal: Option<f64>,
    pub macd_histogram: Option<f64>,
    pub bb_upper: Option<f64>,
    pub bb_middle: Option<f64>,
    pub bb_lower: Option<f64>,
    pub bb_percent_b: Option<f64>,
    pub atr14: Option<f64>,
    pub vwap: Option<f64>,
    pub supertrend_value: Option<f64>,
    pub supertrend_bullish: Option<bool>,
    pub adx14: Option<f64>,
    pub plus_di: Option<f64>,
    pub minus_di: Option<f64>,
    pub regime: Option<MarketRegime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExistingDrawingSummary {
    pub id: String,
    pub layer_id: String,
    pub author: String,
    pub tool: String,
    pub label: Option<String>,
}

/// Dual-modal market context: exact numerical OHLCV/indicators/swings + optional framebuffer PNG snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketContext {
    pub symbol: String,
    pub timeframe: String,
    pub chart_type: String,
    pub last_price: f64,
    pub window_high: f64,
    pub window_low: f64,
    pub window_change_pct: f64,
    pub bar_count: usize,
    pub indicators: IndicatorSnapshot,
    pub swing_highs: Vec<SwingPoint>,
    pub swing_lows: Vec<SwingPoint>,
    pub recent_candles: Vec<CompactCandle>,
    pub existing_drawings: Vec<ExistingDrawingSummary>,
    /// Optional base64-encoded PNG screenshot of the live `wgpu` chart viewport.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart_image_png_base64: Option<String>,
}

/// Builds a high-signal, coordinate-grounded `MarketContext` from chart state and candles.
pub fn build_market_context(
    state: &ChartState,
    candles: &[Candle],
    recent_limit: usize,
    chart_image_png_base64: Option<String>,
) -> MarketContext {
    let mut ema20 = Ema::new(20);
    let mut ema50 = Ema::new(50);
    let mut rsi14 = Rsi::new(14);
    let mut macd = Macd::new(12, 26, 9);
    let mut bb20 = BollingerBands::new(20, 2.0);
    let mut atr14 = Atr::new(14);
    let mut vwap = Vwap::new(None);
    let mut supertrend = Supertrend::new(10, 3.0);
    let mut adx14 = Adx::new(14);

    let mut snap = IndicatorSnapshot::default();
    for c in candles {
        let close = c.close.to_f64();
        snap.ema20 = ema20.update(close);
        snap.ema50 = ema50.update(close);
        snap.rsi14 = rsi14.update(close);
        if let Some(m) = macd.update(close) {
            snap.macd = Some(m.macd);
            snap.macd_signal = m.signal;
            snap.macd_histogram = m.histogram;
        }
        if let Some(b) = bb20.update(close) {
            snap.bb_upper = Some(b.upper);
            snap.bb_middle = Some(b.middle);
            snap.bb_lower = Some(b.lower);
            snap.bb_percent_b = Some(b.percent_b);
        }
        snap.atr14 = atr14.update(c);
        if let Some(v) = vwap.update(c) {
            snap.vwap = Some(v.vwap);
        }
        if let Some(st) = supertrend.update(c) {
            snap.supertrend_value = Some(st.value);
            snap.supertrend_bullish = Some(st.is_bullish);
        }
        if let Some(a) = adx14.update(c) {
            snap.plus_di = Some(a.plus_di);
            snap.minus_di = Some(a.minus_di);
            snap.adx14 = a.adx;
            snap.regime = a.adx.map(|v| {
                if v >= 35.0 {
                    MarketRegime::StrongTrend
                } else if v >= 20.0 {
                    MarketRegime::Trending
                } else {
                    MarketRegime::Ranging
                }
            });
        }
    }

    let window_len = recent_limit.clamp(10, 120).min(candles.len());
    let start = candles.len().saturating_sub(window_len);
    let slice = &candles[start..];

    let last_price = slice.last().map(|c| c.close.to_f64()).unwrap_or(0.0);
    let first_open = slice.first().map(|c| c.open.to_f64()).unwrap_or(0.0);
    let window_high = slice
        .iter()
        .map(|c| c.high.to_f64())
        .fold(f64::NEG_INFINITY, f64::max);
    let window_low = slice
        .iter()
        .map(|c| c.low.to_f64())
        .fold(f64::INFINITY, f64::min);
    let window_change_pct = if first_open.abs() > 1e-12 {
        ((last_price - first_open) / first_open) * 100.0
    } else {
        0.0
    };

    let (swing_highs, swing_lows) = detect_swings(slice, start, 3);

    let recent_candles = slice
        .iter()
        .map(|c| CompactCandle {
            ts: c.timestamp_ns,
            o: round4(c.open.to_f64()),
            h: round4(c.high.to_f64()),
            l: round4(c.low.to_f64()),
            c: round4(c.close.to_f64()),
            v: round4(c.volume.to_f64()),
        })
        .collect();

    let existing_drawings = state
        .drawings
        .values()
        .map(|d| ExistingDrawingSummary {
            id: d.id.to_string(),
            layer_id: d.layer_id.clone(),
            author: match &d.author {
                Actor::Human => "human".into(),
                Actor::Ai { agent_id, .. } => format!("ai:{agent_id}"),
            },
            tool: format!("{:?}", d.tool),
            label: d.style.label.clone(),
        })
        .collect();

    MarketContext {
        symbol: state.symbol.to_string(),
        timeframe: state.timeframe.label(),
        chart_type: format!("{:?}", state.chart_type),
        last_price: round4(last_price),
        window_high: if window_high.is_finite() {
            round4(window_high)
        } else {
            0.0
        },
        window_low: if window_low.is_finite() {
            round4(window_low)
        } else {
            0.0
        },
        window_change_pct: round4(window_change_pct),
        bar_count: candles.len(),
        indicators: snap,
        swing_highs,
        swing_lows,
        recent_candles,
        existing_drawings,
        chart_image_png_base64,
    }
}

fn detect_swings(
    slice: &[Candle],
    offset: usize,
    radius: usize,
) -> (Vec<SwingPoint>, Vec<SwingPoint>) {
    let mut highs = Vec::new();
    let mut lows = Vec::new();
    if slice.len() < radius * 2 + 1 {
        return (highs, lows);
    }

    for i in radius..(slice.len() - radius) {
        let c = slice[i];
        let is_high = (i - radius..=i + radius)
            .filter(|&j| j != i)
            .all(|j| slice[j].high <= c.high);
        if is_high {
            highs.push(SwingPoint {
                kind: "swing_high".into(),
                timestamp_ns: c.timestamp_ns,
                price: round4(c.high.to_f64()),
                bar_index: offset + i,
            });
        }
        let is_low = (i - radius..=i + radius)
            .filter(|&j| j != i)
            .all(|j| slice[j].low >= c.low);
        if is_low {
            lows.push(SwingPoint {
                kind: "swing_low".into(),
                timestamp_ns: c.timestamp_ns,
                price: round4(c.low.to_f64()),
                bar_index: offset + i,
            });
        }
    }

    // Keep the most recent 6 swing highs and 6 swing lows for prompt brevity
    if highs.len() > 6 {
        highs = highs.split_off(highs.len() - 6);
    }
    if lows.len() > 6 {
        lows = lows.split_off(lows.len() - 6);
    }
    (highs, lows)
}

#[inline]
fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn builds_grounded_market_context() {
        let candles = generate_synthetic_candles(250, 95_000.0, 60);
        let state = ChartState::default();
        let ctx = build_market_context(&state, &candles, 60, None);
        assert_eq!(ctx.recent_candles.len(), 60);
        assert!(ctx.indicators.ema20.is_some());
        assert!(ctx.indicators.rsi14.is_some());
        assert!(ctx.indicators.atr14.is_some());
        assert!(ctx.indicators.adx14.is_some());
        assert!(ctx.window_high >= ctx.window_low);
    }
}
