//! UI text: measures runs and rasterizes them with AppKit into coverage textures (white glyphs
//! on transparent; the GPU tints them). Main thread only. Each frame's runs are cached, and
//! runs not drawn for a frame are dropped, so a statusbar that changes every scroll step keeps
//! only a handful of small textures alive.

use std::collections::HashMap;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSFontWeightRegular, NSForegroundColorAttributeName, NSGraphicsContext,
    NSStringDrawing,
};
use objc2_core_foundation::{CGPoint, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSDictionary, NSString};
use quire_gpu::{Gpu, PageTexture};

/// (text, scale in thousandths, line height in hundredths).
type RunKey = (String, u32, u32);

/// A rasterized run, its logical size, and whether the current frame drew it.
struct Run {
    texture: Rc<PageTexture>,
    size: (f32, f32),
    used: bool,
}

pub struct TextRaster {
    font_spec: String,
    attrs: Retained<NSDictionary<NSString, AnyObject>>,
    widths: HashMap<String, f32>,
    runs: HashMap<RunKey, Run>,
}

/// "JetBrains Mono 12" -> the named font at 12 pt; an unknown name falls back to the system
/// monospaced font at that size.
fn font(spec: &str) -> Retained<NSFont> {
    let (name, size) = match spec.rsplit_once(' ') {
        Some((n, s)) => match s.parse::<f64>() {
            Ok(v) if v.is_finite() && v > 0.0 => (n, v),
            _ => (spec, 12.0),
        },
        None => (spec, 12.0),
    };
    NSFont::fontWithName_size(&NSString::from_str(name.trim_matches('"')), size).unwrap_or_else(|| {
        if !name.is_empty() {
            log::warn!("font {name:?} not found; using the system monospaced font");
        }
        // SAFETY: NSFontWeightRegular is an immutable AppKit constant.
        NSFont::monospacedSystemFontOfSize_weight(size, unsafe { NSFontWeightRegular })
    })
}

fn attributes(spec: &str) -> Retained<NSDictionary<NSString, AnyObject>> {
    let f = font(spec);
    let white = NSColor::whiteColor();
    // SAFETY: the keys are immutable AppKit constants; the values are the classes those keys expect.
    let keys: [&NSString; 2] = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [f.as_ref(), white.as_ref()];
    NSDictionary::from_slices(&keys, &values)
}

impl TextRaster {
    pub fn new(font_spec: &str) -> Self {
        Self {
            font_spec: font_spec.to_string(),
            attrs: attributes(font_spec),
            widths: HashMap::new(),
            runs: HashMap::new(),
        }
    }

    /// Switch fonts when the `font` option changes.
    pub fn set_font(&mut self, spec: &str) {
        if spec != self.font_spec {
            *self = Self::new(spec);
        }
    }

    fn size(&self, text: &str) -> CGSize {
        // SAFETY: `attrs` holds a font and a color under their documented keys.
        unsafe { NSString::from_str(text).sizeWithAttributes(Some(&self.attrs)) }
    }

    /// Drawn width in logical px.
    pub fn width(&mut self, text: &str) -> f32 {
        if let Some(w) = self.widths.get(text) {
            return *w;
        }
        let w = self.size(text).width as f32;
        if self.widths.len() > 4096 {
            self.widths.clear();
        }
        self.widths.insert(text.to_string(), w);
        w
    }

    /// The run as a coverage texture `line_h` logical px tall, text vertically centered, and
    /// its logical size. None for empty text or a failed bitmap.
    pub fn run(&mut self, gpu: &Gpu, text: &str, scale: f32, line_h: f32) -> Option<(Rc<PageTexture>, (f32, f32))> {
        if text.is_empty() {
            return None;
        }
        let key = (text.to_string(), (scale * 1000.0).round() as u32, (line_h * 100.0).round() as u32);
        if let Some(r) = self.runs.get_mut(&key) {
            r.used = true;
            return Some((r.texture.clone(), r.size));
        }
        let size = self.size(text);
        let (lw, lh) = ((size.width as f32).ceil() + 1.0, line_h);
        let (w, h) = (((lw * scale).ceil() as usize).max(1), ((lh * scale).ceil() as usize).max(1));
        let mut buf = vec![0u8; w * h * 4];
        // SAFETY: kCGColorSpaceSRGB is an immutable static CFString provided by CoreGraphics.
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
        let info = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
        // SAFETY: `buf` holds w*h*4 bytes, matching width, height and bytes_per_row, and it
        // outlives `ctx`, which is dropped before `buf` is read.
        let ctx = unsafe { CGBitmapContextCreate(buf.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), info) }?;
        CGContext::scale_ctm(Some(&ctx), scale as f64, scale as f64);
        let ns = NSGraphicsContext::graphicsContextWithCGContext_flipped(&ctx, false);
        let previous = NSGraphicsContext::currentContext();
        NSGraphicsContext::setCurrentContext(Some(&ns));
        // Unflipped: y is the bottom of the text box, so this centers it in the line.
        let y = ((lh as f64 - size.height) / 2.0).max(0.0);
        // SAFETY: `attrs` holds a font and a color; a current graphics context is set.
        unsafe { NSString::from_str(text).drawAtPoint_withAttributes(CGPoint::new(0.0, y), Some(&self.attrs)) };
        ns.flushGraphics();
        NSGraphicsContext::setCurrentContext(previous.as_deref());
        drop(ns);
        drop(ctx);
        let tex = Rc::new(PageTexture::upload(gpu, w as u32, h as u32, &buf));
        let logical = (w as f32 / scale, h as f32 / scale);
        self.runs.insert(key, Run { texture: tex.clone(), size: logical, used: true });
        Some((tex, logical))
    }

    /// End of a frame: drop runs that were not drawn in it.
    pub fn end_frame(&mut self) {
        self.runs.retain(|_, r| std::mem::replace(&mut r.used, false));
    }
}
