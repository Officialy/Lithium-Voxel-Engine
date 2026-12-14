//! One immutable centimetre scene authority for visual and acoustic consumers.

use crate::{Result, audio::ListenerSample, camera::Pose, state::View};
use glam::{DVec3, IVec3, UVec2};
use lithium_audio::cm_acoustics::{CmAcousticQuery, CmAcousticTable};
use lithium_core::{
    centimetres::RegionKey,
    cm_store::RegistryKey,
    cm_tree::{CellBox, ExportLimits, ExportWindow, TreeLimits, TreeSnapshot, TreeWorld},
};
use lithium_render::{
    Camera,
    cm_gpu::{CmMaterialTable, PackedSnapshot},
};

/// Stable authored scene variant; the selected snapshot is staged before acceptance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SceneKey {
    pub wall: bool,
    pub missing: bool,
}

impl SceneKey {
    fn index(self) -> usize {
        usize::from(self.wall) + 2 * usize::from(self.missing)
    }

    /// Separate scene identities prevent equal revision numbers aliasing in the cache.
    pub fn id(self) -> u64 {
        self.index() as u64 + 1
    }
}

/// Prepared once, outside the frame loop. Variant selection clones only snapshot handles.
pub(super) struct Scenes {
    snapshots: [TreeSnapshot; 4],
    acoustic: CmAcousticTable,
}

impl Scenes {
    pub fn prepare() -> Result<Self> {
        let snapshots = [
            snapshot(SceneKey::default())?,
            snapshot(SceneKey {
                wall: true,
                missing: false,
            })?,
            snapshot(SceneKey {
                wall: false,
                missing: true,
            })?,
            snapshot(SceneKey {
                wall: true,
                missing: true,
            })?,
        ];
        let mut acoustic = CmAcousticTable::new(snapshots[0].registry());
        for (id, transmission) in [
            (1, [0.08, 0.002, 0.00005]),
            (2, [0.15, 0.02, 0.003]),
            (3, [0.4, 0.2, 0.08]),
            (4, [0.08, 0.002, 0.00005]),
        ] {
            acoustic.set_material(id, transmission)?;
        }
        Ok(Self {
            snapshots,
            acoustic,
        })
    }

    pub fn snapshot(&self, key: SceneKey) -> &TreeSnapshot {
        &self.snapshots[key.index()]
    }

    /// The owner passes its accepted snapshot, never an unaccepted geometry proposal.
    pub fn query<'a>(
        &'a self,
        key: SceneKey,
        accepted: &'a TreeSnapshot,
    ) -> Result<CmAcousticQuery<'a>> {
        if accepted.revision() != self.snapshot(key).revision()
            || accepted.registry() != self.snapshot(key).registry()
        {
            return Err("storm scene and accepted geometry identity differ".into());
        }
        Ok(CmAcousticQuery::new(key.id(), accepted, &self.acoustic)?)
    }

    pub fn colors(&self) -> CmMaterialTable {
        let mut colors = [[0; 4]; 256];
        colors[1] = [38, 46, 60, 255];
        colors[2] = [70, 92, 108, 255];
        colors[3] = [146, 102, 56, 255];
        colors[4] = [94, 75, 62, 255];
        CmMaterialTable::new(self.snapshots[0].registry(), colors)
    }
}

pub(super) fn window() -> Result<ExportWindow> {
    Ok(ExportWindow::new(RegionKey::new([-1, 0, -1])?, [2; 3])?)
}

