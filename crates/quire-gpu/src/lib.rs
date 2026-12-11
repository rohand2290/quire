//! wgpu drawing. Holds no app state: it uploads page textures and draws quads it is given.

use quire_core::RectF;

/// Device, queue and the page pipeline for one output format.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("no GPU adapter: {0}")]
    Adapter(#[from] wgpu::RequestAdapterError),
    #[error("no GPU device: {0}")]
    Device(#[from] wgpu::RequestDeviceError),
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 2],
    uv: [f32; 2],
}

/// A new wgpu instance with Metal enabled. Surfaces must come from the instance `Gpu` uses.
pub fn new_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle())
}

impl Gpu {
    /// Headless device (tests, offscreen rendering) drawing into `format` targets.
    pub async fn new(
        surface: Option<&wgpu::Surface<'_>>,
        format: wgpu::TextureFormat,
    ) -> Result<Self, GpuError> {
        Self::with_instance(new_instance(), surface, format).await
    }

    /// Device on `instance`, compatible with `surface` when one is given.
    pub async fn with_instance(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        format: wgpu::TextureFormat,
    ) -> Result<Self, GpuError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: surface,
                ..Default::default()
            })
            .await?;
        let (device, queue) = adapter.request_device(&Default::default()).await?;
        let shader = device.create_shader_module(wgpu::include_wgsl!("page.wgsl"));
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("page tile"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("page"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("page"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_page"),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_layout)],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_page"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        // Linear filtering: page tiles are drawn near 1:1, and stretched placeholders blur nicely.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("page tile"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            pipeline,
            bind_layout,
            sampler,
        })
    }

    /// One render pass: clear to `clear` (linear RGBA), then draw each quad.
    pub fn draw(
        &self,
        target: &wgpu::TextureView,
        viewport: (f32, f32),
        clear: [f64; 4],
        scene: &Scene<'_>,
    ) {
        let quads = scene.tiles;
        let buffers: Vec<wgpu::Buffer> = quads
            .iter()
            .map(|q| {
                let [x0, y0, x1, y1] = rect_to_ndc(q.dest, viewport);
                let verts = [
                    Vertex {
                        pos: [x0, y0],
                        uv: [0.0, 0.0],
                    },
                    Vertex {
                        pos: [x0, y1],
                        uv: [0.0, 1.0],
                    },
                    Vertex {
                        pos: [x1, y0],
                        uv: [1.0, 0.0],
                    },
                    Vertex {
                        pos: [x1, y1],
                        uv: [1.0, 1.0],
                    },
                ];
                let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("page quad"),
                    size: std::mem::size_of_val(&verts) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.queue
                    .write_buffer(&buf, 0, bytemuck::cast_slice(&verts));
                buf
            })
            .collect();
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear[0],
                            g: clear[1],
                            b: clear[2],
                            a: clear[3],
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            for (q, buf) in quads.iter().zip(&buffers) {
                pass.set_bind_group(0, &q.texture.bind_group, &[]);
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(0..4, 0..1);
            }
        }
        self.queue.submit([enc.finish()]);
    }
}

/// One uploaded page tile.
pub struct PageTexture {
    pub size: (u32, u32),
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

impl PageTexture {
    /// Upload tightly packed RGBA (row 0 at the top) as an sRGB texture.
    pub fn upload(gpu: &Gpu, w: u32, h: u32, rgba: &[u8]) -> Self {
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("page tile"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        gpu.queue.write_texture(
            texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * w),
                rows_per_image: Some(h),
            },
            size,
        );
        let view = texture.create_view(&Default::default());
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("page tile"),
            layout: &gpu.bind_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&gpu.sampler),
                },
            ],
        });
        Self {
            size: (w, h),
            _texture: texture,
            bind_group,
        }
    }
}

/// What one frame draws, bottom to top.
pub struct Scene<'a> {
    /// Solid rects (linear RGBA) under the tiles: page backgrounds.
    pub under: &'a [(RectF, [f32; 4])],
    pub tiles: &'a [PageQuad<'a>],
}

/// A texture drawn into a destination rect in viewport pixels (top-left origin).
pub struct PageQuad<'a> {
    pub texture: &'a PageTexture,
    pub dest: RectF,
}

/// Pixel rect (top-left origin) inside a `viewport` of `(w, h)` px -> NDC `[x0, y0, x1, y1]`
/// with y up, as the vertex shader wants it.
pub fn rect_to_ndc(r: RectF, viewport: (f32, f32)) -> [f32; 4] {
    let (vw, vh) = (viewport.0.max(1.0), viewport.1.max(1.0));
    let x = |px: f32| px / vw * 2.0 - 1.0;
    let y = |py: f32| 1.0 - py / vh * 2.0;
    [x(r.x), y(r.y), x(r.x + r.w), y(r.y + r.h)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_viewport_maps_to_unit_square() {
        let r = RectF {
            x: 0.0,
            y: 0.0,
            w: 800.0,
            h: 600.0,
        };
        assert_eq!(rect_to_ndc(r, (800.0, 600.0)), [-1.0, 1.0, 1.0, -1.0]);
    }

    #[test]
    fn left_half_maps_to_negative_x() {
        let r = RectF {
            x: 0.0,
            y: 0.0,
            w: 400.0,
            h: 600.0,
        };
        assert_eq!(rect_to_ndc(r, (800.0, 600.0)), [-1.0, 1.0, 0.0, -1.0]);
    }

    #[test]
    fn bottom_quarter_maps_below_center() {
        let r = RectF {
            x: 200.0,
            y: 450.0,
            w: 400.0,
            h: 150.0,
        };
        assert_eq!(rect_to_ndc(r, (800.0, 600.0)), [-0.5, -0.5, 0.5, -1.0]);
    }
}
