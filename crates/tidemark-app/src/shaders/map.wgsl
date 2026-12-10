// Province fills and borders.
//
// Province data lives in two textures indexed by province id:
//   prov_color: final fill colour (sRGB, pre-mixed with the ocean)
//   prov_owner: owner country id (0xffffffff = none)

struct View {
    // clip = vec2((x + wrap * 360) * scale.x + offset.x, y * scale.y + offset.y)
    scale: vec2<f32>,
    offset: vec2<f32>,
    // map units per physical pixel
    upp: f32,
    // first world copy index (wrap) for instance 0
    wrap0: f32,
    // pixels per logical pixel
    dpr: f32,
    // 0..1 visibility of province borders
    prov_alpha: f32,
    selected: u32,
    flash: u32,
    flash_t: f32,
    time: f32,
    accent: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var prov_color: texture_2d<f32>;
@group(0) @binding(2) var prov_owner: texture_2d<u32>;
// a front inside a province: x row in front_segments, y how far it has got,
// z attacker colour + 1, w number of segments (0 = no front)
@group(0) @binding(3) var prov_front: texture_2d<f32>;
// the borders the fronts started at: x1, y1, x2, y2
@group(0) @binding(4) var front_segments: texture_2d<f32>;

const TEX_W: u32 = 2048u;
const NONE: u32 = 0xffffffffu;

fn texel(id: u32) -> vec2<i32> {
    return vec2<i32>(i32(id % TEX_W), i32(id / TEX_W));
}

fn to_clip(p: vec2<f32>, inst: u32) -> vec4<f32> {
    let x = p.x + (view.wrap0 + f32(inst)) * 360.0;
    return vec4<f32>(x * view.scale.x + view.offset.x, p.y * view.scale.y + view.offset.y, 0.0, 1.0);
}

// ---------------------------------------------------------------- fills

struct FillOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) @interpolate(flat) front: vec4<f32>,
    @location(2) map: vec2<f32>,
};

@vertex
fn vs_fill(@location(0) p: vec2<f32>, @location(1) prov: u32, @builtin(instance_index) inst: u32) -> FillOut {
    var out: FillOut;
    out.pos = to_clip(p, inst);
    var c = textureLoad(prov_color, texel(prov), 0).rgb;
    if (prov == view.selected) {
        c = mix(c, vec3<f32>(1.0, 1.0, 1.0), 0.13);
    }
    if (prov == view.flash) {
        c = mix(c, view.accent.rgb, 0.55 * (1.0 - view.flash_t));
    }
    out.color = vec4<f32>(c, 1.0);
    out.front = textureLoad(prov_front, texel(prov), 0);
    out.map = p;
    return out;
}

@fragment
fn fs_fill(in: FillOut) -> @location(0) vec4<f32> {
    if (in.front.w < 0.5) {
        return in.color;
    }
    let p = in.map;
    // distance to the nearest border the attack comes from
    let row = i32(in.front.x + 0.5);
    let count = i32(in.front.w + 0.5);
    var near = 1.0e9;
    for (var i = 0; i < count; i++) {
        let s = textureLoad(front_segments, vec2<i32>(i, row), 0);
        let ab = s.zw - s.xy;
        let t = clamp(dot(p - s.xy, ab) / max(dot(ab, ab), 1.0e-8), 0.0, 1.0);
        near = min(near, distance(p, s.xy + ab * t));
    }
    // an uneven edge with bulges and gaps, like a real front line
    let wobble = sin(p.x * 3.7 + p.y * 2.3) * 0.13 + sin(p.y * 6.1 - p.x * 4.9) * 0.09
        + sin(p.x * 13.0 + p.y * 7.0) * 0.045 + sin(p.x * 31.0 + p.y * 23.0) * 0.018;
    let radius = in.front.y;
    let d = near + wobble * clamp(radius * 2.5, 0.0, 1.0) - radius;
    var c = in.color.rgb;
    if (d < 0.0) {
        let n = u32(in.front.z - 0.5);
        c = vec3<f32>(f32((n >> 16u) & 255u), f32((n >> 8u) & 255u), f32(n & 255u)) / 255.0;
    }
    let px = abs(d) / view.upp / view.dpr;
    let line = 1.0 - smoothstep(0.8, 1.8, px);
    let glow = (1.0 - smoothstep(0.0, 9.0, px)) * 0.45;
    c = mix(c, vec3<f32>(1.0, 0.55, 0.35), glow);
    c = mix(c, vec3<f32>(1.0, 0.95, 0.85), line);
    return vec4<f32>(c, 1.0);
}

