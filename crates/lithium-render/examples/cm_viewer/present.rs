//! Fullscreen presentation of display-referred diagnostic and material images.

use crate::state::Lighting;
use glam::DVec3;
use lithium_render::present::composite_encodes_srgb;
use wgpu::TextureFormat;

const SOURCE: &str = include_str!("../../shaders/cm_present.wgsl");

#[derive(Clone, Copy)]
enum Source {
    Diagnostic,
    Material(Lighting),
    Indexed(Lighting),
}

fn fragment_entry(format: TextureFormat, source: Source) -> &'static str {
    match (composite_encodes_srgb(format), source) {
        (true, Source::Diagnostic) => "fs_display",
        (false, Source::Diagnostic) => "fs_linear",
        (true, Source::Material(Lighting::Unlit)) => "fs_material_display",
        (false, Source::Material(Lighting::Unlit)) => "fs_material_linear",
        (true, Source::Material(Lighting::Directional)) => "fs_shaded_display",
        (false, Source::Material(Lighting::Directional)) => "fs_shaded_linear",
        (true, Source::Indexed(_)) => "fs_indexed_display",
        (false, Source::Indexed(_)) => "fs_indexed_linear",
    }
}

// The fixture light points from the surface towards the source. Evaluate
// ambient + Lambert once per signed axis when creating the shaded pipeline.
fn face_gains() -> [(&'static str, f64); 6] {
    let sun = DVec3::new(-2.0, 3.0, -1.0).normalize();
    let ambient = 0.25;
    let gain = |normal: DVec3| ambient + (1.0 - ambient) * normal.dot(sun).max(0.0);
    [
        ("CM_NEG_X", gain(-DVec3::X)),
        ("CM_POS_X", gain(DVec3::X)),
        ("CM_NEG_Y", gain(-DVec3::Y)),
        ("CM_POS_Y", gain(DVec3::Y)),
        ("CM_NEG_Z", gain(-DVec3::Z)),
        ("CM_POS_Z", gain(DVec3::Z)),
    ]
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
        Self::create(device, format, Source::Diagnostic, &[texture(0, color)])
    }

    /// Present the selected material style and preserve status overlays.
    pub(super) fn material(
        device: &wgpu::Device,
        format: TextureFormat,
        color: &wgpu::TextureView,
        status: &wgpu::TextureView,
        lighting: Lighting,
    ) -> Self {
        Self::create(
            device,
            format,
            Source::Material(lighting),
            &[texture(0, color), texture(1, status)],
        )
    }

    /// Look up hit colors from the checked table during presentation.
    pub(super) fn indexed(
        device: &wgpu::Device,
        format: TextureFormat,
        packed: &wgpu::TextureView,
        palette: &wgpu::Buffer,
        lighting: Lighting,
    ) -> Self {
        Self::create(
            device,
            format,
            Source::Indexed(lighting),
            &indexed_inputs(packed, palette),
        )
    }

    fn create(
        device: &wgpu::Device,
        format: TextureFormat,
        source: Source,
        entries: &[wgpu::BindGroupEntry<'_>],
    ) -> Self {
        // Unlit indexed draws keep the shader's neutral default gains.
        let gains = matches!(
            source,
            Source::Material(Lighting::Directional) | Source::Indexed(Lighting::Directional)
        )
        .then(face_gains);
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
                entry_point: Some(fragment_entry(format, source)),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: gains.as_slice().as_flattened(),
                    ..Default::default()
                },
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let image = bind(device, &pipeline, entries);
        Self { pipeline, image }
    }

    /// Replace the input binding after the diagnostic texture changes.
    pub(super) fn rebind(&mut self, device: &wgpu::Device, color: &wgpu::TextureView) {
        self.image = bind(device, &self.pipeline, &[texture(0, color)]);
    }

    /// Refresh both views of a resized material image without rebuilding its pipeline.
    pub(super) fn rebind_material(
        &mut self,
        device: &wgpu::Device,
        color: &wgpu::TextureView,
        status: &wgpu::TextureView,
    ) {
        self.image = bind(
            device,
            &self.pipeline,
            &[texture(0, color), texture(1, status)],
        );
    }

    /// Refresh a resized packed image or replaced palette on the same pipeline.
    pub(super) fn rebind_indexed(
        &mut self,
        device: &wgpu::Device,
        packed: &wgpu::TextureView,
        palette: &wgpu::Buffer,
    ) {
        self.image = bind(device, &self.pipeline, &indexed_inputs(packed, palette));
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

fn indexed_inputs<'a>(
    packed: &'a wgpu::TextureView,
    palette: &'a wgpu::Buffer,
) -> [wgpu::BindGroupEntry<'a>; 2] {
    [
        texture(1, packed),
        wgpu::BindGroupEntry {
            binding: 2,
            resource: palette.as_entire_binding(),
        },
    ]
}

fn bind(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    entries: &[wgpu::BindGroupEntry<'_>],
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cm present"),
        layout: &pipeline.get_bind_group_layout(0),
        entries,
    })
}

