//! Compare queued surface and hit buffers against the identical exact CPU rays.

use super::*;
use crate::cm_camera::PerspectiveQ12;
use glam::UVec2;
use lithium_core::cm_ray::RayOrigin;

const Q: i32 = Q12_TICKS_PER_CM as i32;

// Keep baseline coverage on every CPU ICD. CI repeats these same tests
// with native arithmetic required, so a fallback cannot mask a regression.
pub(super) fn surface_software() -> Software {
    let native = std::env::var_os("LITHIUM_CM_TEST_INT64").is_some();
    let software = if native {
        software_with_features(wgpu::Features::SHADER_INT64)
    } else {
        software()
    };
    assert_eq!(
        software
            .device
            .features()
            .contains(wgpu::Features::SHADER_INT64),
        native
    );
    eprintln!("Q12 surface SHADER_INT64 enabled: {native}");
    software
}

struct Capture {
    receipt: Q12TraceReceipt,
    readback: wgpu::Buffer,
}

// Preserve both mutable outputs before the next submission reuses them.
// Read the whole point buffer so a shrink can also check inactive lanes.
fn submit(
    software: &Software,
    batch: &mut Q12Batch,
    pass: &CmSurfacePass,
    input: Option<&[CmRayQ12]>,
) -> Capture {
    let mut encoder = software.device.create_command_encoder(&Default::default());
    let receipt = match input {
        Some(rays) => pass.write_and_record(batch, &software.queue, &mut encoder, rays),
        None => pass.record_uploaded(batch, &mut encoder),
    }
    .unwrap();
    let hits = (batch.active_count() * size_of::<CmHit>()) as u64;
    let points = pass.points_buffer().size();
    let readback = software.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cm exact hits and reconstructed points"),
        size: hits + points,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_buffer_to_buffer(batch.hits_buffer(), 0, &readback, 0, hits);
    encoder.copy_buffer_to_buffer(pass.points_buffer(), 0, &readback, hits, points);
    software.queue.submit([encoder.finish()]);
    Capture { receipt, readback }
}

impl Capture {
    fn check(
        self,
        device: &wgpu::Device,
        upload: &SnapshotGpu,
        snapshot: Option<&TreeSnapshot>,
        rays: &[CmRayQ12],
        totals: &mut Totals,
    ) -> Vec<CmSurfacePoint> {
        assert!(self.receipt.belongs_to(upload));
        assert_eq!(self.receipt.count(), rays.len());
        assert_eq!(self.receipt.window(), upload.window());
        if let Some(snapshot) = snapshot {
            assert_eq!(self.receipt.registry(), snapshot.registry());
            assert_eq!(self.receipt.revision(), snapshot.revision());
        }
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        self.readback
            .map_async(wgpu::MapMode::Read, .., move |result| {
                let _ = sender.send(result);
            });
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        receiver.recv().unwrap().unwrap();
        let view = self.readback.slice(..).get_mapped_range().unwrap();
        let (hits, points) = view.split_at(rays.len() * size_of::<CmHit>());
        let hits: &[CmHit] = bytemuck::cast_slice(hits);
        let points: &[CmSurfacePoint] = bytemuck::cast_slice(points);
        for (index, &ray) in rays.iter().enumerate() {
            let hit = hits[index];
            match snapshot {
                None => assert_eq!(hit.kind(), Some(CmStatus::InvalidSnapshot)),
                Some(_) if ray.to_exact(upload.window()).is_err() => {
                    assert_eq!(hit.kind(), Some(CmStatus::InvalidRay));
                }
                Some(snapshot) => q12::compare_q12(snapshot, upload.window(), ray, hit, totals),
            }
            check_point(ray, hit, points[index]);
        }
        points.to_vec()
    }
}

pub(super) fn check_point(ray: CmRayQ12, hit: CmHit, point: CmSurfacePoint) {
    assert_eq!(point, surface_point(ray, hit), "{ray:?} -> {hit:?}");
    assert_eq!(point.status, hit.status);
    if hit.kind() != Some(CmStatus::Hit) {
        assert_eq!(point.position(), None);
        assert_eq!(
            (point.position_q12, point.normal, point.material),
            ([0; 3], [0; 3], 0)
        );
        return;
    }
    assert_eq!((point.normal, point.material), (hit.normal, hit.material));
    for (axis, tick) in point.position().unwrap().into_iter().enumerate() {
        // Bound the error against the exact rational without reproducing
        // either implementation's rounding algorithm.
        let start = ray.cell[axis] * Q + ray.fraction_q12[axis] as i32;
        let den = i64::from(hit.t_den);
        let delta = i64::from(ray.displacement_q12[axis]);
        let residual = i64::from(tick - start) * den - delta * i64::from(hit.t_num);
        assert!(2 * residual.abs() <= den, "{ray:?} -> {point:?}");
        if 2 * residual.abs() == den {
            assert_eq!(residual.signum(), delta.signum());
        }
        if hit.normal[axis] != 0 {
            let plane = hit.cell[axis] + i32::from(hit.normal[axis] > 0);
            assert_eq!(tick, plane * Q);
            assert_eq!(residual, 0);
        }
    }
}

