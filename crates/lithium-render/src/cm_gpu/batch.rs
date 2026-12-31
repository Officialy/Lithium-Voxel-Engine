use super::{CmGpuError, CmRayQ12, SnapshotGpu};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::ExportWindow;
use std::num::NonZeroU64;

/// A recorded trace's exact immutable upload association and active count.
///
/// This is recording metadata, not a completion signal. Pair it with the
/// caller's submission index for an explicit capture. Keeping a receipt
/// retains the snapshot buffer; registry plus revision alone is not identity.
#[derive(Clone, Debug)]
pub struct Q12TraceReceipt {
    snapshot: wgpu::Buffer,
    window: ExportWindow,
    registry: RegistryKey,
    revision: u64,
    count: usize,
}

impl Q12TraceReceipt {
    /// Integer window that interprets this trace's local cells and packets.
    pub fn window(&self) -> ExportWindow {
        self.window
    }

    /// Registry belonging to the retained immutable upload.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    /// Revision belonging to the retained immutable upload.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Number of active 48-byte records written by this trace.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Compare actual upload ownership, including independently uploaded
    /// snapshots with identical registry, revision, and window metadata.
    pub fn same_snapshot(&self, other: &Self) -> bool {
        self.snapshot == other.snapshot
    }

    /// Whether this receipt refers to this exact caller-visible upload.
    pub fn belongs_to(&self, snapshot: &SnapshotGpu) -> bool {
        self.snapshot == snapshot.buffer
    }

    pub(super) fn snapshot_buffer(&self) -> &wgpu::Buffer {
        &self.snapshot
    }
}

/// One immutable upload's query bindings, as consumed by a batch. Each
/// public snapshot type supplies its own; batches never mix formats.
#[derive(Clone)]
pub(super) struct BatchSource {
    pub buffer: wgpu::Buffer,
    pub layout: wgpu::BindGroupLayout,
    pub pipeline: wgpu::ComputePipeline,
    pub window: ExportWindow,
    pub registry: RegistryKey,
    pub revision: u64,
}

impl SnapshotGpu {
    pub(super) fn source(&self) -> BatchSource {
        BatchSource {
            buffer: self.buffer.clone(),
            layout: self.layout.clone(),
            pipeline: self.trace_q12.clone(),
            window: self.window(),
            registry: self.registry(),
            revision: self.revision(),
        }
    }
}

/// Reusable input/hit buffers bound to one exact immutable snapshot upload.
///
/// Creation and explicit growth allocate two `48 * capacity` byte buffers.
/// Changing the active count only rebinds exact active byte ranges, so the
/// unchanged Q12 shader's `arrayLength` excludes stale capacity-tail records.
/// Recording has no application-owned allocation, readback, or completion
/// wait. The queue may allocate internal upload staging storage.
///
/// # Submission ordering
///
/// Upload and record at most once per batch, then **submit that encoder
/// before updating or reusing the batch**. `Queue::write_buffer` uploads run
/// before the next submission, not at the position where a pass was recorded.
/// Two different views in one submission therefore need distinct batches.
/// This caller-owned-encoder API does not enforce or infer submission order.
/// GPU completion need not be awaited before the next correctly ordered use.
pub struct Q12Batch {
    input: Input,
    snapshot: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::ComputePipeline,
    rays: wgpu::Buffer,
    hits: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    window: ExportWindow,
    registry: RegistryKey,
    revision: u64,
    capacity: usize,
    active_count: usize,
    uploaded_count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    Packets,
    Direct,
}

// The direct camera prefix is the first two 16-byte lanes of a packet.
// check_batch has already admitted the larger 48-byte hit range.
const HEADER: u64 = 32;

impl Input {
    fn bytes(self, count: usize) -> u64 {
        match self {
            Self::Packets => count as u64 * 48,
            Self::Direct => HEADER + count as u64 * 16,
        }
    }
}

#[test]
fn direct_camera_range_covers_only_active_deltas() {
    assert!(check_batch(&wgpu::Limits::default(), 1, 0).is_err());
    assert_eq!(Input::Direct.bytes(1), 48);
    assert_eq!(Input::Direct.bytes(321 * 181), 929_648);
    assert_eq!(Input::Direct.bytes(2560 * 1440), 58_982_432);
    assert_eq!(Input::Packets.bytes(2560 * 1440), 176_947_200);
}

