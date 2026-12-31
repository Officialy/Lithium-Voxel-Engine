//! Registry-checked unlit output over native-Int64 V2 traces. A separate
//! owner keeps wide packets, uploads and results out of every V1 image type.

use super::super::wide_surface::WIDE_EXTENT_CM;
use super::super::{WideRayQ12, WideSnapshotGpu, WideTraceReceipt};
use super::*;

#[path = "wide_camera.rs"]
mod wide_camera;
pub use wide_camera::WideCameraUpload;

/// Resolve one matched wide hit and point with the table for its registry.
///
/// The flags, colours and malformed-pair rules match [`material_pixel`].
/// Cell and denominator bounds admit the 12,288 cm wide window.
pub fn wide_material_pixel(
    hit: CmHit,
    point: CmSurfacePoint,
    table: &CmMaterialTable,
) -> DiagnosticPixel {
    mapping::pixel_within(hit, point, table, WIDE_EXTENT_CM)
}

/// One independently submitted wide image with a private batch, surface
/// pass and material resolve, under the [`CmMaterialPass`] contract.
///
/// Full packet storage matches [`CmMaterialPass`]. Direct camera
/// images instead reserve 32 bytes plus 16 per ray for input. The device must
/// enable [`wgpu::Features::SHADER_INT64`]. Creation compiles the surface
/// and material pipelines with the wide extent. Direct images compile a
/// matching query pipeline once at creation. Submit each recorded encoder
/// before reusing this owner. Use separate owners for simultaneous views.
/// Treat the exposed buffers and textures as read-only outputs.
pub struct WideMaterialPass {
    trace: ImageTrace,
    output: CmMaterialOutput,
}

impl WideMaterialPass {
    /// Bind an explicit registry and allocate one slot per pixel.
    pub fn new(
        device: &wgpu::Device,
        snapshot: &WideSnapshotGpu,
        table: &CmMaterialTable,
        size: UVec2,
        max_pixels: usize,
    ) -> Result<Self, CmGpuError> {
        Self::create(device, snapshot, table, size, max_pixels, false)
    }

    /// Build an image whose traversal and point passes consume a shared
    /// origin and signed displacements directly. Use [`Self::write_direct`]
    /// followed by [`Self::record_uploaded`] on each camera change.
    pub fn new_direct(
        device: &wgpu::Device,
        snapshot: &WideSnapshotGpu,
        table: &CmMaterialTable,
        size: UVec2,
        max_pixels: usize,
    ) -> Result<Self, CmGpuError> {
        Self::create(device, snapshot, table, size, max_pixels, true)
    }

    fn create(
        device: &wgpu::Device,
        snapshot: &WideSnapshotGpu,
        table: &CmMaterialTable,
        size: UVec2,
        max_pixels: usize,
        direct: bool,
    ) -> Result<Self, CmGpuError> {
        if !device.features().contains(wgpu::Features::SHADER_INT64) {
            return Err(CmGpuError::Int64Required);
        }
        table.check(snapshot.registry())?;
        let count = admit(&device.limits(), size, max_pixels)?;
        let batch = if direct {
            Q12Batch::direct(device, snapshot.source(), count)?
        } else {
            Q12Batch::with_source(device, snapshot.source(), count, count)?
        };
        let trace = ImageTrace::from_batch(batch, size, max_pixels);
        let output =
            CmMaterialOutput::with_extent(device, &trace.batch, table, size, Some(WIDE_EXTENT_CM))?;
        Ok(Self { trace, output })
    }

    /// Stage all bindings and targets before swapping. Shrinking retains
    /// storage. A different shape needs a fresh image of rays.
    pub fn resize(&mut self, device: &wgpu::Device, size: UVec2) -> Result<(), CmGpuError> {
        self.trace.resize(device, size, |batch| {
            self.output.resize(device, batch, size)
        })
    }

    /// Select a wide upload and compatible table together. Only an
    /// unchanged integer window retains uploaded packets.
    pub fn rebind_snapshot(
        &mut self,
        device: &wgpu::Device,
        snapshot: &WideSnapshotGpu,
        table: &CmMaterialTable,
    ) -> Result<(), CmGpuError> {
        table.check(snapshot.registry())?;
        let replacement = self.output.stage_table(device, &self.trace.batch, table)?;
        self.trace.rebind_source(device, snapshot.source())?;
        self.output.install_table(table, replacement);
        Ok(())
    }

    /// Change appearance in the current registry without tracing.
    pub fn update_table(
        &mut self,
        device: &wgpu::Device,
        table: &CmMaterialTable,
    ) -> Result<(), CmGpuError> {
        table.check(self.trace.batch.registry())?;
        self.output.update_table(device, &self.trace.batch, table)
    }

    /// Stage a complete direct camera input. The first 32 bytes of the
    /// template provide the shared origin and work allowance. Displacement
    /// lanes are signed Q12 ticks, with an unused fourth lane. As with
    /// full inputs, traversal checks the segment bounds. Submit before
    /// writing again. A rejected write preserves the previous image.
    pub fn write_direct(
        &mut self,
        queue: &wgpu::Queue,
        template: WideRayQ12,
        deltas: &[[i32; 4]],
    ) -> Result<(), CmGpuError> {
        self.trace.batch.write_direct(queue, template, deltas)?;
        self.trace.input_changed();
        Ok(())
    }

    /// Upload exactly one image and record trace, point and material passes
    /// in order. Reject a wrong count before any queue or encoder writes.
    pub fn write_and_record(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        rays: &[WideRayQ12],
    ) -> Result<WideTraceReceipt, CmGpuError> {
        self.write_and_trace(queue, encoder, rays)?;
        self.record_materials(encoder)
    }

