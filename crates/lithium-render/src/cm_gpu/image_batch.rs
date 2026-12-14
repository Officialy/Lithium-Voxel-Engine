//! One image-shaped batch. A material output can be created after the hits.

use super::*;

/// A single active image with an optional, reusable unlit material output.
///
/// Creation reserves 96 bytes per slot for packets and hits. Trace methods
/// never reconstruct points or resolve colors. A diagnostic consumer can
/// bind [`Self::hits_buffer`] without paying for material storage or work.
/// Call [`Self::prepare_material`] before the first material use and when
/// changing the table, then call [`Self::record_materials`] to consume the
/// latest trace. Do not write the exposed outputs externally.
///
/// Submit the recorded encoder before reusing this owner. A trace and its
/// consumers can share one encoder. Never discard an encoder and reuse its
/// results. Use independent owners for concurrent views in one submission.
pub struct CmImageBatch {
    trace: ImageTrace,
    material: Option<CmMaterialOutput>,
}

impl CmImageBatch {
    /// Allocate only the query batch for a complete, bounded image.
    pub fn new(
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        size: UVec2,
        max_pixels: usize,
    ) -> Result<Self, CmGpuError> {
        let count = admit_image(&device.limits(), size, max_pixels)?;
        Ok(Self {
            trace: ImageTrace::new(device, snapshot, size, max_pixels, count)?,
            material: None,
        })
    }

    /// Preserve capacity on shrink. A changed shape needs a new full upload
    /// and downstream image bindings, even if the pixel count stays equal.
    pub fn resize(&mut self, device: &wgpu::Device, size: UVec2) -> Result<(), CmGpuError> {
        self.trace.resize(device, size, self.material.as_mut())
    }

    /// Change geometry. The current table, if any, must match the upload.
    /// A changed window also invalidates retained packets. For an atomic
    /// registry and table switch use [`CmMaterialPass::rebind_snapshot`].
    pub fn rebind_snapshot(
        &mut self,
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
    ) -> Result<(), CmGpuError> {
        if let Some(output) = &self.material {
            output.table.check(snapshot.registry())?;
        }
        self.trace.rebind(device, snapshot)
    }

    /// Lazily bind the surface and material resources to this exact batch.
    /// The first call adds 32 bytes per reserved slot, eight per active
    /// pixel and a 1,024-byte GPU table. The same table is a no-op. Rejection
    /// leaves the current binding, valid trace and prior output intact.
    pub fn prepare_material(
        &mut self,
        device: &wgpu::Device,
        table: &CmMaterialTable,
    ) -> Result<(), CmGpuError> {
        table.check(self.trace.batch.registry())?;
        if let Some(output) = &mut self.material {
            return output.update_table(device, &self.trace.batch, table);
        }
        admit(&device.limits(), self.trace.size, self.trace.max_pixels)?;
        self.material = Some(CmMaterialOutput::new(
            device,
            &self.trace.batch,
            table,
            self.trace.size,
        )?);
        Ok(())
    }

    /// Current material resources. Their contents are current in queue
    /// order only after a successful [`Self::record_materials`] call.
    pub fn material(&self) -> Option<&CmMaterialOutput> {
        self.material.as_ref()
    }

    /// Reserved slots, including any inactive tail after a shrink.
    pub fn capacity(&self) -> usize {
        self.trace.batch.capacity()
    }

    /// Exact hits for ordered downstream reads. Rebind after growth.
    pub fn hits_buffer(&self) -> &wgpu::Buffer {
        self.trace.batch.hits_buffer()
    }

    /// Upload and trace one complete image. Derive material data separately.
    pub fn write_and_record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        rays: &[CmRayQ12],
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        self.trace.upload(queue, encoder, rays).cloned()
    }

    /// Trace retained packets, for example after a same-window edit.
    pub fn record_uploaded(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        self.trace.retrace(encoder).cloned()
    }

    /// Reconstruct points only for a fresh trace, then resolve only when
    /// the trace or table changed. A clean pair records no GPU work.
    pub fn record_materials(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        let output = self
            .material
            .as_mut()
            .ok_or(CmGpuError::MaterialUninitialized)?;
        self.trace.record_materials(encoder, output)
    }
}

// Both public owners keep this and its possible output private. This
// prevents a caller from recording an unrelated trace on retained storage.
pub(super) struct ImageTrace {
    pub(super) batch: Q12Batch,
    pub(super) size: UVec2,
    max_pixels: usize,
    traced: Option<Q12TraceReceipt>,
    needs_points: bool,
}

impl ImageTrace {
    pub(super) fn new(
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        size: UVec2,
        max_pixels: usize,
        count: usize,
    ) -> Result<Self, CmGpuError> {
        Ok(Self {
            batch: Q12Batch::new(device, snapshot, count, count)?,
            size,
            max_pixels,
            traced: None,
            needs_points: false,
        })
    }

    pub(super) fn resize(
        &mut self,
        device: &wgpu::Device,
        size: UVec2,
        output: Option<&mut CmMaterialOutput>,
    ) -> Result<(), CmGpuError> {
        if size == self.size {
            return Ok(());
        }
        let count = admit_image(&device.limits(), size, self.max_pixels)?;
        let batch = validated(device, "cm image batch", || {
            self.batch.resized_image(device, count)
        })??;
        if let Some(material) = output {
            material.resize(device, &batch, size)?;
        }
        self.batch = batch;
        self.size = size;
        self.traced = None;
        Ok(())
    }

    pub(super) fn rebind(
        &mut self,
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
    ) -> Result<(), CmGpuError> {
        self.batch.rebind_snapshot(device, snapshot)?;
        if self
            .traced
            .as_ref()
            .is_some_and(|r| !r.belongs_to(snapshot))
        {
            self.traced = None;
        }
        Ok(())
    }

    pub(super) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        rays: &[CmRayQ12],
    ) -> Result<&Q12TraceReceipt, CmGpuError> {
        let receipt = self.batch.write_and_record(queue, encoder, rays)?;
        self.needs_points = true;
        Ok(self.traced.insert(receipt))
    }

    pub(super) fn retrace(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<&Q12TraceReceipt, CmGpuError> {
        let receipt = self.batch.record_uploaded(encoder)?;
        self.needs_points = true;
        Ok(self.traced.insert(receipt))
    }

    pub(super) fn record_materials(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        output: &mut CmMaterialOutput,
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        let receipt = self
            .traced
            .as_ref()
            .ok_or(CmGpuError::MaterialUninitialized)?;
        output.table.check(receipt.registry())?;
        if self.needs_points {
            output.surface.reconstruct(encoder);
        }
        if self.needs_points || output.dirty {
            output.resolve(encoder, self.size);
            self.needs_points = false;
        }
        Ok(receipt.clone())
    }
}