impl Q12Batch {
    /// Reserve bounded reusable storage. Both counts must be nonzero, with
    /// `active_count <= capacity`; device byte and dispatch limits also apply.
    /// No adapter is created and no GPU work is submitted here.
    pub fn new(
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
        capacity: usize,
        active_count: usize,
    ) -> Result<Self, CmGpuError> {
        Self::with_source(device, snapshot.source(), capacity, active_count)
    }

    pub(super) fn with_source(
        device: &wgpu::Device,
        source: BatchSource,
        capacity: usize,
        active_count: usize,
    ) -> Result<Self, CmGpuError> {
        Self::allocate(device, source, capacity, active_count, Input::Packets)
    }

    pub(super) fn direct(
        device: &wgpu::Device,
        mut source: BatchSource,
        count: usize,
    ) -> Result<Self, CmGpuError> {
        let layout = super::dispatch::pipeline_layout(device, &source.layout);
        source.pipeline = crate::shader::validated(device, "cm direct Q12", || {
            super::dispatch::q12_pipeline(
                device,
                &layout,
                super::Q12Traversal::Root,
                super::wide::direct_source(),
            )
        })?;
        Self::allocate(device, source, count, count, Input::Direct)
    }

    fn allocate(
        device: &wgpu::Device,
        source: BatchSource,
        capacity: usize,
        active_count: usize,
        input: Input,
    ) -> Result<Self, CmGpuError> {
        let bytes = check_batch(&device.limits(), capacity, active_count)?;
        let (rays, hits) = buffers(device, input.bytes(capacity), bytes);
        let bindings = bind(
            device,
            &source.layout,
            &source.buffer,
            &rays,
            &hits,
            active_count,
            input,
        );
        Ok(Self {
            input,
            snapshot: source.buffer,
            layout: source.layout,
            pipeline: source.pipeline,
            rays,
            hits,
            bindings,
            window: source.window,
            registry: source.registry,
            revision: source.revision,
            capacity,
            active_count,
            uploaded_count: 0,
        })
    }

    pub(super) fn is_direct(&self) -> bool {
        self.input == Input::Direct
    }

    pub(super) fn input_bytes(&self) -> u64 {
        self.input.bytes(self.active_count)
    }

    pub(super) fn write_direct(
        &mut self,
        queue: &wgpu::Queue,
        template: super::WideRayQ12,
        deltas: &[[i32; 4]],
    ) -> Result<(), CmGpuError> {
        if !self.is_direct() {
            return Err(CmGpuError::CameraFormat);
        }
        if deltas.len() != self.active_count {
            return Err(CmGpuError::BatchCount);
        }
        queue.write_buffer(
            &self.rays,
            0,
            &bytemuck::bytes_of(&template)[..HEADER as usize],
        );
        queue.write_buffer(&self.rays, HEADER, bytemuck::cast_slice(deltas));
        self.uploaded_count = self.active_count;
        Ok(())
    }

    /// Reserved query count, including the inactive tail.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Exact currently bound record count, independent of reserved capacity.
    pub fn active_count(&self) -> usize {
        self.active_count
    }

    /// GPU results for downstream storage reads or an explicit capture copy.
    /// A recorded trace writes the active prefix in queue order; before that
    /// it can contain unwritten or earlier-snapshot results. Growth replaces
    /// this buffer, so downstream owners must explicitly rebind afterwards.
    pub fn hits_buffer(&self) -> &wgpu::Buffer {
        &self.hits
    }

    // Keep the writable packet buffer inside the trace/point recording API.
    pub(super) fn rays_buffer(&self) -> &wgpu::Buffer {
        &self.rays
    }

    // The compact upload has recorded a dispatch covering exactly this binding.
    pub(super) fn expanded(&mut self) {
        self.uploaded_count = self.active_count;
    }

    pub(super) fn copy_packets(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        destination: &wgpu::Buffer,
    ) -> Result<(), CmGpuError> {
        if self.uploaded_count < self.active_count {
            return Err(CmGpuError::BatchUninitialized);
        }
        let bytes = self.input_bytes();
        if destination.size() < bytes || !destination.usage().contains(wgpu::BufferUsages::COPY_DST)
        {
            return Err(CmGpuError::Readback(
                "invalid camera packet destination".into(),
            ));
        }
        encoder.copy_buffer_to_buffer(&self.rays, 0, destination, 0, bytes);
        Ok(())
    }

