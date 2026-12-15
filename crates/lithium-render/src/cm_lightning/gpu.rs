//! Retained GPU resources and ordering for one centimetre lightning view.

use super::storm::{PreparedStormTransport, StormAdmission, StormTransport, StormTransportConfig};
use super::{LightningEnergy, LightningError, PreparedLightning, shader_source};
use crate::cm_gpu::{CmMaterialPass, CmMaterialTable, CmRayQ12, Q12TraceReceipt, SnapshotGpu};
use crate::{passes::storage_entry, shader::validated};
use bytemuck::{Pod, Zeroable};
use glam::UVec2;
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

/// WGSL twin `LightningUniform` in `cm_lightning.wgsl` (32 bytes).
#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct LightningUniform {
    counts: [u32; 4],
    tint_surface: [f32; 4],
}
const _: () = assert!(size_of::<LightningUniform>() == 32);

/// One privately owned material image and immutable channel binding.
///
/// Camera/snapshot work is recorded only when explicitly requested. Exposure
/// changes reuse those exact packets, hits and points. An unchanged exposure
/// records no GPU work. Submit each encoder before calling another recording
/// method; queue uploads precede submissions rather than encoder positions.
/// A recorded encoder must be submitted: if discarded, use `write_and_record`
/// with the full camera packet image to invalidate and regenerate all outputs.
/// Create separate owners for simultaneous views. Resize and geometry/event
/// replacement require constructing a new owner, with old resources retired
/// normally after their submissions. No application-owned allocation, readback,
/// completion wait or graph solve occurs in recording methods.
pub struct CmLightningPass {
    material: CmMaterialPass,
    output: wgpu::Texture,
    view: wgpu::TextureView,
    pipeline: wgpu::ComputePipeline,
    group: wgpu::BindGroup,
    energy: wgpu::Buffer,
    last_energy: Vec<LightningEnergy>,
    traced: Option<Q12TraceReceipt>,
    has_output: bool,
    extra_bytes: u64,
    transport: Option<StormTransport>,
}

impl CmLightningPass {
    /// Allocate one exact image and the admitted immutable event's GPU packets.
    /// Additional logical GPU bytes are `4*pixels + 48*segments + 64*edges + 32`.
    /// The private material image adds its documented `136*pixels + 1024` bytes.
    /// `max_segment_tests` bounds pixels times segments, with a hard ceiling of
    /// 2^30. Reject an expensive view before allocating any image resources.
    pub fn new(
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        table: &CmMaterialTable,
        size: UVec2,
        max_pixels: usize,
        max_segment_tests: u64,
        prepared: &PreparedLightning,
    ) -> Result<Self, LightningError> {
        Self::allocate(
            device,
            snapshot,
            table,
            size,
            max_pixels,
            max_segment_tests,
            prepared,
            true,
        )
    }

