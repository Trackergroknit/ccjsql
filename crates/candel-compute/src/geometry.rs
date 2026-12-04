// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use candel_core::{AnchorPoint, DrawingObject, DrawingTool, Price};
use serde::{Deserialize, Serialize};

/// Default TradingView Fibonacci retracement ratios.
pub const DEFAULT_FIB_RATIOS: &[f32] = &[0.0, 0.236, 0.382, 0.5, 0.618, 0.786, 1.0];

/// Default 3-point Trend-Based Fibonacci Extension ratios.
pub const DEFAULT_FIB_EXT_RATIOS: &[f32] = &[0.0, 0.382, 0.618, 1.0, 1.272, 1.618, 2.0, 2.618];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FibLevel {
    pub ratio: f32,
    pub price: Price,
}

/// Computes exact fixed-point Fibonacci price levels between two anchor prices.
pub fn compute_fib_levels(start: Price, end: Price, ratios: &[f32]) -> Vec<FibLevel> {
    let s = start.to_f64();
    let e = end.to_f64();
    let span = s - e;
    ratios
        .iter()
        .map(|&ratio| FibLevel {
            ratio,
            price: Price::from_f64(e + span * f64::from(ratio)),
        })
        .collect()
}

/// Computes 3-point Trend-Based Fibonacci Extension levels projecting `(p0 -> p1)` from pivot `p2`.
pub fn compute_fib_extension(p0: Price, p1: Price, p2: Price, ratios: &[f32]) -> Vec<FibLevel> {
    let impulse = p1.to_f64() - p0.to_f64();
    let base = p2.to_f64();
    ratios
        .iter()
        .map(|&ratio| FibLevel {
            ratio,
            price: Price::from_f64(base + impulse * f64::from(ratio)),
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PitchforkVariant {
    Andrews,
    Schiff,
    ModifiedSchiff,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PitchforkProjection {
    pub origin_ts: f64,
    pub origin_price: f64,
    pub mid_ts: f64,
    pub mid_price: f64,
    pub slope_per_ns: f64,
    pub half_width_price: f64,
}

/// Computes median origin, midpoint, slope, and parallel tine offsets for Andrews, Schiff,
/// and Modified Schiff 3-point Pitchforks.
pub fn compute_pitchfork(
    p0: AnchorPoint,
    p1: AnchorPoint,
    p2: AnchorPoint,
    variant: PitchforkVariant,
) -> Option<PitchforkProjection> {
    let p0_t = p0.timestamp_ns as f64;
    let p0_p = p0.price.to_f64();
    let p1_t = p1.timestamp_ns as f64;
    let p1_p = p1.price.to_f64();
    let p2_t = p2.timestamp_ns as f64;
    let p2_p = p2.price.to_f64();

    let (origin_ts, origin_price) = match variant {
        PitchforkVariant::Andrews => (p0_t, p0_p),
        PitchforkVariant::Schiff => (p0_t, (p0_p + p1_p) * 0.5),
        PitchforkVariant::ModifiedSchiff => ((p0_t + p1_t) * 0.5, (p0_p + p1_p) * 0.5),
    };

    let mid_ts = (p1_t + p2_t) * 0.5;
    let mid_price = (p1_p + p2_p) * 0.5;
    let dt = mid_ts - origin_ts;
    if dt.abs() < 1.0 {
        return None;
    }
    let slope_per_ns = (mid_price - origin_price) / dt;
    // Vertical price offset of P1 relative to median line evaluated at P1's timestamp
    let median_at_p1 = origin_price + slope_per_ns * (p1_t - origin_ts);
    let half_width_price = (p1_p - median_at_p1).abs();

    Some(PitchforkProjection {
        origin_ts,
        origin_price,
        mid_ts,
        mid_price,
        slope_per_ns,
        half_width_price,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HarmonicAnalysis {
    pub pattern_name: String,
    pub is_bullish: bool,
    pub ab_xa: f64,
    pub bc_ab: f64,
    pub cd_bc: f64,
    pub ad_xa: f64,
    pub prz_price: f64,
}

/// Classifies a 5-point `X-A-B-C-D` structure against institutional Fibonacci harmonic tolerances
/// (Gartley, Bat, Butterfly, Crab, Shark, or Custom XABCD).
pub fn classify_harmonic_xabcd(anchors: &[AnchorPoint]) -> Option<HarmonicAnalysis> {
    if anchors.len() < 5 {
        return None;
    }
    let x = anchors[0].price.to_f64();
    let a = anchors[1].price.to_f64();
    let b = anchors[2].price.to_f64();
    let c = anchors[3].price.to_f64();
    let d = anchors[4].price.to_f64();

    let xa = (a - x).abs();
    let ab = (b - a).abs();
    let bc = (c - b).abs();
    let cd = (d - c).abs();
    let ad = (d - a).abs();
    if xa < 1e-12 || ab < 1e-12 || bc < 1e-12 {
        return None;
    }

    let ab_xa = ab / xa;
    let bc_ab = bc / ab;
    let cd_bc = cd / bc;
    let ad_xa = ad / xa;
    let is_bullish = a > x;

    let near = |v: f64, target: f64, tol: f64| (v - target).abs() <= tol;
    let in_band = |v: f64, lo: f64, hi: f64| v >= lo && v <= hi;

    let pattern_name = if near(ab_xa, 0.618, 0.065)
        && in_band(bc_ab, 0.35, 0.92)
        && near(ad_xa, 0.786, 0.065)
    {
        "Gartley"
    } else if in_band(ab_xa, 0.35, 0.54) && in_band(bc_ab, 0.35, 0.92) && near(ad_xa, 0.886, 0.065)
    {
        "Bat"
    } else if near(ab_xa, 0.786, 0.07) && in_band(bc_ab, 0.35, 0.92) && in_band(ad_xa, 1.22, 1.68) {
        "Butterfly"
    } else if in_band(ab_xa, 0.35, 0.66) && in_band(bc_ab, 0.35, 0.92) && near(ad_xa, 1.618, 0.12) {
        "Crab"
    } else if in_band(bc_ab, 1.10, 1.68) && in_band(ad_xa, 0.84, 1.16) {
        "Shark"
    } else {
        "XABCD Harmonic"
    };

    Some(HarmonicAnalysis {
        pattern_name: format!(
            "{} {}",
            if is_bullish { "Bullish" } else { "Bearish" },
            pattern_name
        ),
        is_bullish,
        ab_xa,
        bc_ab,
        cd_bc,
        ad_xa,
        prz_price: d,
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElliottValidation {
    pub is_valid_impulse: bool,
    pub is_bullish: bool,
    pub wave3_to_wave1_ratio: f64,
    pub notes: Vec<String>,
}

/// Validates a 6-anchor (`0-1-2-3-4-5`) Elliott Impulse Wave against core Elliott rules:
/// 1. Wave 2 cannot retrace > 100% of Wave 1
/// 2. Wave 3 cannot be the shortest impulse wave among Waves 1, 3, and 5
/// 3. Wave 4 cannot overlap Wave 1 price territory
pub fn validate_elliott_impulse(anchors: &[AnchorPoint]) -> Option<ElliottValidation> {
    if anchors.len() < 6 {
        return None;
    }
    let p0 = anchors[0].price.to_f64();
    let p1 = anchors[1].price.to_f64();
    let p2 = anchors[2].price.to_f64();
    let p3 = anchors[3].price.to_f64();
    let p4 = anchors[4].price.to_f64();
    let p5 = anchors[5].price.to_f64();

    let is_bullish = p1 >= p0;
    let w1 = (p1 - p0).abs().max(1e-12);
    let w3 = (p3 - p2).abs();
    let w5 = (p5 - p4).abs();

    let mut valid = true;
    let mut notes = Vec::new();

    if is_bullish {
        if p2 <= p0 {
            valid = false;
            notes.push("Rule violation: Wave 2 retraced below Wave 0 origin".into());
        }
        if p4 <= p1 {
            valid = false;
            notes.push("Rule violation: Wave 4 overlapped Wave 1 top".into());
        }
    } else {
        if p2 >= p0 {
            valid = false;
            notes.push("Rule violation: Wave 2 retraced above Wave 0 origin".into());
        }
        if p4 >= p1 {
            valid = false;
            notes.push("Rule violation: Wave 4 overlapped Wave 1 low".into());
        }
    }

    if w3 < w1 && w3 < w5 {
        valid = false;
        notes.push("Rule violation: Wave 3 is the shortest impulse leg".into());
    }

    let ratio = w3 / w1;
    if valid {
        notes.push(format!("Valid 5-wave impulse (W3 = {:.2}x W1)", ratio));
    }

    Some(ElliottValidation {
        is_valid_impulse: valid,
        is_bullish,
        wave3_to_wave1_ratio: ratio,
        notes,
    })
}

/// Evaluates the interpolated/projected price of a line-based drawing (`TrendLine`, `Ray`,
/// `ExtendedLine`, `HorizontalLine`, `HorizontalRay`, `AndrewsPitchfork`, `SchiffPitchfork`,
/// `ModifiedSchiffPitchfork`) at timestamp `timestamp_ns` for real-time Drawing-Intersection Alerts.
pub fn interpolate_drawing_price_at(drawing: &DrawingObject, timestamp_ns: i64) -> Option<f64> {
    let a = &drawing.anchors;
    if a.is_empty() {
        return None;
    }
    match &drawing.tool {
        DrawingTool::HorizontalLine => Some(a[0].price.to_f64()),
        DrawingTool::HorizontalRay => {
            if timestamp_ns >= a[0].timestamp_ns {
                Some(a[0].price.to_f64())
            } else {
                None
            }
        }
        DrawingTool::TrendLine {
            extend_left,
            extend_right,
        } if a.len() >= 2 => {
            let (t0, p0) = (a[0].timestamp_ns, a[0].price.to_f64());
            let (t1, p1) = (a[1].timestamp_ns, a[1].price.to_f64());
            let (min_t, max_t) = (t0.min(t1), t0.max(t1));
            if !*extend_left && timestamp_ns < min_t {
                return None;
            }
            if !*extend_right && timestamp_ns > max_t {
                return None;
            }
            let dt = (t1 - t0) as f64;
            if dt.abs() < 1.0 {
                return Some(p1);
            }
            Some(p0 + ((timestamp_ns - t0) as f64 / dt) * (p1 - p0))
        }
        DrawingTool::Ray | DrawingTool::ExtendedLine | DrawingTool::InfoLine if a.len() >= 2 => {
            let (t0, p0) = (a[0].timestamp_ns, a[0].price.to_f64());
            let (t1, p1) = (a[1].timestamp_ns, a[1].price.to_f64());
            if matches!(drawing.tool, DrawingTool::Ray)
                && ((t1 >= t0 && timestamp_ns < t0) || (t1 < t0 && timestamp_ns > t0))
            {
                return None;
            }
            let dt = (t1 - t0) as f64;
            if dt.abs() < 1.0 {
                return Some(p1);
            }
            Some(p0 + ((timestamp_ns - t0) as f64 / dt) * (p1 - p0))
        }
        DrawingTool::AndrewsPitchfork
        | DrawingTool::SchiffPitchfork
        | DrawingTool::ModifiedSchiffPitchfork
            if a.len() >= 3 =>
        {
            let variant = match drawing.tool {
                DrawingTool::SchiffPitchfork => PitchforkVariant::Schiff,
                DrawingTool::ModifiedSchiffPitchfork => PitchforkVariant::ModifiedSchiff,
                _ => PitchforkVariant::Andrews,
            };
            let proj = compute_pitchfork(a[0], a[1], a[2], variant)?;
            if (timestamp_ns as f64) < proj.origin_ts {
                return None;
            }
            Some(proj.origin_price + proj.slope_per_ns * ((timestamp_ns as f64) - proj.origin_ts))
        }
        _ => None,
    }
}

/// Risk/Reward metrics for LongPosition and ShortPosition chart tools.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RiskReward {
    pub risk_abs: f64,
    pub reward_abs: f64,
    pub risk_pct: f64,
    pub reward_pct: f64,
    pub rr_ratio: f64,
}

pub fn compute_risk_reward(
    entry: Price,
    stop_loss: Price,
    take_profit: Price,
    is_long: bool,
) -> RiskReward {
    let e = entry.to_f64();
    let sl = stop_loss.to_f64();
    let tp = take_profit.to_f64();

    let (risk_abs, reward_abs) = if is_long {
        ((e - sl).max(0.0), (tp - e).max(0.0))
    } else {
        ((sl - e).max(0.0), (e - tp).max(0.0))
    };

    let risk_pct = if e.abs() > 1e-12 {
        (risk_abs / e) * 100.0
    } else {
        0.0
    };
    let reward_pct = if e.abs() > 1e-12 {
        (reward_abs / e) * 100.0
    } else {
        0.0
    };
    let rr_ratio = if risk_abs > 1e-12 {
        reward_abs / risk_abs
    } else {
        0.0
    };

    RiskReward {
        risk_abs,
        reward_abs,
        risk_pct,
        reward_pct,
        rr_ratio,
    }
}

/// Squared Euclidean distance from point `(px, py)` to line segment `(x1, y1)-(x2, y2)`.
pub fn point_to_segment_distance_sq(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-9_f32 {
        let ex = px - x1;
        let ey = py - y1;
        return ex * ex + ey * ey;
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0_f32, 1.0_f32);
    let proj_x = x1 + t * dx;
    let proj_y = y1 + t * dy;
    let ex = px - proj_x;
    let ey = py - proj_y;
    ex * ex + ey * ey
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Actor, DrawingStyle};

    #[test]
    fn fib_and_rr_and_hit_test_math() {
        let levels = compute_fib_levels(
            Price::from_f64(100.0),
            Price::from_f64(200.0),
            &[0.0, 0.5, 1.0],
        );
        assert_eq!(levels[0].price, Price::from_f64(200.0));
        assert_eq!(levels[1].price, Price::from_f64(150.0));
        assert_eq!(levels[2].price, Price::from_f64(100.0));

        let rr = compute_risk_reward(
            Price::from_f64(100.0),
            Price::from_f64(95.0),
            Price::from_f64(115.0),
            true,
        );
        assert!((rr.rr_ratio - 3.0).abs() < 1e-9);

        let d2 =
            point_to_segment_distance_sq(5.0_f32, 3.0_f32, 0.0_f32, 0.0_f32, 10.0_f32, 0.0_f32);
        assert!((d2 - 9.0_f32).abs() < 1e-6_f32);
    }

    #[test]
    fn harmonic_gartley_elliott_and_drawing_interpolation_work() {
        // Bullish Gartley: X=100, A=200 (XA=100), B=138.2 (AB/XA=0.618), C=176.4, D=121.4 (AD/XA=0.786)
        let anchors = vec![
            AnchorPoint {
                timestamp_ns: 10,
                price: Price::from_f64(100.0),
            },
            AnchorPoint {
                timestamp_ns: 20,
                price: Price::from_f64(200.0),
            },
            AnchorPoint {
                timestamp_ns: 30,
                price: Price::from_f64(138.2),
            },
            AnchorPoint {
                timestamp_ns: 40,
                price: Price::from_f64(176.4),
            },
            AnchorPoint {
                timestamp_ns: 50,
                price: Price::from_f64(121.4),
            },
        ];
        let harm = classify_harmonic_xabcd(&anchors).unwrap();
        assert_eq!(harm.pattern_name, "Bullish Gartley");

        let elliott = validate_elliott_impulse(&[
            AnchorPoint {
                timestamp_ns: 1,
                price: Price::from_f64(100.0),
            },
            AnchorPoint {
                timestamp_ns: 2,
                price: Price::from_f64(120.0),
            },
            AnchorPoint {
                timestamp_ns: 3,
                price: Price::from_f64(110.0),
            },
            AnchorPoint {
                timestamp_ns: 4,
                price: Price::from_f64(150.0),
            },
            AnchorPoint {
                timestamp_ns: 5,
                price: Price::from_f64(135.0),
            },
            AnchorPoint {
                timestamp_ns: 6,
                price: Price::from_f64(165.0),
            },
        ])
        .unwrap();
        assert!(elliott.is_valid_impulse);
        assert!((elliott.wave3_to_wave1_ratio - 2.0).abs() < 1e-6);

        let ray = DrawingObject::new(
            "Manual",
            Actor::Human,
            DrawingTool::Ray,
            vec![
                AnchorPoint {
                    timestamp_ns: 100,
                    price: Price::from_f64(50.0),
                },
                AnchorPoint {
                    timestamp_ns: 200,
                    price: Price::from_f64(60.0),
                },
            ],
            DrawingStyle::default(),
        );
        let projected = interpolate_drawing_price_at(&ray, 300).unwrap();
        assert!((projected - 70.0).abs() < 1e-6);
    }
}
