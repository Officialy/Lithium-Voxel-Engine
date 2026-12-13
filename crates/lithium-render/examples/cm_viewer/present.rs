//! Fullscreen presentation of the viewer's display-referred diagnostic bytes.

use lithium_render::present::composite_encodes_srgb;
use wgpu::TextureFormat;

const SOURCE: &str = include_str!("../../shaders/cm_present.wgsl");

fn fragment_entry(format: TextureFormat) -> &'static str {
    if composite_encodes_srgb(format) {
        // The diagnostic palette already supplies display-encoded RGB.
        "fs_display"
    } else {
        "fs_linear"
    }
}

/// One pipeline per output format, with only the diagnostic color view bound.
pub(super) struct Presenter {
    pipeline: wgpu::RenderPipeline,
    image: wgpu::BindGroup,
}

impl Presenter {
    /// Create a presenter for the selected surface or capture format.
    pub(super) fn new(
        device: &wgpu::Device,
        format: TextureFormat,
        color: &wgpu::TextureView,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cm present"),
            source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cm present"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment_entry(format)),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let image = bind(device, &pipeline, color);
        Self { pipeline, image }
    }

    /// Replace the input binding after the diagnostic texture changes.
    pub(super) fn rebind(&mut self, device: &wgpu::Device, color: &wgpu::TextureView) {
        self.image = bind(device, &self.pipeline, color);
    }

    /// Draw the most recent image at the full extent of the current target.
    pub(super) fn record(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cm present"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.image, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn bind(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    color: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cm present"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(color),
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cm_preview;
    use lithium_render::readback::read_texture_rgba8;
    use wgpu::{TextureFormat as F, TextureUsages as U, util::DeviceExt};

    #[test]
    fn shader_validates_and_surface_formats_select_the_transfer() {
        let module = naga::front::wgsl::parse_str(SOURCE).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap();
        for (format, expected) in [
            (F::Bgra8Unorm, "fs_display"),
            (F::Rgba8Unorm, "fs_display"),
            (F::Rgb10a2Unorm, "fs_display"),
            (F::Bgra8UnormSrgb, "fs_linear"),
            (F::Rgba8UnormSrgb, "fs_linear"),
            (F::Rgba16Float, "fs_linear"),
        ] {
            assert_eq!(fragment_entry(format), expected);
            assert!(
                module
                    .entry_points
                    .iter()
                    .any(|entry| entry.name == expected
                        && entry.stage == naga::ShaderStage::Fragment)
            );
        }
    }

    #[test]
    #[ignore = "requires an isolated Vulkan CPU adapter"]
    fn nearest_scaling_preserves_rows_rgb_and_alpha_on_unorm_and_srgb() -> cm_preview::Result<()> {
        let (device, queue) = crate::cm_software::software_device(wgpu::Features::empty())?;
        // Asymmetric pattern with values on both sides of the sRGB knee.
        let pixels: [[u8; 4]; 9] = [
            [0, 10, 11, 32],
            [64, 128, 192, 64],
            [255, 255, 255, 255],
            [11, 10, 0, 128],
            [255, 191, 59, 255],
            [123, 220, 141, 255],
            [46, 156, 201, 255],
            [245, 105, 95, 255],
            [113, 130, 154, 0],
        ];
        let descriptor = |width, height, format, usage| wgpu::TextureDescriptor {
            label: Some("cm present test"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        };
        let source = device.create_texture_with_data(
            &queue,
            &descriptor(3, 3, F::Rgba8Unorm, U::TEXTURE_BINDING),
            Default::default(),
            pixels.as_flattened(),
        );
        let color = source.create_view(&Default::default());
        for format in [
            F::Rgba8Unorm,
            F::Bgra8Unorm,
            F::Rgba8UnormSrgb,
            F::Bgra8UnormSrgb,
        ] {
            let output = device.create_texture(&descriptor(
                7,
                5,
                format,
                U::RENDER_ATTACHMENT | U::COPY_SRC,
            ));
            let presenter = Presenter::new(&device, format, &color);
            let mut encoder = device.create_command_encoder(&Default::default());
            presenter.record(&mut encoder, &output.create_view(&Default::default()));
            queue.submit([encoder.finish()]);
            let bytes = read_texture_rgba8(&device, &queue, &output)?;
            assert_eq!(bytes.len(), 7 * 5 * 4);
            for (i, actual) in bytes.as_chunks::<4>().0.iter().enumerate() {
                // Map each output pixel centre to a texel using integer arithmetic.
                let x = (2 * (i % 7) + 1) * 3 / 14;
                let y = (2 * (i / 7) + 1) * 3 / 10;
                let expected = pixels[y * 3 + x];
                assert_eq!(*actual, expected, "{format:?}, output pixel {i}");
            }
        }
        Ok(())
    }
}