pub(super) fn perspective(window: ExportWindow, size: UVec2) -> Vec<CmRayQ12> {
    let origin = RayOrigin::new(point(window, [512, 512, 864]), [0.5, 0.25, 0.75]).unwrap();
    let camera = crate::Camera {
        fov_x: 60.0_f32.to_radians(),
        ..Default::default()
    };
    let view = PerspectiveQ12::new(window, origin, camera, size, 680.0).unwrap();
    (0..size.x * size.y)
        .map(|i| {
            view.sample(UVec2::new(i % size.x, i / size.x), 8192)
                .unwrap()
                .input
        })
        .collect()
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_surface_perspective_edit_growth_and_shrink() {
    let software = surface_software();
    let device = &software.device;
    let window = window([-WORLD_LIMIT_CM / 512; 3], [2; 3]);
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
    let mut world = wall(RegistryKey([0x51; 32]));
    let before = world.snapshot();
    let original = SnapshotGpu::new(device, &packed(&before, window)).unwrap();
    let small = perspective(window, UVec2::new(21, 13));
    let large = perspective(window, UVec2::new(33, 17));
    let mut batch = Q12Batch::new(device, &original, small.len(), small.len()).unwrap();
    let mut pass = CmSurfacePass::new(device, &batch).unwrap();
    let first = submit(&software, &mut batch, &pass, Some(&small));
    let old_buffer = pass.points_buffer().clone();
    let mut rejected = device.create_command_encoder(&Default::default());
    batch.grow(device, large.len()).unwrap();
    assert!(matches!(
        pass.write_and_record(&mut batch, &software.queue, &mut rejected, &small),
        Err(CmGpuError::SurfaceBinding)
    ));
    pass.rebind(device, &batch).unwrap();
    assert!(matches!(
        pass.record_uploaded(&batch, &mut rejected),
        Err(CmGpuError::BatchUninitialized)
    ));
    batch.set_count(device, large.len()).unwrap();
    assert!(matches!(
        pass.write_and_record(&mut batch, &software.queue, &mut rejected, &large),
        Err(CmGpuError::SurfaceBinding)
    ));
    pass.rebind(device, &batch).unwrap();
    let grown = pass.points_buffer().clone();
    assert_ne!(old_buffer, grown);
    let full = submit(&software, &mut batch, &pass, Some(&large));

    // Cut out the centre ray's first cell on the z=512 region boundary.
    edit(&mut world, window, [512, 512, 511], 0);
    let after = world.snapshot();
    let edited = original
        .with_snapshot(device, &packed(&after, window))
        .unwrap();
    batch.rebind_snapshot(device, &edited).unwrap();
    let cut = submit(&software, &mut batch, &pass, None);
    assert!(!full.receipt.same_snapshot(&cut.receipt));
    assert_eq!(pass.points_buffer(), &grown);

    batch.rebind_snapshot(device, &original).unwrap();
    batch.set_count(device, small.len()).unwrap();
    assert!(matches!(
        pass.record_uploaded(&batch, &mut rejected),
        Err(CmGpuError::SurfaceBinding)
    ));
    pass.rebind(device, &batch).unwrap();
    assert_eq!(pass.points_buffer(), &grown);
    let shrunk = submit(&software, &mut batch, &pass, Some(&small));
    assert!(shrunk.receipt.same_snapshot(&first.receipt));

    // Identical points and revision, but material 17 is scoped to a new registry.
    let other = wall(RegistryKey([0xa5; 32])).snapshot();
    let changed = original
        .with_snapshot(device, &packed(&other, window))
        .unwrap();
    batch.rebind_snapshot(device, &changed).unwrap();
    let switched = submit(&software, &mut batch, &pass, None);
    assert_eq!(first.receipt.revision(), switched.receipt.revision());
    assert_ne!(first.receipt.registry(), switched.receipt.registry());
    assert!(!first.receipt.same_snapshot(&switched.receipt));

    let mut totals = Totals::default();
    let first = first.check(device, &original, Some(&before), &small, &mut totals);
    let full = full.check(device, &original, Some(&before), &large, &mut totals);
    let cut = cut.check(device, &edited, Some(&after), &large, &mut totals);
    let shrunk = shrunk.check(device, &original, Some(&before), &small, &mut totals);
    let switched = switched.check(device, &changed, Some(&other), &small, &mut totals);
    assert_eq!(switched, shrunk);
    let centre = large.len() / 2;
    assert_eq!(full[centre].position_q12[2], 512 * Q);
    assert_eq!(cut[centre].position_q12[2], 511 * Q);
    assert_eq!(&shrunk[..small.len()], &first[..]);
    assert_eq!(&shrunk[small.len()..], &cut[small.len()..]);
    assert_eq!(totals.hits, 3 * small.len() + 2 * large.len());
    eprintln!(
        "centimetre surface perspective: {totals:?}, 21x13 -> 33x17 -> edit -> 21x13 -> registry switch"
    );
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_surface_seams_rounding_and_unresolved_statuses() {
    use CmSurfaceKind::*;

    let software = surface_software();
    let device = &software.device;
    let window = window([-1; 3], [2; 3]);
    let mut world = world();
    for root in [[0; 3], [1, 0, 0], [0, 0, 1], [0, 1, 1], [1; 3]] {
        region(&mut world, window, root, 0);
    }
    edit(&mut world, window, [1023; 3], 255);
    edit(&mut world, window, [511, 201, 201], 42);
    edit(&mut world, window, [1, 0, 0], 7);
    let snapshot = world.snapshot();
    let packed = packed(&snapshot, window);
    let upload = SnapshotGpu::new(device, &packed).unwrap();
    let packet = |cell, fraction_q12, displacement_q12| CmRayQ12 {
        cell,
        fraction_q12,
        displacement_q12,
        work: 8192,
        pad0: 0,
        pad1: 0,
    };
    let max = 1024 * Q;
    let seam = [512, 201, 201];
    let initial = packet(seam, [0, 128, 64], [-1, 0, 0]);
    let rays = [
        packet([0; 3], [0; 3], [max; 3]),
        packet([0; 3], [0; 3], [max - 2, max - 1, max]),
        packet([512, 202, 202], [3, 7, 11], [-6, -14, -22]),
        initial,
        packet(seam, [1, 2048, 2048], [-2, 1, -1]),
        packet(seam, [3, 2048, 2048], [-4, 1023, -1023]),
        packet([0; 3], [4093, 0, 2], [4, 1535, -2]),
        packet(seam, [3, 2048, 2048], [-3, 0, 0]),
        packet([10, 513, 10], [0; 3], [1, 0, 0]),
        CmRayQ12 { work: 0, ..initial },
        packet([0; 3], [0; 3], [i32::MIN, 0, 0]),
    ];
    let mut batch = Q12Batch::new(device, &upload, rays.len(), rays.len()).unwrap();
    let mut pass = CmSurfacePass::new(device, &batch).unwrap();
    let good = submit(&software, &mut batch, &pass, Some(&rays));

    // The second upload has identical metadata but an invalid magic word.
    let mut words = packed.words().to_vec();
    words[0] = 0;
    let broken = SnapshotGpu::upload(device, &packed, &words).unwrap();
    let mut second = Q12Batch::new(device, &broken, rays.len(), rays.len()).unwrap();
    let mut rejected = device.create_command_encoder(&Default::default());
    assert!(matches!(
        pass.write_and_record(&mut second, &software.queue, &mut rejected, &rays),
        Err(CmGpuError::SurfaceBinding)
    ));
    pass.rebind(device, &second).unwrap();
    assert!(matches!(
        pass.record_uploaded(&second, &mut rejected),
        Err(CmGpuError::BatchUninitialized)
    ));
    let bad = submit(&software, &mut second, &pass, Some(&rays));
    assert_eq!(good.receipt.revision(), bad.receipt.revision());
    assert_eq!(good.receipt.registry(), bad.receipt.registry());
    assert!(!good.receipt.same_snapshot(&bad.receipt));

    let mut totals = Totals::default();
    let points = good.check(device, &upload, Some(&snapshot), &rays, &mut totals);
    assert_eq!(
        points.iter().map(CmSurfacePoint::kind).collect::<Vec<_>>(),
        [
            MultiFace, Face, MultiFace, Initial, Face, Face, Face, Miss, Pending, Budget,
            InvalidRay
        ]
    );
    assert_eq!(points[0].position(), Some([1023 * Q; 3]));
    assert_eq!(points[2].normal, [1; 3]);
    assert_eq!(
        points[4].position(),
        Some([512 * Q, 201 * Q + 2049, 201 * Q + 2047])
    );
    assert_eq!(points[6].position(), Some([Q, 1151, 0]));
    let broken = bad.check(device, &broken, None, &rays, &mut totals);
    assert!(broken.iter().all(|p| p.kind() == InvalidSnapshot));
    eprintln!(
        "centimetre surface seams: {totals:?}, one invalid ray and {} invalid snapshot results",
        broken.len()
    );
}