// ---------------------------------------------------------------- lines

struct Pass {
    // 0 borders, 1 coast glow, 2 selection glow, 3 selection line
    mode: u32,
    pulse: f32,
    _p0: f32,
    _p1: f32,
};
@group(1) @binding(0) var<uniform> pass_: Pass;

struct LineOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) side: f32,
    @location(2) soft: f32,
};

@vertex
fn vs_line(
    @location(0) p: vec2<f32>,
    @location(1) miter: vec2<f32>,
    @location(2) side: f32,
    @location(3) ab: vec2<u32>,
    @builtin(instance_index) inst: u32,
) -> LineOut {
    var w = 0.0;            // width in logical px
    var col = vec4<f32>(0.0);
    var soft = 0.0;
    let mode = pass_.mode;
    if (mode == 0u || mode == 1u) {
        let oa = textureLoad(prov_owner, texel(ab.x), 0).r;
        var coast = ab.y == NONE;
        var ob = NONE;
        if (!coast) {
            ob = textureLoad(prov_owner, texel(ab.y), 0).r;
        }
        // 0 when zoomed far out, 1 close up: jagged coasts (fjords) would
        // otherwise turn the lines into fur
        let near = clamp((1.0 / (view.upp * view.dpr) - 6.0) / 30.0, 0.0, 1.0);
        // the high half of an owner holds the war side: 1 player, 2 enemy
        let sa = select(oa >> 16u, 0u, oa == NONE);
        let sb = select(ob >> 16u, 0u, ob == NONE);
        let opposed = !coast && ((sa == 1u && sb == 2u) || (sa == 2u && sb == 1u));
        // where the fighting has already moved into a province, the line is
        // drawn there and not on the old border
        var moved = false;
        if (opposed) {
            moved = textureLoad(prov_front, texel(ab.x), 0).w > 0.5
                || textureLoad(prov_front, texel(ab.y), 0).w > 0.5;
        }
        if (opposed && !moved) {
            if (mode == 0u) {
                w = 2.4;
                col = vec4<f32>(1.0, 0.95, 0.85, 0.95);
            } else {
                w = 11.0;
                soft = 1.0;
                col = vec4<f32>(1.0, 0.55, 0.35, 0.55);
            }
        } else if (mode == 0u) {
            if (coast) {
                w = mix(0.8, 1.1, near);
                col = vec4<f32>(0.47, 0.67, 0.86, mix(0.22, 0.42, near));
            } else if (oa != ob) {
                w = 1.15;
                col = vec4<f32>(0.75, 0.82, 0.92, 0.40);
            } else {
                w = 0.75;
                col = vec4<f32>(0.75, 0.82, 0.92, 0.17 * view.prov_alpha);
            }
        } else if (coast) {
            w = mix(3.0, 6.0, near);
            soft = 1.0;
            col = vec4<f32>(0.47, 0.67, 0.86, mix(0.025, 0.11, near));
        }
    } else if (mode == 2u) {
        w = 12.0;
        soft = 1.0;
        col = vec4<f32>(view.accent.rgb, 0.30 + 0.14 * pass_.pulse);
    } else {
        w = 2.0;
        col = vec4<f32>(view.accent.rgb, 0.95);
    }
    var px = w * view.dpr;
    // keep hairlines at one pixel and fade them instead
    if (px > 0.0 && px < 1.0) {
        col.a = col.a * px;
        px = 1.0;
    }
    var out: LineOut;
    // wide soft strokes get a tight miter limit so hairpin turns do not spike
    var m = miter;
    let ml = length(m);
    if (soft > 0.5 && ml > 1.05) {
        m = m * (1.05 / ml);
    }
    let off = m * (px * 0.5 + select(0.0, 0.5, soft < 0.5)) * view.upp * side;
    out.pos = to_clip(p + off, inst);
    if (px == 0.0) {
        out.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
    }
    out.color = col;
    out.side = side;
    out.soft = soft;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    var a = in.color.a;
    if (in.soft > 0.5) {
        let t = 1.0 - abs(in.side);
        a = a * t * t;
    }
    return vec4<f32>(in.color.rgb, a);
}
