// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::{Candle, Quantity, Tick, Timeframe};

/// Result emitted when a live tick updates or rolls over an OHLCV candle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarUpdate {
    pub candle: Candle,
    /// True if this update represents a newly finalized (closed) bar.
    pub is_closed: bool,
}

/// Real-time tick-to-candle aggregator supporting both time-based and tick-count bars.
#[derive(Debug, Clone)]
pub struct BarAggregator {
    timeframe: Timeframe,
    current: Option<Candle>,
    tick_count: u32,
}

impl BarAggregator {
    pub fn new(timeframe: Timeframe) -> Self {
        Self {
            timeframe,
            current: None,
            tick_count: 0,
        }
    }

    pub fn timeframe(&self) -> Timeframe {
        self.timeframe
    }

    pub fn current_bar(&self) -> Option<Candle> {
        self.current
    }

    /// Returns the bar duration in nanoseconds for fixed-duration timeframes.
    pub fn duration_ns(&self) -> Option<i64> {
        const SEC: i64 = 1_000_000_000;
        match self.timeframe {
            Timeframe::Seconds(v) => Some(i64::from(v) * SEC),
            Timeframe::Minutes(v) => Some(i64::from(v) * 60 * SEC),
            Timeframe::Hours(v) => Some(i64::from(v) * 3_600 * SEC),
            Timeframe::Days(v) => Some(i64::from(v) * 86_400 * SEC),
            Timeframe::Weeks(v) => Some(i64::from(v) * 7 * 86_400 * SEC),
            Timeframe::Months(v) => Some(i64::from(v) * 30 * 86_400 * SEC),
            Timeframe::Ticks(_) | Timeframe::Range(_) | Timeframe::Renko(_) => None,
        }
    }

    /// Ingests a live trade tick and returns 1 update (in-progress) or 2 updates
    /// (closed previous bar + newly opened bar).
    pub fn push_tick(&mut self, tick: Tick) -> Vec<BarUpdate> {
        if let Some(step_ns) = self.duration_ns() {
            return self.push_time_tick(tick, step_ns);
        }
        if let Timeframe::Ticks(target_ticks) = self.timeframe {
            return self.push_count_tick(tick, target_ticks.max(1));
        }
        // Fallback for non-time bars (Range/Renko implemented in v0.3 compute)
        self.push_time_tick(tick, 60_000_000_000)
    }

    fn push_time_tick(&mut self, tick: Tick, step_ns: i64) -> Vec<BarUpdate> {
        let bucket_ts = tick.timestamp_ns.div_euclid(step_ns) * step_ns;
        let mut out = Vec::with_capacity(2);

        match self.current {
            Some(mut bar) if bar.timestamp_ns == bucket_ts => {
                if tick.price > bar.high {
                    bar.high = tick.price;
                }
                if tick.price < bar.low {
                    bar.low = tick.price;
                }
                bar.close = tick.price;
                bar.volume = Quantity(bar.volume.0.saturating_add(tick.quantity.0));
                self.current = Some(bar);
                out.push(BarUpdate {
                    candle: bar,
                    is_closed: false,
                });
            }
            Some(prev) if bucket_ts > prev.timestamp_ns => {
                out.push(BarUpdate {
                    candle: prev,
                    is_closed: true,
                });
                let next = Candle {
                    timestamp_ns: bucket_ts,
                    open: tick.price,
                    high: tick.price,
                    low: tick.price,
                    close: tick.price,
                    volume: tick.quantity,
                };
                self.current = Some(next);
                out.push(BarUpdate {
                    candle: next,
                    is_closed: false,
                });
            }
            Some(prev) => {
                // Out-of-order late tick older than current bar; ignore cleanly.
                out.push(BarUpdate {
                    candle: prev,
                    is_closed: false,
                });
            }
            None => {
                let first = Candle {
                    timestamp_ns: bucket_ts,
                    open: tick.price,
                    high: tick.price,
                    low: tick.price,
                    close: tick.price,
                    volume: tick.quantity,
                };
                self.current = Some(first);
                out.push(BarUpdate {
                    candle: first,
                    is_closed: false,
                });
            }
        }
        out
    }

    fn push_count_tick(&mut self, tick: Tick, target_ticks: u32) -> Vec<BarUpdate> {
        let mut out = Vec::with_capacity(1);
        let mut bar = self.current.unwrap_or(Candle {
            timestamp_ns: tick.timestamp_ns,
            open: tick.price,
            high: tick.price,
            low: tick.price,
            close: tick.price,
            volume: Quantity(0),
        });

        if tick.price > bar.high {
            bar.high = tick.price;
        }
        if tick.price < bar.low {
            bar.low = tick.price;
        }
        bar.close = tick.price;
        bar.volume = Quantity(bar.volume.0.saturating_add(tick.quantity.0));
        self.tick_count += 1;

        if self.tick_count >= target_ticks {
            self.current = None;
            self.tick_count = 0;
            out.push(BarUpdate {
                candle: bar,
                is_closed: true,
            });
        } else {
            self.current = Some(bar);
            out.push(BarUpdate {
                candle: bar,
                is_closed: false,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::Price;

    #[test]
    fn aggregates_ticks_and_rolls_bar_cleanly() {
        let mut agg = BarAggregator::new(Timeframe::Minutes(1));
        let t0 = 1_700_000_040_000_000_000_i64; // inside minute bucket
        let u1 = agg.push_tick(Tick {
            timestamp_ns: t0,
            price: Price::from_f64(100.0),
            quantity: Quantity::from_f64(1.5),
            is_buyer_maker: false,
        });
        assert_eq!(u1.len(), 1);
        assert!(!u1[0].is_closed);

        let u2 = agg.push_tick(Tick {
            timestamp_ns: t0 + 10_000_000_000,
            price: Price::from_f64(105.0),
            quantity: Quantity::from_f64(2.0),
            is_buyer_maker: false,
        });
        assert_eq!(u2[0].candle.high, Price::from_f64(105.0));
        assert_eq!(u2[0].candle.volume, Quantity::from_f64(3.5));

        // Next minute bucket forces close + new bar open
        let u3 = agg.push_tick(Tick {
            timestamp_ns: t0 + 60_000_000_000,
            price: Price::from_f64(102.0),
            quantity: Quantity::from_f64(0.5),
            is_buyer_maker: true,
        });
        assert_eq!(u3.len(), 2);
        assert!(u3[0].is_closed);
        assert_eq!(u3[0].candle.close, Price::from_f64(105.0));
        assert!(!u3[1].is_closed);
        assert_eq!(u3[1].candle.open, Price::from_f64(102.0));
    }
}
