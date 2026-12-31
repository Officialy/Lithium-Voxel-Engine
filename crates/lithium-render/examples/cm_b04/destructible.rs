//! B06 edit and upload benchmark on two building sizes. Compare a
//! root-at-a-time lookup cache with an independent whole-window ray pass.

mod full;
mod resident;
mod script;

use super::{EXPORT, LIMITS, Result, Segment, city, gpu, one, oracle, same_export, whole, windows};
use lithium_core::cm_tree::{ExportWindow, Query, SnapshotExport, TreeLimits, TreeWorld};
use resident::Resident;
use script::{EDITS, Pattern, Script, Stage};

enum Scene {
    Small(city::Scene),
    Full,
}

impl Scene {
    fn pattern(&self) -> &'static Pattern {
        match self {
            Self::Small(_) => &script::SMALL,
            Self::Full => &full::PATTERN,
        }
    }

    fn material(&self, point: [i64; 3]) -> u8 {
        match self {
            Self::Small(scene) => scene.material(point),
            Self::Full => full::material(point),
        }
    }
}

struct Building {
    world: TreeWorld,
    window: ExportWindow,
    resident: Resident,
    script: Script,
}

struct Checked {
    export: SnapshotExport,
    changes: Vec<([i64; 3], usize)>,
    tally: oracle::Tally,
    resident_bytes: usize,
    components: Vec<u128>,
}

impl Building {
    fn new(window: ExportWindow, scene: &Scene) -> Result<Self> {
        let world = match scene {
            Scene::Small(s) => city::build(window, s, TreeLimits { edits: 8, ..LIMITS })?,
            Scene::Full => full::build(window)?,
        };
        Ok(Self {
            world,
            window,
            resident: Resident::new(window)?,
            script: Script::new(window, scene)?,
        })
    }

    fn check(
        &mut self,
        stage: Stage,
        scene: &Scene,
        segments: &[Segment],
        samples: &[[i64; 3]],
        device: Option<(&wgpu::Device, &wgpu::Queue)>,
    ) -> Result<Checked> {
        let previous = self.world.snapshot();
        if stage != Stage::Initial {
            let revision = previous.revision();
            let next = self.script.apply(&mut self.world, revision, stage)?;
            if next != revision + 1 {
                return Err(format!("B06 {stage:?} must change the revision exactly once").into());
            }
        }
        let snapshot = self.world.snapshot();
        let volume = snapshot.present_count(whole(self.window)?, oracle::WORK);
        if volume != Query::Ready(stage.cells(scene.pattern())) {
            return Err(format!("B06 {stage:?} unexpected occupancy {volume:?}").into());
        }
        let components = match scene {
            Scene::Small(_) => Vec::new(),
            Scene::Full => full::components(&snapshot, self.window, stage)?,
        };
        let material = |p| stage.material(scene, p);
        let changes = self
            .resident
            .update(&snapshot, device, samples, &material)?;
        let correct = if stage == Stage::Initial {
            changes.len() == self.window.regions().into_iter().product::<u32>() as usize
        } else {
            changes
                .iter()
                .map(|(root, _)| root)
                .eq(stage.dirty(scene.pattern()))
        };
        if !correct {
            return Err(format!("B06 {stage:?} unexpected changed roots {changes:?}").into());
        }
        if stage != Stage::Initial {
            let revision = snapshot.revision();
            let repeat = self.script.apply(&mut self.world, revision, stage)?;
            if repeat != revision
                || !self
                    .resident
                    .update(&self.world.snapshot(), device, samples, &material)?
                    .is_empty()
            {
                return Err(
                    format!("B06 repeated {stage:?} changed the revision or uploads").into(),
                );
            }
        }
        let tally = oracle::check(self.window, &snapshot, segments, &material)?;
        let export = snapshot.export_compact(self.window, EXPORT)?;
        Ok(Checked {
            export,
            changes,
            tally,
            components,
            resident_bytes: self.resident.packed_bytes(),
        })
    }
}

pub(super) fn run(target: Option<gpu::Target>) -> Result<()> {
    let plan = one()?;
    let mut segments = plan.segments;
    segments.extend(script::witnesses());
    exercise(
        Scene::Small(plan.scene),
        windows(plan.regions, plan.near)?,
        &segments,
        &script::samples(),
        target,
        false,
    )
}

pub(super) fn run_full(target: Option<gpu::Target>, churn: bool) -> Result<()> {
    if churn && cfg!(debug_assertions) {
        return Err("B06 --churn requires a release build".into());
    }
    exercise(
        Scene::Full,
        windows(full::REGIONS, full::NEAR)?,
        &full::probes::segments(),
        &full::probes::samples(),
        target,
        churn,
    )
}

