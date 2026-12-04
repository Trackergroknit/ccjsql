// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 8 (`v3.3` – `v3.5`):
//! - Closed-form **Black-Scholes-Merton** + **Barone-Adesi-Whaley (1987)** American Option Pricing
//!   with 1st, 2nd & 3rd-order Greeks (`Δ, Γ, Θ, ν, ρ, Vanna, Charm, Vomma, Speed`) (`pricing`)
//! - Arbitrage-Free **Gatheral `SVI`** & **Hagan `SABR`** 3D Implied Volatility Surface (`surface`)
//! - **Multi-Leg Strategy Payoff, Breakeven, PoP & `Spot × IV` Stress Matrix** (`multileg`)

pub mod multileg;
pub mod pricing;
pub mod surface;

pub use multileg::{
    build_preset_strategy, evaluate_multileg_strategy, MultiLegPayoffCurvePoint, MultiLegReport,
    MultiLegRequest, OptionLegSpec, StressMatrixRow,
};
pub use pricing::{
    baw_american_price, price_option_full, ExerciseStyle, OptionContractInput, OptionGreeks,
    OptionKind, OptionValuation,
};
pub use surface::{
    calibrate_vol_surface, sabr_implied_vol, svi_total_variance, TenorSliceDto, VolSurfaceNode,
    VolSurfaceReport,
};
