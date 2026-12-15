//! Isolated native-Int64 queries over a bounded V2 snapshot.

use super::{
    CmGpuError, CmHit, CmRayQ12, NATIVE_PRODUCT, Q12Traversal, dispatch, q12_module, snapshot,
};
use bytemuck::{Pod, Zeroable};
use lithium_core::cm_ray::ExactRay;
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{ExportWindow, SnapshotExport};

// Twins of CM_GPU_VERSION and CM_ROOT_LIMIT in cm_window_wide.wgsl.
pub(super) const WIDE_VERSION: u32 = 2;
pub(super) const ROOT_LIMIT: u32 = 24;

fn check_window(window: ExportWindow) -> Result<(), CmGpuError> {
    if window.regions().into_iter().any(|n| n > ROOT_LIMIT) {
        return Err(CmGpuError::WideWindow);
    }
    Ok(())
}

/// V2 storage twin of `CmRayQ12` in `cm_trace_q12.wgsl`. The memory layout
/// matches V1, but the wider numeric range requires a separate tracer.
/// Packets are local to a window. Reusing one at a different anchor
/// deliberately translates its ray by the difference in anchors.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct WideRayQ12(pub(crate) CmRayQ12);

const _: () = assert!(size_of::<WideRayQ12>() == 48);

impl WideRayQ12 {
    /// Encode an exact, contained segment on the 1/4096 cm lattice.
    /// Each axis can span up to 24 full roots, including the excluded endpoint.
    pub fn from_exact(window: ExportWindow, ray: &ExactRay, work: u32) -> Result<Self, CmGpuError> {
        check_window(window)?;
        CmRayQ12::encode(window, ray, work)
            .map(Self)
            .map_err(|_| CmGpuError::WideRay)
    }

    /// Check all fields and recover the identical CPU segment at this anchor.
    pub fn to_exact(self, window: ExportWindow) -> Result<ExactRay, CmGpuError> {
        check_window(window)?;
        self.0.decode(window).map_err(|_| CmGpuError::WideRay)
    }

    /// Window-local start cell. Fields are read-only so a packet can only
    /// be built through the checked encoder.
    pub fn cell(&self) -> [i32; 3] {
        self.0.cell
    }

    /// Start fractions in 1/4096 cm ticks.
    pub fn fraction_q12(&self) -> [u32; 3] {
        self.0.fraction_q12
    }

    /// Displacement in 1/4096 cm ticks.
    pub fn displacement_q12(&self) -> [i32; 3] {
        self.0.displacement_q12
    }

    /// Logical probe allowance.
    pub fn work(&self) -> u32 {
        self.0.work
    }

    /// Change only the logical probe allowance for a budget replay.
    pub fn with_work(mut self, work: u32) -> Self {
        self.0.work = work;
        self
    }
}

pub(super) fn source() -> String {
    q12_module(
        include_str!("../../shaders/cm_window_wide.wgsl"),
        NATIVE_PRODUCT,
    )
}

/// Immutable native-Int64 V2 upload with its compiled Q12 pipeline.
/// [`Self::trace`] is a synchronous validation query;
/// [`super::WideQ12Batch`] records reusable queries without readback.
/// This type cannot bind to V1 batches or image passes.
#[derive(Clone)]
pub struct WideSnapshotGpu {
    pub(super) buffer: wgpu::Buffer,
    pub(super) layout: wgpu::BindGroupLayout,
    pub(super) pipeline: wgpu::ComputePipeline,
    window: ExportWindow,
    registry: RegistryKey,
    revision: u64,
}

impl WideSnapshotGpu {
    /// Validate dimensions and device features before packing a V2 copy.
    /// `max_words` bounds the complete snapshot including the header.
    pub fn new(
        device: &wgpu::Device,
        export: &SnapshotExport,
        max_words: usize,
    ) -> Result<Self, CmGpuError> {
        check_window(export.window())?;
        if !device.features().contains(wgpu::Features::SHADER_INT64) {
            return Err(CmGpuError::Int64Required);
        }
        let words = snapshot::pack_words(export, max_words, WIDE_VERSION)?;
        Self::upload(device, export, &words)
    }

