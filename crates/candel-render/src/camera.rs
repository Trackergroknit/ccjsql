// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::Candle;
use std::ops::Range;

/// Camera-relative viewport transform.
/// Keeps all GPU vertex coordinates in normalized bar-index and relative-price space
/// so 32-bit floats never suffer precision jitter at large Unix timestamps or prices.
#[derive(Debug, Clone, Copy)]
pub struct ChartCamera {
    /// Fractional bar index at the left edge of the viewport.
    pub left_bar: f64,
    /// Number of bars currently visible across the viewport width.
    pub visible_bars: f64,
    /// Minimum price visible at the bottom edge.
    pub min_price: f64,
    /// Maximum price visible at the top edge.
    pub max_price: f64,
}

impl Default for ChartCamera {
    fn default() -> Self {
        Self {
            left_bar: 0.0,
            visible_bars: 140.0,
            min_price: 90_000.0,
            max_price: 100_000.0,
        }
    }
}

impl ChartCamera {
    /// Returns the culled slice range of candles intersecting the current viewport.
    pub fn visible_range(&self, total_candles: usize) -> Range<usize> {
        if total_candles == 0 {
            return 0..0;
        }
        let start = (self.left_bar.floor() as isize).clamp(0, total_candles as isize) as usize;
        let end = ((self.left_bar + self.visible_bars).ceil() as isize + 1)
            .clamp(start as isize, total_candles as isize) as usize;
        start..end
    }

    /// Auto-fits vertical price bounds to the currently visible candles with padding.
    pub fn auto_fit_y(&mut self, candles: &[Candle]) {
        let range = self.visible_range(candles.len());
        if range.is_empty() {
            return;
        }
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for c in &candles[range] {
            lo = lo.min(c.low.to_f64());
            hi = hi.max(c.high.to_f64());
        }
        if lo.is_finite() && hi.is_finite() && hi > lo {
            let pad = (hi - lo) * 0.08;
            self.min_price = lo - pad;
            self.max_price = hi + pad;
        }
    }

    pub fn pan_bars(&mut self, delta_bars: f64, total_candles: usize) {
        let max_left = (total_candles as f64 - 5.0).max(0.0);
        self.left_bar = (self.left_bar + delta_bars).clamp(-self.visible_bars * 0.5, max_left);
    }

    pub fn zoom(&mut self, factor: f64, anchor_ratio: f64, total_candles: usize) {
        let anchor_bar = self.left_bar + self.visible_bars * anchor_ratio;
        let new_visible =
            (self.visible_bars * factor).clamp(15.0, (total_candles as f64).max(500.0));
        self.visible_bars = new_visible;
        self.left_bar = anchor_bar - self.visible_bars * anchor_ratio;
    }

    pub fn bar_to_ndc_x(&self, bar_index: f64) -> f32 {
        (((bar_index - self.left_bar) / self.visible_bars) * 2.0 - 1.0) as f32
    }

    pub fn price_to_ndc_y(&self, price: f64) -> f32 {
        let span = (self.max_price - self.min_price).max(1e-9);
        (((price - self.min_price) / span) * 2.0 - 1.0) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::generate_synthetic_candles;

    #[test]
    fn viewport_culling_bounds_visible_slice() {
        let candles = generate_synthetic_candles(10_000, 50_000.0, 60);
        let mut cam = ChartCamera {
            left_bar: 9_800.0,
            visible_bars: 120.0,
            ..Default::default()
        };
        let range = cam.visible_range(candles.len());
        assert_eq!(range.start, 9_800);
        assert_eq!(range.end, 9_921);
        cam.auto_fit_y(&candles);
        assert!(cam.max_price > cam.min_price);
    }
}
