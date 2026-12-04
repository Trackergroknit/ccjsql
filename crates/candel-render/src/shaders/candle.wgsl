// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Instanced OHLC Candlestick Shader (Body + Wick in a single GPU draw call)

struct CameraUniform {
    left_bar: f32,
    visible_bars: f32,
    min_price: f32,
    max_price: f32,
};

@group(0) @binding(0)
var<uniform> cam: CameraUniform;

struct InstanceInput {
    @location(0) bar_index: f32,
    @location(1) open: f32,
    @location(2) high: f32,
    @location(3) low: f32,
    @location(4) close: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

fn to_ndc_x(bar: f32) -> f32 {
    return ((bar - cam.left_bar) / cam.visible_bars) * 2.0 - 1.0;
}

fn to_ndc_y(price: f32) -> f32 {
    let span = max(cam.max_price - cam.min_price, 0.000001);
    return ((price - cam.min_price) / span) * 2.0 - 1.0;
}

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    inst: InstanceInput,
) -> VertexOutput {
    // 12 vertices per candle instance: 0..5 = wick quad, 6..11 = body quad
    let is_body = vid >= 6u;
    let qv = vid % 6u;

    // Quad corner mapping: (0,0), (1,0), (1,1), (0,0), (1,1), (0,1)
    var ux: f32 = 0.0;
    var uy: f32 = 0.0;
    if (qv == 1u || qv == 2u || qv == 4u) {
        ux = 1.0;
    }
    if (qv == 2u || qv == 4u || qv == 5u) {
        uy = 1.0;
    }

    let bull = inst.close >= inst.open;
    let body_lo = min(inst.open, inst.close);
    let body_hi = max(inst.open, inst.close);

    let half_w = select(0.08, 0.34, is_body);
    let y_lo = select(inst.low, body_lo, is_body);
    let y_hi = select(inst.high, body_hi, is_body);

    let x_bar = inst.bar_index + mix(-half_w, half_w, ux);
    let y_price = mix(y_lo, y_hi, uy);

    var out: VertexOutput;
    out.clip_position = vec4<f32>(to_ndc_x(x_bar), to_ndc_y(y_price), 0.0, 1.0);
    if (bull) {
        out.color = vec4<f32>(0.133, 0.773, 0.369, 1.0); // #22C55E
    } else {
        out.color = vec4<f32>(0.937, 0.267, 0.267, 1.0); // #EF4444
    }
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}
