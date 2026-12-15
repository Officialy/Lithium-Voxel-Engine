//! Short-range clipmap paths. The presentation thread lends the live world to
//! a bounded frame-priority batch. No world reference enters the mixer.
use super::{MAX_SOURCES, NEAR_FIELD_M};
use glam::{DVec3, Vec3};
use lithium_atmosphere::lightning::thunder::{motion::PathTransfer, prepared::TextureEmission};
use lithium_audio::acoustics::{AcousticMaterials, cutoff, maekawa_db};
use lithium_core::{
    Ray, World,
    coords::voxel_size_m,
    raycast::MAX_TOTAL_ITERATIONS,
    work::{self, Priority},
};
use rayon::prelude::*;

const MAX_LAYERS: usize = 32;
const AXES: [Vec3; 6] = [
    Vec3::X,
    Vec3::NEG_X,
    Vec3::Y,
    Vec3::NEG_Y,
    Vec3::Z,
    Vec3::NEG_Z,
];
const MUTED: PathTransfer = PathTransfer {
    pressure_gain: 0.,
    lowpass_hz: Some(600.),
};

fn clear(world: &World, from: DVec3, delta: Vec3) -> bool {
    if delta.length_squared() < 0.000001 {
        return true;
    }
    let r = world.trace(
        Ray::from_world(from, delta),
        0.,
        delta.length().min(NEAR_FIELD_M),
    );
    r.hit.is_none() && r.iterations < MAX_TOTAL_ITERATIONS
}

// Integrate one occupied voxel at a time. Re-enter the DDA just beyond its
// exit so a thin layer does not consume the thickness of a following wall.
fn bands(
    world: &World,
    table: &AcousticMaterials,
    eye: DVec3,
    delta: Vec3,
) -> Option<([f32; 3], Option<f32>)> {
    let limit = delta.length().min(NEAR_FIELD_M);
    if limit <= 0.001 {
        return Some(([1.; 3], None));
    }
    let ray = Ray::from_world(eye, delta);
    let mut start = 0.;
    let mut gain = [1.; 3];
    let mut first = None;
    for _ in 0..MAX_LAYERS {
        let r = world.trace(ray, start, limit);
        if r.iterations >= MAX_TOTAL_ITERATIONS {
            return None;
        }
        let Some(hit) = r.hit else {
            return Some((gain, first));
        };
        let entry = hit.t.max(start);
        first.get_or_insert(entry);
        let size = voxel_size_m(hit.level);
        let mut exit = limit;
        if hit.object.is_some() {
            // Object coordinates are rotated. Use one cell as the local thickness estimate.
            exit = exit.min(entry + size);
        } else {
            let lo = hit.voxel.as_dvec3() * f64::from(size) - eye;
            for i in 0..3 {
                let d = ray.dir[i];
                if d.abs() > 1e-8 {
                    let boundary = lo[i] + if d > 0. { f64::from(size) } else { 0. };
                    exit = exit.min((boundary / f64::from(d)) as f32);
                }
            }
        }
        let thickness = (exit - entry).max(0.);
        for (g, t) in gain
            .iter_mut()
            .zip(table.transmission[hit.material as usize])
        {
            *g *= t.clamp(0., 1.).powf(thickness);
        }
        start = exit.max(entry) + 0.00001;
        if start >= limit || gain.iter().all(|x| *x < 0.0001) {
            return Some((gain, first));
        }
    }
    // A long continuous solid has a bounded, heavily muffled leakage path.
    Some(([0.; 3], first))
}