    /// Allocate opt-in single-scattering cloud illumination and voxel-occluded
    /// surface flash. All emitter-bin, volume, memory and work approximations
    /// are explicit in `config`; zero exposure still copies material bytes.
    // Keep the established image-owner inputs explicit; transport is one
    // additional opt-in policy instead of changing the existing constructor.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_transport(
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        table: &CmMaterialTable,
        size: UVec2,
        max_pixels: usize,
        max_segment_tests: u64,
        prepared: &PreparedLightning,
        config: StormTransportConfig,
    ) -> Result<Self, LightningError> {
        let transport = PreparedStormTransport::new(prepared, size, config)?;
        let mut pass = Self::allocate(
            device,
            snapshot,
            table,
            size,
            max_pixels,
            max_segment_tests,
            prepared,
            false,
        )?;
        let transport = StormTransport::new(
            device,
            snapshot,
            &pass.material,
            &pass.view,
            &pass.energy,
            transport,
        )?;
        pass.extra_bytes += transport.admission().gpu_bytes;
        pass.transport = Some(transport);
        Ok(pass)
    }

    // Shared constructor retains the public image-owner arguments plus its
    // private surface-mode switch; no independently mutable options are stored.
    #[allow(clippy::too_many_arguments)]
    fn allocate(
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        table: &CmMaterialTable,
        size: UVec2,
        max_pixels: usize,
        max_segment_tests: u64,
        prepared: &PreparedLightning,
        unshadowed_surface: bool,
    ) -> Result<Self, LightningError> {
        if snapshot.window() != prepared.window() {
            return Err(LightningError::Binding);
        }
        let count = u64::from(size.x) * u64::from(size.y);
        if !(1..=1 << 30).contains(&max_segment_tests)
            || count.saturating_mul(prepared.segments().len() as u64) > max_segment_tests
        {
            return Err(LightningError::Budget);
        }
        let segment_bytes = std::mem::size_of_val(prepared.segments()) as u64;
        let energy_bytes = (prepared.edge_count() * size_of::<LightningEnergy>()) as u64;
        let bounds_bytes = std::mem::size_of_val(prepared.edge_bounds()) as u64;
        let limits = device.limits();
        if [segment_bytes, energy_bytes, bounds_bytes]
            .into_iter()
            .any(|bytes| {
                bytes == 0
                    || bytes > limits.max_storage_buffer_binding_size
                    || bytes > limits.max_buffer_size
            })
            || size.x.div_ceil(8) > limits.max_compute_workgroups_per_dimension
            || size.y.div_ceil(8) > limits.max_compute_workgroups_per_dimension
            || limits.max_storage_buffers_per_shader_stage < 6
        {
            return Err(LightningError::DeviceLimit);
        }
        let mut last_energy = Vec::new();
        last_energy
            .try_reserve_exact(prepared.edge_count())
            .map_err(|_| LightningError::Allocation)?;
        last_energy.resize(prepared.edge_count(), LightningEnergy::zeroed());
        let material = CmMaterialPass::new(device, snapshot, table, size, max_pixels)?;
        let (output, view, pipeline, group, energy) = validated(device, "cm lightning", || {
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("cm lightning"),
                entries: &[
                    storage_entry(0, true, 48),
                    storage_entry(1, true, 48),
                    storage_entry(2, true, 32),
                    storage_entry(3, true, 48),
                    storage_entry(4, true, 16),
                    wgpu::BindGroupLayoutEntry {
                        binding: 5,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: NonZeroU64::new(32),
                        },
                        count: None,
                    },
                    texture_entry(6, wgpu::TextureSampleType::Float { filterable: false }),
                    texture_entry(7, wgpu::TextureSampleType::Uint),
                    wgpu::BindGroupLayoutEntry {
                        binding: 8,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::StorageTexture {
                            access: wgpu::StorageTextureAccess::WriteOnly,
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            view_dimension: wgpu::TextureViewDimension::D2,
                        },
                        count: None,
                    },
                    storage_entry(9, true, 48),
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("cm lightning"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cm lightning"),
                source: wgpu::ShaderSource::Wgsl(shader_source().into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("cm lightning"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some("lightning_main"),
                compilation_options: Default::default(),
                cache: None,
            });
            let segments = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cm lightning segments"),
                contents: bytemuck::cast_slice(prepared.segments()),
                usage: wgpu::BufferUsages::STORAGE,
            });
            let energy = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cm lightning exposure"),
                size: energy_bytes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bounds = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cm lightning conservative edge bounds"),
                contents: bytemuck::cast_slice(prepared.edge_bounds()),
                usage: wgpu::BufferUsages::STORAGE,
            });
            let style = prepared.style();
            let uniform = LightningUniform {
                counts: [
                    size.x,
                    size.y,
                    prepared.segments().len() as u32,
                    prepared.edge_count() as u32,
                ],
                tint_surface: [
                    style.tint[0],
                    style.tint[1],
                    style.tint[2],
                    if unshadowed_surface {
                        style.surface_gain_cm2
                    } else {
                        0.0
                    },
                ],
            };
            let settings = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cm lightning settings"),
                contents: bytemuck::bytes_of(&uniform),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let output = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cm lightning output"),
                size: wgpu::Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = output.create_view(&Default::default());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cm lightning"),
                layout: &layout,
                entries: &[
                    buffer_entry(0, material.rays_buffer(), 48 * count),
                    buffer_entry(1, material.hits_buffer(), 48 * count),
                    buffer_entry(2, material.points_buffer(), 32 * count),
                    buffer_entry(3, &segments, segment_bytes),
                    buffer_entry(4, &energy, energy_bytes),
                    buffer_entry(5, &settings, 32),
                    view_entry(6, material.color_view()),
                    view_entry(7, material.status_view()),
                    view_entry(8, &view),
                    buffer_entry(9, &bounds, bounds_bytes),
                ],
            });
            (output, view, pipeline, group, energy)
        })?;
        Ok(Self {
            material,
            output,
            view,
            pipeline,
            group,
            energy,
            last_energy,
            traced: None,
            has_output: false,
            extra_bytes: 4 * count + segment_bytes + energy_bytes + bounds_bytes + 32,
            transport: None,
        })
    }

    /// Upload the exact camera packets, trace/resolve materials, then composite.
    /// Wrong exposure data is rejected before any queue or encoder writes.
    pub fn write_and_record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        rays: &[CmRayQ12],
        exposure: &[LightningEnergy],
    ) -> Result<Q12TraceReceipt, LightningError> {
        self.check_exposure(exposure)?;
        let receipt = self.material.write_and_record(queue, encoder, rays)?;
        self.traced = Some(receipt.clone());
        self.has_output = false;
        if let Some(transport) = &mut self.transport {
            transport.camera_changed();
        }
        self.record_exposure(queue, encoder, exposure)?;
        Ok(receipt)
    }

    /// Reuse the current visibility/material image. Returns false if the same
    /// exposure is already recorded. A zero frame uses an exact image copy.
    pub fn record_exposure(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        exposure: &[LightningEnergy],
    ) -> Result<bool, LightningError> {
        self.check_exposure(exposure)?;
        if self.traced.is_none() {
            return Err(LightningError::Uninitialized);
        }
        if self.has_output && exposure == self.last_energy {
            return Ok(false);
        }
        if exposure.iter().all(|e| e.value == 0.0) {
            encoder.copy_texture_to_texture(
                self.material.color_texture().as_image_copy(),
                self.output.as_image_copy(),
                self.output.size(),
            );
            if let Some(transport) = &self.transport {
                transport.zero(encoder, self.material.color_texture());
            }
        } else {
            queue.write_buffer(&self.energy, 0, bytemuck::cast_slice(exposure));
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("cm lightning"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.dispatch_workgroups(
                self.material.size().x.div_ceil(8),
                self.material.size().y.div_ceil(8),
                1,
            );
            drop(pass);
            if let Some(transport) = &mut self.transport {
                transport.record(encoder);
            }
        }
        self.last_energy.copy_from_slice(exposure);
        self.has_output = true;
        Ok(true)
    }

    fn check_exposure(&self, values: &[LightningEnergy]) -> Result<(), LightningError> {
        if values.len() != self.last_energy.len() {
            return Err(LightningError::ExposureCount);
        }
        if values.iter().any(|value| {
            !value.value.is_finite()
                || !(0.0..=1e6).contains(&value.value)
                || value.reserved != [0; 3]
        }) {
            return Err(LightningError::Invalid);
        }
        Ok(())
    }

    /// Composite RGBA8 output. Read only after recording in submission order.
    pub fn color_texture(&self) -> &wgpu::Texture {
        self.transport
            .as_ref()
            .map_or(&self.output, StormTransport::color_texture)
    }
    /// Sampleable composite output for a downstream presenter.
    pub fn color_view(&self) -> &wgpu::TextureView {
        self.transport
            .as_ref()
            .map_or(&self.view, StormTransport::color_view)
    }
    /// Unmodified registry-bound material image, paired with the composite.
    pub fn material_texture(&self) -> &wgpu::Texture {
        self.material.color_texture()
    }
    /// Unmodified exact status/face texture; lightning never overwrites it.
    pub fn status_texture(&self) -> &wgpu::Texture {
        self.material.status_texture()
    }
    /// Sampleable geometry classification, independent of color and alpha.
    pub fn status_view(&self) -> &wgpu::TextureView {
        self.material.status_view()
    }
    /// Exact paired traversal results, retained for inspection in queue order.
    pub fn hits_buffer(&self) -> &wgpu::Buffer {
        self.material.hits_buffer()
    }
    /// Exact paired surface points, retained for inspection in queue order.
    pub fn points_buffer(&self) -> &wgpu::Buffer {
        self.material.points_buffer()
    }
    /// Added logical GPU storage, excluding the private material image and snapshot.
    pub fn extra_gpu_bytes(&self) -> u64 {
        self.extra_bytes
    }

    /// Optional per-pixel transport uncertainty, one u32 in row-major order.
    /// Bits are documented by `storm::StormStatus`; the primary status remains
    /// unchanged. The buffer is cleared on exact zero-exposure copies.
    pub fn transport_status_buffer(&self) -> Option<&wgpu::Buffer> {
        self.transport.as_ref().map(StormTransport::status_buffer)
    }

    /// Explicit retained memory, secondary-ray and probe admission for the
    /// configured transport tier. This is not a measured GPU timing.
    pub fn transport_admission(&self) -> Option<StormAdmission> {
        self.transport.as_ref().map(StormTransport::admission)
    }
}

pub(super) fn texture_entry(
    binding: u32,
    sample_type: wgpu::TextureSampleType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
pub(super) fn buffer_entry(
    binding: u32,
    buffer: &wgpu::Buffer,
    bytes: u64,
) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: NonZeroU64::new(bytes),
        }),
    }
}
pub(super) fn view_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}
