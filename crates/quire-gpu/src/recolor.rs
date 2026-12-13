//! Page recoloring: the shader's math ported to Rust so it can be unit-tested, and the
//! uniform block the page shader reads. Colors are linear RGB unless named `srgb`.

/// What the page shader does to each pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    /// Luminance blends from the dark color (ink) to the light color (paper).
    Plain,
    /// OKLab lightness is remapped; hue and chroma are kept, plus a theme tint.
    KeepHue,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recolor {
    pub mode: Mode,
    /// What black ink becomes (`recolor-darkcolor`), linear RGB.
    pub dark: [f32; 3],
    /// What white paper becomes (`recolor-lightcolor`), linear RGB.
    pub light: [f32; 3],
    pub gamma: f32,
}

/// The page shader's uniform block. Field order and padding match `page.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct RecolorUniforms {
    pub dark: [f32; 4],
    pub light: [f32; 4],
    pub dark_lab: [f32; 4],
    pub light_lab: [f32; 4],
    /// 0 off, 1 plain, 2 keep-hue.
    pub mode: u32,
    pub gamma: f32,
    /// How opaque paper is drawn, 0-1; ink stays opaque.
    pub paper_alpha: f32,
    pub _pad: u32,
}

impl RecolorUniforms {
    /// These settings with paper drawn `alpha` opaque, for a see-through window.
    pub fn with_paper_alpha(self, alpha: f32) -> Self {
        Self { paper_alpha: alpha.clamp(0.0, 1.0), ..self }
    }
}

pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// Linear sRGB to OKLab (Björn Ottosson's matrices, as in `page.wgsl`).
pub fn to_oklab(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c;
    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

pub fn from_oklab(c: [f32; 3]) -> [f32; 3] {
    let [ll, a, b] = c;
    let l = ll + 0.396_337_78 * a + 0.215_803_76 * b;
    let m = ll - 0.105_561_346 * a - 0.063_854_17 * b;
    let s = ll - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Recolor {
    /// From config colors (sRGB, alpha ignored).
    pub fn from_srgb(mode: Mode, dark: [f32; 4], light: [f32; 4], gamma: f32) -> Self {
        let lin = |c: [f32; 4]| [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2])];
        let gamma = if gamma.is_finite() && gamma > 0.0 { gamma } else { 1.0 };
        Self { mode, dark: lin(dark), light: lin(light), gamma }
    }

    /// One pixel, linear RGB in and out: what the shader returns.
    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        match self.mode {
            Mode::Off => c,
            Mode::Plain => {
                let l = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).clamp(0.0, 1.0).powf(self.gamma);
                [0, 1, 2].map(|i| mix(self.dark[i], self.light[i], l))
            }
            Mode::KeepHue => {
                let (dark, light) = (to_oklab(self.dark), to_oklab(self.light));
                let lab = to_oklab(c);
                let t = lab[0].clamp(0.0, 1.0).powf(self.gamma);
                let out =
                    [mix(dark[0], light[0], t), lab[1] + mix(dark[1], light[1], t), lab[2] + mix(dark[2], light[2], t)];
                from_oklab(out).map(|v| v.clamp(0.0, 1.0))
            }
        }
    }

    /// One pixel as the shader writes it with paper `paper_alpha` opaque: linear RGB,
    /// premultiplied in sRGB, and alpha.
    pub fn shade(&self, c: [f32; 3], paper_alpha: f32) -> [f32; 4] {
        let a = mix(1.0, paper_alpha, self.paperness(c));
        let rgb = self.apply(c).map(|v| srgb_to_linear(linear_to_srgb(v) * a));
        [rgb[0], rgb[1], rgb[2], a]
    }

    /// How much a pixel is paper rather than ink, 0-1: the lightness recoloring maps from.
    fn paperness(&self, c: [f32; 3]) -> f32 {
        let lum = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).clamp(0.0, 1.0);
        match self.mode {
            Mode::Off => lum,
            Mode::Plain => lum.powf(self.gamma),
            Mode::KeepHue => to_oklab(c)[0].clamp(0.0, 1.0).powf(self.gamma),
        }
    }

    pub fn uniforms(&self) -> RecolorUniforms {
        let four = |c: [f32; 3]| [c[0], c[1], c[2], 1.0];
        RecolorUniforms {
            dark: four(self.dark),
            light: four(self.light),
            dark_lab: four(to_oklab(self.dark)),
            light_lab: four(to_oklab(self.light)),
            mode: match self.mode {
                Mode::Off => 0,
                Mode::Plain => 1,
                Mode::KeepHue => 2,
            },
            gamma: self.gamma,
            paper_alpha: 1.0,
            _pad: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRUV_INK: [f32; 4] = [0xeb as f32 / 255.0, 0xdb as f32 / 255.0, 0xb2 as f32 / 255.0, 1.0];
    const GRUV_PAPER: [f32; 4] = [0x1d as f32 / 255.0, 0x20 as f32 / 255.0, 0x21 as f32 / 255.0, 1.0];

    fn close3(a: [f32; 3], b: [f32; 3], tol: f32) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
    }

    fn hue_deg(c: [f32; 3]) -> f32 {
        let lab = to_oklab(c);
        lab[2].atan2(lab[1]).to_degrees()
    }

    fn gruvbox(mode: Mode) -> Recolor {
        Recolor::from_srgb(mode, GRUV_INK, GRUV_PAPER, 1.0)
    }

    #[test]
    fn srgb_transfer_round_trips_and_hits_known_points() {
        assert_eq!(srgb_to_linear(0.0), 0.0);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(0.5) - 0.214).abs() < 1e-3);
        for i in 0..=20 {
            let v = i as f32 / 20.0;
            assert!((linear_to_srgb(srgb_to_linear(v)) - v).abs() < 1e-5, "{v}");
        }
    }

    #[test]
    fn oklab_of_white_and_black_and_round_trip() {
        assert!(close3(to_oklab([1.0; 3]), [1.0, 0.0, 0.0], 1e-3));
        assert!(close3(to_oklab([0.0; 3]), [0.0, 0.0, 0.0], 1e-6));
        for c in [[1.0, 0.0, 0.0], [0.2, 0.5, 0.9], [0.05, 0.7, 0.1]] {
            assert!(close3(from_oklab(to_oklab(c)), c, 1e-4), "{c:?}");
        }
    }

    #[test]
    fn off_leaves_pixels_alone() {
        let r = gruvbox(Mode::Off);
        assert_eq!(r.apply([0.3, 0.6, 0.1]), [0.3, 0.6, 0.1]);
    }

    #[test]
    fn plain_maps_paper_to_light_and_ink_to_dark() {
        let r = gruvbox(Mode::Plain);
        assert!(close3(r.apply([1.0; 3]), r.light, 1e-5));
        assert!(close3(r.apply([0.0; 3]), r.dark, 1e-5));
        let mid = r.apply([0.5; 3]);
        assert!(mid[0] < r.dark[0] && mid[0] > r.light[0], "{mid:?}");
    }

    #[test]
    fn from_srgb_converts_theme_colors_to_linear() {
        let r = gruvbox(Mode::Plain);
        assert!(close3(
            r.light,
            [
                srgb_to_linear(0x1d as f32 / 255.0),
                srgb_to_linear(0x20 as f32 / 255.0),
                srgb_to_linear(0x21 as f32 / 255.0)
            ],
            1e-6
        ));
    }

    #[test]
    fn gamma_above_one_pulls_midtones_toward_the_dark_color() {
        let flat = gruvbox(Mode::Plain).apply([0.5; 3]);
        let curved = Recolor { gamma: 2.0, ..gruvbox(Mode::Plain) }.apply([0.5; 3]);
        // On a dark theme the dark color is the bright ink, so midtones get brighter.
        assert!(curved[0] > flat[0]);
    }

    #[test]
    fn keep_hue_maps_paper_and_ink_to_the_theme_colors() {
        let r = gruvbox(Mode::KeepHue);
        assert!(close3(r.apply([1.0; 3]), r.light, 2e-3), "{:?} vs {:?}", r.apply([1.0; 3]), r.light);
        assert!(close3(r.apply([0.0; 3]), r.dark, 2e-3), "{:?} vs {:?}", r.apply([0.0; 3]), r.dark);
    }

    #[test]
    fn keep_hue_keeps_pure_red_red_within_two_degrees() {
        let r = gruvbox(Mode::KeepHue);
        let red = [1.0, 0.0, 0.0];
        let out = r.apply(red);
        let d = (hue_deg(out) - hue_deg(red) + 540.0).rem_euclid(360.0) - 180.0;
        assert!(d.abs() <= 2.0, "hue moved {d} degrees: {out:?}");
    }

    #[test]
    fn keep_hue_inverts_lightness_on_a_dark_theme() {
        let r = gruvbox(Mode::KeepHue);
        let dark_blue = to_oklab(r.apply([0.0, 0.0, 0.3]));
        let light_blue = to_oklab(r.apply([0.6, 0.7, 1.0]));
        assert!(dark_blue[0] > light_blue[0], "{dark_blue:?} {light_blue:?}");
    }

    #[test]
    fn keep_hue_output_stays_in_gamut() {
        let r = gruvbox(Mode::KeepHue);
        for c in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0], [0.0, 1.0, 1.0]] {
            assert!(r.apply(c).iter().all(|v| (0.0..=1.0).contains(v)), "{c:?}");
        }
    }

    #[test]
    fn uniforms_carry_mode_colors_and_lab() {
        let r = gruvbox(Mode::KeepHue);
        let u = r.uniforms();
        assert_eq!(u.mode, 2);
        assert_eq!(&u.dark[..3], &r.dark);
        assert_eq!(&u.light_lab[..3], &to_oklab(r.light));
        assert_eq!(gruvbox(Mode::Plain).uniforms().mode, 1);
        assert_eq!(gruvbox(Mode::Off).uniforms().mode, 0);
        assert_eq!(std::mem::size_of::<RecolorUniforms>() % 16, 0);
    }

    #[test]
    fn recolored_paper_takes_the_paper_alpha() {
        let r = gruvbox(Mode::Plain);

        let alpha = r.shade([1.0; 3], 0.8)[3];

        assert!((alpha - 0.8).abs() < 1e-5, "{alpha}");
    }

    #[test]
    fn ink_stays_opaque_when_the_paper_is_see_through() {
        let r = gruvbox(Mode::KeepHue);

        let alpha = r.shade([0.0; 3], 0.8)[3];

        assert_eq!(alpha, 1.0);
    }

    #[test]
    fn unrecolored_paper_takes_the_paper_alpha_too() {
        let r = gruvbox(Mode::Off);

        let alpha = r.shade([1.0; 3], 0.8)[3];

        assert!((alpha - 0.8).abs() < 1e-5, "{alpha}");
    }

    #[test]
    fn see_through_paper_is_premultiplied_in_srgb() {
        let r = gruvbox(Mode::Off);

        let c = r.shade([1.0; 3], 0.5);

        assert!((c[0] - srgb_to_linear(0.5)).abs() < 1e-5, "{c:?}");
    }

    #[test]
    fn with_paper_alpha_sets_the_paper_opacity() {
        let u = gruvbox(Mode::Plain).uniforms();

        let see_through = u.with_paper_alpha(0.7);

        assert_eq!(see_through.paper_alpha, 0.7);
    }
}