// Independent reference from the original hit normal, without decoding
// the GPU flag word or consulting the pipeline constants.
#[cfg(test)]
pub(super) fn assert_shaded(actual: &[u8], rgba: [u8; 4], normal: [i32; 3], pixel: glam::UVec2) {
    if normal.iter().filter(|&&n| n != 0).count() != 1 {
        assert_eq!(actual, rgba, "initial or tied hit at {pixel}");
        return;
    }
    let [x, y, z] = normal;
    let dot = f64::from(-2 * x + 3 * y - z) / 14.0_f64.sqrt();
    let gain = 0.25 + 0.75 * dot.max(0.0);
    for i in 0..3 {
        let value = f64::from(rgba[i]) / 255.0;
        let linear = if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        };
        let lit = linear * gain;
        let display = if lit <= 0.0031308 {
            12.92 * lit
        } else {
            1.055 * lit.powf(1.0 / 2.4) - 0.055
        };
        let expected = (display * 255.0).round() as u8;
        // Allow one byte step for f32 pow and hardware sRGB conversion.
        assert!(
            actual[i].abs_diff(expected) <= 1,
            "lighting at {pixel}, {normal:?}, channel {i}: {} vs {expected}",
            actual[i]
        );
    }
    assert_eq!(actual[3], rgba[3], "alpha at {pixel}");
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
    fn gains_follow_outward_faces_in_packed_status_order() {
        let expected = [
            ("CM_NEG_X", 2.0),
            ("CM_POS_X", 0.0),
            ("CM_NEG_Y", 0.0),
            ("CM_POS_Y", 3.0),
            ("CM_NEG_Z", 1.0),
            ("CM_POS_Z", 0.0),
        ];
        for ((key, gain), (face, projection)) in face_gains().into_iter().zip(expected) {
            assert_eq!(key, face);
            let reference = 0.25 + 0.75 * projection / 14.0_f64.sqrt();
            assert!((gain - reference).abs() < 1e-12, "{face}");
        }
    }

    #[test]
    fn shader_validates_and_surface_formats_select_the_transfer() {
        let module = naga::front::wgsl::parse_str(SOURCE).unwrap();
        let info = naga::valid::Validator::new(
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
            let shaded = if expected == "fs_display" {
                "fs_shaded_display"
            } else {
                "fs_shaded_linear"
            };
            let indexed = if expected == "fs_display" {
                "fs_indexed_display"
            } else {
                "fs_indexed_linear"
            };
            for (source, name, bindings) in [
                (Source::Diagnostic, expected, &[0][..]),
                (Source::Material(Lighting::Unlit), unlit, &[0, 1]),
                (Source::Material(Lighting::Directional), shaded, &[0, 1]),
                (Source::Indexed(Lighting::Unlit), indexed, &[1, 2]),
                (Source::Indexed(Lighting::Directional), indexed, &[1, 2]),
            ] {
                assert_eq!(fragment_entry(format, source), name);
                let index = module
                    .entry_points
                    .iter()
                    .position(|entry| {
                        entry.name == name && entry.stage == naga::ShaderStage::Fragment
                    })
                    .unwrap();
                let entry = info.get_entry_point(index);
                let mut used: Vec<_> = module
                    .global_variables
                    .iter()
                    .filter(|(handle, _)| !entry[*handle].is_empty())
                    .map(|(_, var)| var.binding.as_ref().unwrap().binding)
                    .collect();
                used.sort_unstable();
                assert_eq!(used, bindings, "{name}");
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
        let cases = rows.map(|flags| (flags, [0; 3]));
        check_rows(Lighting::Unlit, &cases, UVec2::new(31, 19))
    }

    #[test]
    #[ignore = "requires an isolated Vulkan CPU adapter"]
    fn directional_light_preserves_every_tie_and_diagnostic_class() -> cm_preview::Result<()> {
        let mut cases = Vec::new();
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let normal = [x, y, z];
                    let record = CmHit {
                        status: CmStatus::Hit as u32,
                        material: 1,
                        normal,
                        t_num: u32::from(normal != [0; 3]),
                        t_den: 2,
                        ..CmHit::zeroed()
                    };
                    let flags = diagnostic_pixel(record, UVec2::ZERO, &[[0; 4]; 256]).status_flags;
                    cases.push((flags, normal));
                }
            }
        }
        let malformed = CmStatus::Hit as u32 | DIAGNOSTIC_MALFORMED;
        for flags in [
            CmStatus::Miss as u32,
            CmStatus::Pending as u32,
            CmStatus::Budget as u32,
            CmStatus::InvalidSnapshot as u32,
            CmStatus::InvalidRay as u32,
            DIAGNOSTIC_UNKNOWN_STATUS,
            malformed,
            malformed | (1 << DIAGNOSTIC_FACE_SHIFT),
        ] {
            cases.push((flags, [0; 3]));
        }
        check_rows(Lighting::Directional, &cases, UVec2::new(31, 61))
    }

    fn check_rows(
        lighting: Lighting,
        rows: &[(u32, [i32; 3])],
        scaled: UVec2,
    ) -> cm_preview::Result<()> {
        let (device, queue) = crate::cm_software::software_device(wgpu::Features::empty())?;
        let size = UVec2::new(17, rows.len() as u32);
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
        let mut palette = [[0; 4]; 256];
        palette[1] = [10, 11, 191, 0];
        palette[255] = [10, 11, 191, 137];
        palette[128] = [244, 127, 37, 255];
        let id = |i: usize| [1, 255, 128][i % 3];
        let texels: Vec<_> = (0..size.element_product() as usize)
            .map(|i| palette[id(i)])
            .collect();
        let flags: Vec<_> = rows
            .iter()
            .flat_map(|&(flags, _)| std::iter::repeat_n(flags, size.x as usize))
            .collect();
        let color = upload(F::Rgba8Unorm, texels.as_flattened());
        let status = upload(F::R32Uint, bytemuck::cast_slice(&flags));
        let colors = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("cm present test palette"),
            contents: palette.as_flattened(),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let words: Vec<_> = flags
            .iter()
            .enumerate()
            .map(|(i, &flags)| {
                if flags & DIAGNOSTIC_STATUS_MASK != CmStatus::Hit as u32 {
                    flags
                } else if flags & DIAGNOSTIC_MALFORMED != 0 {
                    // A missing ID or an out-of-range ID must also render
                    // the malformed pattern without indexing the table.
                    match i % 3 {
                        0 => flags & !DIAGNOSTIC_MALFORMED,
                        1 => (flags & !DIAGNOSTIC_MALFORMED) | (256 << 17),
                        _ => flags,
                    }
                } else {
                    flags | ((id(i) as u32) << 17)
                }
            })
            .collect();
        let packed = upload(F::R32Uint, bytemuck::cast_slice(&words));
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
            let presenter = Presenter::material(&device, format, &color, &status, lighting);
            let indexed = Presenter::indexed(&device, format, &packed, &colors, lighting);
            let draw = |presenter: &Presenter| {
                let mut encoder = device.create_command_encoder(&Default::default());
                presenter.record(&mut encoder, &output.create_view(&Default::default()));
                queue.submit([encoder.finish()]);
                read_texture_rgba8(&device, &queue, &output)
            };
            let bytes = draw(&presenter)?;
            let deferred = draw(&indexed)?;
            assert_eq!(deferred.len(), bytes.len());
            assert_eq!(bytes.len(), scaled.element_product() as usize * 4);
            for (i, actual) in bytes.as_chunks::<4>().0.iter().enumerate() {
                let out = UVec2::new(i as u32 % scaled.x, i as u32 / scaled.x);
                assert_eq!(
                    *actual,
                    deferred.as_chunks::<4>().0[i],
                    "indexed {format:?}, {out:?}"
                );
                let pixel = (out * 2 + UVec2::ONE) * size / (scaled * 2);
                let index = (pixel.x + pixel.y * size.x) as usize;
                let raw = flags[index] & DIAGNOSTIC_STATUS_MASK;
                let valid = raw == CmStatus::Hit as u32 && flags[index] & DIAGNOSTIC_MALFORMED == 0;
                if valid && lighting == Lighting::Directional {
                    assert_shaded(actual, texels[index], rows[pixel.y as usize].1, pixel);
                    continue;
                }
                let expected = if valid {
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
