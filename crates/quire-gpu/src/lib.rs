//! wgpu drawing. Holds no app state: it uploads page textures and draws the scene it is given.

pub mod recolor;

use quire_core::RectF;

/// Device, queue and pipelines for one output format.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    page_pipeline: wgpu::RenderPipeline,
    rect_pipeline: wgpu::RenderPipeline,
    text_pipeline: wgpu::RenderPipeline,
    bind_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    recolor_buf: wgpu::Buffer,
    recolor_bind: wgpu::BindGroup,
    /// Recoloring off, for quads that keep their true colors (images).
    plain_bind: wgpu::BindGroup,
    _plain_buf: wgpu::Buffer,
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
struct TexVertex {
    pos: [f32; 2],
    uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TextVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct RectVertex {
    pos: [f32; 2],
    color: [f32; 4],
}

/// What one frame draws, bottom to top.
#[derive(Default)]
pub struct Scene<'a> {
    /// Solid rects (linear RGBA) under the tiles: page backgrounds.
    pub under: &'a [(RectF, [f32; 4])],
    pub tiles: &'a [PageQuad<'a>],
    /// Solid rects over the tiles: statusbar, inputbar, completion rows, caret.
    pub over: &'a [(RectF, [f32; 4])],
    /// Text runs over everything.
    pub text: &'a [TextQuad<'a>],
}

/// A rasterized text run: the texture's alpha is coverage, tinted with `color` (linear RGBA).
pub struct TextQuad<'a> {
    pub texture: &'a PageTexture,
    pub dest: RectF,
    pub color: [f32; 4],
}

/// A texture drawn into a destination rect in viewport pixels (top-left origin).
pub struct PageQuad<'a> {
    pub texture: &'a PageTexture,
    pub dest: RectF,
    /// Clockwise turn of the texture inside `dest`: 0, 90, 180 or 270.
    pub rotation: u16,
    /// Only this part of the target (device px) is drawn; None draws everywhere.
    pub clip: Option<RectF>,
    /// False draws the texture's true colors even while recoloring (images).
    pub recolor: bool,
}

/// One uploaded page tile.
pub struct PageTexture {
    pub size: (u32, u32),
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

/// A new wgpu instance with Metal enabled. Surfaces must come from the instance `Gpu` uses.
pub fn new_instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle())
}

/// Pixel rect (top-left origin) inside a `viewport` of `(w, h)` px -> NDC `[x0, y0, x1, y1]`
/// with y up, as the vertex shader wants it.
pub fn rect_to_ndc(r: RectF, viewport: (f32, f32)) -> [f32; 4] {
    let (vw, vh) = (viewport.0.max(1.0), viewport.1.max(1.0));
    let x = |px: f32| px / vw * 2.0 - 1.0;
    let y = |py: f32| 1.0 - py / vh * 2.0;
    [x(r.x), y(r.y), x(r.x + r.w), y(r.y + r.h)]
}

/// Two triangles covering `r`; `make(pos, u, v)` builds each corner's vertex.
fn quad<V>(r: RectF, viewport: (f32, f32), make: impl Fn([f32; 2], f32, f32) -> V) -> [V; 6] {
    let [x0, y0, x1, y1] = rect_to_ndc(r, viewport);
    [
        make([x0, y0], 0.0, 0.0),
        make([x0, y1], 0.0, 1.0),
        make([x1, y0], 1.0, 0.0),
        make([x1, y0], 1.0, 0.0),
        make([x0, y1], 0.0, 1.0),
        make([x1, y1], 1.0, 1.0),
    ]
}

/// The texture coordinate shown at quad corner (u, v) when the texture is turned clockwise.
fn turn_uv(u: f32, v: f32, rotation: u16) -> [f32; 2] {
    match rotation % 360 {
        90 => [v, 1.0 - u],
        180 => [1.0 - u, 1.0 - v],
        270 => [1.0 - v, u],
        _ => [u, v],
    }
}

struct PipelineDesc<'a> {
    label: &'a str,
    shader: &'a wgpu::ShaderModule,
    entries: (&'a str, &'a str),
    layout: &'a wgpu::PipelineLayout,
    vertex: wgpu::VertexBufferLayout<'a>,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
}

