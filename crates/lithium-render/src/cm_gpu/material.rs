//! Registry-checked unlit output over the actual paired Q12 results.

use super::{
    CmGpuError, CmHit, CmRayQ12, CmStatus, CmSurfacePass, CmSurfacePoint, DIAGNOSTIC_COLOR_FORMAT,
    DIAGNOSTIC_FACE_SHIFT, DIAGNOSTIC_INITIAL, DIAGNOSTIC_MALFORMED, DIAGNOSTIC_MULTI,
    DIAGNOSTIC_STATUS_FORMAT, DIAGNOSTIC_UNKNOWN_STATUS, DiagnosticPixel, Q12_TICKS_PER_CM,
    Q12Batch, Q12TraceReceipt, SnapshotGpu,
    batch::BatchSource,
    diagnostic::{self, Targets, WORKGROUP},
};
use crate::{passes::storage_entry, shader::validated};
use glam::UVec2;

#[path = "image_batch.rs"]
mod image_batch;
pub use image_batch::CmImageBatch;
use image_batch::ImageTrace;
#[path = "indexed.rs"]
mod indexed;
pub use indexed::{CmIndexedOutput, MATERIAL_ID_SHIFT};
#[path = "material_map.rs"]
mod mapping;
pub use mapping::{CmMaterialTable, material_pixel};
#[path = "wide_material.rs"]
mod wide_material;
pub use wide_material::{WideCameraUpload, WideMaterialPass, wide_material_pixel};
#[cfg(test)]
#[path = "material_tests.rs"]
mod tests;

/// Exact standalone WGSL compiled by the material pipeline.
pub fn material_shader_source() -> &'static str {
    include_str!("../../shaders/cm_material.wgsl")
}

/// One independently submitted image with a private batch and surface pass.
/// Only this owner can record their writes. A retained trace receipt alone
/// cannot authorize interpreting mutable buffers from another frame.
///
/// Submit the encoder before reusing this owner. Do not discard a recorded
/// encoder and then reuse its results. Queue ordering suffices, without
/// waiting for completion. Use separate owners for simultaneous views.
/// All methods require the creating device and its queue. Treat the
/// exposed buffers and textures as read-only outputs in submission order.
pub struct CmMaterialPass {
    trace: ImageTrace,
    output: CmMaterialOutput,
}

impl CmMaterialPass {
    /// Bind an explicit registry and allocate one slot per pixel. Each slot
    /// costs 128 buffer bytes. The image costs eight bytes per active pixel,
    /// plus 1,024 bytes for the immutable GPU table. The snapshot is shared.
    pub fn new(
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        table: &CmMaterialTable,
        size: UVec2,
        max_pixels: usize,
    ) -> Result<Self, CmGpuError> {
        table.check(snapshot.registry())?;
        let count = admit(&device.limits(), size, max_pixels)?;
        let trace = ImageTrace::new(device, snapshot, size, max_pixels, count)?;
        let output = CmMaterialOutput::new(device, &trace.batch, table, size)?;
        Ok(Self { trace, output })
    }

    /// Stage all bindings and targets before swapping. Shrinking retains
    /// storage. A different shape always needs a new full packet upload,
    /// even if the pixel count is unchanged. Rebind downstream texture views.
    pub fn resize(&mut self, device: &wgpu::Device, size: UVec2) -> Result<(), CmGpuError> {
        self.trace.resize(device, size, |batch| {
            self.output.resize(device, batch, size)
        })
    }

    /// Select an upload and compatible table together, even when changing
    /// registries. Changing the actual upload invalidates the hit/point pair.
    /// Only an unchanged integer window can retain uploaded packets.
    pub fn rebind_snapshot(
        &mut self,
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        table: &CmMaterialTable,
    ) -> Result<(), CmGpuError> {
        table.check(snapshot.registry())?;
        let replacement = self.output.stage_table(device, &self.trace.batch, table)?;
        self.trace.rebind(device, snapshot)?;
        self.output.install_table(table, replacement);
        Ok(())
    }

    /// Change appearance in the current registry without tracing. The old
    /// binding remains live for submitted commands. Rejection changes nothing.
    pub fn update_table(
        &mut self,
        device: &wgpu::Device,
        table: &CmMaterialTable,
    ) -> Result<(), CmGpuError> {
        table.check(self.trace.batch.registry())?;
        self.output.update_table(device, &self.trace.batch, table)
    }

