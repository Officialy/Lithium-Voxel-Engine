//! Pick exactly the centre packet. Store only region-independent edit commands
//! for a scene's current anchor, so revisiting it needs no retained GPU data.
use super::{
    Result,
    scenes::{self, Kind, Scene},
};
use lithium_core::cm_ray::{ExactRay, RayHit};
use lithium_core::cm_tree::{CellBox, ExportLimits, Query, SnapshotExport, TreeSnapshot};
use std::array;

pub const BRUSHES: [i64; 6] = [1, 3, 9, 17, 33, 65];
pub const WORK: u32 = 65536;
const MAX_EDITS: usize = 256;
const EXPORT: ExportLimits = ExportLimits {
    roots: 24 * 11 * 24,
    branches: 1 << 18,
    child_refs: 1 << 22,
    leaves: 1 << 17,
    leaf_bytes: 64 << 20,
};

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Drill,
    Cut,
    Brush { width: i64, material: u8 },
}

#[derive(Clone, Copy, Debug)]
pub struct Edit {
    bounds: CellBox,
    material: u8,
    action: Action,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub drilled: bool,
    pub split: bool,
    pub custom: bool,
}

pub struct Loaded {
    pub kind: Kind,
    pub scene: Scene,
    pub state: State,
    pub history: Vec<Edit>,
}

impl Loaded {
    pub fn build(kind: Kind, history: Vec<Edit>) -> Result<Self> {
        let mut loaded = Self {
            kind,
            scene: kind.build()?,
            state: State::default(),
            history: Vec::with_capacity(MAX_EDITS),
        };
        if kind == Kind::Destruction {
            scenes::components(&loaded.snapshot(), false, false)?;
        }
        for edit in history {
            loaded.apply(edit)?;
        }
        Ok(loaded)
    }

    pub fn snapshot(&self) -> TreeSnapshot {
        self.scene.world.snapshot()
    }

    pub fn export(&self) -> Result<SnapshotExport> {
        Ok(self.snapshot().export_compact(self.scene.window, EXPORT)?)
    }

    pub fn pick(&self, ray: &ExactRay) -> Result<RayHit> {
        match self.snapshot().raycast(ray, WORK as usize) {
            Query::Ready(Some(hit)) => Ok(hit),
            Query::Ready(None) => Err("No surface at the crosshair".into()),
            Query::Pending(_) => Err("Target region is missing".into()),
            Query::BudgetExceeded => Err("Pick exhausted its probe budget".into()),
        }
    }

    pub fn prepare(&self, action: Action, ray: &ExactRay) -> Result<Edit> {
        if self.history.len() >= MAX_EDITS {
            return Err("Edit limit reached. Undo or reset this scene".into());
        }
        let (lo, hi, material) = match action {
            Action::Drill | Action::Cut => {
                if self.kind != Kind::Destruction {
                    return Err("Open scene 9 for the drill and partition".into());
                }
                if self.state.custom {
                    return Err(
                        "Undo brush edits or reset before using the structural tools".into(),
                    );
                }
                let base = scenes::destruction_window()?.anchor_cm();
                let world = |local: [i64; 3]| array::from_fn(|i| base[i] + local[i]);
                if matches!(action, Action::Drill) {
                    let lo = scenes::DRILL;
                    let hi = [lo[0] + 1, lo[1] + 1, lo[2] + scenes::THICKNESS];
                    (
                        world(lo),
                        world(hi),
                        if self.state.drilled { scenes::BRICK } else { 0 },
                    )
                } else {
                    (
                        world(scenes::CUT_MIN),
                        world(scenes::CUT_MAX),
                        if self.state.split { scenes::FRAME } else { 0 },
                    )
                }
            }
            Action::Brush { width, material } => {
                if !BRUSHES.contains(&width) {
                    return Err("Unsupported brush size".into());
                }
                let hit = self.pick(ray)?;
                let mut center = hit.cell.cm();
                let r = width / 2;
                if material != 0 {
                    let normal = hit
                        .faces
                        .ok_or("Move outside the surface before placing")?
                        .normals();
                    // A corner or edge tie selects the first entering face in XYZ order.
                    let axis = normal
                        .iter()
                        .position(|&n| n != 0)
                        .ok_or("No placement face")?;
                    center[axis] += i64::from(normal[axis]) * (r + 1);
                }
                (center.map(|v| v - r), center.map(|v| v + r + 1), material)
            }
        };
        let anchor = self.scene.window.anchor_cm();
        let extent = self.scene.window.extent_cm();
        if (0..3).any(|i| lo[i] < anchor[i] || hi[i] > anchor[i] + i64::from(extent[i])) {
            return Err("Brush crosses the scene boundary".into());
        }
        let eye = ray.origin().cell().cm();
        if material != 0 && (0..3).all(|i| (lo[i]..hi[i]).contains(&eye[i])) {
            return Err("Move back before placing here".into());
        }
        Ok(Edit {
            bounds: CellBox::new(lo, hi)?,
            material,
            action,
        })
    }

