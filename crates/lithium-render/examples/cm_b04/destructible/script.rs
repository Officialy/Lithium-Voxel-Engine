//! Reversible edits in window-local centimetres on B04's single building.

use super::super::{Result, Segment, city, cm_timing, cm_walk::Q, oracle};
use lithium_core::centimetres::WorldVoxel;
use lithium_core::cm_tree::{CellBox, ExportWindow, TreeError, TreeWorld};
use std::time::Instant;

// One unbroken brick column through the front wall and a section of
// the upper floor that crosses region boundaries at x=1024 and z=512.
const DRILL: [i64; 3] = [761, 417, 472];
const LO: [i64; 3] = [975, 576, 495];
const HI: [i64; 3] = [1041, 584, 625];
const DRILL_ROOT: [[i64; 3]; 1] = [[1, 0, 0]];
const CUT_ROOTS: [[i64; 3]; 4] = [[1, 1, 0], [2, 1, 0], [1, 1, 1], [2, 1, 1]];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Stage {
    Initial,
    Drill,
    Cut,
    RepairFloor,
    RepairWall,
}

use Stage::*;

pub(super) const EDITS: [Stage; 4] = [Drill, Cut, RepairFloor, RepairWall];

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Initial => "initial",
            Drill => "drill",
            Cut => "cut",
            RepairFloor => "repair-floor",
            RepairWall => "repair-wall",
        }
    }

    pub fn dirty(self) -> &'static [[i64; 3]] {
        match self {
            Initial => &[],
            Drill | RepairWall => &DRILL_ROOT,
            Cut | RepairFloor => &CUT_ROOTS,
        }
    }

    pub fn removed(self) -> u128 {
        match self {
            Initial | RepairWall => 0,
            Drill | RepairFloor => 8,
            Cut => 8 + 68_640,
        }
    }

    /// Independent membership oracle. Never read back the edited tree
    /// to decide what a ray should see.
    pub fn material(self, scene: &city::Scene, p: [i64; 3]) -> u8 {
        let drilled =
            p[0] == DRILL[0] && p[1] == DRILL[1] && (DRILL[2]..DRILL[2] + 8).contains(&p[2]);
        let cut = (0..3).all(|i| (LO[i]..HI[i]).contains(&p[i]));
        if (self.removed() != 0 && drilled) || (self == Cut && cut) {
            0
        } else {
            scene.material(p)
        }
    }
}

/// Fully prepared inputs keep coordinate conversion outside the timer.
pub(super) struct Script {
    drill: Vec<(WorldVoxel, u8)>,
    repair: Vec<(WorldVoxel, u8)>,
    floor: CellBox,
}

impl Script {
    pub fn new(window: ExportWindow, scene: &city::Scene) -> Result<Self> {
        let origin = window.anchor_cm();
        let world = |p: [i64; 3]| std::array::from_fn(|i| origin[i] + p[i]);
        let mut drill = Vec::with_capacity(8);
        let mut repair = Vec::with_capacity(8);
        for dz in 0..8 {
            let p = [DRILL[0], DRILL[1], DRILL[2] + dz];
            let cell = WorldVoxel::new(world(p))?;
            let id = scene.material(p);
            if id == 0 {
                return Err("B06 drill must start in a solid wall".into());
            }
            drill.push((cell, 0));
            repair.push((cell, id));
        }
        let floor = CellBox::new(world(LO), world(HI))?;
        Ok(Self {
            drill,
            repair,
            floor,
        })
    }

    pub fn apply(
        &self,
        world: &mut TreeWorld,
        revision: u64,
        stage: Stage,
    ) -> std::result::Result<u64, TreeError> {
        match stage {
            Drill => world.edit(revision, &self.drill),
            RepairWall => world.edit(revision, &self.repair),
            Cut => world.fill_box(revision, self.floor, 0, oracle::WORK),
            RepairFloor => world.fill_box(revision, self.floor, city::FLOOR, oracle::WORK),
            Initial => unreachable!("the initial scene precedes the edits"),
        }
    }

    /// Time only the four changing transactions. Pin the preceding
    /// snapshot so each publication pays its copy-on-write cost.
    pub fn measure(&self, world: &mut TreeWorld) -> Result<()> {
        use cm_timing::{SAMPLES, WARMUP};
        let mut samples = EDITS.map(|_| Vec::with_capacity(SAMPLES as usize));
        for round in 0..WARMUP + SAMPLES {
            for (stage, times) in EDITS.into_iter().zip(&mut samples) {
                let before = world.snapshot();
                let revision = before.revision();
                let start = Instant::now();
                let next = self.apply(world, revision, stage)?;
                let ms = start.elapsed().as_secs_f64() * 1e3;
                if next != revision + 1 {
                    return Err(format!("B06 {stage:?} timed a no-op").into());
                }
                if round >= WARMUP {
                    times.push(ms);
                }
            }
        }
        for (stage, times) in EDITS.into_iter().zip(samples) {
            let stats = cm_timing::summary(times)?;
            eprintln!(
                "B06 {} CPU edit_ms warmup={WARMUP} samples={SAMPLES} p50={:.6} p99={:.6}",
                stage.name(),
                stats.median,
                stats.p99
            );
        }
        Ok(())
    }
}

/// Probe through both sides of each opening and each neighbouring intact
/// face. The four inner slab columns in each axis straddle both root seams.
pub(super) fn witnesses() -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut pair = |p: [i64; 3], axis: usize, end: i64| {
        let mut start = p.map(|v| v * Q + Q / 2);
        let mut delta = [0; 3];
        delta[axis] = ((end - p[axis]) * Q) as i32;
        segments.push(Segment { start, delta });
        start[axis] += i64::from(delta[axis]);
        delta[axis] *= -1;
        segments.push(Segment { start, delta });
    };
    for (x, y) in [(761, 417), (760, 417), (762, 417), (761, 416), (761, 418)] {
        pair([x, y, 400], 2, 560);
    }
    for x in [974, 975, 1023, 1024, 1040, 1041] {
        for z in [494, 495, 511, 512, 624, 625] {
            pair([x, 520, z], 1, 640);
        }
    }
    segments
}

/// Visit the entire edited volume and its immediate neighbours on the
/// CPU and, when requested, through the independent resident uploads.
pub(super) fn samples() -> Vec<[i64; 3]> {
    let mut points = Vec::new();
    for z in 0..3 {
        for y in 0..2 {
            for x in 0..3 {
                points.push([512 * x, 512 * y, 512 * z]);
            }
        }
    }
    for (min, max) in [(DRILL, [762, 418, 480]), (LO, HI)] {
        for z in min[2] - 1..=max[2] {
            for y in min[1] - 1..=max[1] {
                for x in min[0] - 1..=max[0] {
                    points.push([x, y, z]);
                }
            }
        }
    }
    points
}
