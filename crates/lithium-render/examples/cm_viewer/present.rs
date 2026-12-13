//! Fullscreen presentation of display-referred diagnostic and material images.

use lithium_render::present::composite_encodes_srgb;
use wgpu::TextureFormat;

const SOURCE: &str = include_str!("../../shaders/cm_present.wgsl");

fn fragment_entry(format: TextureFormat, material: bool) -> &'static str {
    match (composite_encodes_srgb(format), material) {
        (true, false) => "fs_display",
        (false, false) => "fs_linear",
        (true, true) => "fs_material_display",
        (false, true) => "fs_material_linear",
    }
}

/// Each pipeline binds only the inputs used by its fragment entry point.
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
        Self::create(device, format, color, None)
    }

    /// Present unlit hits, using the independent status image for all diagnostics.
    pub(super) fn material(
        device: &wgpu::Device,
        format: TextureFormat,
        color: &wgpu::TextureView,
        status: &wgpu::TextureView,
    ) -> Self {
        Self::create(device, format, color, Some(status))
    }

    fn create(
        device: &wgpu::Device,
        format: TextureFormat,
        color: &wgpu::TextureView,
        status: Option<&wgpu::TextureView>,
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
                entry_point: Some(fragment_entry(format, status.is_some())),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let image = bind(device, &pipeline, color, status);
        Self { pipeline, image }
    }

    /// Replace the input binding after the diagnostic texture changes.
    pub(super) fn rebind(&mut self, device: &wgpu::Device, color: &wgpu::TextureView) {
        self.image = bind(device, &self.pipeline, color, None);
    }

    /// Refresh both views of a resized material image without rebuilding its pipeline.
    pub(super) fn rebind_material(
        &mut self,
        device: &wgpu::Device,
        color: &wgpu::TextureView,
        status: &wgpu::TextureView,
    ) {
        self.image = bind(device, &self.pipeline, color, Some(status));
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

fn texture(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn bind(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    color: &wgpu::TextureView,
    status: Option<&wgpu::TextureView>,
) -> wgpu::BindGroup {
    let create = |entries: &[wgpu::BindGroupEntry<'_>]| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cm present"),
            layout: &pipeline.get_bind_group_layout(0),
            entries,
        })
    };
    match status {
        Some(status) => create(&[texture(0, color), texture(1, status)]),
        None => create(&[texture(0, color)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cm_preview;
    use bytemuck::Zeroable;
    use glam::UVec2;
    use lithium_render::cm_gpu::{
        CmHit, CmStatus, DIAGNOSTIC_FACE_SHIFT, DIAGNOSTIC_INITIAL, DIAGNOSTIC_MALFORMED,
        DIAGNOSTIC_MULTI, DIAGNOSTIC_STATUS_MASK, DIAGNOSTIC_UNKNOWN_STATUS, diagnostic_pixel,
    };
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
            let unlit = if expected == "fs_display" {
                "fs_material_display"
            } else {
                "fs_material_linear"
            };
            for (material, name) in [(false, expected), (true, unlit)] {
                assert_eq!(fragment_entry(format, material), name);
                assert!(
                    module
                        .entry_points
                        .iter()
                        .any(|entry| entry.name == name
                            && entry.stage == naga::ShaderStage::Fragment)
                );
            }
        }
    }

    fn descriptor(
        width: u32,
        height: u32,
        format: F,
        usage: U,
    ) -> wgpu::TextureDescriptor<'static> {
        wgpu::TextureDescriptor {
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

    #[test]
    #[ignore = "requires an isolated Vulkan CPU adapter"]
    fn material_status_uses_source_texels_and_preserves_hit_alpha() -> cm_preview::Result<()> {
        let (device, queue) = crate::cm_software::software_device(wgpu::Features::empty())?;
        // Each row spans both halves of the widest (8x8) diagnostic checker.
        let hit = CmStatus::Hit as u32;
        let rows = [
            CmStatus::Miss as u32,
            hit | DIAGNOSTIC_INITIAL,
            hit | (1 << DIAGNOSTIC_FACE_SHIFT),
            hit | DIAGNOSTIC_MULTI | (5 << DIAGNOSTIC_FACE_SHIFT),
            DIAGNOSTIC_UNKNOWN_STATUS,
            CmStatus::Budget as u32,
            CmStatus::InvalidSnapshot as u32,
            CmStatus::InvalidRay as u32,
            CmStatus::Pending as u32,
            hit | DIAGNOSTIC_MALFORMED,
            7,
        ];
        let size = UVec2::new(17, rows.len() as u32);
        let scaled = UVec2::new(31, 19);
        let upload = |format, data: &[u8]| {
            device
                .create_texture_with_data(
                    &queue,
                    &descriptor(size.x, size.y, format, U::TEXTURE_BINDING),
                    Default::default(),
                    data,
                )
                .create_view(&Default::default())
        };
        // Non-hit colors deliberately contain unrelated bytes. Alpha zero is a valid hit.
        let texels: Vec<_> = (0..size.element_product())
            .map(|i| [10u8, 11, 191, if i.is_multiple_of(2) { 0 } else { 137 }])
            .collect();
        let flags: Vec<_> = rows
            .into_iter()
            .flat_map(|row| std::iter::repeat_n(row, size.x as usize))
            .collect();
        let color = upload(F::Rgba8Unorm, texels.as_flattened());
        let status = upload(F::R32Uint, bytemuck::cast_slice(&flags));
        let palette = [[0; 4]; 256];
        for format in [
            F::Rgba8Unorm,
            F::Bgra8Unorm,
            F::Rgba8UnormSrgb,
            F::Bgra8UnormSrgb,
        ] {
            let output = device.create_texture(&descriptor(
                scaled.x,
                scaled.y,
                format,
                U::RENDER_ATTACHMENT | U::COPY_SRC,
            ));
            let presenter = Presenter::material(&device, format, &color, &status);
            let mut encoder = device.create_command_encoder(&Default::default());
            presenter.record(&mut encoder, &output.create_view(&Default::default()));
            queue.submit([encoder.finish()]);
            let bytes = read_texture_rgba8(&device, &queue, &output)?;
            assert_eq!(bytes.len(), scaled.element_product() as usize * 4);
            for (i, actual) in bytes.as_chunks::<4>().0.iter().enumerate() {
                let out = UVec2::new(i as u32 % scaled.x, i as u32 / scaled.x);
                let pixel = (out * 2 + UVec2::ONE) * size / (scaled * 2);
                let index = (pixel.x + pixel.y * size.x) as usize;
                let raw = flags[index] & DIAGNOSTIC_STATUS_MASK;
                let expected = if raw == hit && flags[index] & DIAGNOSTIC_MALFORMED == 0 {
                    texels[index]
                } else {
                    // A hit with a zero denominator is a malformed diagnostic.
                    let record = CmHit {
                        status: raw,
                        ..CmHit::zeroed()
                    };
                    diagnostic_pixel(record, pixel, &palette).rgba
                };
                assert_eq!(*actual, expected, "{format:?}, {out:?} -> {pixel:?}");
            }
        }
        Ok(())
    }
}
