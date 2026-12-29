//! One retained wide material image. Scene uploads share the compiled query.
//! Never reuse a recorded batch before its queue submission.
use crate::{
    Result,
    camera::Pose,
    edit::{Loaded, WORK},
    present::{Present, Style},
    resolution::{self, MAX_PIXELS},
    scenes::{Kind, destruction_window},
};
use glam::{UVec2, Vec3};
use lithium_core::cm_tree::SnapshotExport;
use lithium_render::cm_gpu::{
    CmMaterialTable, WideCameraUpload, WideMaterialPass, WideRayQ12, WideSnapshotGpu,
};
use std::time::{Duration, Instant};

const MAX_WORDS: usize = 32 << 20;

/// Host intervals only. Submission can return while the GPU is working.
#[derive(Clone, Copy, Default)]
pub struct CpuTime {
    pub rays: Duration,
    pub stage_trace: Duration,
    pub submit: Duration,
    pub bytes: usize,
    pub retraced: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Options {
    pub mode: u32,
    pub split: bool,
    pub crosshair: bool,
}

pub fn material(kind: Kind) -> u8 {
    match kind {
        Kind::Plane | Kind::FarPlane => 3,
        Kind::Tree | Kind::Forest => 2,
        Kind::Building | Kind::City | Kind::Destruction => 10,
        Kind::Bars => 4,
        _ => 7,
    }
}

// IDs come from the selected generator. Each table is scoped to its snapshot.
pub(super) fn table(kind: Kind, upload: &WideSnapshotGpu) -> CmMaterialTable {
    let mut colors = [[0; 4]; 256];
    let accents = [
        [238, 171, 62],
        [67, 173, 183],
        [232, 96, 81],
        [244, 228, 191],
        [119, 150, 107],
        [111, 125, 190],
    ];
    let brick = [
        [185, 84, 58],
        [211, 137, 80],
        [164, 81, 55],
        [175, 126, 90],
        [193, 101, 67],
        [122, 133, 136],
        [192, 153, 120],
        [192, 108, 86],
    ];
    for (id, out) in colors.iter_mut().enumerate().skip(1) {
        let [r, g, b] = match kind {
            Kind::Plane | Kind::FarPlane => match id {
                1 => [161, 120, 82],
                2 => [125, 139, 96],
                _ => [118, 182, 92],
            },
            Kind::Tree | Kind::Forest => match id {
                1 => [170, 148, 97],
                2 => [127, 81, 48],
                _ => [91, 153, 68],
            },
            Kind::Building | Kind::City | Kind::Destruction => match id {
                1 => [110, 130, 113],
                2 => [222, 200, 166],
                3 => [248, 199, 105],
                4 => [180, 174, 168],
                10..=25 => brick[(id - 10) / 2].map(|v| v - (id as u8 % 2) * 18),
                _ => accents[id % accents.len()],
            },
            Kind::Checker | Kind::Sparse => [31, 171, 176],
            Kind::Random => [id as u8, (id * 139) as u8, (id * 67) as u8].map(|v| v / 4 * 3 + 55),
            Kind::Bars => match id {
                1 => [234, 219, 196],
                2 => [226, 96, 72],
                3 => [65, 166, 238],
                4 => [82, 186, 111],
                _ => [95, 115, 130],
            },
        };
        *out = [r, g, b, 255];
    }
    CmMaterialTable::new(upload.registry(), colors)
}

pub struct Frame {
    pub pass: WideMaterialPass,
    pub deltas: Vec<[i32; 4]>,
    // Only the paired benchmark allocates a full host packet image.
    pub baseline: Vec<WideRayQ12>,
    camera: WideCameraUpload,
    pub upload: WideSnapshotGpu,
    present: Present,
    format: wgpu::TextureFormat,
    last: Option<Pose>,
    retrace: bool,
    kind: Kind,
    split_x: u32,
}

impl Frame {
    /// A pick must use the same camera and upload as the last submitted image.
    pub fn can_pick(&self, pose: Pose) -> bool {
        self.last == Some(pose) && !self.retrace
    }

    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        loaded: &Loaded,
        size: UVec2,
        pose: Pose,
    ) -> Result<Self> {
        let upload = WideSnapshotGpu::new(device, &loaded.export()?, MAX_WORDS)?;
        let pass = WideMaterialPass::new(
            device,
            &upload,
            &table(loaded.kind, &upload),
            size,
            MAX_PIXELS,
        )?;
        let present = Present::new(device, format, &pass);
        let camera = WideCameraUpload::new(device, &pass)?;
        pose.pick(upload.window(), size)?;
        Ok(Self {
            kind: loaded.kind,
            split_x: split_plane(loaded)?,
            pass,
            upload,
            present,
            format,
            deltas: Vec::new(),
            baseline: Vec::new(),
            camera,
            last: None,
            retrace: false,
        })
    }

    pub fn format(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        if self.format != format {
            self.present = Present::new(device, format, &self.pass);
            self.format = format;
        }
    }