    /// Stage an exact image and record only its trace, so a caller can
    /// insert a timestamp before surface reconstruction. Call
    /// [`Self::record_materials`] on the same encoder before consuming
    /// points or textures. The normal combined path is [`Self::write_and_record`].
    pub fn write_and_trace(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        rays: &[WideRayQ12],
    ) -> Result<(), CmGpuError> {
        self.trace
            .upload(queue, encoder, bytemuck::cast_slice(rays))?;
        Ok(())
    }

    /// Retrace the retained packets after a same-window geometry edit.
    pub fn record_uploaded(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<WideTraceReceipt, CmGpuError> {
        self.trace_uploaded(encoder)?;
        self.record_materials(encoder)
    }

    /// Trace the current direct or full input without reconstructing points.
    /// After [`WideCameraUpload::write_and_expand`], use the same encoder
    /// for this call and [`Self::record_materials`], in that order.
    pub fn trace_uploaded(&mut self, encoder: &mut wgpu::CommandEncoder) -> Result<(), CmGpuError> {
        self.trace.retrace(encoder)?;
        Ok(())
    }

    /// Record a verification copy of the active Q12 rays in submission order.
    /// The destination needs COPY_DST and space for 48 bytes per active pixel.
    /// The writable ray buffer stays private to the image.
    pub fn copy_camera_packets(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        destination: &wgpu::Buffer,
    ) -> Result<(), CmGpuError> {
        if self.trace.batch.is_direct() {
            return Err(CmGpuError::CameraFormat);
        }
        self.trace.batch.copy_packets(encoder, destination)
    }

    /// Record an explicit capture of the 32-byte prefix and active
    /// displacements. Reject ordinary packet images before recording.
    pub fn copy_direct_input(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        destination: &wgpu::Buffer,
    ) -> Result<(), CmGpuError> {
        if !self.trace.batch.is_direct() {
            return Err(CmGpuError::CameraFormat);
        }
        self.trace.batch.copy_packets(encoder, destination)
    }

    /// Actual reserved input buffer size, including inactive slots.
    pub fn input_capacity_bytes(&self) -> u64 {
        self.trace.batch.rays_buffer().size()
    }

    /// Reuse the current hit and point buffers. Only a changed table records
    /// work. The returned receipt identifies the original geometry trace.
    pub fn record_materials(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<WideTraceReceipt, CmGpuError> {
        self.trace
            .record_materials(encoder, &mut self.output)
            .map(WideTraceReceipt)
    }

    /// Current output dimensions.
    pub fn size(&self) -> UVec2 {
        self.trace.size
    }

    /// Reserved packet, hit and surface slots, including any inactive tail.
    pub fn capacity(&self) -> usize {
        self.trace.batch.capacity()
    }

    /// Exact hits for ordered inspection of the active prefix, or for a
    /// [`super::super::CmDiagnostic`] image of the same trace.
    pub fn hits_buffer(&self) -> &wgpu::Buffer {
        self.trace.batch.hits_buffer()
    }

    /// Reconstructed window-local points for the same active prefix.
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

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::cm_store::RegistryKey;

    const Q: u32 = Q12_TICKS_PER_CM;

    fn table() -> CmMaterialTable {
        let mut colors = [[0; 4]; 256];
        colors[7] = [10, 20, 30, 40];
        CmMaterialTable::new(RegistryKey([3; 32]), colors)
    }

    // A hit on the minimum X face of the last cell of the wide window.
    fn edge_pair() -> (CmHit, CmSurfacePoint) {
        let cell = [WIDE_EXTENT_CM as i32 - 1, 0, 6000];
        let hit = CmHit {
            status: CmStatus::Hit as u32,
            material: 7,
            t_num: 1,
            t_den: WIDE_EXTENT_CM * Q,
            cell,
            probes: 3,
            normal: [-1, 0, 0],
            pad: 0,
        };
        let point = CmSurfacePoint {
            position_q12: [cell[0] * Q as i32, 100, cell[2] * Q as i32 + 4095],
            status: hit.status,
            normal: hit.normal,
            material: 7,
        };
        (hit, point)
    }

    #[test]
    fn wide_pixels_admit_the_full_window_and_v1_refuses_them() {
        let (hit, point) = edge_pair();
        let pixel = wide_material_pixel(hit, point, &table());
        assert_eq!(pixel.rgba, [10, 20, 30, 40]);
        assert_eq!(pixel.status_flags, 1 | (1 << DIAGNOSTIC_FACE_SHIFT));
        let v1 = material_pixel(hit, point, &table());
        assert_eq!(v1.status_flags, 1 | DIAGNOSTIC_MALFORMED);
        assert_eq!(v1.rgba, [0; 4]);
    }

    #[test]
    fn wide_pixels_still_reject_records_outside_the_window() {
        let (hit, point) = edge_pair();
        let malformed = |hit, point| {
            let pixel = wide_material_pixel(hit, point, &table());
            pixel.status_flags & DIAGNOSTIC_MALFORMED != 0 && pixel.rgba == [0; 4]
        };
        let mut cell = hit.cell;
        cell[0] += 1;
        let mut position = point.position_q12;
        position[0] += Q as i32;
        let beyond = CmHit { cell, ..hit };
        assert!(malformed(
            beyond,
            CmSurfacePoint {
                position_q12: position,
                ..point
            }
        ));
        let long = CmHit {
            t_den: WIDE_EXTENT_CM * Q + 1,
            ..hit
        };
        assert!(malformed(long, point));
        let off_face = CmSurfacePoint {
            position_q12: [point.position_q12[0] + 1, 100, point.position_q12[2]],
            ..point
        };
        assert!(malformed(hit, off_face));
    }
}
