// 📡 Signals → https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

pub mod geometry;
pub mod indicators;
pub mod profile;
pub mod transforms;

pub use geometry::{
    classify_harmonic_xabcd, compute_fib_extension, compute_fib_levels, compute_pitchfork,
    compute_risk_reward, interpolate_drawing_price_at, point_to_segment_distance_sq,
    validate_elliott_impulse, ElliottValidation, FibLevel, HarmonicAnalysis, PitchforkProjection,
    PitchforkVariant, RiskReward, DEFAULT_FIB_EXT_RATIOS, DEFAULT_FIB_RATIOS,
};
pub use indicators::{
    Adx, AdxPoint, Atr, BollingerBands, BollingerPoint, Ema, Macd, MacdPoint, Obv, Rma, Rsi, Sma,
    Stochastic, StochasticPoint, Supertrend, SupertrendPoint, Vwap, VwapPoint, Wma,
};
pub use profile::{compute_volume_profile, VolumeProfileBin, VolumeProfileResult};
pub use transforms::{to_heikin_ashi, to_kagi, to_line_break, to_renko, KagiSegment};
