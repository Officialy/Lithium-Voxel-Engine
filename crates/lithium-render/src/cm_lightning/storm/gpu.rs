//! Retained illumination caches. Camera and immutable-volume visibility have
//! separate dirty bits; changing exposure never retraces either cache. Explicit
//! camera uploads invalidate both so they also recover discarded encoders.

use super::super::{
    LightningError,
    gpu::{buffer_entry, texture_entry, view_entry},
};
use super::config::StormUniform;
use super::{PreparedStormTransport, StormAdmission, shader_source};
use crate::{
    cm_gpu::{CmMaterialPass, SnapshotGpu},
    passes::storage_entry,
    shader::validated,
};
use std::num::NonZeroU64;
use wgpu::util::DeviceExt;

pub(crate) struct StormTransport {
    output: wgpu::Texture,
    view: wgpu::TextureView,
    status: wgpu::Buffer,
    group: wgpu::BindGroup,
    cloud_visibility: wgpu::ComputePipeline,
    surface_visibility: wgpu::ComputePipeline,
    exposure: wgpu::ComputePipeline,
    irradiance: wgpu::ComputePipeline,
    composite: wgpu::ComputePipeline,
    admission: StormAdmission,
    size: glam::UVec2,
    cloud_dirty: bool,
    surface_dirty: bool,
}

