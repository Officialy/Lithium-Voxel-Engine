//! Two bounded perspective views of centimetre geometry, shaded from GPU
//! compute hits. Every pixel is checked against its identical quantized
//! CPU ray before the image is saved. Only a software Vulkan CPU adapter is
//! accepted; this example is not a hardware-performance measurement.

#[path = "support/cm_preview.rs"]
mod cm_preview;

use cm_preview::{Result, fixture, shade, software_device};
use glam::{DVec3, UVec2};
use image::{ImageFormat, Rgb, RgbImage};
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_ray::RayOrigin;
use lithium_core::cm_tree::{ExportLimits, ExportWindow, Query, TreeSnapshot};
use lithium_core::work::Priority;
use lithium_render::Camera;
use lithium_render::cm_camera::{PerspectiveQ12, PerspectiveSample};
use lithium_render::cm_gpu::{
    CmHit, CmRayQ12, CmStatus, PackedSnapshot, Q12_TICKS_PER_CM, SnapshotGpu,
};
use rayon::prelude::*;
use std::path::PathBuf;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const WORK: u32 = 8192;
const RANGE_CM: f64 = 550.0;

fn camera(window: ExportWindow, cell: [i64; 3], fraction: [f64; 3]) -> Result<PerspectiveQ12> {
    let origin = RayOrigin::new(WorldVoxel::new(cell)?, fraction)?;
    // These fixture-local values determine the view orientation only.
    // The split RayOrigin remains the authority for the ray positions.
    let local = DVec3::from_array(cell.map(|value| value as f64)) + DVec3::from_array(fraction);
    let toward = (DVec3::new(560.0, 555.0, 560.0) - local).normalize();
    let mut view = Camera::new(
        DVec3::ZERO,
        (-toward.x).atan2(-toward.z) as f32,
        toward.y.asin() as f32,
    );
    view.fov_x = 60_f32.to_radians();
    Ok(PerspectiveQ12::new(
        window,
        origin,
        view,
        UVec2::new(WIDTH, HEIGHT),
        RANGE_CM,
    )?)
}

fn compare_pixel(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    sample: &PerspectiveSample,
    gpu: CmHit,
) -> std::result::Result<(), String> {
    let input = sample.input;
    let failure = |reason: &str| format!("{reason}; input={input:?}; GPU={gpu:?}");
    if gpu.pad != 0 || gpu.probes > input.work || gpu.t_den == 0 {
        return Err(failure("invalid result metadata"));
    }
    let global = std::array::from_fn(|axis| window.anchor_cm()[axis] + i64::from(gpu.cell[axis]));
    match snapshot.raycast(&sample.exact, input.work as usize) {
        Query::Ready(None) => {
            if gpu.kind() != Some(CmStatus::Miss) || gpu.material != 0 {
                return Err(failure("CPU miss disagrees"));
            }
        }
        Query::Ready(Some(cpu)) => {
            let normals = cpu
                .faces
                .map_or([0; 3], |faces| faces.normals().map(i32::from));
            if gpu.kind() != Some(CmStatus::Hit)
                || global != cpu.cell.cm()
                || gpu.material != u32::from(cpu.material)
                || gpu.normal != normals
                || cpu.revision != snapshot.revision()
                || gpu.t_num >= gpu.t_den
            {
                return Err(failure(&format!("CPU hit disagrees: {cpu:?}")));
            }
            if normals == [0; 3] {
                if (gpu.t_num, gpu.t_den) != (0, 1) {
                    return Err(failure("initial solid hit must have parameter zero"));
                }
            } else {
                // Independent host-u64 equality, derived from the CPU hit
                // cell's entry planes. It does not use shader arithmetic
                // or a tolerance on a grazing or nearly tied event.
                for (axis, normal) in normals.into_iter().enumerate() {
                    if normal == 0 {
                        continue;
                    }
                    let delta = input.displacement_q12[axis];
                    let plane =
                        cpu.cell.cm()[axis] - window.anchor_cm()[axis] + i64::from(delta < 0);
                    let start = i64::from(input.cell[axis]);
                    let fraction = i64::from(input.fraction_q12[axis]);
                    let scale = i64::from(Q12_TICKS_PER_CM);
                    let numerator = if delta > 0 {
                        scale * (plane - start) - fraction
                    } else {
                        scale * (start - plane) + fraction
                    };
                    let denominator = u64::from(delta.unsigned_abs());
                    if !(0..=1024 * scale).contains(&numerator)
                        || denominator == 0
                        || u64::from(gpu.t_num) * denominator
                            != numerator as u64 * u64::from(gpu.t_den)
                    {
                        return Err(failure("exact entry parameter disagrees"));
                    }
                }
            }
        }
        Query::Pending(expected) => {
            let region = WorldVoxel::new(global)
                .map_err(|_| failure("invalid pending cell"))?
                .split()
                .0;
            if gpu.kind() != Some(CmStatus::Pending) || region != expected {
                return Err(failure("CPU pending region disagrees"));
            }
        }
        Query::BudgetExceeded => {
            if gpu.kind() != Some(CmStatus::Budget) || gpu.probes != input.work {
                return Err(failure("CPU probe budget disagrees"));
            }
        }
    }
    Ok(())
}