pub(super) fn transfer(
    world: &World,
    table: &AcousticMaterials,
    eye: DVec3,
    delta: Vec3,
    enclosure: f32,
) -> PathTransfer {
    let Some(([low, mid, high], first)) = bands(world, table, eye, delta) else {
        return MUTED;
    };
    let Some(distance) = first else {
        return PathTransfer::default();
    };
    let mut pressure = 0.44 * low + 0.42 * mid + 0.14 * high;
    let mut treble = high;
    if pressure < 0.78 {
        let axis = delta.normalize();
        let side = axis.any_orthonormal_vector();
        let up = axis.cross(side);
        let end = axis * delta.length().min(NEAR_FIELD_M);
        // Test both legs around a nearby edge before admitting a diffracted path.
        for offset in [side, -side, up, -up] {
            let via = axis * (distance - 0.10).max(0.) + offset * 1.25;
            if clear(world, eye, via) && clear(world, eye + via.as_dvec3(), end - via) {
                let extra = via.length() + (end - via).length() - end.length();
                let bend = 10f32.powf(-maekawa_db(extra) / 20.);
                pressure = pressure.max(bend);
                treble = treble.max(bend * 0.15);
            }
        }
    }
    PathTransfer {
        pressure_gain: pressure.clamp(0., 1.),
        lowpass_hz: Some(f64::from(cutoff(0., treble) * (1. - 0.42 * enclosure))),
    }
}

pub(super) struct Sources {
    pub(super) emissions: Vec<TextureEmission>,
    direct: usize,
    reflections: [DVec3; 2],
}

impl Sources {
    pub(super) fn new(
        world: &World,
        table: &AcousticMaterials,
        eye: DVec3,
        anchor: DVec3,
        sources: &[TextureEmission],
    ) -> Self {
        let mut emissions = Vec::with_capacity(MAX_SOURCES);
        emissions.extend_from_slice(sources);
        let mut reflections = [DVec3::ZERO; 2];
        if let Some(strongest) = sources.iter().max_by(|a, b| a.gain.total_cmp(&b.gain)) {
            let source = anchor + DVec3::from_array(strongest.position_m);
            for axis in AXES {
                let n = emissions.len() - sources.len();
                if n == 2 || emissions.len() >= MAX_SOURCES {
                    break;
                }
                let ray = Ray::from_world(eye, axis);
                let Some(hit) = world.raycast(ray, NEAR_FIELD_M) else {
                    continue;
                };
                if hit.t < 0.5 {
                    continue;
                }
                let bounce = ray.at_world(hit.t) + world.hit_normal(&hit).as_dvec3() * 0.01;
                let toward = source - bounce;
                if !clear(world, bounce, toward.as_vec3()) {
                    continue;
                }
                let path = toward.length() + eye.distance(bounce);
                let extra = path - eye.distance(source);
                if extra < 0.5 {
                    continue;
                }
                let mut echo = *strongest;
                // Preserve distance delay and pan from the bounce direction via
                // a virtual source at the total reflected path length.
                echo.position_m = (eye - anchor + axis.as_dvec3() * path).to_array();
                let absorption = table.absorption[hit.material as usize][1].clamp(0., 1.);
                echo.gain *= 0.21 * (1. - absorption).sqrt() / (1. + hit.t / 24.);
                reflections[n] = bounce;
                emissions.push(echo);
            }
        }
        Self {
            emissions,
            direct: sources.len(),
            reflections,
        }
    }

