//! Shared immutable fixture and software-only preview helpers.

use image::Rgb;
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{CellBox, Query, TreeLimits, TreeSnapshot, TreeWorld};
use lithium_render::cm_gpu::CmHit;
use std::error::Error;

/// Example-boundary errors retain their concrete source messages.
pub(super) type Result<T> = std::result::Result<T, Box<dyn Error>>;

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

/// Build and verify the frame, base and exact-width spindle geometry.
pub(super) fn fixture() -> Result<TreeSnapshot> {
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

/// Require a Vulkan CPU adapter before requesting a device.
pub(super) fn software_device() -> Result<(wgpu::Device, wgpu::Queue)> {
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

/// Color a previously validated fixture hit from its material and faces.
pub(super) fn shade(hit: CmHit) -> Rgb<u8> {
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
