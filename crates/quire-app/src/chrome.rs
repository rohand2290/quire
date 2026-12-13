//! The window's title bar takes the canvas color so the two read as one surface; its
//! title text and buttons use the dark or light system look to stay readable on it.

/// The title bar for a canvas of sRGB color `bg`: that color, opaque, and whether it wants
/// the dark appearance.
pub fn titlebar(bg: [f32; 4]) -> ([f64; 3], bool) {
    let rgb = [bg[0], bg[1], bg[2]].map(|c| c.clamp(0.0, 1.0) as f64);
    // Relative luminance of the sRGB color; below the midpoint the dark look reads better.
    let lin = rgb.map(srgb_to_linear);
    let lum = 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
    (rgb, lum < 0.18)
}

/// How a window shows the desktop behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backdrop {
    /// The window lets what is behind it show through.
    pub translucent: bool,
    /// The window's background: the canvas color (sRGB) at the window's opacity.
    pub window: [f64; 4],
    /// What the canvas clears to (linear, premultiplied): the canvas color when opaque,
    /// nothing when translucent, so the window's background shows through.
    pub clear: [f64; 4],
    /// Blur radius for what shows through, in points; 0 while opaque.
    pub blur: i64,
    /// How opaque page paper is: the opacity when translucent, else 1.
    pub paper: f32,
    /// The title bar strip's color (sRGB, straight alpha), when the title bar shows.
    pub titlebar: [f64; 4],
}

/// The backdrop for a canvas of sRGB color `bg` at `opacity` (0-1) with `blur` points of blur.
pub fn backdrop(bg: [f32; 4], opacity: f64, blur: i64) -> Backdrop {
    let rgb = [bg[0], bg[1], bg[2]].map(|c| c.clamp(0.0, 1.0) as f64);
    let opacity = opacity.clamp(0.0, 1.0);
    let translucent = opacity < 1.0;
    // Premultiplied as stored (sRGB), then linear for the sRGB target.
    let [r, g, b] = rgb.map(|c| srgb_to_linear(c * opacity));
    Backdrop {
        translucent,
        // The canvas paints the whole window; a tinted window under it would tint twice.
        window: if translucent { [0.0; 4] } else { [rgb[0], rgb[1], rgb[2], 1.0] },
        clear: [r, g, b, opacity],
        blur: if translucent { blur.max(0) } else { 0 },
        paper: opacity as f32,
        titlebar: [rgb[0], rgb[1], rgb[2], opacity],
    }
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

// The window server's own blur for what shows through a window, as iTerm2 and other
// terminals use it: private, but stable since macOS 10.x and the only way to pick a radius.
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSMainConnectionID() -> u32;
    fn CGSSetWindowBackgroundBlurRadius(connection: u32, window: u32, radius: i32) -> i32;
}

/// Paint the title bar strip `color` (sRGB, straight alpha), or nothing. The strip is the
/// window buttons' parent view; over a full-size canvas it stays clear so the canvas
/// isn't tinted twice.
fn tint_titlebar(window: &objc2_app_kit::NSWindow, color: Option<[f64; 4]>) {
    use objc2_app_kit::NSWindowButton;
    let Some(button) = window.standardWindowButton(NSWindowButton::CloseButton) else { return };
    // SAFETY: read on the main thread, which owns the window's views.
    let Some(strip) = (unsafe { button.superview() }) else { return };
    strip.setWantsLayer(true);
    let Some(layer) = strip.layer() else { return };
    let cg = color.map(|[r, g, b, a]| objc2_core_graphics::CGColor::new_srgb(r, g, b, a));
    layer.setBackgroundColor(cg.as_deref());
}

fn set_blur(window: &objc2_app_kit::NSWindow, radius: i64) {
    let Ok(number) = u32::try_from(window.windowNumber()) else { return };
    let radius = radius.clamp(0, i32::MAX as i64) as i32;
    // SAFETY: plain C calls with a live window's number; a bad number gives an error code.
    let err = unsafe { CGSSetWindowBackgroundBlurRadius(CGSMainConnectionID(), number, radius) };
    if err != 0 {
        log::debug!("window blur not set (error {err})");
    }
}

/// Whether the window button `kind` is hidden, given the button and title bar settings.
pub fn hides(kind: objc2_app_kit::NSWindowButton, buttons: bool, titlebar_visible: bool) -> bool {
    use objc2_app_kit::NSWindowButton as B;
    match kind {
        // The file's icon belongs to the title, and goes with it.
        B::DocumentIconButton => !titlebar_visible,
        B::CloseButton | B::MiniaturizeButton | B::ZoomButton => !buttons,
        _ => false,
    }
}