    pub(super) fn paths(
        &self,
        world: &World,
        table: &AcousticMaterials,
        eye: DVec3,
        anchor: DVec3,
    ) -> [PathTransfer; MAX_SOURCES] {
        let mut out = [PathTransfer::default(); MAX_SOURCES];
        work::engine().install(Priority::Frame, || {
            let enclosed = AXES.iter().filter(|d| !clear(world, eye, **d * 8.)).count() as f32 / 6.;
            out[..self.emissions.len()]
                .par_iter_mut()
                .enumerate()
                .for_each(|(i, slot)| {
                    if i >= self.direct {
                        let bounce = self.reflections[i - self.direct];
                        *slot = if clear(world, eye, (bounce - eye).as_vec3()) {
                            PathTransfer {
                                pressure_gain: 1.,
                                lowpass_hz: Some(3500.),
                            }
                        } else {
                            MUTED
                        };
                    } else {
                        let delta = (anchor - eye
                            + DVec3::from_array(self.emissions[i].position_m))
                        .as_vec3();
                        *slot = transfer(world, table, eye, delta, enclosed);
                    }
                });
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{IVec3, UVec3};
    use lithium_core::config::{LevelConfig, WorldConfig};
    fn scene() -> World {
        let mut cfg = WorldConfig::from_levels(vec![LevelConfig {
            dims: UVec3::splat(4),
            max_trace_distance: f32::INFINITY,
        }]);
        cfg.brick_pool_capacity = 64;
        let mut w = lithium_core::testutil::world(cfg);
        w.recenter_level(0, IVec3::ZERO, &mut Default::default())
            .unwrap();
        w
    }
    #[test]
    fn reflection_adds_path_length_and_uses_surface_absorption() {
        use lithium_atmosphere::lightning::thunder::prepared::{SourceKey, SourceKind};
        let mut world = scene();
        let ear = DVec3::splat(0.03125);
        let source = TextureEmission {
            source: SourceKey {
                kind: SourceKind::Roll,
                seed: 7,
            },
            position_m: [0.0, 0.0, -10.0],
            emission_time_us: 10_000,
            gain: 1.,
        };
        let table = AcousticMaterials::uniform([0.2; 3], [0.1; 3]);
        assert_eq!(
            Sources::new(&world, &table, ear, ear, &[source])
                .emissions
                .len(),
            1
        );
        world.set_voxel(0, IVec3::new(32, 0, 0), 1).unwrap();
        let paths = Sources::new(&world, &table, ear, ear, &[source]);
        assert_eq!(paths.emissions.len(), 2);
        let echo = paths.emissions[1];
        assert!(echo.position_m[0] > 11.9 && echo.position_m[0] < 12.3);
        assert!(echo.gain > 0. && echo.gain < 0.21);
        assert_eq!(echo.emission_time_us, source.emission_time_us);
    }

    #[test]
    fn edge_path_requires_two_clear_legs() {
        let mut w = scene();
        let table = AcousticMaterials::uniform([0.2; 3], [0.0; 3]);
        let eye = DVec3::splat(0.03125);
        let ray = Vec3::X * 4.;
        w.set_voxel(0, IVec3::new(16, 0, 0), 1).unwrap();
        let bend = transfer(&w, &table, eye, ray, 0.);
        assert!(bend.pressure_gain > 0. && bend.pressure_gain < 1.);
        for i in -24..=24 {
            w.set_voxel(0, IVec3::new(16, i, 0), 1).unwrap();
            w.set_voxel(0, IVec3::new(16, 0, i), 1).unwrap();
        }
        assert_eq!(transfer(&w, &table, eye, ray, 0.).pressure_gain, 0.);
    }

    #[test]
    fn layers_obey_metric_thickness_and_reopen() {
        let mut world = scene();
        let mut table = AcousticMaterials::uniform([0.2; 3], [0.5, 0.2, 0.01]);
        table.transmission[2] = [0.8, 0.7, 0.3];
        let eye = DVec3::splat(0.03125);
        let ray = Vec3::X * 4.;
        assert_eq!(
            transfer(&world, &table, eye, ray, 0.),
            PathTransfer::default()
        );
        for x in 8..24 {
            world
                .set_voxel(0, IVec3::new(x, 0, 0), if x < 16 { 1 } else { 2 })
                .unwrap();
        }
        let (gain, _) = bands(&world, &table, eye, ray).unwrap();
        for i in 0..3 {
            assert!(
                (gain[i] - (table.transmission[1][i] * table.transmission[2][i]).sqrt()).abs()
                    < 0.001,
                "{gain:?}"
            );
        }
        assert_eq!(
            transfer(&world, &table, eye, Vec3::X * 0.25, 0.),
            PathTransfer::default()
        );
        let closed = transfer(&world, &table, eye, ray, 0.);
        assert!(closed.pressure_gain < 1. && closed.lowpass_hz.is_some());
        for x in 8..24 {
            world.set_voxel(0, IVec3::new(x, 0, 0), 0).unwrap();
        }
        assert_eq!(
            transfer(&world, &table, eye, ray, 0.),
            PathTransfer::default()
        );
    }
}
