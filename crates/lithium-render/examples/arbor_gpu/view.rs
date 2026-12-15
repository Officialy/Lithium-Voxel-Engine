//! Perspective primary and sunlight segments, clipped before Q12 quantisation.
use super::{DVec3, Result, WideSnapshotGpu, WorldVoxel};
use image::{Rgb, RgbImage};
use lithium_core::{
    cm_ray::{ExactRay, RayOrigin},
    cm_tree::{ExportWindow, Query, TreeSnapshot},
};
use lithium_gen::arbor::TreeRecipe;
use lithium_render::cm_gpu::{CmHit, CmStatus, WideRayQ12};
const WORK: u32 = 32768;

pub(super) struct Camera {
    eye: DVec3,
    forward: DVec3,
    right: DVec3,
    up: DVec3,
    w: u32,
    h: u32,
    forest: bool,
}
impl Camera {
    pub fn stand(mode: &str, h: u32) -> Result<Self> {
        let trail = super::forest::eye().map(|v| v as f64);
        let (p, aim, scale) = match mode {
            "trail" => (trail, [0., 465., -160.], 0.61),
            "crown" => ([0., 291., 165.], [0., 1160., -320.], 0.91),
            "above" => ([0., 4000., 1.], [0., 0., 0.], 0.414),
            "overlook" => ([1570., 1690., 2820.], [0., 770., 0.], 0.46),
            _ => return Err("use trail, crown, above, overlook or suite".into()),
        };
        let eye = DVec3::from_array(p) + DVec3::new(1536., 0., 1536.);
        let forward = (DVec3::from_array(aim) - DVec3::from_array(p)).normalize();
        let w = if mode == "above" { h } else { h * 16 / 9 };
        let right = forward.cross(DVec3::Y).normalize();
        let up = right.cross(forward) * scale;
        Ok(Self {
            eye,
            forward,
            right: right * scale * f64::from(w) / f64::from(h),
            up,
            w,
            h,
            forest: true,
        })
    }

    pub fn new(base: DVec3, r: &TreeRecipe, mode: &str, h: u32) -> Result<Self> {
        let height = 100. * f64::from(r.height_m);
        let crown = 100. * f64::from(r.crown_width_m);
        let radius = 50. * f64::from(r.dbh_m);
        let (distance, aim, scale) = match mode {
            "full" => ((height * 1.12).max(crown * 1.40), height * 0.46, 0.53),
            "walk" => (crown * 0.29 + radius, height * 0.69, 0.71),
            "bark" => (radius + 159., 157., 0.67),
            _ => return Err("unknown view".into()),
        };
        let eye = base + DVec3::new(distance * 0.32, 164., distance * 0.948);
        let forward = (base + DVec3::Y * aim - eye).normalize();
        let right = forward.cross(DVec3::Y).normalize() * scale;
        let up = right.cross(forward);
        Ok(Self {
            eye,
            forward,
            right,
            up,
            w: h,
            forest: false,
            h,
        })
    }
}

// Intersect the half-line with the known snapshot. Inset by one tick to
// avoid starting in the excluded upper cell when entering from above.
fn packet(window: ExportWindow, p: DVec3, d: DVec3) -> Result<Option<WideRayQ12>> {
    let extent = window.extent_cm().map(f64::from);
    let (mut low, mut high) = (0f64, f64::INFINITY);
    for i in 0..3 {
        if d[i] == 0. {
            if !(0.0..extent[i]).contains(&p[i]) {
                return Ok(None);
            }
            continue;
        }
        let a = -p[i] / d[i];
        let b = (extent[i] - p[i]) / d[i];
        low = low.max(a.min(b));
        high = high.min(a.max(b));
    }
    if high <= low {
        return Ok(None);
    }
    let ticks = |t: f64| -> [i64; 3] {
        std::array::from_fn(|i| {
            ((p[i] + t * d[i]) * 4096.)
                .round()
                .clamp(0., extent[i] * 4096. - 1.) as i64
        })
    };
    let a = ticks(low);
    let b = ticks(high);
    if a == b {
        return Ok(None);
    }
    let anchor = window.anchor_cm();
    let start = WorldVoxel::new(std::array::from_fn(|i| anchor[i] + a[i] / 4096))?;
    let ray = ExactRay::segment(
        RayOrigin::new(start, a.map(|v| (v % 4096) as f64 / 4096.))?,
        std::array::from_fn(|i| (b[i] - a[i]) as f64 / 4096.),
    )?;
    Ok(Some(WideRayQ12::from_exact(window, &ray, WORK)?))
}