/// Paint `window`'s background and title bar from `bg` (sRGB), let the desktop show
/// through it as `backdrop` says, pick the matching look, show or hide the close, minimize
/// and zoom buttons, and show the title bar or let the canvas fill it.
pub fn apply(
    window: &objc2_app_kit::NSWindow,
    bg: [f32; 4],
    backdrop: &Backdrop,
    buttons: bool,
    titlebar_visible: bool,
) {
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
    for kind in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
        NSWindowButton::DocumentIconButton,
    ] {
        if let Some(b) = window.standardWindowButton(kind) {
            b.setHidden(hides(kind, buttons, titlebar_visible));
        }
    }
    let (_, dark) = titlebar(bg);
    window.setTitlebarAppearsTransparent(true);
    // A translucent window's own background is clear: the canvas paints itself at the
    // opacity, and a shown title bar strip is tinted to match.
    let [r, g, b, a] = backdrop.window;
    window.setOpaque(!backdrop.translucent);
    window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, a)));
    let strip = (backdrop.translucent && titlebar_visible).then_some(backdrop.titlebar);
    tint_titlebar(window, strip);
    set_blur(window, backdrop.blur);
    // SAFETY: AppKit's appearance name constants.
    let name = unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    window.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
}

#[cfg(test)]
mod tests {
    use objc2_app_kit::NSWindowButton;

    use super::{backdrop, hides, titlebar};

    const GRUVBOX: [f32; 4] = [0x1d as f32 / 255.0, 0x20 as f32 / 255.0, 0x21 as f32 / 255.0, 1.0];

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

    #[test]
    fn a_window_at_full_opacity_is_not_translucent() {
        let b = backdrop(GRUVBOX, 1.0, 20);

        let translucent = b.translucent;

        assert!(!translucent);
    }

    #[test]
    fn an_opaque_window_clears_the_canvas_to_its_color() {
        let white = [1.0, 1.0, 1.0, 1.0];

        let b = backdrop(white, 1.0, 0);

        assert_eq!(b.clear, [1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn a_translucent_window_clears_the_canvas_to_its_color_at_the_opacity() {
        let white = [1.0, 1.0, 1.0, 1.0];

        let b = backdrop(white, 0.5, 0);

        // Premultiplied in sRGB (0.5 of white), then linear for the sRGB target.
        let half = ((0.5f64 + 0.055) / 1.055).powf(2.4);
        assert!(b.clear.iter().zip([half, half, half, 0.5]).all(|(a, b)| (a - b).abs() < 1e-9), "{:?}", b.clear);
    }

    #[test]
    fn a_translucent_window_background_is_clear() {
        let b = backdrop(GRUVBOX, 0.75, 0);

        let alpha = b.window[3];

        assert_eq!(alpha, 0.0);
    }

    #[test]
    fn a_translucent_window_paper_takes_the_opacity() {
        let b = backdrop(GRUVBOX, 0.8, 0);

        let paper = b.paper;

        assert_eq!(paper, 0.8);
    }

    #[test]
    fn a_translucent_title_bar_takes_the_canvas_color_at_the_opacity() {
        let bg = [0.2, 0.4, 0.6, 1.0];

        let b = backdrop(bg, 0.75, 0);

        assert_eq!(b.titlebar, [0.2f32 as f64, 0.4f32 as f64, 0.6f32 as f64, 0.75]);
    }

    #[test]
    fn the_document_icon_hides_with_the_title_bar() {
        let kind = NSWindowButton::DocumentIconButton;

        let hidden = hides(kind, true, false);

        assert!(hidden);
    }

    #[test]
    fn the_document_icon_shows_with_the_title_bar() {
        let kind = NSWindowButton::DocumentIconButton;

        let hidden = hides(kind, true, true);

        assert!(!hidden);
    }

    #[test]
    fn blur_is_off_while_the_window_is_opaque() {
        let b = backdrop(GRUVBOX, 1.0, 20);

        let blur = b.blur;

        assert_eq!(blur, 0);
    }

    #[test]
    fn a_translucent_window_keeps_the_blur_radius() {
        let b = backdrop(GRUVBOX, 0.8, 20);

        let blur = b.blur;

        assert_eq!(blur, 20);
    }
}
