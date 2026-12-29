//! One image-shaped batch. A material output can be created after the hits.

use super::*;

enum Output {
    Raw(CmMaterialOutput),
    Indexed(CmIndexedOutput),
}

/// A single active image with one optional, reusable material output.
///
/// Creation reserves 96 bytes per slot for packets and hits. Trace methods
/// never reconstruct points or resolve colors. A diagnostic consumer can
/// bind [`Self::hits_buffer`] without paying for material storage or work.
/// Call [`Self::prepare_material`] before the first material use and when
/// changing the table, then call [`Self::record_materials`] to consume the
/// latest trace. For deferred color lookup, use
/// [`Self::prepare_indexed_material`] instead. Selecting a different
/// output replaces the previous targets. Reacquire downstream bindings.
/// Do not write the exposed outputs externally.
///
/// Submit the recorded encoder before reusing this owner. A trace and its
/// consumers can share one encoder. Never discard an encoder and reuse its
/// results. Use independent owners for concurrent views in one submission.
pub struct CmImageBatch {
    trace: ImageTrace,
    material: Option<Output>,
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
        self.trace
            .resize(device, size, |batch| match &mut self.material {
                Some(Output::Raw(output)) => output.resize(device, batch, size),
                Some(Output::Indexed(output)) => output.resize(device, batch, size),
                None => Ok(()),
            })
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
            let table = match output {
                Output::Raw(output) => &output.table,
                Output::Indexed(output) => &output.table,
            };
            table.check(snapshot.registry())?;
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
        if let Some(Output::Raw(output)) = &mut self.material {
            return output.update_table(device, &self.trace.batch, table);
        }
        admit(&device.limits(), self.trace.size, self.trace.max_pixels)?;
        self.material = Some(Output::Raw(CmMaterialOutput::new(
            device,
            &self.trace.batch,
            table,
            self.trace.size,
        )?));
        self.trace.needs_points = true;
        Ok(())
    }

    /// Prepare a single R32Uint image and a registry-checked GPU palette.
    /// This adds 32 bytes per reserved slot, four per pixel and 1,024
    /// palette bytes. A table-only change queues a write into the retained
    /// palette. Submit before reusing it for another appearance. No image
    /// resolve is required until the geometry trace changes.
    pub fn prepare_indexed_material(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        table: &CmMaterialTable,
    ) -> Result<(), CmGpuError> {
        table.check(self.trace.batch.registry())?;
        if let Some(Output::Indexed(output)) = &mut self.material {
            output.update_table(queue, table);
            return Ok(());
        }
        admit_image(&device.limits(), self.trace.size, self.trace.max_pixels)?;
        self.material = Some(Output::Indexed(CmIndexedOutput::new(
            device,
            &self.trace.batch,
            table,
            self.trace.size,
        )?));
        self.trace.needs_points = true;
        Ok(())
    }

    /// Raw RGBA and status outputs. Their contents are current in queue
    /// order only after a successful [`Self::record_materials`] call.
    pub fn material(&self) -> Option<&CmMaterialOutput> {
        match &self.material {
            Some(Output::Raw(output)) => Some(output),
            _ => None,
        }
    }

    /// Indexed presentation resources, valid in queue order after
    /// [`Self::record_materials`]. No raw RGBA target exists in this mode.
    pub fn indexed_material(&self) -> Option<&CmIndexedOutput> {
        match &self.material {
            Some(Output::Indexed(output)) => Some(output),
            _ => None,
        }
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
    /// the trace or raw color table changed. A clean pair records no GPU work.
    pub fn record_materials(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        let output = self
            .material
            .as_mut()
            .ok_or(CmGpuError::MaterialUninitialized)?;
        match output {
            Output::Raw(raw) => self.trace.record_materials(encoder, raw),
            Output::Indexed(indexed) => {
                let (receipt, changed) =
                    self.trace
                        .record_points(encoder, &indexed.table, &indexed.surface)?;
                if changed {
                    indexed.resolve(encoder, self.trace.size);
                }
                Ok(receipt)
            }
        }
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
        Q12Batch::new(device, snapshot, count, count)
            .map(|batch| Self::from_batch(batch, size, max_pixels))
    }

    // Wrap a batch whose active count equals the admitted pixel count.
    pub(super) fn from_batch(batch: Q12Batch, size: UVec2, max_pixels: usize) -> Self {
        Self {
            batch,
            size,
            max_pixels,
            traced: None,
            needs_points: false,
        }
    }

    pub(super) fn resize(
        &mut self,
        device: &wgpu::Device,
        size: UVec2,
        resize_output: impl FnOnce(&Q12Batch) -> Result<(), CmGpuError>,
    ) -> Result<(), CmGpuError> {
        if size == self.size {
            return Ok(());
        }
        let count = admit_image(&device.limits(), size, self.max_pixels)?;
        let batch = validated(device, "cm image batch", || {
            self.batch.resized_image(device, count)
        })??;
        resize_output(&batch)?;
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
        self.rebind_source(device, snapshot.source())
    }

    pub(super) fn rebind_source(
        &mut self,
        device: &wgpu::Device,
        source: BatchSource,
    ) -> Result<(), CmGpuError> {
        let buffer = source.buffer.clone();
        self.batch.rebind_source(device, source)?;
        if self
            .traced
            .as_ref()
            .is_some_and(|r| *r.snapshot_buffer() != buffer)
        {
            self.traced = None;
        }
        Ok(())
    }

    // A new input image invalidates both the old trace and the points derived from it.
    pub(super) fn expanded(&mut self) {
        self.batch.expanded();
        self.traced = None;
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
        let (receipt, changed) = self.record_points(encoder, &output.table, &output.surface)?;
        if changed || output.dirty {
            output.resolve(encoder, self.size);
        }
        Ok(receipt)
    }

    fn record_points(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        table: &CmMaterialTable,
        surface: &CmSurfacePass,
    ) -> Result<(Q12TraceReceipt, bool), CmGpuError> {
        let receipt = self
            .traced
            .as_ref()
            .ok_or(CmGpuError::MaterialUninitialized)?;
        table.check(receipt.registry())?;
        let changed = self.needs_points;
        if changed {
            surface.reconstruct(encoder);
            self.needs_points = false;
        }
        Ok((receipt.clone(), changed))
    }
}