    /// Upload exactly one image and record trace, point and material passes
    /// in order. Reject a wrong count before any queue or encoder writes.
    pub fn write_and_record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        rays: &[CmRayQ12],
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        self.trace.upload(queue, encoder, rays)?;
        self.record_materials(encoder)
    }

    /// Retrace the retained packets after a same-window geometry edit.
    pub fn record_uploaded(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        self.trace.retrace(encoder)?;
        self.record_materials(encoder)
    }

    /// Reuse the current hit and point buffers. Only a changed table records
    /// work. The returned receipt identifies the original geometry trace.
    pub fn record_materials(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        self.trace.record_materials(encoder, &mut self.output)
    }

    /// Current output dimensions.
    pub fn size(&self) -> UVec2 {
        self.trace.size
    }

    /// Reserved packet, hit and surface slots, including any inactive tail.
    pub fn capacity(&self) -> usize {
        self.trace.batch.capacity()
    }

    /// Exact hits for ordered inspection of the active prefix.
    pub fn hits_buffer(&self) -> &wgpu::Buffer {
        self.trace.batch.hits_buffer()
    }

    /// Reconstructed positions and metadata for the same active prefix.
    pub fn points_buffer(&self) -> &wgpu::Buffer {
        self.output.points_buffer()
    }

    /// Unlit RGBA8 bytes, with transparent black for non-hits.
    pub fn color_texture(&self) -> &wgpu::Texture {
        self.output.color_texture()
    }

    /// Sampleable unlit image for a downstream pass.
    pub fn color_view(&self) -> &wgpu::TextureView {
        self.output.color_view()
    }

    /// Independent R32Uint status and signed face bits for explicit capture.
    pub fn status_texture(&self) -> &wgpu::Texture {
        self.output.status_texture()
    }

    /// Sampleable status and face classifications, independent of alpha.
    pub fn status_view(&self) -> &wgpu::TextureView {
        self.output.status_view()
    }
}

/// Read-only handles for the points and images retained by [`CmImageBatch`].
/// After a resize, reacquire all downstream bindings. Only the active
/// prefix identifies points from the most recent recorded material image.
pub struct CmMaterialOutput {
    surface: CmSurfacePass,
    table: CmMaterialTable,
    palette: wgpu::Buffer,
    dirty: bool,
    targets: Targets,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    group: wgpu::BindGroup,
}

impl CmMaterialOutput {
    fn new(
        device: &wgpu::Device,
        batch: &Q12Batch,
        table: &CmMaterialTable,
        size: UVec2,
    ) -> Result<Self, CmGpuError> {
        Self::with_extent(device, batch, table, size, None)
    }

