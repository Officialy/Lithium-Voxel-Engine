//! One owner for the last accepted view and its submission-ordered GPU state.

use crate::cm_preview::Result;
use crate::present::Presenter;
use crate::scene::{self, Scene};
use crate::state::{Lighting, PIXELS, View, Work, count};
use lithium_core::cm_tree::TreeSnapshot;
use lithium_render::cm_gpu::{
    CmDiagnostic, CmGpuError, CmImageBatch, CmMaterialTable, CmRayQ12, DiagnosticPalette,
    Q12TraceReceipt, SnapshotGpu,
};
use wgpu::{Device, Queue, TextureFormat, TextureView};

/// Only admission failures leave the existing bindings usable. Unexpected
/// GPU failures during resource replacement must stop the loop.
#[derive(Debug, thiserror::Error)]
pub(super) enum SubmitError {
    #[error("rejected view: {0}")]
    Rejected(Box<dyn std::error::Error>),
    #[error(transparent)]
    Batch(#[from] lithium_render::cm_gpu::CmGpuError),
    #[error(transparent)]
    Diagnostic(#[from] lithium_render::cm_gpu::DiagnosticError),
}

#[cfg(test)]
#[path = "indexed_tests.rs"]
mod indexed_tests;
#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "unlit_tests.rs"]
mod unlit_tests;

#[path = "../support/cm_colors.rs"]
mod cm_colors;

fn palette(alternate: bool) -> DiagnosticPalette {
    let mut colors = [[255; 4]; 256];
    colors[..6].copy_from_slice(&[
        [0, 0, 0, 255],
        [46, 156, 201, 255],
        [255, 191, 59, 255],
        [245, 105, 95, 255],
        [123, 220, 141, 255],
        [113, 130, 154, 255],
    ]);
    if alternate {
        colors[1..=5].rotate_left(2);
    }
    colors
}

pub(super) struct Frame {
    scene: Scene,
    snapshot: TreeSnapshot,
    upload: SnapshotGpu,
    batch: CmImageBatch,
    indexed: bool,
    tables: [CmMaterialTable; 2],
    // Each material pipeline has its own inferred bind group layout.
    unlit: Option<Presenter>,
    shaded: Option<Presenter>,
    diagnostic_dirty: bool,
    diagnostic_alternate: bool,
    image: CmDiagnostic,
    presenter: Presenter,
    format: TextureFormat,
    // Scratch may contain a rejected proposal. Only the GPU buffer supplies
    // retained packets for geometry-only changes.
    scratch: Vec<CmRayQ12>,
    receipt: Option<Q12TraceReceipt>,
    current: View,
}

impl Frame {
    /// Choose the output before the first material frame. Both constructors
    /// initially allocate only the diagnostic resources.
    pub fn indexed(device: &Device, format: TextureFormat, view: View) -> Result<Self> {
        Ok(Self {
            indexed: true,
            ..Self::new(device, format, view)?
        })
    }

    pub fn new(device: &Device, format: TextureFormat, view: View) -> Result<Self> {
        let n = count(view.size, &device.limits())?;
        let mut scene = Scene::new()?;
        let snapshot = scene.stage(view.bar, view.missing)?;
        let upload = SnapshotGpu::new(device, &scene::pack(&snapshot, view.window)?)?;
        let batch = CmImageBatch::new(device, &upload, view.size, PIXELS)?;
        // These tables describe the fixture's original IDs. Never relabel them
        // with an incoming upload's key to make a registry check succeed.
        let tables =
            cm_colors::colors().map(|rgba| CmMaterialTable::new(snapshot.registry(), rgba));
        let image = CmDiagnostic::new(
            device,
            batch.hits_buffer(),
            n,
            view.size,
            &palette(view.alternate),
            PIXELS,
        )?;
        let presenter = lithium_render::shader::validated(device, "cm present", || {
            Presenter::new(device, format, image.color_view())
        })?;
        Ok(Self {
            scene,
            snapshot,
            upload,
            batch,
            indexed: false,
            tables,
            unlit: None,
            shaded: None,
            diagnostic_dirty: true,
            diagnostic_alternate: view.alternate,
            image,
            presenter,
            format,
            scratch: Vec::with_capacity(n),
            receipt: None,
            current: view,
        })
    }

    pub fn current(&self) -> View {
        self.current
    }

    /// A recreated surface can advertise a different format.
    pub fn change_format(&mut self, device: &Device, format: TextureFormat) {
        if format != self.format {
            self.presenter = Presenter::new(device, format, self.image.color_view());
            self.format = format;
            for (slot, lighting) in [
                (&mut self.unlit, Lighting::Unlit),
                (&mut self.shaded, Lighting::Directional),
            ] {
                if slot.is_some() {
                    *slot = Some(material_presenter(device, format, &self.batch, lighting));
                }
            }
        }
    }

    /// Validate the entire proposal before changing live bindings. Invalid
    /// proposals still present the previous image, even on a resized surface.
    pub fn submit(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: &TextureView,
        next: View,
    ) -> std::result::Result<Work, SubmitError> {
        let due = if self.receipt.is_none() {
            Work::Upload
        } else {
            next.due(self.current)
        };
        let replacement = match self.stage(device, next, due) {
            Ok(replacement) => replacement,
            Err(error) => {
                if self.receipt.is_some() {
                    self.present_only(device, queue, target);
                }
                return Err(SubmitError::Rejected(error));
            }
        };

        if next.size != self.current.size {
            self.batch.resize(device, next.size)?;
            if self.batch.capacity() != self.image.capacity() {
                self.image
                    .rebind_hits(device, self.batch.hits_buffer(), self.batch.capacity())?;
            }
            self.image.resize(device, next.size)?;
            self.presenter.rebind(device, self.image.color_view());
            for presenter in [&mut self.unlit, &mut self.shaded].into_iter().flatten() {
                if let Some(image) = self.batch.indexed_material() {
                    presenter.rebind_indexed(device, image.index_view(), image.palette_buffer());
                } else if let Some(image) = self.batch.material() {
                    presenter.rebind_material(device, image.color_view(), image.status_view());
                }
            }
        }
        if let Some((snapshot, upload)) = replacement {
            self.batch.rebind_snapshot(device, &upload)?;
            self.snapshot = snapshot;
            self.upload = upload;
        }
        self.prepare_output(device, queue, next)?;
        // At most one packet upload and one independent palette write.
        // No later proposal can overwrite either before submission.
        let mut encoder = device.create_command_encoder(&Default::default());
        match due {
            Work::Upload => {
                self.receipt = Some(self.batch.write_and_record(
                    queue,
                    &mut encoder,
                    &self.scratch,
                )?)
            }
            Work::Retrace => self.receipt = Some(self.batch.record_uploaded(&mut encoder)?),
            Work::Recolor | Work::Present => {}
        }
        self.diagnostic_dirty |= matches!(due, Work::Upload | Work::Retrace);
        if next.material {
            if due != Work::Present {
                self.batch.record_materials(&mut encoder)?;
            }
        } else if self.diagnostic_dirty {
            self.image.record(&mut encoder, self.image.pixel_count())?;
            self.diagnostic_dirty = false;
        }
        self.presenter_for(next).record(&mut encoder, target);
        queue.submit([encoder.finish()]);
        self.current = next;
        Ok(due)
    }

    fn prepare_output(
        &mut self,
        device: &Device,
        queue: &Queue,
        next: View,
    ) -> std::result::Result<(), SubmitError> {
        if next.material {
            if self.receipt.is_none()
                || !self.current.material
                || next.alternate != self.current.alternate
            {
                let table = &self.tables[usize::from(next.alternate)];
                if self.indexed {
                    self.batch.prepare_indexed_material(device, queue, table)?;
                } else {
                    self.batch.prepare_material(device, table)?;
                }
            }
            let slot = match next.lighting {
                Lighting::Unlit => &mut self.unlit,
                Lighting::Directional => &mut self.shaded,
            };
            if slot.is_none() {
                *slot = Some(
                    lithium_render::shader::validated(device, "cm material present", || {
                        material_presenter(device, self.format, &self.batch, next.lighting)
                    })
                    .map_err(CmGpuError::from)?,
                );
            }
        } else if self.diagnostic_alternate != next.alternate {
            self.image
                .update_palette(device, &palette(next.alternate))?;
            self.diagnostic_alternate = next.alternate;
            self.diagnostic_dirty = true;
        }
        Ok(())
    }

    fn stage(
        &mut self,
        device: &Device,
        next: View,
        due: Work,
    ) -> Result<Option<(TreeSnapshot, SnapshotGpu)>> {
        // Reject a bad table before touching the scene, active range or
        // retained textures, even for a combined edit and resize.
        if next.material {
            let table = self.tables[usize::from(next.alternate)].registry();
            let snapshot = self.upload.registry();
            if table != snapshot {
                return Err(CmGpuError::MaterialRegistry { table, snapshot }.into());
            }
        }
        if due == Work::Upload {
            let n = count(next.size, &device.limits())?;
            self.scratch.clear();
            self.scratch.try_reserve_exact(n)?;
            next.pose.fill(
                next.window,
                next.size,
                next.range_cm,
                next.work,
                &mut self.scratch,
            )?;
        }
        if !next.needs_snapshot(self.current) {
            return Ok(None);
        }
        let snapshot = self.scene.stage(next.bar, next.missing)?;
        let packed = scene::pack(&snapshot, next.window)?;
        let upload = self.upload.with_snapshot(device, &packed)?;
        Ok(Some((snapshot, upload)))
    }

    fn presenter_for(&self, view: View) -> &Presenter {
        if view.material {
            match view.lighting {
                Lighting::Unlit => &self.unlit,
                Lighting::Directional => &self.shaded,
            }
            .as_ref()
            .expect("accepted material view has a presenter")
        } else {
            &self.presenter
        }
    }

    fn present_only(&self, device: &Device, queue: &Queue, target: &TextureView) {
        let mut encoder = device.create_command_encoder(&Default::default());
        self.presenter_for(self.current)
            .record(&mut encoder, target);
        queue.submit([encoder.finish()]);
    }
}

fn material_presenter(
    device: &Device,
    format: TextureFormat,
    batch: &CmImageBatch,
    lighting: Lighting,
) -> Presenter {
    if let Some(image) = batch.indexed_material() {
        Presenter::indexed(
            device,
            format,
            image.index_view(),
            image.palette_buffer(),
            lighting,
        )
    } else {
        let image = batch
            .material()
            .expect("a prepared material frame has one active output");
        Presenter::material(
            device,
            format,
            image.color_view(),
            image.status_view(),
            lighting,
        )
    }
}