    // Raw words stay private for cross-version and damaged-header tests.
    pub(super) fn upload(
        device: &wgpu::Device,
        export: &SnapshotExport,
        words: &[u32],
    ) -> Result<Self, CmGpuError> {
        let buffer = dispatch::snapshot_buffer(device, words)?;
        let (layout, pipeline) = crate::shader::validated(device, "cm wide Q12", || {
            let layout = dispatch::query_layout(device);
            let pipeline_layout = dispatch::pipeline_layout(device, &layout);
            let pipeline =
                dispatch::q12_pipeline(device, &pipeline_layout, Q12Traversal::Root, source());
            (layout, pipeline)
        })?;
        Ok(Self {
            buffer,
            layout,
            pipeline,
            window: export.window(),
            registry: export.registry(),
            revision: export.revision(),
        })
    }

    /// Upload another export on the same device, sharing this upload's
    /// layout and compiled pipeline. Even identical contents get a distinct
    /// buffer. Rebind batches explicitly to use it.
    pub fn with_snapshot(
        &self,
        device: &wgpu::Device,
        export: &SnapshotExport,
        max_words: usize,
    ) -> Result<Self, CmGpuError> {
        check_window(export.window())?;
        let words = snapshot::pack_words(export, max_words, WIDE_VERSION)?;
        Ok(Self {
            buffer: dispatch::snapshot_buffer(device, &words)?,
            window: export.window(),
            registry: export.registry(),
            revision: export.revision(),
            ..self.clone()
        })
    }

    /// Window whose anchor defines local packet and hit coordinates.
    pub fn window(&self) -> ExportWindow {
        self.window
    }

    /// Registry for interpreting returned material IDs.
    pub fn registry(&self) -> RegistryKey {
        self.registry
    }

    /// Revision of the immutable tree that supplied the upload.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Bytes of the packed snapshot buffer, header included: the storage
    /// the upload occupies against the binding limit.
    pub fn size_bytes(&self) -> u64 {
        self.buffer.size()
    }

    /// Trace on the creating device and wait for the complete readback.
    /// The hit's numerator and denominator may exceed V1 surface limits.
    pub fn trace(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        input: &[WideRayQ12],
    ) -> Result<Vec<CmHit>, CmGpuError> {
        dispatch::query(
            device,
            queue,
            &self.buffer,
            &self.layout,
            input,
            &self.pipeline,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::Q12_TICKS_PER_CM;
    use super::*;
    use lithium_core::centimetres::{RegionKey, WORLD_LIMIT_CM, WorldVoxel};
    use lithium_core::cm_ray::RayOrigin;

    #[test]
    fn wide_limits_are_separate_from_v1() {
        let edge = WORLD_LIMIT_CM / 512;
        let key = RegionKey::new([-edge, edge - 1, 0]).unwrap();
        let grid = ExportWindow::new(key, [24, 1, 1]).unwrap();
        let too_wide = ExportWindow::new(key, [25, 1, 1]).unwrap();
        let tick = 1.0 / f64::from(Q12_TICKS_PER_CM);
        let origin =
            RayOrigin::new(WorldVoxel::new(grid.anchor_cm()).unwrap(), [0.0, tick, 0.5]).unwrap();
        let exact = |x| ExactRay::segment(origin, [x, -tick, 0.0]).unwrap();
        let ray = exact(12288.0);
        let packet = WideRayQ12::from_exact(grid, &ray, 7).unwrap();
        let decoded = packet.to_exact(grid).unwrap();
        assert_eq!(decoded.origin(), origin);
        assert_eq!(decoded.displacement_cm(), ray.displacement_cm());
        assert!(matches!(
            CmRayQ12::from_exact(grid, &ray, 7),
            Err(CmGpuError::Window)
        ));
        assert!(matches!(
            WideRayQ12::from_exact(too_wide, &ray, 7),
            Err(CmGpuError::WideWindow)
        ));
        assert!(matches!(
            packet.to_exact(too_wide),
            Err(CmGpuError::WideWindow)
        ));
        for x in [-tick, tick * 0.5, 12288.0 + tick] {
            assert!(matches!(
                WideRayQ12::from_exact(grid, &exact(x), 7),
                Err(CmGpuError::WideRay)
            ));
        }
    }
}
