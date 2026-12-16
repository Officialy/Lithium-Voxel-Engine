//! Verify unlit material output and its exact source records on CPU Vulkan.

use super::frame::capture::{HitReadback, ImageReadback, Pixels, destination, read_bytes};
use super::*;
use glam::UVec2;

#[path = "material/indexed.rs"]
mod indexed;

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_lazy_material_checks_identity_before_allocating_or_reusing() {
    let software = q12_software();
    let device = &software.device;
    let queue = &software.queue;
    let window = window([0; 3], [1; 3]);
    let solid = |key, id| {
        let mut world = world_with_registry(key);
        region(&mut world, window, [0; 3], id);
        world.snapshot()
    };
    let key = RegistryKey([1; 32]);
    let other_key = RegistryKey([2; 32]);
    let a = solid(key, 17);
    let b = solid(key, 23);
    let other = solid(other_key, 17);
    let first = SnapshotGpu::new(device, &packed(&a, window)).unwrap();
    let second = first.with_snapshot(device, &packed(&b, window)).unwrap();
    let wrong = first
        .with_snapshot(device, &packed(&other, window))
        .unwrap();
    assert_eq!(first.revision(), second.revision());
    let mut colors = [[0; 4]; 256];
    colors[17] = [123, 45, 67, 89];
    colors[23] = [91, 2, 3, 4];
    let table = CmMaterialTable::new(key, colors);
    let invalid = CmMaterialTable::new(other_key, colors);
    let mut image = CmImageBatch::new(device, &first, UVec2::ONE, 2).unwrap();
    let hit_buffer = image.hits_buffer().clone();
    let ray = CmRayQ12 {
        cell: [0; 3],
        fraction_q12: [0; 3],
        displacement_q12: [1; 3],
        work: 8192,
        pad0: 0,
        pad1: 0,
    };
    let mut cmd = device.create_command_encoder(&Default::default());
    image.write_and_record(queue, &mut cmd, &[ray]).unwrap();
    queue.submit([cmd.finish()]);
    assert!(image.material().is_none());
    assert!(matches!(
        image.prepare_material(device, &invalid),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    let mut cmd = device.create_command_encoder(&Default::default());
    assert!(image.material().is_none());
    assert!(matches!(
        image.record_materials(&mut cmd),
        Err(CmGpuError::MaterialUninitialized)
    ));
    image.prepare_material(device, &table).unwrap();
    assert!(image.record_materials(&mut cmd).unwrap().belongs_to(&first));
    queue.submit([cmd.finish()]);
    let output = image.material().unwrap();
    let points = output.points_buffer().clone();
    let texture = output.color_texture().clone();
    assert_eq!(
        crate::readback::read_texture_rgba8(device, queue, &texture).unwrap(),
        colors[17]
    );

    assert!(matches!(
        image.rebind_snapshot(device, &wrong),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    let mut cmd = device.create_command_encoder(&Default::default());
    assert!(image.record_materials(&mut cmd).unwrap().belongs_to(&first));
    queue.submit([cmd.finish()]);

    // A new upload with identical metadata must invalidate the points.
    image.rebind_snapshot(device, &second).unwrap();
    let mut cmd = device.create_command_encoder(&Default::default());
    assert!(matches!(
        image.record_materials(&mut cmd),
        Err(CmGpuError::MaterialUninitialized)
    ));
    image.record_uploaded(&mut cmd).unwrap();
    queue.submit([cmd.finish()]);
    assert_eq!(
        crate::readback::read_texture_rgba8(device, queue, &texture).unwrap(),
        colors[17]
    );
    let mut cmd = device.create_command_encoder(&Default::default());
    assert!(
        image
            .record_materials(&mut cmd)
            .unwrap()
            .belongs_to(&second)
    );
    queue.submit([cmd.finish()]);
    assert_eq!(
        crate::readback::read_texture_rgba8(device, queue, &texture).unwrap(),
        colors[23]
    );
    assert_eq!(image.hits_buffer(), &hit_buffer);
    assert_eq!(image.material().unwrap().points_buffer(), &points);
    assert_eq!(image.material().unwrap().color_texture(), &texture);

    // Switch outputs on a consumed trace. The old points were clean, but
    // each new output must fill its own point and image storage.
    assert!(matches!(
        image.prepare_indexed_material(device, queue, &invalid),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    assert_eq!(image.material().unwrap().color_texture(), &texture);
    image
        .prepare_indexed_material(device, queue, &table)
        .unwrap();
    assert!(image.material().is_none());
    let packed = image.indexed_material().unwrap().index_texture().clone();
    assert!(matches!(
        image.prepare_indexed_material(device, queue, &invalid),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    assert!(matches!(
        image.rebind_snapshot(device, &wrong),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    let mut cmd = device.create_command_encoder(&Default::default());
    assert!(
        image
            .record_materials(&mut cmd)
            .unwrap()
            .belongs_to(&second)
    );
    queue.submit([cmd.finish()]);
    assert_eq!(
        crate::readback::read_texture_u32(device, queue, &packed).unwrap(),
        [CmStatus::Hit as u32 | DIAGNOSTIC_INITIAL | (23 << MATERIAL_ID_SHIFT)]
    );
    image.prepare_material(device, &table).unwrap();
    assert!(image.indexed_material().is_none());
    let mut cmd = device.create_command_encoder(&Default::default());
    assert!(
        image
            .record_materials(&mut cmd)
            .unwrap()
            .belongs_to(&second)
    );
    queue.submit([cmd.finish()]);
    assert_eq!(image.hits_buffer(), &hit_buffer);
    let restored = image.material().unwrap().color_texture();
    assert_eq!(
        crate::readback::read_texture_rgba8(device, queue, restored).unwrap(),
        colors[23]
    );
}

struct Capture {
    receipt: Q12TraceReceipt,
    hits: HitReadback,
    points: wgpu::Buffer,
    image: ImageReadback,
}

struct Frame {
    hits: Vec<CmHit>,
    points: Vec<CmSurfacePoint>,
    pixels: Pixels,
}

// Copy before reuse, but allow multiple submissions before the first map.
fn submit(
    software: &Software,
    pass: &CmMaterialPass,
    mut encoder: wgpu::CommandEncoder,
    receipt: Q12TraceReceipt,
) -> Capture {
    let device = &software.device;
    let hits = HitReadback::encode(device, &mut encoder, pass.hits_buffer(), pass.capacity());
    let bytes = pass.points_buffer().size();
    let points = destination(device, bytes);
    encoder.copy_buffer_to_buffer(pass.points_buffer(), 0, &points, 0, bytes);
    let image = ImageReadback::encode(
        device,
        &mut encoder,
        pass.color_texture(),
        pass.status_texture(),
        pass.size(),
    );
    software.queue.submit([encoder.finish()]);
    Capture {
        receipt,
        hits,
        points,
        image,
    }
}

impl Capture {
    fn check(
        self,
        device: &wgpu::Device,
        upload: &SnapshotGpu,
        snapshot: Option<&TreeSnapshot>,
        rays: &[CmRayQ12],
        table: &CmMaterialTable,
        totals: &mut Totals,
    ) -> Frame {
        assert!(self.receipt.belongs_to(upload));
        assert_eq!(self.receipt.registry(), upload.registry());
        assert_eq!(self.receipt.revision(), upload.revision());
        assert_eq!(self.receipt.window(), upload.window());
        assert_eq!(self.receipt.count(), rays.len());
        let hits = self.hits.read(device);
        let points: Vec<CmSurfacePoint> = read_bytes(device, &self.points)
            .as_chunks::<32>()
            .0
            .iter()
            .map(|bytes| bytemuck::pod_read_unaligned(bytes))
            .collect();
        let pixels = self.image.read(device);
        assert_eq!(pixels.rgba.len(), rays.len());
        assert_eq!(pixels.flags.len(), rays.len());
        for (i, &ray) in rays.iter().enumerate() {
            let hit = hits[i];
            match snapshot {
                None => assert_eq!(hit.kind(), Some(CmStatus::InvalidSnapshot)),
                Some(_) if ray.to_exact(upload.window()).is_err() => {
                    assert_eq!(hit.kind(), Some(CmStatus::InvalidRay));
                }
                Some(snapshot) => q12::compare_q12(snapshot, upload.window(), ray, hit, totals),
            }
            surface::check_point(ray, hit, points[i]);
            let expected = material_pixel(hit, points[i], table);
            assert_eq!(
                (pixels.rgba[i], pixels.flags[i]),
                (expected.rgba, expected.status_flags),
                "material pixel {i} for {ray:?} -> {hit:?}"
            );
        }
        Frame {
            hits,
            points,
            pixels,
        }
    }
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_material_registry_recolor_edit_and_resize() {
    let software = q12_software();
    let device = &software.device;
    let queue = &software.queue;
    let encoder = || device.create_command_encoder(&Default::default());
    let window = window([-1; 3], [2; 3]);
    let wall = |registry| {
        let mut world = world_with_registry(registry);
        for y in 0..2 {
            for x in 0..2 {
                region(&mut world, window, [x, y, 0], 17);
                region(&mut world, window, [x, y, 1], 0);
            }
        }
        world
    };
    let a = wall(RegistryKey([0x51; 32])).snapshot();
    let mut world_b = wall(RegistryKey([0xa5; 32]));
    let b = world_b.snapshot();
    assert_eq!(a.revision(), b.revision());
    let upload_a = SnapshotGpu::new(device, &packed(&a, window)).unwrap();
    let upload_b = upload_a.with_snapshot(device, &packed(&b, window)).unwrap();
    let table = |key, color| {
        let mut colors = [[255; 4]; 256];
        colors[17] = color;
        CmMaterialTable::new(key, colors)
    };
    let red = table(a.registry(), [251, 2, 3, 127]);
    let green = table(a.registry(), [5, 241, 7, 0]);
    let blue = table(b.registry(), [11, 13, 251, 255]);
    let small = UVec2::new(17, 9);
    let large = UVec2::new(65, 33);
    let few = surface::perspective(window, small);
    let many = surface::perspective(window, large);
    assert!(matches!(
        CmMaterialPass::new(device, &upload_a, &blue, small, many.len()),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    let mut pass = CmMaterialPass::new(device, &upload_a, &red, small, many.len()).unwrap();
    let mut cmd = encoder();
    assert!(matches!(
        pass.record_materials(&mut cmd),
        Err(CmGpuError::MaterialUninitialized)
    ));
    let receipt = pass.write_and_record(queue, &mut cmd, &few).unwrap();
    let first = submit(&software, &pass, cmd, receipt);
    let hits = pass.hits_buffer().clone();
    let points = pass.points_buffer().clone();
    let color = pass.color_texture().clone();
    let status = pass.status_texture().clone();

    // Rejection must preserve the existing image as well as the next recording.
    assert!(matches!(
        pass.update_table(device, &blue),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    assert!(matches!(
        pass.rebind_snapshot(device, &upload_b, &red),
        Err(CmGpuError::MaterialRegistry { .. })
    ));
    assert!(pass.resize(device, UVec2::new(66, 33)).is_err());
    assert!(pass.resize(device, UVec2::ZERO).is_err());
    let mut cmd = encoder();
    assert!(pass.write_and_record(queue, &mut cmd, &many).is_err());
    let retained = submit(&software, &pass, cmd, first.receipt.clone());
    pass.resize(device, small).unwrap();
    pass.update_table(device, &green).unwrap();
    let mut cmd = encoder();
    let receipt = pass.record_materials(&mut cmd).unwrap();
    let recolored = submit(&software, &pass, cmd, receipt);
    assert_eq!(pass.hits_buffer(), &hits);
    assert_eq!(pass.points_buffer(), &points);
    assert_eq!(pass.color_texture(), &color);
    assert_eq!(pass.status_texture(), &status);

    // The same ID and revision in a different registry require a new trace.
    pass.rebind_snapshot(device, &upload_b, &blue).unwrap();
    let mut cmd = encoder();
    assert!(matches!(
        pass.record_materials(&mut cmd),
        Err(CmGpuError::MaterialUninitialized)
    ));
    let receipt = pass.record_uploaded(&mut cmd).unwrap();
    let switched = submit(&software, &pass, cmd, receipt);
    assert!(!first.receipt.same_snapshot(&switched.receipt));

    pass.resize(device, large).unwrap();
    assert_ne!(pass.hits_buffer(), &hits);
    assert_ne!(pass.points_buffer(), &points);
    let grown_hits = pass.hits_buffer().clone();
    let grown_points = pass.points_buffer().clone();
    let mut cmd = encoder();
    assert!(pass.record_uploaded(&mut cmd).is_err());
    let receipt = pass.write_and_record(queue, &mut cmd, &many).unwrap();
    let grown = submit(&software, &pass, cmd, receipt);

    // Change only the centre ray's first cell. Retrace the retained packets.
    edit(&mut world_b, window, [512, 512, 511], 255);
    let c = world_b.snapshot();
    let upload_c = upload_b.with_snapshot(device, &packed(&c, window)).unwrap();
    pass.rebind_snapshot(device, &upload_c, &blue).unwrap();
    let mut cmd = encoder();
    assert!(matches!(
        pass.record_materials(&mut cmd),
        Err(CmGpuError::MaterialUninitialized)
    ));
    let receipt = pass.record_uploaded(&mut cmd).unwrap();
    let edited = submit(&software, &pass, cmd, receipt);

    pass.resize(device, small).unwrap();
    assert_eq!(pass.hits_buffer(), &grown_hits);
    assert_eq!(pass.points_buffer(), &grown_points);
    let mut cmd = encoder();
    assert!(pass.record_uploaded(&mut cmd).is_err());
    assert!(pass.record_materials(&mut cmd).is_err());
    let receipt = pass.write_and_record(queue, &mut cmd, &few).unwrap();
    let shrunk = submit(&software, &pass, cmd, receipt);

    // Equal-length images can have different pixel-to-packet mappings.
    pass.resize(device, UVec2::new(small.y, small.x)).unwrap();
    let mut cmd = encoder();
    assert!(pass.record_uploaded(&mut cmd).is_err());
    assert!(pass.record_materials(&mut cmd).is_err());
    pass.resize(device, small).unwrap();
    let receipt = pass.write_and_record(queue, &mut cmd, &few).unwrap();
    let restored = submit(&software, &pass, cmd, receipt);

    // A different integer anchor cannot reuse the previous local packets.
    let shifted = packed(&c, super::window([0; 3], [2; 3]));
    let shifted = upload_c.with_snapshot(device, &shifted).unwrap();
    pass.rebind_snapshot(device, &shifted, &blue).unwrap();
    let mut cmd = encoder();
    assert!(pass.record_uploaded(&mut cmd).is_err());
    assert!(pass.record_materials(&mut cmd).is_err());

    let mut totals = Totals::default();
    let first = first.check(device, &upload_a, Some(&a), &few, &red, &mut totals);
    let retained = retained.check(device, &upload_a, Some(&a), &few, &red, &mut totals);
    let recolored = recolored.check(device, &upload_a, Some(&a), &few, &green, &mut totals);
    let switched = switched.check(device, &upload_b, Some(&b), &few, &blue, &mut totals);
    for frame in [&retained, &recolored, &switched] {
        assert_eq!(frame.hits, first.hits);
        assert_eq!(frame.points, first.points);
        assert_eq!(frame.pixels.flags, first.pixels.flags);
    }
    assert_eq!(retained.pixels.rgba, first.pixels.rgba);
    assert_eq!(first.pixels.rgba[0], [251, 2, 3, 127]);
    assert_eq!(recolored.pixels.rgba[0], [5, 241, 7, 0]);
    assert_eq!(switched.pixels.rgba[0], [11, 13, 251, 255]);
    let grown = grown.check(device, &upload_b, Some(&b), &many, &blue, &mut totals);
    let edited = edited.check(device, &upload_c, Some(&c), &many, &blue, &mut totals);
    let shrunk = shrunk.check(device, &upload_c, Some(&c), &few, &blue, &mut totals);
    let restored = restored.check(device, &upload_c, Some(&c), &few, &blue, &mut totals);
    assert_eq!(restored.pixels.rgba, shrunk.pixels.rgba);
    assert_eq!(restored.pixels.flags, shrunk.pixels.flags);
    let center = many.len() / 2;
    assert_eq!(grown.hits[center].material, 17);
    assert_eq!(edited.hits[center].material, 255);
    assert_eq!(edited.pixels.rgba[center], [255; 4]);
    assert_eq!(&shrunk.hits[few.len()..], &edited.hits[few.len()..]);
    assert_eq!(&shrunk.points[few.len()..], &edited.points[few.len()..]);
    assert_eq!(totals.hits, 6 * few.len() + 2 * many.len());
    eprintln!(
        "centimetre material table: {totals:?}, recolor, registry switch, grow, edit, shrink"
    );
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_material_initial_tied_and_unresolved() {
    let software = q12_software();
    let device = &software.device;
    let window = window([0; 3], [2; 3]);
    let mut world = world();
    region(&mut world, window, [0; 3], 0);
    edit(&mut world, window, [1; 3], 255);
    let snapshot = world.snapshot();
    let packed = packed(&snapshot, window);
    let upload = SnapshotGpu::new(device, &packed).unwrap();
    let q = Q12_TICKS_PER_CM as i32;
    let corner = CmRayQ12 {
        cell: [0; 3],
        fraction_q12: [0; 3],
        displacement_q12: [2 * q; 3],
        work: 8192,
        pad0: 0,
        pad1: 0,
    };
    let rays = [
        CmRayQ12 {
            cell: [1; 3],
            ..corner
        },
        corner,
        CmRayQ12 {
            cell: [0, 0, 1],
            displacement_q12: [2 * q, 2 * q, 0],
            ..corner
        },
        CmRayQ12 {
            cell: [10; 3],
            ..corner
        },
        CmRayQ12 {
            cell: [512; 3],
            ..corner
        },
        CmRayQ12 { work: 0, ..corner },
        CmRayQ12 {
            displacement_q12: [0; 3],
            ..corner
        },
    ];
    // A bright zero slot makes accidental air lookups visible.
    let mut colors = [[255; 4]; 256];
    let rgba = [1, 127, 255, 33];
    colors[255] = rgba;
    let table = CmMaterialTable::new(snapshot.registry(), colors);
    let size = UVec2::new(rays.len() as u32, 1);
    let mut pass = CmMaterialPass::new(device, &upload, &table, size, rays.len()).unwrap();
    let mut cmd = device.create_command_encoder(&Default::default());
    let receipt = pass
        .write_and_record(&software.queue, &mut cmd, &rays)
        .unwrap();
    let valid = submit(&software, &pass, cmd, receipt);

    // A distinct upload can have identical metadata and even the same registry.
    let mut words = packed.words().to_vec();
    words[0] = 0;
    let broken = SnapshotGpu::upload(device, &packed, &words).unwrap();
    pass.rebind_snapshot(device, &broken, &table).unwrap();
    let mut cmd = device.create_command_encoder(&Default::default());
    assert!(matches!(
        pass.record_materials(&mut cmd),
        Err(CmGpuError::MaterialUninitialized)
    ));
    let receipt = pass.record_uploaded(&mut cmd).unwrap();
    let invalid = submit(&software, &pass, cmd, receipt);

    let mut totals = Totals::default();
    let valid = valid.check(device, &upload, Some(&snapshot), &rays, &table, &mut totals);
    let invalid = invalid.check(device, &broken, None, &rays, &table, &mut totals);
    let hit = CmStatus::Hit as u32;
    assert_eq!(
        valid.pixels.flags,
        [
            hit | DIAGNOSTIC_INITIAL,
            hit | DIAGNOSTIC_MULTI | (0b010101 << DIAGNOSTIC_FACE_SHIFT),
            hit | DIAGNOSTIC_MULTI | (0b000101 << DIAGNOSTIC_FACE_SHIFT),
            CmStatus::Miss as u32,
            CmStatus::Pending as u32,
            CmStatus::Budget as u32,
            CmStatus::InvalidRay as u32,
        ]
    );
    assert_eq!(&valid.pixels.rgba[..3], &[rgba; 3]);
    assert_eq!(&valid.pixels.rgba[3..], &[[0; 4]; 4]);
    assert_eq!(invalid.pixels.flags, [CmStatus::InvalidSnapshot as u32; 7]);
    assert_eq!(invalid.pixels.rgba, [[0; 4]; 7]);
    eprintln!(
        "centimetre material status: {totals:?}, one invalid ray and seven invalid snapshots"
    );
}
