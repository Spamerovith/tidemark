// UI: rounded rectangles (solid, glass, shadow, gradient) and coloured triangles.

struct Screen {
    size: vec2<f32>,
    _p: vec2<f32>,
};
@group(0) @binding(0) var<uniform> screen: Screen;
@group(0) @binding(1) var blur_tex: texture_2d<f32>;
@group(0) @binding(2) var blur_smp: sampler;

fn px_to_clip(p: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(p.x / screen.size.x * 2.0 - 1.0, 1.0 - p.y / screen.size.y * 2.0, 0.0, 1.0);
}

struct QuadIn {
    @location(0) rect: vec4<f32>,     // x, y, w, h (px)
    @location(1) params: vec4<f32>,   // radius, border width, kind, softness
    @location(2) fill: vec4<f32>,
    @location(3) border: vec4<f32>,
    @location(4) fill2: vec4<f32>,
};

struct QuadOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) hs: vec2<f32>,
    @location(2) @interpolate(flat) params: vec4<f32>,
    @location(3) @interpolate(flat) fill: vec4<f32>,
    @location(4) @interpolate(flat) border: vec4<f32>,
    @location(5) @interpolate(flat) fill2: vec4<f32>,
};

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32, q: QuadIn) -> QuadOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let c = corners[vi];
    let grow = q.params.w + 1.0;
    let hs = q.rect.zw * 0.5;
    let center = q.rect.xy + hs;
    let local = (c * 2.0 - 1.0) * (hs + vec2<f32>(grow));
    var out: QuadOut;
    out.pos = px_to_clip(center + local);
    out.local = local;
    out.hs = hs;
    out.params = q.params;
    out.fill = q.fill;
    out.border = q.border;
    out.fill2 = q.fill2;
    return out;
}

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_quad(in: QuadOut) -> @location(0) vec4<f32> {
    let r = min(in.params.x, min(in.hs.x, in.hs.y));
    let d = sd_round_box(in.local, in.hs, r);
    let kind = u32(in.params.z + 0.5);
    if (kind == 2u) {
        // soft shadow
        let s = max(in.params.w, 1.0);
        let a = in.fill.a * (1.0 - smoothstep(-s, s, d));
        return vec4<f32>(in.fill.rgb, a);
    }
    let cover = clamp(0.5 - d, 0.0, 1.0);
    if (cover <= 0.0) {
        discard;
    }
    var col = in.fill;
    if (kind == 1u) {
        let uv = in.pos.xy / screen.size;
        let b = textureSampleLevel(blur_tex, blur_smp, uv, 0.0).rgb;
        col = vec4<f32>(mix(b, in.fill.rgb, in.fill.a), in.fill2.a);
    } else if (kind == 3u) {
        let t = clamp((in.local.y + in.hs.y) / max(in.hs.y * 2.0, 1.0), 0.0, 1.0);
        col = mix(in.fill, in.fill2, t);
    }
    let bw = in.params.y;
    if (bw > 0.0) {
        let inner = clamp(0.5 - (d + bw), 0.0, 1.0);
        // blend border over the fill where we are inside the border band
        let band = 1.0 - inner;
        let bc = in.border;
        let rgb = mix(col.rgb, bc.rgb, bc.a * band);
        let a = col.a + (1.0 - col.a) * bc.a * band;
        col = vec4<f32>(rgb, a);
    }
    return vec4<f32>(col.rgb, col.a * cover);
}

struct TriOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_tri(@location(0) p: vec2<f32>, @location(1) color: vec4<f32>) -> TriOut {
    var out: TriOut;
    out.pos = px_to_clip(p);
    out.color = color;
    return out;
}

@fragment
fn fs_tri(in: TriOut) -> @location(0) vec4<f32> {
    return in.color;
}
