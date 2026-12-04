// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::types::Price;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Identifies whether an action or drawing originated from a human trader or an AI agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Actor {
    Human,
    Ai {
        agent_id: String,
        #[serde(default)]
        rationale: Option<String>,
    },
}

/// Price-and-time anchored coordinate (never screen pixels) so drawings stay locked
/// across zoom levels, pan offsets, log/linear scales, and timeframe switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AnchorPoint {
    pub timestamp_ns: i64,
    pub price: Price,
}

/// Visual styling for any chart drawing object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingStyle {
    /// RGBA hex string, e.g. "#22C55E" or "#38BDF8CC"
    pub stroke_color: String,
    pub fill_color: Option<String>,
    pub line_width: f32,
    pub dashed: bool,
    pub opacity: f32,
    pub label: Option<String>,
}

impl Default for DrawingStyle {
    fn default() -> Self {
        Self {
            stroke_color: "#38BDF8".to_string(),
            fill_color: Some("#38BDF822".to_string()),
            line_width: 1.5,
            dashed: false,
            opacity: 1.0,
            label: None,
        }
    }
}

/// Controls which timeframe bounds a drawing is visible on (e.g. show 4H zones on 15m, hide on 1W).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct TimeframeVisibility {
    pub min_seconds: Option<u64>,
    pub max_seconds: Option<u64>,
}

/// Complete TradingView-grade drawing tool catalog — 100% shared between human UI and AI agents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "tool", rename_all = "snake_case")]
pub enum DrawingTool {
    // 1. Trend Lines & Channels
    TrendLine {
        extend_left: bool,
        extend_right: bool,
    },
    Ray,
    InfoLine,
    ExtendedLine,
    TrendAngle,
    HorizontalLine,
    HorizontalRay,
    VerticalLine,
    CrossLine,
    ParallelChannel {
        extend_right: bool,
    },
    RegressionTrend {
        upper_std: f32,
        lower_std: f32,
    },
    FlatTopBottomChannel,
    DisjointChannel,

    // 2. Pitchforks, Fibonacci & Gann
    AndrewsPitchfork,
    SchiffPitchfork,
    ModifiedSchiffPitchfork,
    InsidePitchfork,
    FibRetracement {
        levels: Vec<f32>,
        extend_right: bool,
    },
    TrendBasedFibExtension {
        levels: Vec<f32>,
    },
    FibChannel,
    FibTimeZone,
    FibSpeedResistanceFan,
    FibCircles,
    FibArcs,
    FibWedge,
    GannBox,
    GannSquare,
    GannFan,

    // 3. Geometric Shapes, Zones & Freehand
    Rectangle,
    RotatedRectangle,
    Path,
    Polyline,
    Triangle,
    Ellipse,
    Circle,
    Arc,
    Curve,
    Brush,
    Highlighter,
    ArrowMarker {
        direction: String,
    },

    // 4. Annotations, Labels & On-Chart Tables
    Text {
        content: String,
    },
    AnchoredText {
        content: String,
    },
    Note {
        title: String,
        body: String,
    },
    PriceNote {
        content: String,
    },
    Callout {
        content: String,
    },
    PriceLabel,
    FlagMark,
    StatsTable {
        title: String,
        rows: Vec<(String, String)>,
    },

    // 5. Patterns, Harmonics, Elliott Waves & Cycles
    HarmonicXabcd,
    CypherPattern,
    HeadAndShoulders,
    AbcdPattern,
    ThreeDrives,
    ElliottImpulse,
    ElliottCorrection,
    ElliottTriangle,
    ElliottDoubleCombo,
    ElliottTripleCombo,
    CyclicLines,
    TimeCycles,
    SineLine,

    // 6. Forecasting, Risk/Reward & Measurement
    LongPosition {
        entry: Price,
        stop_loss: Price,
        take_profit: Price,
        risk_percent: Option<f32>,
    },
    ShortPosition {
        entry: Price,
        stop_loss: Price,
        take_profit: Price,
        risk_percent: Option<f32>,
    },
    Forecast {
        target_price: Price,
    },
    BarsPattern,
    GhostFeed,
    PriceRange,
    DateRange,
    DateAndPriceRange,

    // 7. Anchored Volume & Profile Tools
    AnchoredVwap {
        std_bands: Vec<f32>,
    },
    FixedRangeVolumeProfile {
        row_size: u16,
    },
    AnchoredVolumeProfile {
        row_size: u16,
    },
}

/// A persisted, versioned drawing object on a Candel chart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingObject {
    pub id: Uuid,
    pub layer_id: String,
    pub author: Actor,
    pub tool: DrawingTool,
    pub anchors: Vec<AnchorPoint>,
    pub style: DrawingStyle,
    pub visibility: TimeframeVisibility,
    pub locked: bool,
    pub visible: bool,
}

impl DrawingObject {
    pub fn new(
        layer_id: impl Into<String>,
        author: Actor,
        tool: DrawingTool,
        anchors: Vec<AnchorPoint>,
        style: DrawingStyle,
    ) -> Self {
        Self {
            id: crate::next_entity_uuid(),
            layer_id: layer_id.into(),
            author,
            tool,
            anchors,
            style,
            visibility: TimeframeVisibility::default(),
            locked: false,
            visible: true,
        }
    }
}
