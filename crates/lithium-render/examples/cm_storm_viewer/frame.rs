//! Accepted camera/snapshot authority and immediate submission for one storm image.

#[path = "../support/cm_color_present.rs"]
mod color_present;

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;

use crate::cm_preview::Result;
use crate::scene;
use crate::state::{PIXELS, SEGMENT_TESTS, View, Work, WorkCounts, count};
use bytemuck::Zeroable;
use color_present::ColorPresenter;
use lithium_core::cm_tree::TreeSnapshot;
use lithium_render::cm_gpu::{CmGpuError, CmMaterialTable, CmRayQ12, Q12TraceReceipt, SnapshotGpu};
use lithium_render::cm_lightning::storm::{StormAdmission, StormTransportConfig};
use lithium_render::cm_lightning::{
    CmLightningPass, LightningEnergy, LightningError, PreparedLightning,
};
use std::sync::Arc;
use wgpu::{Device, Queue, TextureFormat, TextureView};

/// Admission errors retain the last submitted image. A recording failure stops
/// the host because cached pass metadata may already describe an unsubmitted trace.
#[derive(Debug, thiserror::Error)]
pub(super) enum SubmitError {
    #[error("rejected storm view: {0}")]
    Rejected(Box<dyn std::error::Error>),
    #[error(transparent)]
    Recording(#[from] LightningError),
}

struct Replacement {
    snapshot: Option<TreeSnapshot>,
    upload: Option<SnapshotGpu>,
    pass: CmLightningPass,
    presenter: ColorPresenter,
}

/// The window and captures consume this same retained composite. Every upload is
/// submitted before this owner can be reused; ordinary frames never read back.
pub(super) struct VisualFrame {
    prepared: Arc<PreparedLightning>,
    transport: Option<StormTransportConfig>,
    snapshot: TreeSnapshot,
    upload: SnapshotGpu,
    table: CmMaterialTable,
    pass: CmLightningPass,
    presenter: ColorPresenter,
    format: TextureFormat,
    current: View,
    // Two admitted buffers preserve capture rays when a proposal is rejected.
    // They swap only after a successful trace submission.
    rays: Vec<CmRayQ12>,
    staging: Vec<CmRayQ12>,
    energy: Vec<LightningEnergy>,
    receipt: Option<Q12TraceReceipt>,
    counts: WorkCounts,
}

impl VisualFrame {
    /// Prepare one view. The first `submit` traces before any image is exposed.
    /// Packet storage reserves 2×48×76,800 bytes once, independently of resize.
    #[cfg(test)]
    pub fn new(
        device: &Device,
        format: TextureFormat,
        prepared: Arc<PreparedLightning>,
        snapshot: TreeSnapshot,
        table: CmMaterialTable,
        initial: View,
    ) -> Result<Self> {
        Self::new_with_transport(device, format, prepared, snapshot, table, initial, None)
    }

    /// Opt-in fixed cloud and shadowed-surface resources follow every replacement.
    // The single construction boundary binds the accepted view and both resource owners.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_transport(
        device: &Device,
        format: TextureFormat,
        prepared: Arc<PreparedLightning>,
        snapshot: TreeSnapshot,
        table: CmMaterialTable,
        initial: View,
        transport: Option<StormTransportConfig>,
    ) -> Result<Self> {
        admit_view(&prepared, initial, &device.limits())?;
        check_registry(&table, &snapshot)?;
        let mut rays = Vec::new();
        rays.try_reserve_exact(PIXELS)?;
        initial.pose.fill(
            initial.window,
            initial.size,
            initial.range_cm,
            initial.work,
            &mut rays,
        )?;
        let mut staging = Vec::new();
        staging.try_reserve_exact(PIXELS)?;
        let mut energy = Vec::new();
        energy.try_reserve_exact(prepared.edge_count())?;
        energy.resize(prepared.edge_count(), LightningEnergy::zeroed());
        let packed = scene::pack(&snapshot, initial.window)?;
        let upload = SnapshotGpu::new(device, &packed)?;
        let pass = make_pass(device, &upload, &table, initial.size, &prepared, transport)?;
        let presenter = ColorPresenter::new(device, format, pass.color_view())?;
        Ok(Self {
            prepared,
            transport,
            snapshot,
            upload,
            table,
            pass,
            presenter,
            format,
            current: initial,
            rays,
            staging,
            energy,
            receipt: None,
            counts: WorkCounts::default(),
        })
    }

