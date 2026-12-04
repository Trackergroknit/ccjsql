// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::{Candle, Price};

/// Converts standard OHLCV candles into Heikin Ashi candles.
pub fn to_heikin_ashi(candles: &[Candle]) -> Vec<Candle> {
    let mut out = Vec::with_capacity(candles.len());
    let mut prev_open: Option<f64> = None;
    let mut prev_close: Option<f64> = None;

    for c in candles {
        let o = c.open.to_f64();
        let h = c.high.to_f64();
        let l = c.low.to_f64();
        let cl = c.close.to_f64();

        let ha_close = (o + h + l + cl) * 0.25;
        let ha_open = match (prev_open, prev_close) {
            (Some(po), Some(pc)) => (po + pc) * 0.5,
            _ => (o + cl) * 0.5,
        };
        let ha_high = h.max(ha_open).max(ha_close);
        let ha_low = l.min(ha_open).min(ha_close);

        out.push(Candle {
            timestamp_ns: c.timestamp_ns,
            open: Price::from_f64(ha_open),
            high: Price::from_f64(ha_high),
            low: Price::from_f64(ha_low),
            close: Price::from_f64(ha_close),
            volume: c.volume,
        });
        prev_open = Some(ha_open);
        prev_close = Some(ha_close);
    }
    out
}

/// Converts OHLCV candles into fixed-brick-size Renko bars (2-brick reversal rule).
pub fn to_renko(candles: &[Candle], brick_size: Price) -> Vec<Candle> {
    let step = brick_size.raw();
    if candles.is_empty() || step <= 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut anchor = (candles[0].close.raw() / step) * step;
    let mut trend: i8 = 0; // 1 = up, -1 = down, 0 = undecided

    for c in candles {
        let price = c.close.raw();
        loop {
            let up_thresh = if trend == -1 {
                anchor + step * 2
            } else {
                anchor + step
            };
            let down_thresh = if trend == 1 {
                anchor - step * 2
            } else {
                anchor - step
            };

            if price >= up_thresh {
                let open = if trend == -1 { anchor + step } else { anchor };
                let close = open + step;
                out.push(Candle {
                    timestamp_ns: c.timestamp_ns,
                    open: Price(open),
                    high: Price(close),
                    low: Price(open),
                    close: Price(close),
                    volume: c.volume,
                });
                anchor = close;
                trend = 1;
            } else if price <= down_thresh {
                let open = if trend == 1 { anchor - step } else { anchor };
                let close = open - step;
                out.push(Candle {
                    timestamp_ns: c.timestamp_ns,
                    open: Price(open),
                    high: Price(open),
                    low: Price(close),
                    close: Price(close),
                    volume: c.volume,
                });
                anchor = close;
                trend = -1;
            } else {
                break;
            }
        }
    }
    out
}

/// Converts OHLCV candles into N-Line Break bars (standard = 3-line break).
pub fn to_line_break(candles: &[Candle], lines: usize) -> Vec<Candle> {
    let lookback = lines.max(1);
    if candles.is_empty() {
        return Vec::new();
    }

    let mut out: Vec<Candle> = Vec::new();
    for c in candles {
        if out.is_empty() {
            out.push(*c);
            continue;
        }
        let recent_start = out.len().saturating_sub(lookback);
        let recent = &out[recent_start..];
        let highest = recent
            .iter()
            .map(|b| b.open.max(b.close))
            .max()
            .unwrap_or(c.close);
        let lowest = recent
            .iter()
            .map(|b| b.open.min(b.close))
            .min()
            .unwrap_or(c.close);
        let last = *out.last().expect("non-empty");

        if c.close > highest {
            let open = last.open.max(last.close);
            out.push(Candle {
                timestamp_ns: c.timestamp_ns,
                open,
                high: c.close,
                low: open,
                close: c.close,
                volume: c.volume,
            });
        } else if c.close < lowest {
            let open = last.open.min(last.close);
            out.push(Candle {
                timestamp_ns: c.timestamp_ns,
                open,
                high: open,
                low: c.close,
                close: c.close,
                volume: c.volume,
            });
        }
    }
    out
}

/// A directional Kagi segment (`is_yang` = thick bullish line, false = thin bearish line).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KagiSegment {
    pub timestamp_ns: i64,
    pub start: Price,
    pub end: Price,
    pub is_yang: bool,
}

/// Converts OHLCV candles into Kagi segments with fixed reversal threshold.
pub fn to_kagi(candles: &[Candle], reversal: Price) -> Vec<KagiSegment> {
    let rev = reversal.raw();
    if candles.len() < 2 || rev <= 0 {
        return Vec::new();
    }

    let mut segments = Vec::new();
    let mut start = candles[0].close.raw();
    let mut current = start;
    let mut dir: i8 = 0;
    let mut is_yang = true;
    let mut prev_shoulder = start;
    let mut prev_waist = start;

    for c in &candles[1..] {
        let p = c.close.raw();
        if dir == 0 {
            if p >= start + rev {
                dir = 1;
                current = p;
                is_yang = true;
            } else if p <= start - rev {
                dir = -1;
                current = p;
                is_yang = false;
            }
        } else if dir == 1 {
            if p >= current {
                current = p;
                if current > prev_shoulder {
                    is_yang = true;
                }
            } else if p <= current - rev {
                segments.push(KagiSegment {
                    timestamp_ns: c.timestamp_ns,
                    start: Price(start),
                    end: Price(current),
                    is_yang,
                });
                prev_shoulder = current;
                start = current;
                current = p;
                dir = -1;
                if current < prev_waist {
                    is_yang = false;
                }
            }
        } else if p <= current {
            current = p;
            if current < prev_waist {
                is_yang = false;
            }
        } else if p >= current + rev {
            segments.push(KagiSegment {
                timestamp_ns: c.timestamp_ns,
                start: Price(start),
                end: Price(current),
                is_yang,
            });
            prev_waist = current;
            start = current;
            current = p;
            dir = 1;
            if current > prev_shoulder {
                is_yang = true;
            }
        }
    }

    if dir != 0 {
        segments.push(KagiSegment {
            timestamp_ns: candles.last().expect("non-empty").timestamp_ns,
            start: Price(start),
            end: Price(current),
            is_yang,
        });
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn heikin_ashi_renko_linebreak_kagi_produce_valid_series() {
        let candles = generate_synthetic_candles(400, 100.0, 60);
        let ha = to_heikin_ashi(&candles);
        assert_eq!(ha.len(), candles.len());
        assert!(ha.iter().all(|c| c.high >= c.low));

        let renko = to_renko(&candles, Price::from_f64(0.5));
        assert!(!renko.is_empty());

        let lb = to_line_break(&candles, 3);
        assert!(!lb.is_empty());

        let kagi = to_kagi(&candles, Price::from_f64(0.8));
        assert!(!kagi.is_empty());
    }
}