fn exercise(
    scene: Scene,
    [near, far]: [ExportWindow; 2],
    segments: &[Segment],
    samples: &[[i64; 3]],
    target: Option<gpu::Target>,
    churn: bool,
) -> Result<()> {
    let mut buildings = [Building::new(near, &scene)?, Building::new(far, &scene)?];
    let context = target.as_ref().map(gpu::Target::device).transpose()?;
    let device = context.as_ref().map(|(device, queue)| (device, queue));
    let mut verified: Vec<Checked> = Vec::with_capacity(5);
    for stage in std::iter::once(Stage::Initial).chain(EDITS) {
        let [a, b] = &mut buildings;
        let near = a.check(stage, &scene, segments, samples, device)?;
        let far = b.check(stage, &scene, segments, samples, device)?;
        if near.tally != far.tally
            || near.changes != far.changes
            || near.components != far.components
            || near.resident_bytes != far.resident_bytes
            || !same_export(&near.export, &far.export)
        {
            return Err(format!("B06 {stage:?} translation changed the result").into());
        }
        let bytes: usize = near.changes.iter().map(|(_, n)| n).sum();
        let label = stage.name(&scene);
        let prefix = match scene {
            Scene::Small(_) => "B06",
            Scene::Full => "B06 full",
        };
        eprintln!(
            "{prefix} {label} cells={} rays={} misses={} dirty_roots={} packed_bytes={bytes} lookups={}",
            stage.cells(scene.pattern()),
            segments.len(),
            near.tally.misses,
            near.changes.len(),
            samples.len()
        );
        if matches!(scene, Scene::Full) {
            eprintln!(
                "{prefix} {label} components={:?} resident_bytes={}",
                near.components, near.resident_bytes
            );
        }
        if let Some((device, queue)) = device {
            let snapshots = [a.world.snapshot(), b.world.snapshot()];
            let anchors = [
                gpu::Anchor {
                    snapshot: &snapshots[0],
                    exports: vec![&near.export],
                },
                gpu::Anchor {
                    snapshot: &snapshots[1],
                    exports: vec![&far.export],
                },
            ];
            gpu::check_on_device(
                device.clone(),
                queue.clone(),
                anchors,
                segments,
                false,
                &format!("{prefix} {label}"),
            )
            .map_err(|e| format!("B06 {label} wide verification failed: {e}"))?;
            eprintln!("{prefix} {label} uploaded_root_bytes_per_anchor={bytes}");
        }
        if stage == Stage::RepairCut && !same_export(&verified[1].export, &near.export) {
            return Err("B06 cut repair did not recover the drilled state".into());
        }
        if stage == Stage::RepairWall && !same_export(&verified[0].export, &near.export) {
            return Err("B06 repairs did not restore the initial compact export".into());
        }
        verified.push(near);
    }
    let [mut near, far] = buildings;
    drop(far);
    if !cfg!(debug_assertions) {
        if churn {
            full::churn::run(&mut near, &verified, samples, device)?;
        } else {
            near.script.measure(&mut near.world, &scene)?;
        }
        let after = near.world.snapshot().export_compact(near.window, EXPORT)?;
        if !same_export(&verified[0].export, &after) {
            return Err("B06 timing changed the restored building".into());
        }
    }
    Ok(())
}

#[test]
fn edits_open_and_restore_the_wall_and_floor_without_touching_neighbours() -> Result<()> {
    use lithium_core::cm_tree::TreeError;

    let scene = Scene::Small(city::one());
    let windows = windows(city::ONE_REGIONS, [-1; 3])?;
    let segments = script::witnesses();
    let samples = script::samples();
    assert_eq!(segments.len(), 82);
    assert_eq!(samples.len(), 89_868);
    for window in windows {
        let mut b = Building::new(window, &scene)?;
        let initial = b.world.snapshot();
        let base = b.check(Stage::Initial, &scene, &segments, &samples, None)?;
        assert_eq!(base.tally.misses, 0);
        let mut last = b.world.snapshot();
        let mut last_export = base.export;
        for (stage, misses) in EDITS.into_iter().zip([2, 34, 2, 0]) {
            let checked = b.check(stage, &scene, &segments, &samples, None)?;
            assert_eq!(checked.tally.misses, misses);
            assert!(same_export(
                &last_export,
                &last.export_compact(window, EXPORT)?
            ));
            last = b.world.snapshot();
            last_export = checked.export;
            assert_eq!(
                b.script.apply(&mut b.world, initial.revision(), stage),
                Err(TreeError::Conflict)
            );
        }
        assert_eq!(last.revision(), initial.revision() + 4);
        assert!(same_export(
            &last_export,
            &initial.export_compact(window, EXPORT)?
        ));
    }
    Ok(())
}