    // The two traversals produce identical records, so a rebind test must
    // inspect the selected pipeline independently of its output.
    #[cfg(test)]
    pub(super) fn pipeline_and_bindings(&self) -> (&wgpu::ComputePipeline, &wgpu::BindGroup) {
        (&self.pipeline, &self.bindings)
    }

    // Check a prospective material binding even before the first trace.
    pub(super) fn registry(&self) -> RegistryKey {
        self.registry
    }

    // Stage an image resize without mutating a live frame. A change of
    // dimensions invalidates even an equal-length packet sequence. This
    // temporary alias stays private until the owner swaps all three passes.
    pub(super) fn resized_image(
        &self,
        device: &wgpu::Device,
        count: usize,
    ) -> Result<Self, CmGpuError> {
        let capacity = self.capacity.max(count);
        let bytes = check_batch(&device.limits(), capacity, count)?;
        let (rays, hits) = if capacity > self.capacity {
            buffers(device, self.input.bytes(capacity), bytes)
        } else {
            (self.rays.clone(), self.hits.clone())
        };
        Ok(Self {
            input: self.input,
            snapshot: self.snapshot.clone(),
            layout: self.layout.clone(),
            pipeline: self.pipeline.clone(),
            bindings: bind(
                device,
                &self.layout,
                &self.snapshot,
                &rays,
                &hits,
                count,
                self.input,
            ),
            rays,
            hits,
            window: self.window,
            registry: self.registry,
            revision: self.revision,
            capacity,
            active_count: count,
            uploaded_count: 0,
        })
    }

    /// Change the exact binding range without replacing either buffer.
    /// The same count is a no-op; rejection leaves the previous state intact.
    /// A smaller range can reuse the prefix of the last uploaded packets.
    pub fn set_count(&mut self, device: &wgpu::Device, count: usize) -> Result<(), CmGpuError> {
        check_batch(&device.limits(), self.capacity, count)?;
        if count != self.active_count {
            self.bindings = bind(
                device,
                &self.layout,
                &self.snapshot,
                &self.rays,
                &self.hits,
                count,
                self.input,
            );
            self.active_count = count;
        }
        Ok(())
    }

    /// Explicitly grow both buffers, retaining the active count. Nonzero
    /// requests at or below current capacity are no-ops. Growth invalidates
    /// uploaded packets and downstream hit bindings; it does not copy data.
    /// Admission failure leaves all existing resources and packets usable.
    pub fn grow(&mut self, device: &wgpu::Device, capacity: usize) -> Result<(), CmGpuError> {
        if capacity == 0 {
            return Err(CmGpuError::BatchCount);
        }
        if capacity <= self.capacity {
            return Ok(());
        }
        let bytes = check_batch(&device.limits(), capacity, self.active_count)?;
        let (rays, hits) = buffers(device, self.input.bytes(capacity), bytes);
        let bindings = bind(
            device,
            &self.layout,
            &self.snapshot,
            &rays,
            &hits,
            self.active_count,
            self.input,
        );
        self.rays = rays;
        self.hits = hits;
        self.bindings = bindings;
        self.capacity = capacity;
        self.uploaded_count = 0;
        Ok(())
    }

    /// Bind a new immutable upload or Q12 pipeline without replacing query
    /// buffers. An unchanged window retains packets. A changed window requires
    /// a fresh upload because its integer anchor interprets those packets.
    /// Already submitted commands and receipts retain their old association.
    pub fn rebind_snapshot(
        &mut self,
        device: &wgpu::Device,
        snapshot: &SnapshotGpu,
    ) -> Result<(), CmGpuError> {
        self.rebind_source(device, snapshot.source())
    }