fn pipeline(device: &wgpu::Device, d: PipelineDesc<'_>) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(d.label),
        layout: Some(d.layout),
        vertex: wgpu::VertexState {
            module: d.shader,
            entry_point: Some(d.entries.0),
            compilation_options: Default::default(),
            buffers: &[Some(d.vertex)],
        },
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: d.shader,
            entry_point: Some(d.entries.1),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: d.format,
                blend: d.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl Gpu {
    /// Headless device (tests, offscreen rendering) drawing into `format` targets.
    pub async fn new(surface: Option<&wgpu::Surface<'_>>, format: wgpu::TextureFormat) -> Result<Self, GpuError> {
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
        let recolor_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("recolor"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let recolor_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("recolor"),
            size: std::mem::size_of::<recolor::RecolorUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let off = recolor::Recolor { mode: recolor::Mode::Off, dark: [0.0; 3], light: [1.0; 3], gamma: 1.0 };
        queue.write_buffer(&recolor_buf, 0, bytemuck::bytes_of(&off.uniforms()));
        let recolor_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("recolor"),
            layout: &recolor_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: recolor_buf.as_entire_binding() }],
        });
        let plain_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("recolor off"),
            size: std::mem::size_of::<recolor::RecolorUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&plain_buf, 0, bytemuck::bytes_of(&off.uniforms()));
        let plain_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("recolor off"),
            layout: &recolor_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: plain_buf.as_entire_binding() }],
        });
        let page_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("page"),
            bind_group_layouts: &[Some(&bind_layout), Some(&recolor_layout)],
            immediate_size: 0,
        });
        let text_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("text"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let rect_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rect"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let page_shader = device.create_shader_module(wgpu::include_wgsl!("page.wgsl"));
        let rect_shader = device.create_shader_module(wgpu::include_wgsl!("rect.wgsl"));
        let text_shader = device.create_shader_module(wgpu::include_wgsl!("text.wgsl"));
        let page_pipeline = pipeline(
            &device,
            PipelineDesc {
                label: "page",
                shader: &page_shader,
                entries: ("vs_page", "fs_page"),
                layout: &page_layout,
                vertex: wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TexVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
                },
                format,
                blend: None,
            },
        );
        let rect_pipeline = pipeline(
            &device,
            PipelineDesc {
                label: "rect",
                shader: &rect_shader,
                entries: ("vs_rect", "fs_rect"),
                layout: &rect_layout,
                vertex: wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<RectVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
                },
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            },
        );
        let text_pipeline = pipeline(
            &device,
            PipelineDesc {
                label: "text",
                shader: &text_shader,
                entries: ("vs_text", "fs_text"),
                layout: &text_layout,
                vertex: wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TextVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4],
                },
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            },
        );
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
            page_pipeline,
            rect_pipeline,
            text_pipeline,
            bind_layout,
            sampler,
            recolor_buf,
            recolor_bind,
            plain_bind,
            _plain_buf: plain_buf,
        })
    }

    fn vertex_buffer(&self, label: &str, bytes: &[u8]) -> Option<wgpu::Buffer> {
        if bytes.is_empty() {
            return None;
        }
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buf, 0, bytes);
        Some(buf)
    }

    /// Recolor settings for every page tile drawn from now on.
    pub fn set_recolor(&self, u: &recolor::RecolorUniforms) {
        self.queue.write_buffer(&self.recolor_buf, 0, bytemuck::bytes_of(u));
    }

    /// One render pass: clear to `clear` (linear RGBA), then draw the scene bottom to top.
    pub fn draw(&self, target: &wgpu::TextureView, viewport: (f32, f32), clear: [f64; 4], scene: &Scene<'_>) {
        // Under and over rects share one buffer: under first, then over.
        let rects: Vec<RectVertex> = scene
            .under
            .iter()
            .chain(scene.over)
            .flat_map(|(r, c)| quad(*r, viewport, |pos, _, _| RectVertex { pos, color: *c }))
            .collect();
        let under_verts = scene.under.len() as u32 * 6;
        let texts: Vec<TextVertex> = scene
            .text
            .iter()
            .flat_map(|t| quad(t.dest, viewport, |pos, u, v| TextVertex { pos, uv: [u, v], color: t.color }))
            .collect();
        let tiles: Vec<TexVertex> = scene
            .tiles
            .iter()
            .flat_map(|q| quad(q.dest, viewport, |pos, u, v| TexVertex { pos, uv: turn_uv(u, v, q.rotation) }))
            .collect();
        let rect_buf = self.vertex_buffer("rects", bytemuck::cast_slice(&rects));
        let tile_buf = self.vertex_buffer("tiles", bytemuck::cast_slice(&tiles));
        let text_buf = self.vertex_buffer("text", bytemuck::cast_slice(&texts));

        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: clear[0], g: clear[1], b: clear[2], a: clear[3] }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some(buf) = &rect_buf
                && under_verts > 0
            {
                pass.set_pipeline(&self.rect_pipeline);
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(0..under_verts, 0..1);
            }
            if let Some(buf) = &tile_buf {
                pass.set_pipeline(&self.page_pipeline);
                pass.set_bind_group(1, &self.recolor_bind, &[]);
                let mut recoloring = true;
                pass.set_vertex_buffer(0, buf.slice(..));
                let (tw, th) = (viewport.0.max(1.0) as u32, viewport.1.max(1.0) as u32);
                let mut scissor = None;
                for (i, q) in scene.tiles.iter().enumerate() {
                    if q.clip != scissor {
                        let (x, y, w, h) = match q.clip {
                            Some(c) => {
                                let x0 = (c.x.max(0.0) as u32).min(tw);
                                let y0 = (c.y.max(0.0) as u32).min(th);
                                let x1 = ((c.x + c.w).max(0.0).ceil() as u32).min(tw);
                                let y1 = ((c.y + c.h).max(0.0).ceil() as u32).min(th);
                                (x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0))
                            }
                            None => (0, 0, tw, th),
                        };
                        pass.set_scissor_rect(x, y, w, h);
                        scissor = q.clip;
                    }
                    if q.recolor != recoloring {
                        recoloring = q.recolor;
                        pass.set_bind_group(1, if recoloring { &self.recolor_bind } else { &self.plain_bind }, &[]);
                    }
                    pass.set_bind_group(0, &q.texture.bind_group, &[]);
                    let first = i as u32 * 6;
                    pass.draw(first..first + 6, 0..1);
                }
                pass.set_scissor_rect(0, 0, tw, th);
            }
            if let Some(buf) = &rect_buf
                && rects.len() as u32 > under_verts
            {
                pass.set_pipeline(&self.rect_pipeline);
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(under_verts..rects.len() as u32, 0..1);
            }
            if let Some(buf) = &text_buf {
                pass.set_pipeline(&self.text_pipeline);
                pass.set_vertex_buffer(0, buf.slice(..));
                for (i, t) in scene.text.iter().enumerate() {
                    pass.set_bind_group(0, &t.texture.bind_group, &[]);
                    let first = i as u32 * 6;
                    pass.draw(first..first + 6, 0..1);
                }
            }
        }
        self.queue.submit([enc.finish()]);
    }
}