#[derive(PartialEq)]
pub(super) struct Frame {
    pub image: RgbImage,
    pub probes: u64,
    pub hits: [usize; 8],
    pub rays: usize,
    records: Vec<CmHit>,
}

struct Pass<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    gpu: &'a WideSnapshotGpu,
    cpu: &'a TreeSnapshot,
}
impl Pass<'_> {
    fn trace(&self, packets: &[WideRayQ12], frame: &mut Frame) -> Result<Vec<CmHit>> {
        if packets.is_empty() {
            return Ok(vec![]);
        }
        let hits = self.gpu.trace(self.device, self.queue, packets)?;
        if hits.len() != packets.len() {
            return Err("incomplete GPU output".into());
        }
        let window = self.gpu.window();
        for (&q, h) in packets.iter().zip(&hits) {
            let ray = q.to_exact(window)?;
            let valid = match self.cpu.raycast(&ray, WORK as usize) {
                Query::Ready(None) => h.kind() == Some(CmStatus::Miss) && h.material == 0,
                Query::Ready(Some(cpu)) => {
                    let n = cpu.faces.map_or([0; 3], |f| f.normals().map(i32::from));
                    let global =
                        std::array::from_fn(|i| window.anchor_cm()[i] + i64::from(h.cell[i]));
                    let param = (0..3).all(|i| {
                        if n[i] == 0 {
                            return true;
                        }
                        let delta = i64::from(q.displacement_q12()[i]);
                        let plane = (i64::from(h.cell[i]) + i64::from(delta < 0)) * 4096;
                        let start = i64::from(q.cell()[i]) * 4096 + i64::from(q.fraction_q12()[i]);
                        (plane - start).abs() * i64::from(h.t_den)
                            == delta.abs() * i64::from(h.t_num)
                    });
                    h.kind() == Some(CmStatus::Hit)
                        && h.material == u32::from(cpu.material)
                        && h.normal == n
                        && global == cpu.cell.cm()
                        && param
                        && h.t_num < h.t_den
                }
                _ => false,
            };
            if !valid || h.t_den == 0 || h.probes > WORK || h.pad != 0 {
                return Err(format!("CPU/GPU mismatch {q:?} {h:?}").into());
            }
            frame.probes += u64::from(h.probes);
        }
        frame.rays += hits.len();
        frame.records.extend_from_slice(&hits);
        Ok(hits)
    }
}

pub(super) fn capture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    gpu: &WideSnapshotGpu,
    cpu: &TreeSnapshot,
    c: Camera,
) -> Result<Frame> {
    let pass = Pass {
        device,
        queue,
        gpu,
        cpu,
    };
    let mut frame = Frame {
        image: RgbImage::new(c.w, c.h),
        probes: 0,
        hits: [0; 8],
        rays: 0,
        records: vec![],
    };
    let sun = DVec3::new(-0.55, 0.83, 0.24).normalize();
    let window = gpu.window();
    for first in (0..c.h).step_by(64) {
        let mut primary = vec![];
        let mut pixels = vec![];
        for y in first..(first + 64).min(c.h) {
            let v = 1. - (2 * y + 1) as f64 / c.h as f64;
            for x in 0..c.w {
                let u = (2 * x + 1) as f64 / c.w as f64 - 1.;
                let d = (c.forward + c.right * u + c.up * v).normalize();
                let sky = if c.forest {
                    sky_color(d)
                } else {
                    [207., 225., 229.].map(|a| (a - 42. * d.y) as u8)
                };
                frame.image.put_pixel(x, y, Rgb(sky));
                if let Some(q) = packet(window, c.eye, d)? {
                    primary.push(q);
                    pixels.push((x, y));
                }
            }
        }
        let hits = pass.trace(&primary, &mut frame)?;
        let mut shadows = vec![];
        let mut surfaces = vec![];
        for (hit, xy) in hits.iter().zip(pixels) {
            frame.hits[hit.material as usize] += 1;
            if hit.material == 0 {
                continue;
            }
            let n = DVec3::from_array(hit.normal.map(f64::from)).normalize_or_zero();
            let p = DVec3::from_array(hit.cell.map(f64::from)) + DVec3::splat(0.5) + n * 0.9;
            let shadow = if let Some(q) = packet(window, p, sun)? {
                shadows.push(q);
                Some(shadows.len() - 1)
            } else {
                None
            };
            surfaces.push((xy, hit, n, shadow));
        }
        let shade = pass.trace(&shadows, &mut frame)?;
        for ((x, y), hit, n, shadow) in surfaces {
            let sunlit = shadow.is_none_or(|i| shade[i].material == 0);
            if c.forest {
                frame
                    .image
                    .put_pixel(x, y, Rgb(stand_color(hit, c.eye, n, sun, sunlit)));
                continue;
            }
            let color = match hit.material {
                1 => [176., 123., 76.],
                2 => [127., 84., 57.],
                3 => [111., 158., 52.],
                _ => [49., 130., 83.],
            };
            let light = 0.60
                + 0.09 * n.y
                + if sunlit {
                    0.31 + 0.43 * n.dot(sun).max(0.)
                } else {
                    0.
                };
            frame
                .image
                .put_pixel(x, y, Rgb(color.map(|v| (v * light) as u8)));
        }
    }
    if frame.hits[1..].iter().sum::<usize>() == 0 {
        return Err("empty capture".into());
    }
    Ok(frame)
}

