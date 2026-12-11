//! wgpu drawing. Holds no app state: it uploads page textures and draws quads it is given.

use quire_core::RectF;

/// Device, queue and the page pipeline for one output format.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("no GPU adapter: {0}")]
    Adapter(#[from] wgpu::RequestAdapterError),
    #[error("no GPU device: {0}")]
    Device(#[from] wgpu::RequestDeviceError),
}

impl Gpu {
    pub async fn new(
        _surface: Option<&wgpu::Surface<'_>>,
        _format: wgpu::TextureFormat,
    ) -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance.request_adapter(&Default::default()).await?;
        let (device, queue) = adapter.request_device(&Default::default()).await?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }

    pub fn draw(
        &self,
        _target: &wgpu::TextureView,
        _viewport: (f32, f32),
        _clear: [f64; 4],
        _quads: &[PageQuad<'_>],
    ) {
    }
}

/// One uploaded page tile.
pub struct PageTexture {}

impl PageTexture {
    pub fn upload(_gpu: &Gpu, _w: u32, _h: u32, _rgba: &[u8]) -> Self {
        Self {}
    }
}

/// A texture drawn into a destination rect in viewport pixels (top-left origin).
pub struct PageQuad<'a> {
    pub texture: &'a PageTexture,
    pub dest: RectF,
}

/// Pixel rect (top-left origin) inside a `viewport` of `(w, h)` px -> NDC `[x0, y0, x1, y1]`
/// with y up, as the vertex shader wants it.
pub fn rect_to_ndc(r: RectF, viewport: (f32, f32)) -> [f32; 4] {
    let _ = (r, viewport);
    [0.0; 4]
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
