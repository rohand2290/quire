//! The window's title bar takes the canvas color so the two read as one surface; its
//! title text and buttons use the dark or light system look to stay readable on it.

/// The title bar for a canvas of sRGB color `bg`: that color, opaque, and whether it wants
/// the dark appearance.
#[allow(dead_code)] // used once the window is wired up
pub fn titlebar(bg: [f32; 4]) -> ([f64; 3], bool) {
    let _ = bg;
    ([0.0; 3], false)
}

#[cfg(test)]
mod tests {
    use super::titlebar;

    #[test]
    fn the_title_bar_takes_the_canvas_color() {
        let nord = [0x2e as f32 / 255.0, 0x34 as f32 / 255.0, 0x40 as f32 / 255.0, 1.0];
        let (rgb, _) = titlebar(nord);
        for (a, b) in rgb.iter().zip(nord) {
            assert!((a - b as f64).abs() < 1e-6);
        }
    }

    #[test]
    fn dark_canvases_get_the_dark_look_and_light_ones_the_light_look() {
        assert!(titlebar([0.11, 0.13, 0.13, 1.0]).1, "gruvbox dark");
        assert!(titlebar([0.18, 0.2, 0.25, 1.0]).1, "nord");
        assert!(!titlebar([0.99, 0.96, 0.89, 1.0]).1, "solarized light");
        assert!(!titlebar([1.0, 1.0, 1.0, 1.0]).1, "paper");
    }
}