fn sky_color(d: DVec3) -> [u8; 3] {
    let t = d.y.clamp(0., 1.);
    [
        (239. - 114. * t) as u8,
        (236. - 52. * t) as u8,
        (210. + 12. * t) as u8,
    ]
}

fn stand_color(hit: &CmHit, eye: DVec3, n: DVec3, sun: DVec3, lit: bool) -> [u8; 3] {
    let [x, y, z] = hit.cell;
    let point = DVec3::from_array(hit.cell.map(f64::from));
    let dir = (point - eye).normalize_or_zero();
    let length = point.distance(eye);
    let mottling = |s: i32| {
        let h = ((x / s) as u32).wrapping_mul(1147)
            ^ ((y / s) as u32).wrapping_mul(347)
            ^ ((z / s) as u32).wrapping_mul(2389);
        f64::from(h.wrapping_mul(0x9e3779b1) >> 24) / 255. - 0.5
    };
    let tint = 0.17 * mottling(23) + 0.12 * mottling(7) + 0.1 * mottling(2);
    let leaf = matches!(hit.material, 3 | 4 | 7);
    let color = match hit.material {
        1 => [184., 131., 83.],
        2 => [129., 89., 61.],
        3 => [133., 165., 62.],
        4 => [67., 128., 74.],
        5 => [165., 125., 79.],
        6 => [107., 125., 55.],
        _ => [140., 155., 62.],
    };
    let ambient = 0.48 + 0.13 * n.y + 0.09 * (f64::from(y) / 1450.).min(1.);
    let direct = if lit {
        0.30 + 0.60 * n.dot(sun).max(0.)
    } else {
        0.
    };
    let glow = if leaf {
        0.12 + 0.17 * dir.dot(sun).max(0.)
    } else {
        0.
    };
    let fog = (length / 11900.).min(0.38);
    let sky = sky_color(dir);
    std::array::from_fn(|i| {
        ((color[i] * (ambient + direct + glow + tint)) * (1. - fog) + f64::from(sky[i]) * fog) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::centimetres::RegionKey;
    #[test]
    fn clipped_rays_keep_the_same_local_ticks_across_world_seams() {
        let window = |i| ExportWindow::new(RegionKey::new([i, -1, 0]).unwrap(), [2, 3, 1]).unwrap();
        let start = DVec3::new(1400., 100., 255.);
        let ray = |i| packet(window(i), start, -DVec3::X).unwrap().unwrap();
        assert_eq!(ray(-1), ray(2000000));
        assert_eq!(ray(-1).cell()[0], 1023);
        assert_eq!(ray(-1).fraction_q12()[0], 4095);
        assert!(packet(window(0), start, DVec3::X).unwrap().is_none());
        assert!(packet(window(0), start, DVec3::Y).unwrap().is_none());
    }
}