impl PageTexture {
    /// Upload tightly packed RGBA (row 0 at the top) as an sRGB texture.
    pub fn upload(gpu: &Gpu, w: u32, h: u32, rgba: &[u8]) -> Self {
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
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
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
            size,
        );
        let view = texture.create_view(&Default::default());
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("page tile"),
            layout: &gpu.bind_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&gpu.sampler) },
            ],
        });
        Self { size: (w, h), _texture: texture, bind_group }
    }

    /// GPU memory used by the texture.
    pub fn bytes(&self) -> usize {
        self.size.0 as usize * self.size.1 as usize * 4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_viewport_maps_to_unit_square() {
        let r = RectF { x: 0.0, y: 0.0, w: 800.0, h: 600.0 };
        assert_eq!(rect_to_ndc(r, (800.0, 600.0)), [-1.0, 1.0, 1.0, -1.0]);
    }

    #[test]
    fn left_half_maps_to_negative_x() {
        let r = RectF { x: 0.0, y: 0.0, w: 400.0, h: 600.0 };
        assert_eq!(rect_to_ndc(r, (800.0, 600.0)), [-1.0, 1.0, 0.0, -1.0]);
    }

    #[test]
    fn bottom_quarter_maps_below_center() {
        let r = RectF { x: 200.0, y: 450.0, w: 400.0, h: 150.0 };
        assert_eq!(rect_to_ndc(r, (800.0, 600.0)), [-0.5, -0.5, 0.5, -1.0]);
    }
}