    pub fn apply(&mut self, edit: Edit) -> Result<()> {
        let rev = self.snapshot().revision();
        let next = self
            .scene
            .world
            .fill_box(rev, edit.bounds, edit.material, 1 << 20)?;
        if next == rev {
            return Err("Brush made no change".into());
        }
        match edit.action {
            Action::Drill => self.state.drilled = !self.state.drilled,
            Action::Cut => self.state.split = !self.state.split,
            Action::Brush { .. } => self.state.custom = true,
        }
        self.history.push(edit);
        if self.kind == Kind::Destruction && !self.state.custom {
            scenes::components(&self.snapshot(), self.state.split, self.state.drilled)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Pose;
    use glam::UVec2;

    fn pick_ray(s: &Loaded) -> Result<ExactRay> {
        Pose::look_at(s.scene.eye, s.scene.target).pick(s.scene.window, UVec2::new(161, 91))
    }

    #[test]
    fn partition_and_drill_restore_and_replay() -> Result<()> {
        let mut s = Loaded::build(Kind::Destruction, vec![])?;
        let original = s.export()?;
        let ray = pick_ray(&s)?;
        for action in [Action::Drill, Action::Cut, Action::Cut, Action::Drill] {
            s.apply(s.prepare(action, &ray)?)?;
            if s.state.split {
                let other = Loaded::build(s.kind, s.history.clone())?;
                assert_eq!(other.state, s.state);
                assert_eq!(other.export()?.children(), s.export()?.children());
            }
        }
        let restored = s.export()?;
        assert_eq!(s.state, State::default());
        assert_eq!(restored.roots(), original.roots());
        assert_eq!(restored.branches(), original.branches());
        assert_eq!(restored.children(), original.children());
        assert_eq!(restored.leaves(), original.leaves());
        Ok(())
    }

    #[test]
    fn brushes_and_reset_use_the_exact_surface() -> Result<()> {
        let mut s = Loaded::build(Kind::Plane, vec![])?;
        let ray = pick_ray(&s)?;
        let hit = s.pick(&ray)?;
        let edit = s.prepare(
            Action::Brush {
                width: 1,
                material: 0,
            },
            &ray,
        )?;
        s.apply(edit)?;
        assert_eq!(s.snapshot().voxel(hit.cell), Query::Ready(0));
        let replay = Loaded::build(s.kind, s.history.clone())?;
        assert_eq!(s.pick(&ray)?, replay.pick(&ray)?);
        assert!(s.prepare(Action::Cut, &ray).is_err());
        assert!(
            s.prepare(
                Action::Brush {
                    width: 2,
                    material: 0
                },
                &ray
            )
            .is_err()
        );
        assert_eq!(Loaded::build(s.kind, vec![])?.pick(&ray)?, hit);
        Ok(())
    }
}
