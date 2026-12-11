// Page tile quads. M0 draws true color; the recolor uniforms (group 0) arrive in M3.

@group(0) @binding(0) var tile_tex: texture_2d<f32>;
@group(0) @binding(1) var tile_samp: sampler;

struct VsIn { @location(0) pos: vec2<f32>, @location(1) uv: vec2<f32> };
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_page(in: VsIn) -> VsOut {
    var out: VsOut;
    out.pos = vec4<f32>(in.pos, 0.0, 1.0);
    out.uv = in.uv;
    return out;
}

@fragment
fn fs_page(in: VsOut) -> @location(0) vec4<f32> {
    // Rgba8UnormSrgb sampling returns linear RGB; the sRGB target re-encodes it.
    let c = textureSample(tile_tex, tile_samp, in.uv).rgb;
    return vec4<f32>(c, 1.0);
}
