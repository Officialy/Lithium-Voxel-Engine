//! Reusable native-Int64 V2 query recording. Separate types keep wide
//! packets, uploads and results out of every V1 batch and image pass.

use super::batch::BatchSource;
use super::{CmGpuError, CmRayQ12, Q12Batch, Q12TraceReceipt, WideRayQ12, WideSnapshotGpu};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::ExportWindow;

impl WideSnapshotGpu {
    pub(super) fn source(&self) -> BatchSource {
        BatchSource {
            buffer: self.buffer.clone(),
            layout: self.layout.clone(),
            pipeline: self.pipeline.clone(),
            window: self.window(),
            registry: self.registry(),
            revision: self.revision(),
        }
    }
}

/// A recorded wide trace's exact upload association and active count.
///
/// Recording metadata, not a completion signal. Keeping a receipt
/// retains the snapshot buffer; registry plus revision alone is not identity.
#[derive(Clone, Debug)]
pub struct WideTraceReceipt(pub(super) Q12TraceReceipt);

impl WideTraceReceipt {
    /// Integer window that interprets this trace's local cells and packets.
    pub fn window(&self) -> ExportWindow {
        self.0.window()
    }

    /// Registry belonging to the retained immutable upload.
    pub fn registry(&self) -> RegistryKey {
        self.0.registry()
    }

    /// Revision belonging to the retained immutable upload.
    pub fn revision(&self) -> u64 {
        self.0.revision()
    }

    /// Number of active 48-byte records written by this trace.
    pub fn count(&self) -> usize {
        self.0.count()
    }

    /// Compare actual upload ownership, not only matching metadata.
    pub fn same_snapshot(&self, other: &Self) -> bool {
        self.0.same_snapshot(&other.0)
    }

    /// Whether this receipt refers to this exact caller-visible upload.
    pub fn belongs_to(&self, snapshot: &WideSnapshotGpu) -> bool {
        *self.0.snapshot_buffer() == snapshot.buffer
    }
}

/// Reusable input and hit buffers bound to one [`WideSnapshotGpu`] upload.
///
/// This has the [`Q12Batch`] storage, binding and submission-order contract:
/// two `48 * capacity` byte buffers, exact active binding ranges, recording
/// into a caller-owned encoder and no readback or completion wait. Submit
/// each recorded encoder before writing or reusing the batch again. The
/// pipeline is the upload's compiled V2 pipeline; no recording compiles one.
pub struct WideQ12Batch(Q12Batch);

impl WideQ12Batch {
    /// Reserve bounded reusable storage. Both counts must be nonzero, with
    /// `active_count <= capacity`; device byte and dispatch limits also apply.
    pub fn new(
        device: &wgpu::Device,
        snapshot: &WideSnapshotGpu,
        capacity: usize,
        active_count: usize,
    ) -> Result<Self, CmGpuError> {
        Q12Batch::with_source(device, snapshot.source(), capacity, active_count).map(Self)
    }

    /// Reserved records per buffer; each record consumes 48 bytes.
    pub fn capacity(&self) -> usize {
        self.0.capacity()
    }

    /// Exact currently bound record count.
    pub fn active_count(&self) -> usize {
        self.0.active_count()
    }

    /// GPU results for downstream reads or an explicit capture copy. Growth
    /// replaces this buffer, so downstream owners must rebind afterwards.
    pub fn hits_buffer(&self) -> &wgpu::Buffer {
        self.0.hits_buffer()
    }

    /// Change the exact binding range without replacing either buffer.
    /// Rejection leaves the previous state intact.
    pub fn set_count(&mut self, device: &wgpu::Device, count: usize) -> Result<(), CmGpuError> {
        self.0.set_count(device, count)
    }

    /// Explicitly grow both buffers. Growth invalidates uploaded packets
    /// and downstream bindings. Admission failure leaves everything usable.
    pub fn grow(&mut self, device: &wgpu::Device, capacity: usize) -> Result<(), CmGpuError> {
        self.0.grow(device, capacity)
    }

    /// Bind another wide upload without replacing query buffers. An
    /// unchanged window retains uploaded packets for geometry-only
    /// retracing. A changed window requires a fresh upload.
    pub fn rebind_snapshot(
        &mut self,
        device: &wgpu::Device,
        snapshot: &WideSnapshotGpu,
    ) -> Result<(), CmGpuError> {
        self.0.rebind_source(device, snapshot.source())
    }

    /// Upload exactly the active packets and record their trace. Packets
    /// reach the shader's own validation. A length mismatch is rejected
    /// before the queue or encoder changes. This method never waits.
    pub fn write_and_record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input: &[WideRayQ12],
    ) -> Result<WideTraceReceipt, CmGpuError> {
        let packets: &[CmRayQ12] = bytemuck::cast_slice(input);
        self.0
            .write_and_record(queue, encoder, packets)
            .map(WideTraceReceipt)
    }

    /// Trace the already uploaded active prefix, for example after a
    /// same-window geometry update. No upload occurs.
    pub fn record_uploaded(
        &self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<WideTraceReceipt, CmGpuError> {
        self.0.record_uploaded(encoder).map(WideTraceReceipt)
    }

    pub(super) fn inner(&self) -> &Q12Batch {
        &self.0
    }
}