    /// Validated initial view, then the last successfully submitted proposal.
    pub fn current(&self) -> View {
        self.current
    }

    /// Immutable CPU geometry paired with the accepted GPU owner.
    pub fn snapshot(&self) -> &TreeSnapshot {
        &self.snapshot
    }

    /// Recording totals; explicit capture submissions are counted separately by callers.
    pub fn counts(&self) -> WorkCounts {
        self.counts
    }

    /// Whether a complete image has been submitted and may be presented or captured.
    pub fn ready(&self) -> bool {
        self.receipt.is_some()
    }

    /// Recreate only presentation when a replacement surface changes format.
    pub fn change_format(&mut self, device: &Device, format: TextureFormat) -> Result<()> {
        if format != self.format {
            let presenter = ColorPresenter::new(device, format, self.pass.color_view())?;
            self.presenter = presenter;
            self.format = format;
        }
        Ok(())
    }

    /// Stage a complete proposal, record all due work, submit immediately, then
    /// publish the accepted authority. `None` renders the same image headlessly.
    /// A rejected proposal presents the previous image when a target is supplied.
    pub fn submit(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: Option<&TextureView>,
        next: View,
        candidate_snapshot: Option<TreeSnapshot>,
        exposure: &[LightningEnergy],
    ) -> std::result::Result<Work, SubmitError> {
        let due = next.due(
            self.current,
            candidate_snapshot.is_some(),
            self.ready(),
            exposure != self.energy,
        );
        let mut replacement = match self.stage(device, next, candidate_snapshot, exposure, due) {
            Ok(replacement) => replacement,
            Err(error) => {
                self.counts.rejections = self.counts.rejections.saturating_add(1);
                if let Some(target) = target {
                    self.present_only(device, queue, target);
                }
                return Err(SubmitError::Rejected(error));
            }
        };
        if due == Work::Present && target.is_none() {
            return Ok(due);
        }

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cm storm frame"),
        });
        let pass = replacement
            .as_mut()
            .map_or(&mut self.pass, |replacement| &mut replacement.pass);
        let receipt = match due {
            Work::Replace | Work::Trace => {
                Some(pass.write_and_record(queue, &mut encoder, &self.staging, exposure)?)
            }
            Work::Exposure => {
                pass.record_exposure(queue, &mut encoder, exposure)?;
                None
            }
            Work::Present => None,
        };
        if let Some(target) = target {
            let presenter = replacement
                .as_ref()
                .map_or(&self.presenter, |replacement| &replacement.presenter);
            presenter.record(&mut encoder, target);
        }
        queue.submit([encoder.finish()]);

        if let Some(replacement) = replacement {
            if let Some(snapshot) = replacement.snapshot {
                self.snapshot = snapshot;
            }
            if let Some(upload) = replacement.upload {
                self.upload = upload;
            }
            self.pass = replacement.pass;
            self.presenter = replacement.presenter;
        }
        if let Some(receipt) = receipt {
            self.receipt = Some(receipt);
            std::mem::swap(&mut self.rays, &mut self.staging);
        }
        self.current = next;
        self.energy.copy_from_slice(exposure);
        self.counts.submitted(due, target.is_some());
        Ok(due)
    }

    fn stage(
        &mut self,
        device: &Device,
        next: View,
        snapshot: Option<TreeSnapshot>,
        exposure: &[LightningEnergy],
        due: Work,
    ) -> Result<Option<Replacement>> {
        check_exposure(exposure, self.energy.len())?;
        admit_view(&self.prepared, next, &device.limits())?;
        if let Some(snapshot) = &snapshot {
            check_registry(&self.table, snapshot)?;
        }
        if matches!(due, Work::Replace | Work::Trace) {
            next.pose.fill(
                next.window,
                next.size,
                next.range_cm,
                next.work,
                &mut self.staging,
            )?;
        }
        if due != Work::Replace {
            return Ok(None);
        }
        let upload = snapshot
            .as_ref()
            .map(|snapshot| {
                let packed = scene::pack(snapshot, next.window)?;
                Ok::<_, Box<dyn std::error::Error>>(self.upload.with_snapshot(device, &packed)?)
            })
            .transpose()?;
        let pass = make_pass(
            device,
            upload.as_ref().unwrap_or(&self.upload),
            &self.table,
            next.size,
            &self.prepared,
            self.transport,
        )?;
        let presenter = self.presenter.with_image(device, pass.color_view())?;
        Ok(Some(Replacement {
            snapshot,
            upload,
            pass,
            presenter,
        }))
    }

    /// Present retained bytes without changing camera, scene, or pulse exposure.
    pub fn present_only(&mut self, device: &Device, queue: &Queue, target: &TextureView) {
        if !self.ready() {
            return;
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        self.presenter.record(&mut encoder, target);
        queue.submit([encoder.finish()]);
        self.counts.submitted(Work::Present, true);
    }

    /// Declared bounded transport work and retained storage, when enabled.
    pub fn transport_admission(&self) -> Option<StormAdmission> {
        self.pass.transport_admission()
    }

    /// Per-pixel secondary-ray uncertainty; offline captures may read it explicitly.
    pub fn transport_status_buffer(&self) -> Option<&wgpu::Buffer> {
        self.pass.transport_status_buffer()
    }

    /// Last submitted trace identity; this is not a GPU completion signal.
    pub fn receipt(&self) -> Option<&Q12TraceReceipt> {
        self.receipt.as_ref()
    }

    /// Accepted CPU packets paired with the last submitted hit/point buffers.
    pub fn rays(&self) -> &[CmRayQ12] {
        &self.rays
    }

    /// Composite capture source, valid after `ready` in queue submission order.
    pub fn color_texture(&self) -> &wgpu::Texture {
        self.pass.color_texture()
    }

    /// Unmodified underlying material pixels for explicit composite validation.
    pub fn material_texture(&self) -> &wgpu::Texture {
        self.pass.material_texture()
    }

    /// Exact geometry classification; lightning leaves these words unchanged.
    pub fn status_texture(&self) -> &wgpu::Texture {
        self.pass.status_texture()
    }

    /// Exact hits paired with `rays`, read only after the owner's submission.
    pub fn hits_buffer(&self) -> &wgpu::Buffer {
        self.pass.hits_buffer()
    }

    /// Window-local surface points paired with the accepted hits and camera packets.
    pub fn points_buffer(&self) -> &wgpu::Buffer {
        self.pass.points_buffer()
    }
}

