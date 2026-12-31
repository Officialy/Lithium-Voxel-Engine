//! Render a bounded centimetre fixture using software Vulkan compute hits.
//! Run with one explicit output PNG path. This does not run the legacy app
//! or establish hardware-GPU performance; all geometry comes from Tree64.

#[path = "support/cm_preview.rs"]
mod cm_preview;
#[path = "support/cm_shade.rs"]
mod cm_shade;

use cm_preview::{Result, fixture, software_device};
use cm_shade::shade;
use image::{ImageFormat, Rgb, RgbImage};
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_tree::{ExportLimits, ExportWindow};
use lithium_render::cm_gpu::{CmRay, CmStatus, PackedSnapshot, SnapshotGpu};
use std::path::PathBuf;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;
const WORK: u32 = 8192;

fn camera_rays(window: ExportWindow) -> Result<Vec<CmRay>> {
    let mut rays = Vec::with_capacity((WIDTH * HEIGHT) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let u = i64::from(x) - i64::from(WIDTH / 2);
            let v = i64::from(HEIGHT / 2) - i64::from(y);
            // Orthographic basis vectors are perpendicular to [2,-1,2].
            // All starts are exact quarter-centimetres and both segment
            // endpoints are checked against the exported 1024 cm window.
            let quarter = [1600 + 3 * u + v, 2600 + 4 * v, 1600 - 3 * u + v];
            let origin = RayOrigin::new(
                WorldVoxel::new(quarter.map(|q| q.div_euclid(4)))?,
                quarter.map(|q| q.rem_euclid(4) as f64 * 0.25),
            )?;
            let exact = ExactRay::segment(origin, [256.0, -128.0, 256.0])?;
            let input = CmRay::from_exact(window, &exact, WORK)?;
            let reconstructed = input.to_exact(window)?;
            if reconstructed.origin() != exact.origin()
                || reconstructed.displacement_cm() != exact.displacement_cm()
            {
                return Err("quarter-grid camera adapter changed a ray".into());
            }
            rays.push(input);
        }
    }
    Ok(rays)
}

fn output_path() -> Result<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    let Some(path) = args.next() else {
        return Err("usage: cm_snapshot_preview <output.png>".into());
    };
    if args.next().is_some() {
        return Err("usage: cm_snapshot_preview <output.png>".into());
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
    eprintln!(
        "Geometry: 1 cm cells; 160 cm cubic frame; 1/2/4 cm wide, 136 cm tall, 4 cm deep spindles; 200x200x8 cm base"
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
    let rays = camera_rays(window)?;
    let (device, queue) = software_device(wgpu::Features::empty())?;
    let upload = SnapshotGpu::new(&device, &packed)?;
    let hits = upload.trace(&device, &queue, &rays)?;
    if hits.len() != rays.len() {
        return Err("compute readback did not return one result per pixel".into());
    }
    let mut image = RgbImage::new(WIDTH, HEIGHT);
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
                Rgb([9, 15, 25].map(|channel| (f64::from(channel) + 13.0 * blend).round() as u8))
            }
            Some(CmStatus::Hit) if (1..materials.len() as u32).contains(&hit.material) => {
                materials[hit.material as usize] += 1;
                shade(hit)
            }
            _ => {
                return Err(
                    format!("unexpected compute result at pixel ({x},{y}): {hit:?}").into(),
                );
            }
        };
        image.put_pixel(x, y, color);
    }
    if materials.contains(&0) {
        return Err(format!(
            "preview must show air, frame, all three spindles and base: {materials:?}"
        )
        .into());
    }
    image.save_with_format(&path, ImageFormat::Png)?;
    eprintln!(
        "Saved {}x{} compute-hit preview to {}; miss/frame/1cm/2cm/4cm/base pixels {:?}; maximum probes {max_probes}/{WORK}",
        WIDTH,
        HEIGHT,
        path.display(),
        materials,
    );
    Ok(())
}
