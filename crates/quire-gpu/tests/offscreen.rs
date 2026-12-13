//! Draws through the real pipelines into an offscreen texture and reads the pixels back.

use quire_core::RectF;
use quire_gpu::{Gpu, PageQuad, PageTexture, Scene, TextQuad};

const W: u32 = 64;
const H: u32 = 32;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn target(gpu: &Gpu) -> (wgpu::Texture, wgpu::TextureView) {
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("target"),
        size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = target.create_view(&Default::default());
    (target, view)
}

fn read_back(gpu: &Gpu, target: &wgpu::Texture) -> Vec<u8> {
    let bytes_per_row = W * 4; // 256: already a multiple of COPY_BYTES_PER_ROW_ALIGNMENT
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (bytes_per_row * H) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    buf.slice(..).get_mapped_range().expect("mapped").to_vec()
}

fn px(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
    let i = ((y * W + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

#[test]
fn page_quad_draws_texture_over_clear_color() {
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let (target, view) = target(&gpu);
    // A 2 x 1 texture: red on the left, green on the right.
    let tex = PageTexture::upload(&gpu, 2, 1, &[255, 0, 0, 255, 0, 255, 0, 255]);
    let quads = [PageQuad {
        texture: &tex,
        dest: RectF { x: 0.0, y: 0.0, w: 32.0, h: 32.0 },
        rotation: 0,
        clip: None,
        recolor: true,
    }];
    gpu.draw(
        &view,
        (W as f32, H as f32),
        [0.0, 0.0, 1.0, 1.0],
        &Scene { under: &[], tiles: &quads, ..Default::default() },
    );

    let rgba = read_back(&gpu, &target);
    assert_eq!(px(&rgba, 2, 16), [255, 0, 0, 255], "left of quad is the texture's red texel");
    assert_eq!(px(&rgba, 29, 16), [0, 255, 0, 255], "right of quad is the texture's green texel");
    assert_eq!(px(&rgba, 48, 16), [0, 0, 255, 255], "outside the quad is the clear color");
}

#[test]
fn solid_rects_draw_under_tiles() {
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let (target, view) = target(&gpu);
    let tex = PageTexture::upload(&gpu, 1, 1, &[255, 0, 0, 255]);
    // A white page background over the whole right half, and a red tile over its left half.
    let under = [(RectF { x: 32.0, y: 0.0, w: 32.0, h: 32.0 }, [1.0, 1.0, 1.0, 1.0])];
    let quads = [PageQuad {
        texture: &tex,
        dest: RectF { x: 32.0, y: 0.0, w: 16.0, h: 32.0 },
        rotation: 0,
        clip: None,
        recolor: true,
    }];
    gpu.draw(
        &view,
        (W as f32, H as f32),
        [0.0, 0.0, 0.0, 1.0],
        &Scene { under: &under, tiles: &quads, ..Default::default() },
    );
    let rgba = read_back(&gpu, &target);
    assert_eq!(px(&rgba, 10, 16), [0, 0, 0, 255], "clear color left of the page");
    assert_eq!(px(&rgba, 40, 16), [255, 0, 0, 255], "tile drawn over the page background");
    assert_eq!(px(&rgba, 56, 16), [255, 255, 255, 255], "page background where no tile is");
}

#[test]
fn rotated_quads_turn_their_texture_clockwise() {
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let (target, view) = target(&gpu);
    // Red on the left, green on the right; turned 90 degrees clockwise, red is on top.
    let tex = PageTexture::upload(&gpu, 2, 1, &[255, 0, 0, 255, 0, 255, 0, 255]);
    let quads = [PageQuad {
        texture: &tex,
        dest: RectF { x: 0.0, y: 0.0, w: 32.0, h: 32.0 },
        rotation: 90,
        clip: None,
        recolor: true,
    }];
    gpu.draw(&view, (W as f32, H as f32), [0.0; 4], &Scene { tiles: &quads, ..Default::default() });
    let rgba = read_back(&gpu, &target);
    assert_eq!(px(&rgba, 16, 3), [255, 0, 0, 255], "top: red");
    assert_eq!(px(&rgba, 16, 28), [0, 255, 0, 255], "bottom: green");
}

#[test]
fn a_clipped_quad_draws_only_inside_its_clip() {
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let (target, view) = target(&gpu);
    let tex = PageTexture::upload(&gpu, 1, 1, &[255, 0, 0, 255]);
    let clip = Some(RectF { x: 0.0, y: 0.0, w: 16.0, h: 32.0 });
    let quads = [PageQuad {
        texture: &tex,
        dest: RectF { x: 0.0, y: 0.0, w: 32.0, h: 32.0 },
        rotation: 0,
        clip,
        recolor: true,
    }];
    gpu.draw(&view, (W as f32, H as f32), [0.0; 4], &Scene { tiles: &quads, ..Default::default() });
    let rgba = read_back(&gpu, &target);
    assert_eq!(px(&rgba, 8, 16), [255, 0, 0, 255], "inside");
    assert_eq!(px(&rgba, 24, 16), [0, 0, 0, 0], "clipped");
}

#[test]
fn ui_rects_draw_over_tiles() {
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let (target, view) = target(&gpu);
    let tex = PageTexture::upload(&gpu, 1, 1, &[255, 0, 0, 255]);
    let quads = [PageQuad {
        texture: &tex,
        dest: RectF { x: 0.0, y: 0.0, w: 64.0, h: 32.0 },
        rotation: 0,
        clip: None,
        recolor: true,
    }];
    // A green bar over the bottom half.
    let over = [(RectF { x: 0.0, y: 16.0, w: 64.0, h: 16.0 }, [0.0, 1.0, 0.0, 1.0])];
    gpu.draw(&view, (W as f32, H as f32), [0.0; 4], &Scene { tiles: &quads, over: &over, ..Default::default() });
    let rgba = read_back(&gpu, &target);
    assert_eq!(px(&rgba, 10, 8), [255, 0, 0, 255], "tile above the bar");
    assert_eq!(px(&rgba, 10, 24), [0, 255, 0, 255], "bar over the tile");
}

#[test]
fn text_tints_its_coverage_with_its_color_over_ui_rects() {
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let (target, view) = target(&gpu);
    // Coverage in alpha: full on the left texel, none on the right.
    let mask = PageTexture::upload(&gpu, 2, 1, &[255, 255, 255, 255, 255, 255, 255, 0]);
    let over = [(RectF { x: 0.0, y: 0.0, w: 64.0, h: 32.0 }, [0.0, 0.0, 1.0, 1.0])];
    let text =
        [TextQuad { texture: &mask, dest: RectF { x: 0.0, y: 0.0, w: 32.0, h: 32.0 }, color: [1.0, 0.0, 0.0, 1.0] }];
    gpu.draw(&view, (W as f32, H as f32), [0.0; 4], &Scene { over: &over, text: &text, ..Default::default() });
    let rgba = read_back(&gpu, &target);
    assert_eq!(px(&rgba, 2, 16), [255, 0, 0, 255], "covered: the text color");
    assert_eq!(px(&rgba, 29, 16), [0, 0, 255, 255], "uncovered: the rect shows through");
    assert_eq!(px(&rgba, 48, 16), [0, 0, 255, 255], "outside the text quad");
}

#[test]
fn a_quad_marked_not_to_recolor_keeps_its_true_colors() {
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let (target, view) = target(&gpu);
    let tex = PageTexture::upload(&gpu, 1, 1, &[255, 0, 0, 255]);
    // Plain recolor to black ink on white paper turns pure red into a gray.
    let rc = quire_gpu::recolor::Recolor {
        mode: quire_gpu::recolor::Mode::Plain,
        dark: [0.0; 3],
        light: [1.0; 3],
        gamma: 1.0,
    };
    gpu.set_recolor(&rc.uniforms());
    let left = RectF { x: 0.0, y: 0.0, w: 32.0, h: 32.0 };
    let right = RectF { x: 32.0, y: 0.0, w: 32.0, h: 32.0 };
    let quads = [
        PageQuad { texture: &tex, dest: left, rotation: 0, clip: None, recolor: true },
        PageQuad { texture: &tex, dest: right, rotation: 0, clip: None, recolor: false },
    ];
    gpu.draw(&view, (W as f32, H as f32), [0.0; 4], &Scene { tiles: &quads, ..Default::default() });
    let rgba = read_back(&gpu, &target);
    let gray = px(&rgba, 16, 16);
    assert!(gray[0] == gray[1] && gray[1] == gray[2], "recolored: {gray:?}");
    assert_eq!(px(&rgba, 48, 16), [255, 0, 0, 255], "kept");
}

#[test]
fn a_see_through_page_lets_its_paper_through() {
    let gpu = pollster::block_on(Gpu::new(None, FORMAT)).expect("gpu");
    let (target, view) = target(&gpu);
    let white = PageTexture::upload(&gpu, 1, 1, &[255, 255, 255, 255]);
    let off = quire_gpu::recolor::Recolor {
        mode: quire_gpu::recolor::Mode::Off,
        dark: [0.0; 3],
        light: [1.0; 3],
        gamma: 1.0,
    };
    gpu.set_recolor(&off.uniforms().with_paper_alpha(0.5));
    let page = RectF { x: 0.0, y: 0.0, w: W as f32, h: H as f32 };
    let quads = [PageQuad { texture: &white, dest: page, rotation: 0, clip: None, recolor: true }];

    gpu.draw(&view, (W as f32, H as f32), [0.0; 4], &Scene { tiles: &quads, ..Default::default() });

    let rgba = read_back(&gpu, &target);
    // Half of white is 127.5 in every channel; the GPU may round either way.
    let got = px(&rgba, 16, 16);
    assert!(got.iter().all(|&c| c.abs_diff(128) <= 1), "{got:?}");
}