    pub(super) fn rebind_source(
        &mut self,
        device: &wgpu::Device,
        mut source: BatchSource,
    ) -> Result<(), CmGpuError> {
        check_batch(&device.limits(), self.capacity, self.active_count)?;
        // V2 uploads carry the generic packet pipeline. A direct image
        // keeps its own compatible layout and specialization across edits.
        if self.is_direct() {
            source.layout = self.layout.clone();
            source.pipeline = self.pipeline.clone();
        }
        if self.snapshot == source.buffer {
            // A traversal specialization shares the exact immutable buffer.
            if self.pipeline != source.pipeline {
                self.pipeline = source.pipeline;
            }
            return Ok(());
        }
        let bindings = bind(
            device,
            &source.layout,
            &source.buffer,
            &self.rays,
            &self.hits,
            self.active_count,
            self.input,
        );
        if self.window != source.window {
            self.uploaded_count = 0;
        }
        self.snapshot = source.buffer;
        self.layout = source.layout;
        self.pipeline = source.pipeline;
        self.window = source.window;
        self.registry = source.registry;
        self.revision = source.revision;
        self.bindings = bindings;
        Ok(())
    }

    /// Upload exactly the active packets and record their trace. Raw packets
    /// intentionally reach the shader's validation and status handling.
    /// Length rejection happens before either the upload or encoder changes.
    /// Submit this encoder before writing/reusing this batch again; see the
    /// type-level submission-order contract. This method never waits.
    pub fn write_and_record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input: &[CmRayQ12],
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        if self.is_direct() {
            return Err(CmGpuError::CameraFormat);
        }
        if input.len() != self.active_count {
            return Err(CmGpuError::BatchCount);
        }
        queue.write_buffer(&self.rays, 0, bytemuck::cast_slice(input));
        self.uploaded_count = input.len();
        self.record_uploaded(encoder)
    }

    /// Trace the already uploaded active prefix, for example after rebinding
    /// a geometry-only update with the same integer window. No upload occurs.
    /// Skip both tracing and conversion when the caller's inputs are unchanged;
    /// the previous diagnostic textures can remain available on the GPU.
    pub fn record_uploaded(
        &self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Q12TraceReceipt, CmGpuError> {
        if self.uploaded_count < self.active_count {
            return Err(CmGpuError::BatchUninitialized);
        }
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("cm reusable Q12 trace"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bindings, &[]);
            pass.dispatch_workgroups(self.active_count.div_ceil(64) as u32, 1, 1);
        }
        Ok(Q12TraceReceipt {
            snapshot: self.snapshot.clone(),
            window: self.window,
            registry: self.registry,
            revision: self.revision,
            count: self.active_count,
        })
    }
}

pub(super) fn check_batch(
    limits: &wgpu::Limits,
    capacity: usize,
    active_count: usize,
) -> Result<u64, CmGpuError> {
    if active_count == 0 || active_count > capacity {
        return Err(CmGpuError::BatchCount);
    }
    u32::try_from(capacity).map_err(|_| CmGpuError::Overflow)?;
    let bytes = capacity.checked_mul(48).ok_or(CmGpuError::Overflow)?;
    let bytes = u64::try_from(bytes).map_err(|_| CmGpuError::Overflow)?;
    if bytes > limits.max_buffer_size || bytes > limits.max_storage_buffer_binding_size {
        return Err(CmGpuError::DeviceLimit("storage buffer bytes"));
    }
    if active_count.div_ceil(64) > limits.max_compute_workgroups_per_dimension as usize
        || limits.max_compute_workgroup_size_x < 64
        || limits.max_compute_invocations_per_workgroup < 64
    {
        return Err(CmGpuError::DeviceLimit("compute workgroup count or size"));
    }
    Ok(bytes)
}

fn buffers(device: &wgpu::Device, ray_bytes: u64, hit_bytes: u64) -> (wgpu::Buffer, wgpu::Buffer) {
    let create = |label, bytes, usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes,
            usage,
            mapped_at_creation: false,
        })
    };
    (
        create(
            "cm reusable Q12 input",
            ray_bytes,
            wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
        ),
        create(
            "cm reusable Q12 hits",
            hit_bytes,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        ),
    )
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    snapshot: &wgpu::Buffer,
    rays: &wgpu::Buffer,
    hits: &wgpu::Buffer,
    count: usize,
    input: Input,
) -> wgpu::BindGroup {
    // Every caller has checked nonzero count and the capacity byte product.
    let record_binding = |buffer, bytes| {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: NonZeroU64::new(bytes),
        })
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("cm exact active Q12 range"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: snapshot.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: record_binding(rays, input.bytes(count)),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: record_binding(hits, count as u64 * 48),
            },
        ],
    })
}
