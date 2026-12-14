//! A checked material index for deferred lookup in the presentation pass.

use super::*;
use wgpu::util::DeviceExt;

/// First bit of the byte material ID in an indexed R32Uint texel.
/// WGSL twins are cm_indexed_main and the cm_present indexed fragments.
pub const MATERIAL_ID_SHIFT: u32 = 17;

const _: () = assert!(DIAGNOSTIC_MALFORMED == 1 << (MATERIAL_ID_SHIFT - 1));

/// One checked material image with a separately updated GPU palette.
/// Bits 0 through 16 have the same meaning as the raw status image.
/// Bits 17 through 24 contain a valid hit's nonzero material ID, or zero
/// for every other result. Higher bits are zero. Rebind after resize.
pub struct CmIndexedOutput {
    pub(super) surface: CmSurfacePass,
    pub(super) table: CmMaterialTable,
    palette: wgpu::Buffer,
    pipeline: wgpu::ComputePipeline,
    target: IndexTarget,
}

struct IndexTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

impl IndexTarget {
    fn new(
        device: &wgpu::Device,
        pipeline: &wgpu::ComputePipeline,
        batch: &Q12Batch,
        surface: &CmSurfacePass,
        size: UVec2,
    ) -> Self {
        let texture = diagnostic::image_texture(
            device,
            size,
            "cm indexed material",
            DIAGNOSTIC_STATUS_FORMAT,
        );
        let view = texture.create_view(&Default::default());
        let [hits, points] = active_inputs(batch, surface);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cm indexed material"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                hits,
                points,
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        Self {
            texture,
            view,
            group,
        }
    }
}

impl CmIndexedOutput {
    pub(super) fn new(
        device: &wgpu::Device,
        batch: &Q12Batch,
        table: &CmMaterialTable,
        size: UVec2,
    ) -> Result<Self, CmGpuError> {
        if device.limits().max_bindings_per_bind_group < 5 {
            return Err(CmGpuError::DeviceLimit("indexed material binding 4"));
        }
        diagnostic::check_formats(device)?;
        let surface = CmSurfacePass::new(device, batch)?;
        let (pipeline, target, palette) = validated(device, "cm indexed material", || {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cm indexed material"),
                source: wgpu::ShaderSource::Wgsl(material_shader_source().into()),
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("cm indexed material"),
                layout: None,
                module: &module,
                entry_point: Some("cm_indexed_main"),
                compilation_options: Default::default(),
                cache: None,
            });
            let target = IndexTarget::new(device, &pipeline, batch, &surface, size);
            let palette = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cm indexed palette"),
                contents: bytemuck::cast_slice(&table.colors.map(u32::from_le_bytes)),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            });
            (pipeline, target, palette)
        })?;
        Ok(Self {
            surface,
            table: table.clone(),
            palette,
            pipeline,
            target,
        })
    }

    pub(super) fn update_table(&mut self, queue: &wgpu::Queue, table: &CmMaterialTable) {
        if table != &self.table {
            let words = table.colors.map(u32::from_le_bytes);
            queue.write_buffer(&self.palette, 0, bytemuck::cast_slice(&words));
            self.table.clone_from(table);
        }
    }

    pub(super) fn resize(
        &mut self,
        device: &wgpu::Device,
        batch: &Q12Batch,
        size: UVec2,
    ) -> Result<(), CmGpuError> {
        let surface = self.surface.rebound(device, batch)?;
        let target = validated(device, "cm indexed material resize", || {
            IndexTarget::new(device, &self.pipeline, batch, &surface, size)
        })?;
        self.surface = surface;
        self.target = target;
        Ok(())
    }

    pub(super) fn resolve(&self, encoder: &mut wgpu::CommandEncoder, size: UVec2) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cm indexed material"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.target.group, &[]);
        pass.dispatch_workgroups(size.x.div_ceil(WORKGROUP), size.y.div_ceil(WORKGROUP), 1);
    }

    /// Surface records of the trace that supplied these indices.
    pub fn points_buffer(&self) -> &wgpu::Buffer {
        self.surface.points_buffer()
    }

    /// Packed R32Uint texels for explicit inspection after submission.
    pub fn index_texture(&self) -> &wgpu::Texture {
        &self.target.texture
    }

    /// Integer texture for the presentation pass.
    pub fn index_view(&self) -> &wgpu::TextureView {
        &self.target.view
    }

    /// The 256 low-to-high RGBA words for the next submitted draw.
    /// This buffer retains its identity across palette updates.
    pub fn palette_buffer(&self) -> &wgpu::Buffer {
        &self.palette
    }
}
