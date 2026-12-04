// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::Candle;
use std::collections::VecDeque;

/// O(1) Simple Moving Average using a fixed-capacity ring buffer and running sum.
#[derive(Debug, Clone)]
pub struct Sma {
    period: usize,
    window: VecDeque<f64>,
    sum: f64,
}

impl Sma {
    pub fn new(period: usize) -> Self {
        let p = period.max(1);
        Self {
            period: p,
            window: VecDeque::with_capacity(p + 1),
            sum: 0.0,
        }
    }

    pub fn update(&mut self, value: f64) -> Option<f64> {
        self.window.push_back(value);
        self.sum += value;
        if self.window.len() > self.period {
            self.sum -= self.window.pop_front().unwrap_or(0.0);
        }
        if self.window.len() == self.period {
            Some(self.sum / (self.period as f64))
        } else {
            None
        }
    }
}

/// O(1) Exponential Moving Average seeded with initial SMA (TradingView `ta.ema` parity).
#[derive(Debug, Clone)]
pub struct Ema {
    period: usize,
    alpha: f64,
    seed_sum: f64,
    count: usize,
    current: Option<f64>,
}

impl Ema {
    pub fn new(period: usize) -> Self {
        let p = period.max(1);
        Self {
            period: p,
            alpha: 2.0 / ((p as f64) + 1.0),
            seed_sum: 0.0,
            count: 0,
            current: None,
        }
    }

    pub fn update(&mut self, value: f64) -> Option<f64> {
        self.count += 1;
        match self.current {
            Some(prev) => {
                let next = self.alpha * value + (1.0 - self.alpha) * prev;
                self.current = Some(next);
                Some(next)
            }
            None => {
                self.seed_sum += value;
                if self.count == self.period {
                    let seed = self.seed_sum / (self.period as f64);
                    self.current = Some(seed);
                    Some(seed)
                } else {
                    None
                }
            }
        }
    }

    pub fn compute_closes(candles: &[Candle], period: usize) -> Vec<Option<f64>> {
        let mut ema = Self::new(period);
        candles
            .iter()
            .map(|c| ema.update(c.close.to_f64()))
            .collect()
    }
}

/// O(1) Wilder's Running Moving Average (`ta.rma` parity, used by RSI, ATR, and ADX).
#[derive(Debug, Clone)]
pub struct Rma {
    period: usize,
    alpha: f64,
    seed_sum: f64,
    count: usize,
    current: Option<f64>,
}

impl Rma {
    pub fn new(period: usize) -> Self {
        let p = period.max(1);
        Self {
            period: p,
            alpha: 1.0 / (p as f64),
            seed_sum: 0.0,
            count: 0,
            current: None,
        }
    }

    pub fn update(&mut self, value: f64) -> Option<f64> {
        self.count += 1;
        match self.current {
            Some(prev) => {
                let next = self.alpha * value + (1.0 - self.alpha) * prev;
                self.current = Some(next);
                Some(next)
            }
            None => {
                self.seed_sum += value;
                if self.count == self.period {
                    let seed = self.seed_sum / (self.period as f64);
                    self.current = Some(seed);
                    Some(seed)
                } else {
                    None
                }
            }
        }
    }
}

/// O(1) Linearly Weighted Moving Average (`ta.wma`).
#[derive(Debug, Clone)]
pub struct Wma {
    period: usize,
    window: VecDeque<f64>,
    sum: f64,
    weighted_sum: f64,
    denom: f64,
}

impl Wma {
    pub fn new(period: usize) -> Self {
        let p = period.max(1);
        let denom = (p * (p + 1)) as f64 / 2.0;
        Self {
            period: p,
            window: VecDeque::with_capacity(p + 1),
            sum: 0.0,
            weighted_sum: 0.0,
            denom,
        }
    }

    pub fn update(&mut self, value: f64) -> Option<f64> {
        if self.window.len() < self.period {
            self.window.push_back(value);
            self.sum += value;
            self.weighted_sum += (self.window.len() as f64) * value;
            if self.window.len() == self.period {
                Some(self.weighted_sum / self.denom)
            } else {
                None
            }
        } else {
            let old = self.window.pop_front().unwrap_or(0.0);
            self.weighted_sum = self.weighted_sum - self.sum + (self.period as f64) * value;
            self.sum = self.sum - old + value;
            self.window.push_back(value);
            Some(self.weighted_sum / self.denom)
        }
    }
}

