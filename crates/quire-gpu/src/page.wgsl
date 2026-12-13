// Page tile quads. Tiles are always true color; recoloring happens here, from a uniform block,
// so switching it or the theme costs nothing. The math matches `recolor.rs`, which tests it.

@group(0) @binding(0) var tile_tex: texture_2d<f32>;
@group(0) @binding(1) var tile_samp: sampler;

struct Recolor {
    dark: vec4<f32>,
    light: vec4<f32>,
    dark_lab: vec4<f32>,
    light_lab: vec4<f32>,
    mode: u32,
    gamma: f32,
    paper_alpha: f32,
    pad0: u32,
};
@group(1) @binding(0) var<uniform> rc: Recolor;

struct VsIn { @location(0) pos: vec2<f32>, @location(1) uv: vec2<f32> };
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_page(in: VsIn) -> VsOut {
    var out: VsOut;
    out.pos = vec4<f32>(in.pos, 0.0, 1.0);
    out.uv = in.uv;
    return out;
}

fn cbrt(x: f32) -> f32 { return sign(x) * pow(abs(x), 1.0 / 3.0); }

fn to_oklab(c: vec3<f32>) -> vec3<f32> {
    let l = 0.4122214708 * c.r + 0.5363325363 * c.g + 0.0514459929 * c.b;
    let m = 0.2119034982 * c.r + 0.6806995451 * c.g + 0.1073969566 * c.b;
    let s = 0.0883024619 * c.r + 0.2817188376 * c.g + 0.6299787005 * c.b;
    let l_ = cbrt(l);
    let m_ = cbrt(m);
    let s_ = cbrt(s);
    return vec3<f32>(
        0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
        1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
        0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_);
}

fn from_oklab(c: vec3<f32>) -> vec3<f32> {
    let l_ = c.x + 0.3963377774 * c.y + 0.2158037573 * c.z;
    let m_ = c.x - 0.1055613458 * c.y - 0.0638541728 * c.z;
    let s_ = c.x - 0.0894841775 * c.y - 1.2914855480 * c.z;
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    return vec3<f32>(
         4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s);
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// Paper is drawn `paper_alpha` opaque and ink stays solid, so a see-through window shows
// through the page. The layer wants color premultiplied as stored (sRGB), so the multiply
// happens there and the result goes back to linear for the sRGB target.
fn see_through(c: vec3<f32>, paper: f32) -> vec4<f32> {
    let a = mix(1.0, rc.paper_alpha, paper);
    return vec4<f32>(to_linear(to_srgb(c) * a), a);
}

@fragment
fn fs_page(in: VsOut) -> @location(0) vec4<f32> {
    // Rgba8UnormSrgb sampling returns linear RGB; the sRGB target re-encodes it.
    let c = textureSample(tile_tex, tile_samp, in.uv).rgb;
    let lum = clamp(dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    if (rc.mode == 0u) {
        return see_through(c, lum);
    }
    if (rc.mode == 1u) {
        let l = pow(lum, rc.gamma);
        return see_through(mix(rc.dark.rgb, rc.light.rgb, l), l);
    }
    var lab = to_oklab(c);
    let t = pow(clamp(lab.x, 0.0, 1.0), rc.gamma);
    lab = vec3<f32>(mix(rc.dark_lab.x, rc.light_lab.x, t), lab.yz + mix(rc.dark_lab.yz, rc.light_lab.yz, t));
    return see_through(clamp(from_oklab(lab), vec3<f32>(0.0), vec3<f32>(1.0)), t);
}