fn admit_view(prepared: &PreparedLightning, view: View, limits: &wgpu::Limits) -> Result<()> {
    let pixels = count(view.size, limits)?;
    if view.window != prepared.window() {
        return Err(LightningError::Binding.into());
    }
    if (pixels as u64).saturating_mul(prepared.segments().len() as u64) > SEGMENT_TESTS {
        return Err(LightningError::Budget.into());
    }
    Ok(())
}

fn check_registry(table: &CmMaterialTable, snapshot: &TreeSnapshot) -> Result<()> {
    if table.registry() != snapshot.registry() {
        return Err(CmGpuError::MaterialRegistry {
            table: table.registry(),
            snapshot: snapshot.registry(),
        }
        .into());
    }
    Ok(())
}

fn check_exposure(exposure: &[LightningEnergy], count: usize) -> Result<()> {
    if exposure.len() != count {
        return Err(LightningError::ExposureCount.into());
    }
    if exposure.iter().any(|energy| {
        !energy.value.is_finite()
            || !(0.0..=1e6).contains(&energy.value)
            || energy.reserved != [0; 3]
    }) {
        return Err(LightningError::Invalid.into());
    }
    Ok(())
}

fn make_pass(
    device: &Device,
    upload: &SnapshotGpu,
    table: &CmMaterialTable,
    size: glam::UVec2,
    prepared: &PreparedLightning,
    transport: Option<StormTransportConfig>,
) -> Result<CmLightningPass> {
    Ok(match transport {
        Some(config) => CmLightningPass::new_with_transport(
            device,
            upload,
            table,
            size,
            PIXELS,
            SEGMENT_TESTS,
            prepared,
            config,
        )?,
        None => CmLightningPass::new(device, upload, table, size, PIXELS, SEGMENT_TESTS, prepared)?,
    })
}