    pub fn install(
        &mut self,
        device: &wgpu::Device,
        loaded: &Loaded,
        export: &SnapshotExport,
    ) -> Result<()> {
        let next = self.upload.with_snapshot(device, export, MAX_WORDS)?;
        let split = split_plane(loaded)?;
        let snapshot = loaded.snapshot();
        if next.window() != loaded.scene.window
            || next.revision() != snapshot.revision()
            || next.registry() != snapshot.registry()
        {
            return Err("Scene and export differ".into());
        }
        self.pass
            .rebind_snapshot(device, &next, &table(loaded.kind, &next))?;
        if self.upload.window() != next.window() {
            self.last = None;
        }
        self.split_x = split;
        self.kind = loaded.kind;
        self.upload = next;
        self.retrace = true;
        Ok(())
    }

    pub fn draw(
        &mut self,
        gpu: (&wgpu::Device, &wgpu::Queue),
        target: &wgpu::TextureView,
        size: UVec2,
        pose: Pose,
        options: Options,
        trial: Option<crate::bench::Trial<'_>>,
    ) -> Result<CpuTime> {
        let (device, queue) = gpu;
        let mut cpu = CpuTime::default();
        let resize = self.pass.size() != size;
        // Both sides of a benchmark pair must emit and upload the same pose.
        let changed = resize || self.last != Some(pose) || trial.is_some();
        let mut template = None;
        if changed {
            self.last = None;
            let start = Instant::now();
            if trial.is_some_and(|t| t.reference) {
                resolution::reserve(&mut self.baseline, size)?;
                pose.fill(self.upload.window(), size, WORK, &mut self.baseline)?;
                cpu.bytes = std::mem::size_of_val(self.baseline.as_slice());
            } else {
                resolution::reserve(&mut self.deltas, size)?;
                template =
                    Some(pose.compact(self.upload.window(), size, WORK, &mut self.deltas)?);
                cpu.bytes = size_of::<WideRayQ12>() + std::mem::size_of_val(self.deltas.as_slice());
            }
            cpu.rays = start.elapsed();
        }
        if resize {
            self.pass.resize(device, size)?;
            self.camera.rebind(device, &self.pass)?;
            self.present.rebind(device, &self.pass);
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        let clocks = trial.and_then(|t| t.clocks);
        if changed || self.retrace {
            cpu.retraced = true;
            let receipt = if changed {
                let start = Instant::now();
                if let Some(template) = template {
                    if let Some((clocks, slot)) = clocks {
                        clocks.expand.begin(&mut encoder, slot / 2);
                    }
                    self.camera.write_and_expand(
                        queue,
                        &mut encoder,
                        &mut self.pass,
                        template,
                        &self.deltas,
                    )?;
                    if let Some((clocks, slot)) = clocks {
                        clocks.expand.end(&mut encoder, slot / 2);
                        clocks.trace.begin(&mut encoder, slot);
                    }
                    self.pass.trace_uploaded(&mut encoder)?;
                } else {
                    if let Some((clocks, slot)) = clocks {
                        clocks.trace.begin(&mut encoder, slot);
                    }
                    self.pass
                        .write_and_trace(queue, &mut encoder, &self.baseline)?;
                }
                cpu.stage_trace = start.elapsed();
                if let Some((clocks, slot)) = clocks {
                    clocks.trace.end(&mut encoder, slot);
                    clocks.resolve.begin(&mut encoder, slot);
                }
                let receipt = self.pass.record_materials(&mut encoder)?;
                if let Some((clocks, slot)) = clocks {
                    clocks.resolve.end(&mut encoder, slot);
                }
                receipt
            } else {
                self.pass.record_uploaded(&mut encoder)?
            };
            if !receipt.belongs_to(&self.upload) || receipt.count() != (size.x * size.y) as usize {
                return Err("Showcase recorded an unexpected snapshot or ray count".into());
            }
        }
        let lens = pose.lens;
        let tan = (lens.view_fov_x() * 0.5).tan();
        let sky = Vec3::new(
            (lens.rotation() * Vec3::X).y * tan,
            (lens.rotation() * Vec3::Y).y * tan * size.y as f32 / size.x as f32,
            lens.forward().y,
        );
        if let Some((clocks, slot)) = clocks {
            clocks.present.begin(&mut encoder, slot);
        }
        self.present.record(
            queue,
            &mut encoder,
            target,
            Style {
                grid: matches!(self.kind, Kind::Plane | Kind::FarPlane),
                brick: if self.kind == Kind::Destruction {
                    u32::from(crate::scenes::BRICK)
                } else {
                    0
                },
                mode: options.mode,
                eye: pose.ticks,
                crosshair: options.crosshair,
                sky,
                split_x: if options.split { self.split_x } else { 0 },
            },
        );
        if let Some((clocks, slot)) = clocks {
            clocks.present.end(&mut encoder, slot);
        }
        let start = Instant::now();
        queue.submit([encoder.finish()]);
        cpu.submit = start.elapsed();
        self.last = Some(pose);
        self.retrace = false;
        Ok(cpu)
    }
}

fn split_plane(loaded: &Loaded) -> Result<u32> {
    if loaded.kind != Kind::Destruction || loaded.state.custom || !loaded.state.split {
        return Ok(0);
    }
    let center = destruction_window()?.anchor_cm()[0]
        + (crate::scenes::CUT_MIN[0] + crate::scenes::CUT_MAX[0]) / 2;
    Ok((center - loaded.scene.window.anchor_cm()[0]).try_into()?)
}
