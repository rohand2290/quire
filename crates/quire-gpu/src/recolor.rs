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
    pub _pad: [u32; 2],
}

pub fn srgb_to_linear(c: f32) -> f32 {
    let _ = c;
    0.0
}

pub fn linear_to_srgb(c: f32) -> f32 {
    let _ = c;
    0.0
}

pub fn to_oklab(c: [f32; 3]) -> [f32; 3] {
    let _ = c;
    [0.0; 3]
}

pub fn from_oklab(c: [f32; 3]) -> [f32; 3] {
    let _ = c;
    [0.0; 3]
}

impl Recolor {
    /// From config colors (sRGB, alpha ignored).
    pub fn from_srgb(mode: Mode, dark: [f32; 4], light: [f32; 4], gamma: f32) -> Self {
        let _ = (dark, light);
        Self { mode, dark: [0.0; 3], light: [0.0; 3], gamma }
    }

    /// One pixel, linear RGB in and out: what the shader returns.
    pub fn apply(&self, c: [f32; 3]) -> [f32; 3] {
        c
    }

    pub fn uniforms(&self) -> RecolorUniforms {
        RecolorUniforms {
            dark: [0.0; 4],
            light: [0.0; 4],
            dark_lab: [0.0; 4],
            light_lab: [0.0; 4],
            mode: 0,
            gamma: self.gamma,
            _pad: [0; 2],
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
}