    // `extent` overrides CM_SURFACE_EXTENT and CM_MATERIAL_EXTENT together,
    // for the native wide pass only.
    fn with_extent(
        device: &wgpu::Device,
        batch: &Q12Batch,
        table: &CmMaterialTable,
        size: UVec2,
        extent: Option<u32>,
    ) -> Result<Self, CmGpuError> {
        diagnostic::check_formats(device)?;
        let surface = CmSurfacePass::with_extent(device, batch, extent)?;
        let constants = extent.map(|cm| [("CM_MATERIAL_EXTENT", f64::from(cm))]);
        let (layout, pipeline, targets, palette, group) = validated(device, "cm material", || {
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("cm material"),
                entries: &[
                    storage_entry(0, true, size_of::<CmHit>() as u64),
                    storage_entry(1, true, size_of::<CmSurfacePoint>() as u64),
                    storage_entry(2, true, diagnostic::PALETTE_BYTES),
                    diagnostic::texture_entry(3, DIAGNOSTIC_COLOR_FORMAT),
                    diagnostic::texture_entry(4, DIAGNOSTIC_STATUS_FORMAT),
                ],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cm material"),
                source: wgpu::ShaderSource::Wgsl(material_shader_source().into()),
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("cm material"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("cm material"),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some("cm_material_main"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: constants.as_ref().map_or(&[], |c| c.as_slice()),
                    ..Default::default()
                },
                cache: None,
            });
            let targets = Targets::new(device, size);
            let palette = diagnostic::palette_buffer(device, &table.colors);
            let group = bind(device, &layout, batch, &surface, &palette, &targets);
            (layout, pipeline, targets, palette, group)
        })?;
        Ok(Self {
            surface,
            table: table.clone(),
            palette,
            dirty: false,
            targets,
            pipeline,
            layout,
            group,
        })
    }

    fn resize(
        &mut self,
        device: &wgpu::Device,
        batch: &Q12Batch,
        size: UVec2,
    ) -> Result<(), CmGpuError> {
        let surface = self.surface.rebound(device, batch)?;
        let (targets, group) = validated(device, "cm material resize", || {
            let targets = Targets::new(device, size);
            let group = bind(
                device,
                &self.layout,
                batch,
                &surface,
                &self.palette,
                &targets,
            );
            (targets, group)
        })?;
        self.surface = surface;
        self.targets = targets;
        self.group = group;
        Ok(())
    }

    fn update_table(
        &mut self,
        device: &wgpu::Device,
        batch: &Q12Batch,
        table: &CmMaterialTable,
    ) -> Result<(), CmGpuError> {
        let replacement = self.stage_table(device, batch, table)?;
        self.install_table(table, replacement);
        Ok(())
    }

    fn stage_table(
        &self,
        device: &wgpu::Device,
        batch: &Q12Batch,
        table: &CmMaterialTable,
    ) -> Result<Option<(wgpu::Buffer, wgpu::BindGroup)>, CmGpuError> {
        if table == &self.table {
            return Ok(None);
        }
        Ok(Some(validated(device, "cm material table", || {
            let palette = diagnostic::palette_buffer(device, &table.colors);
            let group = bind(
                device,
                &self.layout,
                batch,
                &self.surface,
                &palette,
                &self.targets,
            );
            (palette, group)
        })?))
    }

    fn install_table(
        &mut self,
        table: &CmMaterialTable,
        replacement: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    ) {
        if let Some((palette, group)) = replacement {
            self.table = table.clone();
            self.palette = palette;
            self.group = group;
            self.dirty = true;
        }
    }

    fn resolve(&mut self, encoder: &mut wgpu::CommandEncoder, size: UVec2) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cm unlit material"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.dispatch_workgroups(size.x.div_ceil(WORKGROUP), size.y.div_ceil(WORKGROUP), 1);
        self.dirty = false;
    }

    /// Reconstructed positions and metadata for the same active prefix.
    pub fn points_buffer(&self) -> &wgpu::Buffer {
        self.surface.points_buffer()
    }

    /// Unlit RGBA8 bytes, with transparent black for non-hits.
    pub fn color_texture(&self) -> &wgpu::Texture {
        &self.targets.color
    }

    /// Sampleable unlit image for a downstream pass.
    pub fn color_view(&self) -> &wgpu::TextureView {
        &self.targets.color_view
    }

    /// Independent R32Uint status and signed face bits for explicit capture.
    pub fn status_texture(&self) -> &wgpu::Texture {
        &self.targets.status
    }

    /// Sampleable status and face classifications, independent of alpha.
    pub fn status_view(&self) -> &wgpu::TextureView {
        &self.targets.status_view
    }
}

fn admit_image(limits: &wgpu::Limits, size: UVec2, max_pixels: usize) -> Result<usize, CmGpuError> {
    let count = (size.x as usize)
        .checked_mul(size.y as usize)
        .ok_or(CmGpuError::Overflow)?;
    let bytes = super::batch::check_batch(limits, count, count)?;
    diagnostic::check_limits(
        limits,
        count,
        size,
        max_pixels,
        bytes,
        wgpu::BufferUsages::STORAGE,
    )?;
    Ok(count)
}

fn admit(limits: &wgpu::Limits, size: UVec2, max_pixels: usize) -> Result<usize, CmGpuError> {
    let count = admit_image(limits, size, max_pixels)?;
    if limits.max_bindings_per_bind_group < 5
        || limits.max_storage_buffers_per_shader_stage < 3
        || limits.max_buffers_and_acceleration_structures_per_shader_stage < 3
    {
        return Err(CmGpuError::DeviceLimit("material bindings"));
    }
    Ok(count)
}

fn active_inputs<'a>(
    batch: &'a Q12Batch,
    surface: &'a CmSurfacePass,
) -> [wgpu::BindGroupEntry<'a>; 2] {
    let range = |binding, buffer, stride| wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: wgpu::BufferSize::new(batch.active_count() as u64 * stride),
        }),
    };
    [
        range(0, batch.hits_buffer(), size_of::<CmHit>() as u64),
        range(
            1,
            surface.points_buffer(),
            size_of::<CmSurfacePoint>() as u64,
        ),
    ]
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    batch: &Q12Batch,
    surface: &CmSurfacePass,
    palette: &wgpu::Buffer,
    targets: &Targets,
) -> wgpu::BindGroup {
    let [hits, points] = active_inputs(batch, surface);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cm active unlit image"),
        layout,
        entries: &[
            hits,
            points,
            wgpu::BindGroupEntry {
                binding: 2,
                resource: palette.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&targets.color_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&targets.status_view),
            },
        ],
    })
}
