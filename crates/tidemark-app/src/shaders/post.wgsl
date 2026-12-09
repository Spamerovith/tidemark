// Full-screen passes: dual-Kawase blur and scene composite.

struct Post {
    // texel size of the source texture
    texel: vec2<f32>,
    // composite: brightness, saturation
    brightness: f32,
    saturation: f32,
};
@group(0) @binding(0) var<uniform> post: Post;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct FsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> FsOut {
    let x = f32((vi << 1u) & 2u);
    let y = f32(vi & 2u);
    var out: FsOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@fragment
fn fs_down(in: FsOut) -> @location(0) vec4<f32> {
    let h = post.texel * 0.5;
    var s = textureSample(src, smp, in.uv) * 4.0;
    s += textureSample(src, smp, in.uv - h);
    s += textureSample(src, smp, in.uv + h);
    s += textureSample(src, smp, in.uv + vec2<f32>(h.x, -h.y));
    s += textureSample(src, smp, in.uv - vec2<f32>(h.x, -h.y));
    return s / 8.0;
}

@fragment
fn fs_up(in: FsOut) -> @location(0) vec4<f32> {
    let h = post.texel * 0.5;
    var s = textureSample(src, smp, in.uv + vec2<f32>(-h.x * 2.0, 0.0));
    s += textureSample(src, smp, in.uv + vec2<f32>(-h.x, h.y)) * 2.0;
    s += textureSample(src, smp, in.uv + vec2<f32>(0.0, h.y * 2.0));
    s += textureSample(src, smp, in.uv + vec2<f32>(h.x, h.y)) * 2.0;
    s += textureSample(src, smp, in.uv + vec2<f32>(h.x * 2.0, 0.0));
    s += textureSample(src, smp, in.uv + vec2<f32>(h.x, -h.y)) * 2.0;
    s += textureSample(src, smp, in.uv + vec2<f32>(0.0, -h.y * 2.0));
    s += textureSample(src, smp, in.uv + vec2<f32>(-h.x, -h.y)) * 2.0;
    return s / 12.0;
}

@fragment
fn fs_composite(in: FsOut) -> @location(0) vec4<f32> {
    let c = textureSample(src, smp, in.uv).rgb;
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let sat = mix(vec3<f32>(l), c, post.saturation);
    return vec4<f32>(sat * post.brightness, 1.0);
}
