//! Render a bounded centimetre fixture using software Vulkan compute hits.
//! Run with one explicit output PNG path. This does not run the legacy app
//! or establish hardware-GPU performance; all geometry comes from Tree64.

use image::{ImageFormat, Rgb, RgbImage};
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{
    CellBox, ExportLimits, ExportWindow, Query, TreeLimits, TreeSnapshot, TreeWorld,
};
use lithium_render::cm_gpu::{CmHit, CmRay, CmStatus, PackedSnapshot, SnapshotGpu};
use std::error::Error;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 360;
const WORK: u32 = 8192;
// X position, exact width in centimetres, fixture-only material ID.
const SPINDLES: [(i64, i64, u8); 3] = [(506, 1, 2), (540, 2, 3), (578, 4, 4)];

fn fill(world: &mut TreeWorld, min: [i64; 3], max: [i64; 3], material: u8) -> Result<()> {
    world.fill_box(
        world.snapshot().revision(),
        CellBox::new(min, max)?,
        material,
        500_000,
    )?;
    Ok(())
}

fn fixture() -> Result<TreeSnapshot> {
    let mut world = TreeWorld::new(
        RegistryKey([0x53; 32]),
        TreeLimits {
            leaf_bytes: 32 << 20,
            leaf_entries: 65_536,
            branches: 65_536,
            regions: 8,
            edits: 2048,
        },
    );
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                world.fill_region(world.snapshot().revision(), RegionKey::new([x, y, z])?, 0)?;
            }
        }
    }
    fill(&mut world, [480; 3], [640; 3], 1)?;
    // Three through-windows leave a 160 cm cubic frame with 12 cm beams.
    for (min, max) in [
        ([492, 492, 480], [628, 628, 640]),
        ([480, 492, 492], [640, 628, 628]),
        ([492, 480, 492], [628, 640, 628]),
    ] {
        fill(&mut world, min, max, 0)?;
    }
    for (x, width, material) in SPINDLES {
        fill(&mut world, [x, 492, 480], [x + width, 628, 484], material)?;
    }
    fill(&mut world, [460, 472, 460], [660, 480, 660], 5)?;
    let snapshot = world.snapshot();
    verify_geometry(&snapshot)?;
    Ok(snapshot)
}

fn verify_geometry(snapshot: &TreeSnapshot) -> Result<()> {
    for (x, width, material) in SPINDLES {
        let bounds = CellBox::new([x, 492, 480], [x + width, 628, 484])?;
        let expected = width as u128 * 136 * 4;
        if snapshot.present_count(bounds, 100_000) != Query::Ready(expected)
            || snapshot.voxel(WorldVoxel::new([x, 550, 482])?) != Query::Ready(material)
        {
            return Err(format!("CPU geometry check failed for the {width} cm spindle").into());
        }
    }
    for x in [505, 507] {
        if snapshot.voxel(WorldVoxel::new([x, 550, 482])?) != Query::Ready(0) {
            return Err("the one-centimetre spindle must have air immediately beside it".into());
        }
    }
    let ray = ExactRay::segment(
        RayOrigin::new(WorldVoxel::new([504, 550, 482])?, [0.5; 3])?,
        [8.0, 0.0, 0.0],
    )?;
    match snapshot.raycast(&ray, 2048) {
        Query::Ready(Some(hit)) if hit.cell.cm() == [506, 550, 482] && hit.material == 2 => {}
        result => return Err(format!("CPU one-centimetre ray check failed: {result:?}").into()),
    }
    Ok(())
}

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

fn software_device() -> Result<(wgpu::Device, wgpu::Queue)> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        force_fallback_adapter: true,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))?;
    let info = adapter.get_info();
    // Enforce this before requesting a device; no hardware adapter fallback.
    if info.device_type != wgpu::DeviceType::Cpu || info.backend != wgpu::Backend::Vulkan {
        return Err(format!("software Vulkan CPU adapter required, found {info:?}").into());
    }
    eprintln!(
        "Software Vulkan: {} ({:?}), driver {} {}",
        info.name, info.device_type, info.driver, info.driver_info
    );
    let result = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("centimetre software preview"),
        required_features: wgpu::Features::empty(),
        required_limits: wgpu::Limits::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        trace: wgpu::Trace::Off,
    }))?;
    eprintln!(
        "Device limits: storage binding {} bytes, buffer {} bytes, dispatch {} workgroups",
        result.0.limits().max_storage_buffer_binding_size,
        result.0.limits().max_buffer_size,
        result.0.limits().max_compute_workgroups_per_dimension,
    );
    Ok(result)
}

fn shade(hit: CmHit) -> Rgb<u8> {
    let palette = [
        [0, 0, 0],
        [46, 156, 201],
        [255, 191, 59],
        [245, 105, 95],
        [123, 220, 141],
        [113, 130, 154],
    ];
    let light = 0.48
        + 0.34 * f64::from(hit.normal[1].max(0))
        + 0.14 * f64::from((-hit.normal[0]).max(0))
        + 0.22 * f64::from((-hit.normal[2]).max(0));
    let checker = if hit.material == 5 && (hit.cell[0] / 20 + hit.cell[2] / 20) % 2 == 0 {
        0.86
    } else {
        1.0
    };
    Rgb(palette[hit.material as usize]
        .map(|channel| (f64::from(channel) * light.min(1.0) * checker).round() as u8))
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
    let (device, queue) = software_device()?;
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
