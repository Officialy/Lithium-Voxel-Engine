//! B06 edit and upload benchmark using the B04 test building. Compare a
//! root-at-a-time lookup cache with an independent whole-window ray pass.

mod resident;
mod script;

use super::{EXPORT, LIMITS, Result, Segment, city, gpu, one, oracle, same_export, whole, windows};
use lithium_core::cm_tree::{ExportWindow, Query, SnapshotExport, TreeLimits, TreeWorld};
use resident::Resident;
use script::{EDITS, Script, Stage};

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
}

impl Building {
    fn new(window: ExportWindow, scene: &city::Scene) -> Result<Self> {
        let limits = TreeLimits { edits: 8, ..LIMITS };
        Ok(Self {
            world: city::build(window, scene, limits)?,
            window,
            resident: Resident::new(window)?,
            script: Script::new(window, scene)?,
        })
    }

    fn check(
        &mut self,
        stage: Stage,
        scene: &city::Scene,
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
        if volume != Query::Ready(INITIAL_CELLS - stage.removed()) {
            return Err(format!("B06 {stage:?} unexpected occupancy {volume:?}").into());
        }
        let material = |p| stage.material(scene, p);
        let changes = self
            .resident
            .update(&snapshot, device, samples, &material)?;
        let correct = if stage == Stage::Initial {
            changes.len() == 18
        } else {
            changes.iter().map(|(root, _)| root).eq(stage.dirty())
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
        })
    }
}

const INITIAL_CELLS: u128 = 37_442_560;

pub(super) fn run(target: Option<gpu::Target>) -> Result<()> {
    let plan = one()?;
    let mut segments = plan.segments;
    segments.extend(script::witnesses());
    let [near, far] = windows(plan.regions, plan.near)?;
    let mut buildings = [
        Building::new(near, &plan.scene)?,
        Building::new(far, &plan.scene)?,
    ];
    let context = target.as_ref().map(gpu::Target::device).transpose()?;
    let device = context.as_ref().map(|(device, queue)| (device, queue));
    let samples = script::samples();
    let mut initial = None;
    for stage in std::iter::once(Stage::Initial).chain(EDITS) {
        let [a, b] = &mut buildings;
        let near = a.check(stage, &plan.scene, &segments, &samples, device)?;
        let far = b.check(stage, &plan.scene, &segments, &samples, device)?;
        if near.tally != far.tally
            || near.changes != far.changes
            || !same_export(&near.export, &far.export)
        {
            return Err(format!("B06 {stage:?} translation changed the result").into());
        }
        let bytes: usize = near.changes.iter().map(|(_, n)| n).sum();
        let label = stage.name();
        eprintln!(
            "B06 {label} cells={} rays={} misses={} dirty_roots={} packed_bytes={bytes} lookups={}",
            INITIAL_CELLS - stage.removed(),
            segments.len(),
            near.tally.misses,
            near.changes.len(),
            samples.len()
        );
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
                &segments,
                false,
                &format!("B06 {label}"),
            )
            .map_err(|e| format!("B06 {label} wide verification failed: {e}"))?;
            eprintln!("B06 {label} uploaded_root_bytes_per_anchor={bytes}");
        }
        match stage {
            Stage::Initial => initial = Some(near.export),
            Stage::RepairWall
                if !initial
                    .as_ref()
                    .is_some_and(|base| same_export(base, &near.export)) =>
            {
                return Err("B06 repairs did not restore the initial compact export".into());
            }
            _ => {}
        }
    }
    if !cfg!(debug_assertions) {
        let near = &mut buildings[0];
        near.script.measure(&mut near.world)?;
        let after = near.world.snapshot().export_compact(near.window, EXPORT)?;
        if !initial
            .as_ref()
            .is_some_and(|base| same_export(base, &after))
        {
            return Err("B06 timing changed the restored building".into());
        }
    }
    Ok(())
}

#[test]
fn edits_open_and_restore_the_wall_and_floor_without_touching_neighbours() -> Result<()> {
    use lithium_core::cm_tree::TreeError;

    let scene = city::one();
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
