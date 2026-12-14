//! Scratch probe: GPU footprint of the Gpu setup and of uploading and dropping page tiles.
use quire_gpu::{Gpu, PageTexture};
use std::collections::VecDeque;

fn gfx() -> String {
    let out = std::process::Command::new("footprint").arg(std::process::id().to_string()).output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    let total = s
        .lines()
        .find(|l| l.contains("Footprint:"))
        .map(|l| l.split("Footprint:").nth(1).unwrap().split('(').next().unwrap().trim().to_string())
        .unwrap_or_default();
    let g = s
        .lines()
        .find(|l| l.trim_end().ends_with("(graphics)") && l.contains("unmapped"))
        .map(|l| l.split_whitespace().take(2).collect::<Vec<_>>().join(" "))
        .unwrap_or("0".into());
    format!("total {total:>7}  gfx {g}")
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    println!("start                          {}", gfx());
    let gpu = pollster::block_on(Gpu::new(None, wgpu::TextureFormat::Bgra8UnormSrgb)).unwrap();
    println!("after Gpu::new                 {}", gfx());
    let rgba = vec![200u8; 1024 * 1024 * 4];
    let flush = |gpu: &Gpu| {
        gpu.queue.submit([]);
        if mode == "poll" {
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
    };
    if mode == "draw" {
        let tiles: Vec<_> = (0..16).map(|_| PageTexture::upload(&gpu, 1024, 1024, &rgba)).collect();
        gpu.queue.submit([]);
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        println!(" 16 tiles live, before draw     {}", gfx());
        let w: u32 = std::env::args().nth(2).map(|v| v.parse().unwrap()).unwrap_or(3024);
        let h = w * 2 / 3;
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&Default::default());
        let r = |x: f32, y: f32, w: f32, h: f32| quire_core::RectF { x, y, w, h };
        let quads: Vec<_> = tiles
            .iter()
            .enumerate()
            .map(|(i, t)| quire_gpu::PageQuad {
                texture: t,
                dest: r((i % 4) as f32 * 700.0, (i / 4) as f32 * 500.0, 700.0, 500.0),
                rotation: 0,
                clip: None,
                recolor: true,
            })
            .collect();
        let under = [(r(0.0, 0.0, 100.0, 100.0), [1.0; 4])];
        if std::env::args().nth(3).as_deref() == Some("clear") {
            for _ in 0..120 {
                let mut enc = gpu.device.create_command_encoder(&Default::default());
                drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        depth_slice: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                }));
                gpu.queue.submit([enc.finish()]);
                gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
            println!(" + clear-only passes            {}", gfx());
            return;
        }
        for _ in 0..120 {
            gpu.draw(
                &view,
                (w as f32, h as f32),
                [0.0, 0.0, 0.0, 1.0],
                &quire_gpu::Scene { under: &under, tiles: &quads, over: &under, text: &[] },
            );
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        println!(" + {w}x{h} target ({} MB), 120 frames {}", (w * h * 4) >> 20, gfx());
        let out = std::process::Command::new("footprint").arg(std::process::id().to_string()).output().unwrap();
        print!("{}", String::from_utf8_lossy(&out.stdout).lines().skip(5).take(8).collect::<Vec<_>>().join("\n"));
        for n in [1, 10, 100] {
            for _ in 0..n {
                gpu.draw(
                    &view,
                    (w as f32, h as f32),
                    [0.0, 0.0, 0.0, 1.0],
                    &quire_gpu::Scene { under: &under, tiles: &quads, over: &under, text: &[] },
                );
                gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            }
            println!("\nafter {n} more polled frames   {}", gfx());
        }
        return;
    }
    if mode == "scale" {
        let mut live = Vec::new();
        for n in [16usize, 32, 64] {
            while live.len() < n {
                live.push(PageTexture::upload(&gpu, 1024, 1024, &rgba));
                gpu.queue.submit([]);
            }
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            println!("{n:>3} tiles live ({:>3} MB)       {}", n * 4, gfx());
        }
        return;
    }
    // Keep 32 live tiles (128 MB) and churn 300 uploads through them, LRU style.
    let mut live = VecDeque::new();
    for i in 0..300 {
        live.push_back(PageTexture::upload(&gpu, 1024, 1024, &rgba));
        if live.len() > 32 {
            live.pop_front();
        }
        if i % 4 == 0 {
            flush(&gpu);
        }
        if i == 31 {
            println!("32 tiles live (128 MB)         {}", gfx());
        }
    }
    flush(&gpu);
    std::thread::sleep(std::time::Duration::from_millis(500));
    println!("after 300 uploads, 32 live     {}", gfx());
    live.clear();
    flush(&gpu);
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    println!("all tiles dropped + poll       {}", gfx());
}