/// O(1) Relative Strength Index using Wilder's RMA (`ta.rsi` parity).
#[derive(Debug, Clone)]
pub struct Rsi {
    prev_close: Option<f64>,
    avg_gain: Rma,
    avg_loss: Rma,
}

impl Rsi {
    pub fn new(period: usize) -> Self {
        Self {
            prev_close: None,
            avg_gain: Rma::new(period),
            avg_loss: Rma::new(period),
        }
    }

    pub fn update(&mut self, close: f64) -> Option<f64> {
        let Some(prev) = self.prev_close else {
            self.prev_close = Some(close);
            return None;
        };
        self.prev_close = Some(close);
        let delta = close - prev;
        let gain = delta.max(0.0);
        let loss = (-delta).max(0.0);

        match (self.avg_gain.update(gain), self.avg_loss.update(loss)) {
            (Some(g), Some(l)) => {
                if l == 0.0 {
                    Some(if g == 0.0 { 50.0 } else { 100.0 })
                } else {
                    let rs = g / l;
                    Some(100.0 - (100.0 / (1.0 + rs)))
                }
            }
            _ => None,
        }
    }

    pub fn compute_closes(candles: &[Candle], period: usize) -> Vec<Option<f64>> {
        let mut rsi = Self::new(period);
        candles
            .iter()
            .map(|c| rsi.update(c.close.to_f64()))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MacdPoint {
    pub macd: f64,
    pub signal: Option<f64>,
    pub histogram: Option<f64>,
}

/// O(1) Moving Average Convergence Divergence.
#[derive(Debug, Clone)]
pub struct Macd {
    fast: Ema,
    slow: Ema,
    signal: Ema,
}

impl Macd {
    pub fn new(fast_period: usize, slow_period: usize, signal_period: usize) -> Self {
        Self {
            fast: Ema::new(fast_period),
            slow: Ema::new(slow_period),
            signal: Ema::new(signal_period),
        }
    }

    pub fn update(&mut self, close: f64) -> Option<MacdPoint> {
        let f = self.fast.update(close);
        let s = self.slow.update(close);
        match (f, s) {
            (Some(fv), Some(sv)) => {
                let macd = fv - sv;
                let sig = self.signal.update(macd);
                let hist = sig.map(|sg| macd - sg);
                Some(MacdPoint {
                    macd,
                    signal: sig,
                    histogram: hist,
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BollingerPoint {
    pub upper: f64,
    pub middle: f64,
    pub lower: f64,
    pub bandwidth: f64,
    pub percent_b: f64,
}

/// Bollinger Bands with rolling population standard deviation.
#[derive(Debug, Clone)]
pub struct BollingerBands {
    period: usize,
    std_mult: f64,
    window: VecDeque<f64>,
    sum: f64,
}

impl BollingerBands {
    pub fn new(period: usize, std_mult: f64) -> Self {
        let p = period.max(1);
        Self {
            period: p,
            std_mult,
            window: VecDeque::with_capacity(p + 1),
            sum: 0.0,
        }
    }

    pub fn update(&mut self, value: f64) -> Option<BollingerPoint> {
        self.window.push_back(value);
        self.sum += value;
        if self.window.len() > self.period {
            self.sum -= self.window.pop_front().unwrap_or(0.0);
        }
        if self.window.len() < self.period {
            return None;
        }
        let mean = self.sum / (self.period as f64);
        let variance = self
            .window
            .iter()
            .map(|v| {
                let d = *v - mean;
                d * d
            })
            .sum::<f64>()
            / (self.period as f64);
        let std_dev = variance.sqrt();
        let upper = mean + self.std_mult * std_dev;
        let lower = mean - self.std_mult * std_dev;
        let width = upper - lower;
        let bandwidth = if mean.abs() > 1e-12 {
            width / mean
        } else {
            0.0
        };
        let percent_b = if width > 1e-12 {
            (value - lower) / width
        } else {
            0.5
        };

        Some(BollingerPoint {
            upper,
            middle: mean,
            lower,
            bandwidth,
            percent_b,
        })
    }

    pub fn compute_closes(
        candles: &[Candle],
        period: usize,
        std_mult: f64,
    ) -> Vec<Option<BollingerPoint>> {
        let mut bb = Self::new(period, std_mult);
        candles
            .iter()
            .map(|c| bb.update(c.close.to_f64()))
            .collect()
    }
}

/// O(1) Average True Range using Wilder's RMA (`ta.atr` parity).
#[derive(Debug, Clone)]
pub struct Atr {
    prev_close: Option<f64>,
    rma: Rma,
}

impl Atr {
    pub fn new(period: usize) -> Self {
        Self {
            prev_close: None,
            rma: Rma::new(period),
        }
    }

    pub fn update(&mut self, candle: &Candle) -> Option<f64> {
        let high = candle.high.to_f64();
        let low = candle.low.to_f64();
        let close = candle.close.to_f64();
        let tr = match self.prev_close {
            Some(pc) => (high - low).max((high - pc).abs()).max((low - pc).abs()),
            None => high - low,
        };
        self.prev_close = Some(close);
        self.rma.update(tr)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SupertrendPoint {
    pub value: f64,
    pub is_bullish: bool,
}

/// O(1) ATR-based Supertrend indicator.
#[derive(Debug, Clone)]
pub struct Supertrend {
    multiplier: f64,
    atr: Atr,
    prev_upper: Option<f64>,
    prev_lower: Option<f64>,
    prev_close: Option<f64>,
    is_bullish: bool,
}

impl Supertrend {
    pub fn new(period: usize, multiplier: f64) -> Self {
        Self {
            multiplier,
            atr: Atr::new(period),
            prev_upper: None,
            prev_lower: None,
            prev_close: None,
            is_bullish: true,
        }
    }

    pub fn update(&mut self, candle: &Candle) -> Option<SupertrendPoint> {
        let atr = self.atr.update(candle)?;
        let high = candle.high.to_f64();
        let low = candle.low.to_f64();
        let close = candle.close.to_f64();
        let hl2 = (high + low) * 0.5;

        let basic_upper = hl2 + self.multiplier * atr;
        let basic_lower = hl2 - self.multiplier * atr;

        let final_upper = match (self.prev_upper, self.prev_close) {
            (Some(pu), Some(pc)) if basic_upper < pu || pc > pu => basic_upper,
            (Some(pu), _) => pu,
            _ => basic_upper,
        };

        let final_lower = match (self.prev_lower, self.prev_close) {
            (Some(pl), Some(pc)) if basic_lower > pl || pc < pl => basic_lower,
            (Some(pl), _) => pl,
            _ => basic_lower,
        };

        if self.is_bullish && close < final_lower {
            self.is_bullish = false;
        } else if !self.is_bullish && close > final_upper {
            self.is_bullish = true;
        }

        self.prev_upper = Some(final_upper);
        self.prev_lower = Some(final_lower);
        self.prev_close = Some(close);

        Some(SupertrendPoint {
            value: if self.is_bullish {
                final_lower
            } else {
                final_upper
            },
            is_bullish: self.is_bullish,
        })
    }

    pub fn compute(
        candles: &[Candle],
        period: usize,
        multiplier: f64,
    ) -> Vec<Option<SupertrendPoint>> {
        let mut st = Self::new(period, multiplier);
        candles.iter().map(|c| st.update(c)).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VwapPoint {
    pub vwap: f64,
    pub upper_1sigma: f64,
    pub lower_1sigma: f64,
    pub upper_2sigma: f64,
    pub lower_2sigma: f64,
}

/// O(1) Anchored / Cumulative VWAP with volume-weighted standard deviation bands.
#[derive(Debug, Clone, Default)]
pub struct Vwap {
    anchor_timestamp_ns: Option<i64>,
    cum_pv: f64,
    cum_pv2: f64,
    cum_vol: f64,
}

impl Vwap {
    pub fn new(anchor_timestamp_ns: Option<i64>) -> Self {
        Self {
            anchor_timestamp_ns,
            cum_pv: 0.0,
            cum_pv2: 0.0,
            cum_vol: 0.0,
        }
    }

    pub fn update(&mut self, candle: &Candle) -> Option<VwapPoint> {
        if self
            .anchor_timestamp_ns
            .is_some_and(|anchor| candle.timestamp_ns < anchor)
        {
            return None;
        }
        let typical = (candle.high.to_f64() + candle.low.to_f64() + candle.close.to_f64()) / 3.0;
        let vol = candle.volume.to_f64().max(0.0);
        self.cum_pv += typical * vol;
        self.cum_pv2 += typical * typical * vol;
        self.cum_vol += vol;

        if self.cum_vol <= 1e-12 {
            return None;
        }
        let vwap = self.cum_pv / self.cum_vol;
        let var = ((self.cum_pv2 / self.cum_vol) - vwap * vwap).max(0.0);
        let sigma = var.sqrt();
        Some(VwapPoint {
            vwap,
            upper_1sigma: vwap + sigma,
            lower_1sigma: vwap - sigma,
            upper_2sigma: vwap + 2.0 * sigma,
            lower_2sigma: vwap - 2.0 * sigma,
        })
    }

    pub fn compute(candles: &[Candle], anchor_timestamp_ns: Option<i64>) -> Vec<Option<VwapPoint>> {
        let mut vwap = Self::new(anchor_timestamp_ns);
        candles.iter().map(|c| vwap.update(c)).collect()
    }

    /// Institutional daily session-anchored VWAP resetting at 00:00 UTC each calendar day.
    pub fn compute_daily_session(candles: &[Candle]) -> Vec<Option<VwapPoint>> {
        const DAY_NS: i64 = 86_400_000_000_000;
        let mut vwap = Self::new(None);
        let mut current_day: Option<i64> = None;
        let mut out = Vec::with_capacity(candles.len());
        for c in candles {
            let day = c.timestamp_ns.div_euclid(DAY_NS);
            if current_day != Some(day) {
                current_day = Some(day);
                vwap = Self::new(None);
            }
            out.push(vwap.update(c));
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StochasticPoint {
    pub k: f64,
    pub d: Option<f64>,
}

/// Stochastic Oscillator (%K and %D).
#[derive(Debug, Clone)]
pub struct Stochastic {
    k_period: usize,
    highs: VecDeque<f64>,
    lows: VecDeque<f64>,
    d_sma: Sma,
}

impl Stochastic {
    pub fn new(k_period: usize, d_period: usize) -> Self {
        let kp = k_period.max(1);
        Self {
            k_period: kp,
            highs: VecDeque::with_capacity(kp + 1),
            lows: VecDeque::with_capacity(kp + 1),
            d_sma: Sma::new(d_period),
        }
    }

    pub fn update(&mut self, candle: &Candle) -> Option<StochasticPoint> {
        self.highs.push_back(candle.high.to_f64());
        self.lows.push_back(candle.low.to_f64());
        if self.highs.len() > self.k_period {
            self.highs.pop_front();
            self.lows.pop_front();
        }
        if self.highs.len() < self.k_period {
            return None;
        }
        let hh = self.highs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let ll = self.lows.iter().copied().fold(f64::INFINITY, f64::min);
        let denom = hh - ll;
        let k = if denom > 1e-12 {
            ((candle.close.to_f64() - ll) / denom) * 100.0
        } else {
            50.0
        };
        let d = self.d_sma.update(k);
        Some(StochasticPoint { k, d })
    }
}

/// O(1) On-Balance Volume (OBV).
#[derive(Debug, Clone, Default)]
pub struct Obv {
    prev_close: Option<f64>,
    value: f64,
}

impl Obv {
    pub fn update(&mut self, candle: &Candle) -> f64 {
        let close = candle.close.to_f64();
        let vol = candle.volume.to_f64();
        if let Some(pc) = self.prev_close {
            if close > pc {
                self.value += vol;
            } else if close < pc {
                self.value -= vol;
            }
        }
        self.prev_close = Some(close);
        self.value
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdxPoint {
    pub plus_di: f64,
    pub minus_di: f64,
    pub adx: Option<f64>,
}

/// O(1) Average Directional Index (ADX / +DI / -DI) for trend-vs-chop regime detection.
#[derive(Debug, Clone)]
pub struct Adx {
    prev_high: Option<f64>,
    prev_low: Option<f64>,
    prev_close: Option<f64>,
    tr_rma: Rma,
    plus_dm_rma: Rma,
    minus_dm_rma: Rma,
    adx_rma: Rma,
}

impl Adx {
    pub fn new(period: usize) -> Self {
        Self {
            prev_high: None,
            prev_low: None,
            prev_close: None,
            tr_rma: Rma::new(period),
            plus_dm_rma: Rma::new(period),
            minus_dm_rma: Rma::new(period),
            adx_rma: Rma::new(period),
        }
    }

    pub fn update(&mut self, candle: &Candle) -> Option<AdxPoint> {
        let high = candle.high.to_f64();
        let low = candle.low.to_f64();
        let close = candle.close.to_f64();

        let (Some(ph), Some(pl), Some(pc)) = (self.prev_high, self.prev_low, self.prev_close)
        else {
            self.prev_high = Some(high);
            self.prev_low = Some(low);
            self.prev_close = Some(close);
            return None;
        };

        let up_move = high - ph;
        let down_move = pl - low;
        let plus_dm = if up_move > down_move && up_move > 0.0 {
            up_move
        } else {
            0.0
        };
        let minus_dm = if down_move > up_move && down_move > 0.0 {
            down_move
        } else {
            0.0
        };
        let tr = (high - low).max((high - pc).abs()).max((low - pc).abs());

        self.prev_high = Some(high);
        self.prev_low = Some(low);
        self.prev_close = Some(close);

        let (Some(s_tr), Some(s_pdm), Some(s_mdm)) = (
            self.tr_rma.update(tr),
            self.plus_dm_rma.update(plus_dm),
            self.minus_dm_rma.update(minus_dm),
        ) else {
            return None;
        };

        let plus_di = if s_tr > 1e-12 {
            100.0 * (s_pdm / s_tr)
        } else {
            0.0
        };
        let minus_di = if s_tr > 1e-12 {
            100.0 * (s_mdm / s_tr)
        } else {
            0.0
        };
        let di_sum = plus_di + minus_di;
        let dx = if di_sum > 1e-12 {
            100.0 * ((plus_di - minus_di).abs() / di_sum)
        } else {
            0.0
        };
        let adx = self.adx_rma.update(dx);

        Some(AdxPoint {
            plus_di,
            minus_di,
            adx,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn sma_ema_wma_exact_values() {
        let mut sma = Sma::new(3);
        assert_eq!(sma.update(10.0), None);
        assert_eq!(sma.update(20.0), None);
        assert_eq!(sma.update(30.0), Some(20.0));
        assert_eq!(sma.update(40.0), Some(30.0));

        let mut wma = Wma::new(3);
        assert_eq!(wma.update(10.0), None);
        assert_eq!(wma.update(20.0), None);
        // (1*10 + 2*20 + 3*30) / 6 = 140 / 6
        let v = wma.update(30.0).unwrap();
        assert!((v - (140.0 / 6.0)).abs() < 1e-9);

        let mut ema = Ema::new(3);
        assert_eq!(ema.update(10.0), None);
        assert_eq!(ema.update(20.0), None);
        assert_eq!(ema.update(30.0), Some(20.0));
        // alpha = 2/4 = 0.5 => 0.5*40 + 0.5*20 = 30
        assert_eq!(ema.update(40.0), Some(30.0));
    }

    #[test]
    fn rsi_macd_bb_supertrend_vwap_adx_invariants() {
        let candles = generate_synthetic_candles(300, 95_000.0, 60);
        let rsis = Rsi::compute_closes(&candles, 14);
        assert!(rsis.iter().flatten().all(|&v| (0.0..=100.0).contains(&v)));

        let bbs = BollingerBands::compute_closes(&candles, 20, 2.0);
        assert!(bbs
            .iter()
            .flatten()
            .all(|b| b.lower <= b.middle && b.middle <= b.upper));

        let sts = Supertrend::compute(&candles, 10, 3.0);
        assert!(sts.iter().flatten().count() > 250);

        let vwaps = Vwap::compute(&candles, None);
        assert!(vwaps
            .iter()
            .flatten()
            .all(|v| v.lower_2sigma <= v.vwap && v.vwap <= v.upper_2sigma));

        let mut macd = Macd::new(12, 26, 9);
        let mut adx = Adx::new(14);
        let mut stoch = Stochastic::new(14, 3);
        let mut obv = Obv::default();
        let mut macd_count = 0;
        let mut adx_count = 0;
        for c in &candles {
            if macd.update(c.close.to_f64()).is_some() {
                macd_count += 1;
            }
            if let Some(val) = adx.update(c).and_then(|a| a.adx) {
                assert!((0.0..=100.0).contains(&val));
                adx_count += 1;
            }
            let _ = stoch.update(c);
            let _ = obv.update(c);
        }
        assert!(macd_count > 250);
        assert!(adx_count > 250);
    }
}
