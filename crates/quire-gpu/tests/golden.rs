//! Golden images for page recoloring (M3 acceptance): the first page of three fixtures, drawn
//! through the real page shader in plain and keep-hue mode with the gruvbox colors, must match
//! stored PNGs. The PNGs are made from the Rust port of the shader math (`recolor.rs`), not
//! from the GPU, so they check the shader against an independent reference.
//!
//! Regenerate after a deliberate change with `QUIRE_BLESS=1 cargo test -p quire-gpu --test golden`.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};

use quire_core::RectF;
use quire_gpu::recolor::{Mode, Recolor, linear_to_srgb, srgb_to_linear};
use quire_gpu::{Gpu, PageQuad, PageTexture, Scene};
use quire_pdf::{PdfDoc, TileRect};

/// 320 px wide: 1280-byte rows, already aligned for texture readback.
const W: u32 = 320;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const INK: [f32; 4] = [0xeb as f32 / 255.0, 0xdb as f32 / 255.0, 0xb2 as f32 / 255.0, 1.0];
const PAPER: [f32; 4] = [0x1d as f32 / 255.0, 0x20 as f32 / 255.0, 0x21 as f32 / 255.0, 1.0];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Page 1 of a fixture, 320 px wide, as sRGB RGBA.
fn page(fixture: &str) -> (u32, u32, Vec<u8>) {
    let doc = PdfDoc::open(&root().join("tests/fixtures").join(fixture)).expect("open fixture");
    let info = doc.page_info(0).expect("page info");
    let scale = W as f64 / info.width as f64;
    let h = (info.height as f64 * scale).round() as u32;
    let rgba = doc.render_tile(0, scale, &TileRect { x: 0, y: 0, w: W, h }).expect("render");
    (W, h, rgba)
}

/// The Rust reference: decode, recolor, encode, as the shader and an sRGB target do.
fn reference(rgba: &[u8], rc: &Recolor) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        let c = [0, 1, 2].map(|i| srgb_to_linear(px[i] as f32 / 255.0));
        let r = rc.apply(c);
        for i in 0..3 {
            px[i] = (linear_to_srgb(r[i].clamp(0.0, 1.0)) * 255.0).round() as u8;
        }
        px[3] = 255;
    }
    out
}

/// The page drawn recolored, then again in true colors inside each `keep` rect (px), as
/// the app does for images with `recolor-images false`.
fn gpu_render(gpu: &Gpu, w: u32, h: u32, rgba: &[u8], rc: &Recolor, keep: &[RectF]) -> Vec<u8> {
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("golden"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = target.create_view(&Default::default());
    let tex = PageTexture::upload(gpu, w, h, rgba);
    let dest = RectF { x: 0.0, y: 0.0, w: w as f32, h: h as f32 };
    let mut quads = vec![PageQuad { texture: &tex, dest, rotation: 0, clip: None, recolor: true }];
    quads.extend(keep.iter().map(|&k| PageQuad { texture: &tex, dest, rotation: 0, clip: Some(k), recolor: false }));
    gpu.set_recolor(&rc.uniforms());
    gpu.draw(&view, (w as f32, h as f32), [0.0, 0.0, 0.0, 1.0], &Scene { tiles: &quads, ..Default::default() });

    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (w * 4 * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    buf.slice(..).get_mapped_range().expect("mapped").to_vec()
}

fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let file =
        std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e} (bless with QUIRE_BLESS=1)", path.display()));
    let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().expect("png header");
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("png frame");
    assert_eq!(info.color_type, png::ColorType::Rgba);
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn check(fixture: &str, mode: Mode) {
    let name =
        format!("{}-{}", fixture.trim_end_matches(".pdf"), if mode == Mode::Plain { "plain" } else { "keephue" });
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(format!("{name}.png"));
    let (w, h, rgba) = page(fixture);
    let rc = Recolor::from_srgb(mode, INK, PAPER, 1.0);
    if std::env::var_os("QUIRE_BLESS").is_some() {
        write_png(&golden, w, h, &reference(&rgba, &rc));
    }
    let (gw, gh, want) = read_png(&golden);
    assert_eq!((gw, gh), (w, h), "{name}: size");
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let got = gpu_render(&gpu, w, h, &rgba, &rc, &[]);
    // Rounding and GPU float differences: a few levels per channel; anything bigger is a bug.
    let mut off = 0usize;
    let mut worst = 0u8;
    for (a, b) in got.as_chunks::<4>().0.iter().zip(want.as_chunks::<4>().0) {
        let d = (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0);
        worst = worst.max(d);
        if d > 3 {
            off += 1;
        }
    }
    let total = (w * h) as usize;
    if off * 1000 > total || worst > 24 {
        let actual = golden.with_file_name(format!("{name}.actual.png"));
        write_png(&actual, w, h, &got);
        panic!("{name}: {off} of {total} pixels differ by more than 3 (worst {worst}); wrote {}", actual.display());
    }
}

#[test]
fn text_paper_plain() {
    check("text-paper.pdf", Mode::Plain);
}

#[test]
fn text_paper_keep_hue() {
    check("text-paper.pdf", Mode::KeepHue);
}

#[test]
fn color_plots_plain() {
    check("color-plots.pdf", Mode::Plain);
}

#[test]
fn color_plots_keep_hue() {
    check("color-plots.pdf", Mode::KeepHue);
}

#[test]
fn scanned_pset_plain() {
    check("scanned-pset.pdf", Mode::Plain);
}

#[test]
fn scanned_pset_keep_hue() {
    check("scanned-pset.pdf", Mode::KeepHue);
}

/// M5 acceptance: with `recolor-images false`, photos keep their true colors while the
/// text and paper around them are recolored.
#[test]
fn photos_keep_true_colors_when_recolor_images_is_false() {
    let (w, h, rgba) = page("photo-page.pdf");
    let doc = PdfDoc::open(&root().join("tests/fixtures/photo-page.pdf")).unwrap();
    let scale = w as f32 / doc.page_info(0).unwrap().width;
    let keep: Vec<RectF> = doc
        .image_rects(0)
        .into_iter()
        .map(|r| RectF { x: r.x * scale, y: r.y * scale, w: r.w * scale, h: r.h * scale })
        .collect();
    assert_eq!(keep.len(), 2);
    let rc = Recolor::from_srgb(Mode::Plain, INK, PAPER, 1.0);
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let kept = gpu_render(&gpu, w, h, &rgba, &rc, &keep);
    let all = gpu_render(&gpu, w, h, &rgba, &rc, &[]);
    let at = |buf: &[u8], x: f32, y: f32| {
        let i = ((y as u32 * w + x as u32) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2]]
    };
    let close = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 3);
    for k in &keep {
        // Inside each photo, away from its edges: the PDF's own colors.
        let (x, y) = (k.x + k.w * 0.3, k.y + k.h * 0.4);
        let truth = at(&rgba, x, y);
        assert!(close(at(&kept, x, y), truth), "photo at ({x}, {y}): {:?} vs {truth:?}", at(&kept, x, y));
        assert!(!close(at(&all, x, y), truth), "recolor-images true recolors it");
    }
    // Paper outside the photos is recolored.
    let paper = [PAPER[0], PAPER[1], PAPER[2]].map(|c| (c * 255.0).round() as u8);
    assert!(close(at(&kept, 20.0, h as f32 - 20.0), paper), "{:?}", at(&kept, 20.0, h as f32 - 20.0));
}