fn verify_metadata(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    packed: &PackedSnapshot,
    upload: &SnapshotGpu,
) -> Result<()> {
    if packed.window() != window
        || upload.window() != window
        || packed.registry() != snapshot.registry()
        || upload.registry() != snapshot.registry()
        || packed.revision() != snapshot.revision()
        || upload.revision() != snapshot.revision()
    {
        return Err("snapshot/export/upload metadata disagree".into());
    }
    // These values are consistency checks, not a global snapshot identity.
    // The caller retains the exact immutable source used for this upload.
    Ok(())
}

fn output_path() -> Result<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    let Some(path) = args.next() else {
        return Err("usage: cm_perspective_preview <output.png>".into());
    };
    if args.next().is_some() {
        return Err("usage: cm_perspective_preview <output.png>".into());
    }
    Ok(PathBuf::from(path))
}

fn main() -> Result<()> {
    let path = output_path()?;
    let snapshot = fixture()?;
    let window = ExportWindow::new(RegionKey::new([0; 3])?, [2; 3])?;
    let export = snapshot.export(
        window,
        ExportLimits {
            roots: 8,
            branches: 65_536,
            child_refs: 1 << 22,
            leaves: 65_536,
            leaf_bytes: 32 << 20,
        },
    )?;
    let packed = PackedSnapshot::new(&export, 16 << 20)?;
    let (device, queue) = software_device()?;
    let upload = SnapshotGpu::new(&device, &packed)?;
    verify_metadata(&snapshot, window, &packed, &upload)?;
    eprintln!(
        "Perspective Q12: two {WIDTH}x{HEIGHT} views, horizontal FOV 60 degrees, range {RANGE_CM} cm, {Q12_TICKS_PER_CM} ticks/cm; parity applies to the quantized rays"
    );
    eprintln!(
        "Snapshot revision {}: {} roots, {} branches, {} child refs, {} leaf occurrences, {} packed bytes",
        snapshot.revision(),
        export.roots().len(),
        export.branches().len(),
        export.children().len(),
        export.leaves().len(),
        packed.words().len() * 4,
    );
    let views = [
        (
            "left",
            [360, 675, 340],
            [0.123456789, 0.345678901, 0.567890123],
        ),
        (
            "right",
            [735, 625, 340],
            [0.87654321, 0.23456789, 0.7654321],
        ),
    ];
    let mut image = RgbImage::new(WIDTH * views.len() as u32, HEIGHT);
    for (view_index, (name, cell, fraction)) in views.into_iter().enumerate() {
        let camera = camera(window, cell, fraction)?;
        let mut samples = Vec::with_capacity((WIDTH * HEIGHT) as usize);
        let mut origin_error = [0.0_f64; 3];
        let mut displacement_error = [0.0_f64; 3];
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let sample = camera.sample(UVec2::new(x, y), WORK)?;
                if CmRayQ12::from_exact(window, &sample.exact, WORK)? != sample.input {
                    return Err(format!("{name} pixel ({x},{y}) CPU/GPU ray inputs differ").into());
                }
                for axis in 0..3 {
                    origin_error[axis] =
                        origin_error[axis].max(sample.origin_rounding_cm[axis].abs());
                    displacement_error[axis] =
                        displacement_error[axis].max(sample.displacement_rounding_cm[axis].abs());
                }
                samples.push(sample);
            }
        }
        if samples[0].input.displacement_q12 == samples[samples.len() - 1].input.displacement_q12 {
            return Err("perspective corner rays must have different directions".into());
        }
        let center = &samples[(HEIGHT / 2 * WIDTH + WIDTH / 2) as usize];
        eprintln!(
            "{name}: origin {cell:?} + {fraction:?} cm; centre source direction {:?}; tracing {} pixels",
            center.source_direction.to_array(),
            samples.len(),
        );
        let inputs: Vec<_> = samples.iter().map(|sample| sample.input).collect();
        let hits = upload.trace_q12(&device, &queue, &inputs)?;
        if hits.len() != samples.len() {
            return Err("compute readback did not return one result per pixel".into());
        }
        // Every pixel runs the CPU oracle, including misses. Parallel CPU
        // validation happens after GPU readback, with one retained snapshot.
        let differences: Vec<_> =
            lithium_core::work::engine().install(Priority::Background, || {
                samples
                    .par_iter()
                    .zip(&hits)
                    .enumerate()
                    .filter_map(|(index, (sample, &hit))| {
                        compare_pixel(&snapshot, window, sample, hit)
                            .err()
                            .map(|reason| (index, reason))
                    })
                    .collect()
            });
        if !differences.is_empty() {
            for (index, reason) in differences.iter().take(8) {
                eprintln!(
                    "{name} mismatch ({},{}): {reason}",
                    *index as u32 % WIDTH,
                    *index as u32 / WIDTH,
                );
            }
            return Err(format!("{name}: {} CPU/GPU pixel mismatches", differences.len()).into());
        }
        let mut materials = [0_usize; 6];
        let mut max_probes = 0;
        for (index, hit) in hits.into_iter().enumerate() {
            let x = index as u32 % WIDTH;
            let y = index as u32 / WIDTH;
            max_probes = max_probes.max(hit.probes);
            let color = match hit.kind() {
                Some(CmStatus::Miss) => {
                    materials[0] += 1;
                    let blend = f64::from(y) / f64::from(HEIGHT - 1);
                    Rgb([9, 15, 25]
                        .map(|channel| (f64::from(channel) + 13.0 * blend).round() as u8))
                }
                Some(CmStatus::Hit) if (1..materials.len() as u32).contains(&hit.material) => {
                    materials[hit.material as usize] += 1;
                    shade(hit)
                }
                _ => {
                    return Err(format!("{name} unresolved pixel ({x},{y}): {hit:?}").into());
                }
            };
            image.put_pixel(x + view_index as u32 * WIDTH, y, color);
        }
        if materials.contains(&0) {
            return Err(
                format!("{name} must show air and every fixture material: {materials:?}").into(),
            );
        }
        verify_metadata(&snapshot, window, &packed, &upload)?;
        eprintln!(
            "{name}: miss/frame/1cm/2cm/4cm/base pixels {materials:?}; maximum probes {max_probes}/{WORK}; zero cell/material/face/status/rational-time mismatches"
        );
        eprintln!(
            "{name}: maximum absolute origin rounding {origin_error:?} cm; displacement rounding {displacement_error:?} cm"
        );
    }
    image.save_with_format(&path, ImageFormat::Png)?;
    eprintln!(
        "Saved {}x{} GPU-hit perspective preview to {}; checked {} pixels against exact quantized CPU rays",
        image.width(),
        image.height(),
        path.display(),
        WIDTH * HEIGHT * 2,
    );
    Ok(())
}