fn snapshot(key: SceneKey) -> Result<TreeSnapshot> {
    let mut world = TreeWorld::new(
        RegistryKey([0x74; 32]),
        TreeLimits {
            leaf_bytes: 32 << 20,
            leaf_entries: 65_536,
            branches: 65_536,
            regions: 8,
            edits: 65_536,
        },
    );
    // An unavailable export has no inferred air or solids, including behind a wall.
    if key.missing {
        return Ok(world.snapshot());
    }
    for z in -1..1 {
        for y in 0..2 {
            for x in -1..1 {
                world.fill_region(world.snapshot().revision(), RegionKey::new([x, y, z])?, 0)?;
            }
        }
    }
    for (min, max, id) in [
        ([-500, 0, -500], [500, 12, 500], 1),
        ([-100, 12, -100], [-88, 220, 100], 2),
        ([88, 12, -100], [100, 220, 100], 2),
        ([-100, 208, -100], [100, 220, 100], 2),
        ([-50, 12, -100], [-48, 208, -96], 3),
        ([0, 12, -100], [1, 208, -96], 3),
        ([48, 12, -100], [52, 208, -96], 3),
    ] {
        world.fill_box(
            world.snapshot().revision(),
            CellBox::new(min, max)?,
            id,
            1_000_000,
        )?;
    }
    if key.wall {
        world.fill_box(
            world.snapshot().revision(),
            CellBox::new([-250, 0, -220], [250, 650, -180])?,
            4,
            1_000_000,
        )?;
    }
    Ok(world.snapshot())
}

pub(super) fn pack(snapshot: &TreeSnapshot, window: ExportWindow) -> Result<PackedSnapshot> {
    let export = snapshot.export(
        window,
        ExportLimits {
            roots: 8,
            branches: 65_536,
            child_refs: 1 << 20,
            leaves: 65_536,
            leaf_bytes: 32 << 20,
        },
    )?;
    Ok(PackedSnapshot::new(&export, 16 << 20)?)
}

pub(super) fn initial(size: UVec2) -> Result<View> {
    let window = window()?;
    let position = DVec3::new(-380.0, 280.0, -380.0);
    let direction = (DVec3::new(0.0, 360.0, 0.0) - position).normalize();
    let mut lens = Camera::new(
        DVec3::ZERO,
        (-direction.x).atan2(-direction.z) as f32,
        direction.y.asin() as f32,
    );
    lens.fov_x = 60_f32.to_radians();
    let local: [i32; 3] =
        std::array::from_fn(|i| (position[i] as i64 - window.anchor_cm()[i]) as i32);
    Ok(View {
        pose: Pose {
            ticks: IVec3::from_array(local) * 4096,
            lens,
        },
        size,
        window,
        range_cm: 900.0,
        work: crate::camera::WORK,
    })
}

/// Split the accepted Q12 ticks exactly, matching Pose::perspective's origin.
pub(super) fn listener(view: View) -> Result<ListenerSample> {
    Ok(ListenerSample::from_q12(
        view.window.anchor_cm(),
        view.pose.ticks.to_array().map(i64::from),
        view.pose.lens.right().as_dvec3().to_array(),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_audio::cm_acoustics::{CmAcousticBudget, CmAcousticPoint, CmAcousticUnavailable};

    #[test]
    fn listener_and_camera_share_exact_negative_anchor_and_fraction() {
        let mut view = initial(UVec2::ONE).unwrap();
        view.pose.ticks += IVec3::new(1, 1023, 4095);
        let mut rays = Vec::with_capacity(1);
        view.pose
            .fill(view.window, view.size, view.range_cm, view.work, &mut rays)
            .unwrap();
        let origin = rays[0].to_exact(view.window).unwrap().origin();
        let listener = listener(view).unwrap();
        assert_eq!(listener.position.cell(), origin.cell());
        assert_eq!(
            listener
                .position
                .fraction_q12()
                .map(|n| f64::from(n) / 4096.0),
            origin.fraction_cm()
        );
    }

    #[test]
    fn missing_region_remains_unknown_for_the_shared_acoustic_scene() {
        let scenes = Scenes::prepare().unwrap();
        let point = CmAcousticPoint::from_local_metres([0; 3], [1.0, 6.0, 1.0]).unwrap();
        let listener = listener(initial(UVec2::ONE).unwrap()).unwrap().position;
        for missing in [false, true] {
            let key = SceneKey {
                wall: false,
                missing,
            };
            let query = scenes.query(key, scenes.snapshot(key)).unwrap();
            let result = query.trace(
                listener,
                point,
                &mut CmAcousticBudget::new(1, 65_536, 65_536).unwrap(),
            );
            if missing {
                assert!(matches!(result, Err(CmAcousticUnavailable::Pending(_))));
            } else {
                assert!(result.is_ok());
            }
        }
    }
}
