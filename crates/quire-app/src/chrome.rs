//! The window's title bar takes the canvas color so the two read as one surface; its
//! title text and buttons use the dark or light system look to stay readable on it.

/// The title bar for a canvas of sRGB color `bg`: that color, opaque, and whether it wants
/// the dark appearance.
pub fn titlebar(bg: [f32; 4]) -> ([f64; 3], bool) {
    let rgb = [bg[0], bg[1], bg[2]].map(|c| c.clamp(0.0, 1.0) as f64);
    // Relative luminance of the sRGB color; below the midpoint the dark look reads better.
    let lin = rgb.map(|c| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
    let lum = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
    (rgb, lum < 0.18)
}

/// Paint `window`'s title bar `bg` (sRGB), pick the matching look, show or hide the
/// close, minimize and zoom buttons, and show the title bar or let the canvas fill it.
pub fn apply(window: &objc2_app_kit::NSWindow, bg: [f32; 4], buttons: bool, titlebar_visible: bool) {
    use objc2_app_kit::{
        NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor,
        NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility,
    };
    // Without a title bar the canvas runs under it: the title and file icon go, and the
    // strip stays draggable to move the window.
    let mut style = window.styleMask();
    style.set(NSWindowStyleMask::FullSizeContentView, !titlebar_visible);
    if style != window.styleMask() {
        window.setStyleMask(style);
    }
    window.setTitleVisibility(if titlebar_visible {
        NSWindowTitleVisibility::Visible
    } else {
        NSWindowTitleVisibility::Hidden
    });
    // Hidden buttons leave their shortcuts (Cmd-W, Cmd-M) and the Window menu working.
    for kind in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
        if let Some(b) = window.standardWindowButton(kind) {
            b.setHidden(!buttons);
        }
    }
    let ([r, g, b], dark) = titlebar(bg);
    window.setTitlebarAppearsTransparent(true);
    window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0)));
    // SAFETY: AppKit's appearance name constants.
    let name = unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    window.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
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