impl StormTransport {
    pub(crate) fn new(
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        material: &CmMaterialPass,
        base: &wgpu::TextureView,
        energy: &wgpu::Buffer,
        prepared: PreparedStormTransport,
    ) -> Result<Self, LightningError> {
        let admission = prepared.admission;
        let pixels = u64::from(prepared.uniform.image[3]);
        let cache_bytes = (admission.secondary_rays
            + u64::from(admission.cloud_cells)
            + u64::from(admission.emitters))
            * 16;
        let emitter_bytes = u64::from(admission.emitters) * 32;
        let limits = device.limits();
        if limits.max_storage_buffers_per_shader_stage < 8
            || [cache_bytes, emitter_bytes, pixels * 4]
                .into_iter()
                .any(|bytes| {
                    bytes > limits.max_storage_buffer_binding_size || bytes > limits.max_buffer_size
                })
            || (pixels * u64::from(admission.emitters)).div_ceil(64)
                > u64::from(limits.max_compute_workgroups_per_dimension)
            || (u64::from(admission.cloud_cells) * u64::from(admission.emitters)).div_ceil(64)
                > u64::from(limits.max_compute_workgroups_per_dimension)
        {
            return Err(LightningError::DeviceLimit);
        }
        validated(device, "cm bounded storm transport", || {
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("cm storm transport"),
                entries: &[
                    storage_entry(0, true, 4),
                    storage_entry(1, true, 48),
                    storage_entry(2, false, 48),
                    storage_entry(3, true, 32),
                    storage_entry(4, true, 16),
                    storage_entry(5, true, 32),
                    storage_entry(6, false, 16),
                    storage_entry(7, false, 4),
                    wgpu::BindGroupLayoutEntry {
                        binding: 8,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: NonZeroU64::new(size_of::<StormUniform>() as u64),
                        },
                        count: None,
                    },
                    texture_entry(9, wgpu::TextureSampleType::Float { filterable: false }),
                    texture_entry(10, wgpu::TextureSampleType::Uint),
                    wgpu::BindGroupLayoutEntry {
                        binding: 11,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::StorageTexture {
                            access: wgpu::StorageTextureAccess::WriteOnly,
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            view_dimension: wgpu::TextureViewDimension::D2,
                        },
                        count: None,
                    },
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("cm storm transport"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cm storm Q12 transport"),
                source: wgpu::ShaderSource::Wgsl(shader_source().into()),
            });
            let pipeline = |entry| {
                device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&pipeline_layout),
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                })
            };
            let cloud_visibility = pipeline("storm_cloud_visibility");
            let surface_visibility = pipeline("storm_surface_visibility");
            let exposure = pipeline("storm_exposure");
            let irradiance = pipeline("storm_irradiance");
            let composite = pipeline("storm_composite");
            let emitters = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cm storm canonical emitter bins"),
                contents: bytemuck::cast_slice(&prepared.emitters),
                usage: wgpu::BufferUsages::STORAGE,
            });
            let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cm storm admitted settings"),
                contents: bytemuck::bytes_of(&prepared.uniform),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let cache = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cm storm retained visibility and irradiance"),
                size: cache_bytes,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            });
            let status = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cm storm explicit transport uncertainty"),
                size: pixels * 4,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let size = material.size();
            let output = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cm storm cloud and shadowed flash"),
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
                label: Some("cm storm exact snapshot and retained caches"),
                layout: &layout,
                entries: &[
                    buffer_entry(
                        0,
                        snapshot.storage_buffer(),
                        snapshot.storage_buffer().size(),
                    ),
                    buffer_entry(1, material.rays_buffer(), pixels * 48),
                    buffer_entry(2, material.hits_buffer(), pixels * 48),
                    buffer_entry(3, material.points_buffer(), pixels * 32),
                    buffer_entry(4, energy, energy.size()),
                    buffer_entry(5, &emitters, emitter_bytes),
                    buffer_entry(6, &cache, cache_bytes),
                    buffer_entry(7, &status, pixels * 4),
                    buffer_entry(8, &uniform, size_of::<StormUniform>() as u64),
                    view_entry(9, base),
                    view_entry(10, material.status_view()),
                    view_entry(11, &view),
                ],
            });
            Self {
                output,
                view,
                status,
                group,
                cloud_visibility,
                surface_visibility,
                exposure,
                irradiance,
                composite,
                admission,
                size,
                cloud_dirty: true,
                surface_dirty: true,
            }
        })
        .map_err(Into::into)
    }

    pub(crate) fn camera_changed(&mut self) {
        self.surface_dirty = true;
        self.cloud_dirty = true;
    }

    pub(crate) fn zero(&self, encoder: &mut wgpu::CommandEncoder, base: &wgpu::Texture) {
        encoder.copy_texture_to_texture(
            base.as_image_copy(),
            self.output.as_image_copy(),
            self.output.size(),
        );
        encoder.clear_buffer(&self.status, 0, None);
    }

    pub(crate) fn record(&mut self, encoder: &mut wgpu::CommandEncoder) {
        if self.cloud_dirty {
            self.dispatch(
                encoder,
                &self.cloud_visibility,
                (self.admission.cloud_cells * self.admission.emitters).div_ceil(64),
                1,
            );
            self.cloud_dirty = false;
        }
        if self.surface_dirty {
            self.dispatch(
                encoder,
                &self.surface_visibility,
                (self.size.x * self.size.y * self.admission.emitters).div_ceil(64),
                1,
            );
            self.surface_dirty = false;
        }
        self.dispatch(encoder, &self.exposure, 1, 1);
        self.dispatch(
            encoder,
            &self.irradiance,
            self.admission.cloud_cells.div_ceil(64),
            1,
        );
        self.dispatch(
            encoder,
            &self.composite,
            self.size.x.div_ceil(8),
            self.size.y.div_ceil(8),
        );
    }

    fn dispatch(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        x: u32,
        y: u32,
    ) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cm storm retained transport"),
            timestamp_writes: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.dispatch_workgroups(x, y, 1);
    }

    pub(crate) fn color_texture(&self) -> &wgpu::Texture {
        &self.output
    }
    pub(crate) fn color_view(&self) -> &wgpu::TextureView {
        &self.view
    }
    pub(crate) fn status_buffer(&self) -> &wgpu::Buffer {
        &self.status
    }
    pub(crate) fn admission(&self) -> StormAdmission {
        self.admission
    }
}
