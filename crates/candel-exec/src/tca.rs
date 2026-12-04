// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Post-Trade Transaction Cost Analysis (`TCA`) engine attributing Perold (1988)
//! Implementation Shortfall vs Arrival Mid ($P_0$), Interval VWAP Slippage, Spread Capture,
//! Square-Root Market Impact, Timing Delay, Net Maker Rebate / Taker Fee Drag, Maker Ratio,
//! and `OFI` Toxicity Cancels Avoided.

use candel_core::Candle;

use crate::{ChildSliceFill, ExecSide, TcaAttributionDto};

/// Per-slice microstructure attribution metrics recorded during routing.
#[derive(Debug, Clone, Copy)]
pub struct SliceTcaSample {
    pub filled_qty: f64,
    pub reference_mid: f64,
    pub spread_capture_bps: f64,
    pub market_impact_bps: f64,
    pub net_fee_rebate_bps: f64,
}

/// Computes complete Post-Trade `TCA` attribution against Arrival Mid ($P_0$) and Interval VWAP.
pub fn compute_post_trade_tca(
    side: ExecSide,
    arrival_mid_price: f64,
    window_candles: &[Candle],
    slices: &[ChildSliceFill],
    samples: &[SliceTcaSample],
) -> TcaAttributionDto {
    let p0 = arrival_mid_price.max(1e-8);

    // Interval VWAP across the execution horizon window
    let (vwap_num, vwap_den) = window_candles.iter().fold((0.0, 0.0), |(num, den), c| {
        let vol = c.volume.to_f64().max(1e-6);
        let hlc3 = (c.high.to_f64() + c.low.to_f64() + c.close.to_f64()) / 3.0;
        (num + vol * hlc3, den + vol)
    });
    let interval_vwap_price = if vwap_den > 0.0 {
        (vwap_num / vwap_den).max(1e-8)
    } else {
        p0
    };

    let total_qty: f64 = slices.iter().map(|s| s.filled_qty).sum();
    let total_notional: f64 = slices.iter().map(|s| s.filled_qty * s.fill_price).sum();
    let toxicity_cancels_avoided = slices.iter().filter(|s| s.ofi_toxicity_repeg).count();

    if total_qty <= 1e-12 {
        return TcaAttributionDto {
            arrival_mid_price: p0,
            avg_fill_price: p0,
            interval_vwap_price,
            implementation_shortfall_bps: 0.0,
            implementation_shortfall_usd: 0.0,
            vwap_slippage_bps: 0.0,
            spread_capture_bps: 0.0,
            market_impact_bps: 0.0,
            timing_delay_bps: 0.0,
            net_fee_rebate_bps: 0.0,
            maker_fill_ratio_pct: 0.0,
            toxicity_cancels_avoided,
        };
    }

    let avg_fill_price = total_notional / total_qty;

    // Signed Implementation Shortfall vs Arrival Mid:
    // Buy:  (avg_fill - arrival_mid) / arrival_mid * 10_000
    // Sell: (arrival_mid - avg_fill) / arrival_mid * 10_000
    let (implementation_shortfall_bps, implementation_shortfall_usd, vwap_slippage_bps) = match side
    {
        ExecSide::Buy => {
            let is_bps = ((avg_fill_price - p0) / p0) * 10_000.0;
            let is_usd = (avg_fill_price - p0) * total_qty;
            let vwap_bps =
                ((avg_fill_price - interval_vwap_price) / interval_vwap_price) * 10_000.0;
            (is_bps, is_usd, vwap_bps)
        }
        ExecSide::Sell => {
            let is_bps = ((p0 - avg_fill_price) / p0) * 10_000.0;
            let is_usd = (p0 - avg_fill_price) * total_qty;
            let vwap_bps =
                ((interval_vwap_price - avg_fill_price) / interval_vwap_price) * 10_000.0;
            (is_bps, is_usd, vwap_bps)
        }
    };

    let weighted_ref_mid: f64 = samples
        .iter()
        .map(|s| s.filled_qty * s.reference_mid)
        .sum::<f64>()
        / total_qty;

    let timing_delay_bps = match side {
        ExecSide::Buy => ((weighted_ref_mid - p0) / p0) * 10_000.0,
        ExecSide::Sell => ((p0 - weighted_ref_mid) / p0) * 10_000.0,
    };

    let spread_capture_bps: f64 = samples
        .iter()
        .map(|s| s.filled_qty * s.spread_capture_bps)
        .sum::<f64>()
        / total_qty;

    let market_impact_bps: f64 = samples
        .iter()
        .map(|s| s.filled_qty * s.market_impact_bps)
        .sum::<f64>()
        / total_qty;

    let net_fee_rebate_bps: f64 = samples
        .iter()
        .map(|s| s.filled_qty * s.net_fee_rebate_bps)
        .sum::<f64>()
        / total_qty;

    let maker_qty: f64 = slices
        .iter()
        .filter(|s| s.is_maker)
        .map(|s| s.filled_qty)
        .sum();
    let maker_fill_ratio_pct = ((maker_qty / total_qty) * 100.0).clamp(0.0, 100.0);

    TcaAttributionDto {
        arrival_mid_price: p0,
        avg_fill_price,
        interval_vwap_price,
        implementation_shortfall_bps,
        implementation_shortfall_usd,
        vwap_slippage_bps,
        spread_capture_bps,
        market_impact_bps,
        timing_delay_bps,
        net_fee_rebate_bps,
        maker_fill_ratio_pct,
        toxicity_cancels_avoided,
    }
}
