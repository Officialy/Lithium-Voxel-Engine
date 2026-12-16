//! Reusable wide batches and surface points: retained packets, geometry-only
//! retracing, world-edge translation, count changes and growth.

use super::frame::capture::{HitReadback, destination, read_bytes};
use super::*;
use lithium_core::cm_ray::{ExactRay, RayOrigin};

pub(super) const LIMITS: ExportLimits = ExportLimits {
    roots: 24,
    branches: 16,
    child_refs: 1024,
    leaves: 4,
    leaf_bytes: 4096,
};
pub(super) const WORDS: usize = 1 << 16;
// Local cell of the single mixed leaf's solid voxel.
const LEAF: [i32; 3] = [5000, 100, 100];

// A 24-root X row: air everywhere, solid root 20, unknown root 22 and
// one voxel of `leaf` material in root 9.
pub(super) fn row(grid: ExportWindow, leaf: u8) -> TreeSnapshot {
    let mut tree = TreeWorld::new(
        RegistryKey([0x2b; 32]),
        TreeLimits {
            regions: 24,
            branches: 64,
            leaf_entries: 8,
            leaf_bytes: 8192,
            edits: 8,
        },
    );
    for x in (0..24).filter(|&x| x != 22) {
        region(&mut tree, grid, [x, 0, 0], if x == 20 { 4 } else { 0 });
    }
    edit(&mut tree, grid, LEAF, leaf);
    tree.snapshot()
}

pub(super) fn packets(grid: ExportWindow) -> Vec<WideRayQ12> {
    let segment = |cell: [i32; 3], fraction: [f64; 3], delta: [f64; 3], work| {
        let origin = RayOrigin::new(point(grid, cell), fraction).unwrap();
        let exact = ExactRay::segment(origin, delta).unwrap();
        WideRayQ12::from_exact(grid, &exact, work).unwrap()
    };
    let edge = 24.0 * 512.0;
    vec![
        // Full window length, skipping 20 air roots before the solid one.
        segment([0, 256, 256], [0.0, 0.25, 0.75], [edge, 0.0, 0.0], 64),
        // Enters the mixed leaf's voxel through its minimum X face.
        segment([4990, 100, 100], [0.5; 3], [20.0, 0.0, 0.0], 64),
        // Stays in known air and misses.
        segment([100, 300, 300], [0.0; 3], [100.0, 0.0, 0.0], 64),
        // The full-length ray with one probe too few.
        segment([0, 256, 256], [0.0, 0.25, 0.75], [edge, 0.0, 0.0], 0),
        // Starts in the unknown root.
        segment([11300, 100, 100], [0.0; 3], [10.0, 0.0, 0.0], 64),
        // Positive travel from the solid root's minimum plane hits at once.
        segment([10240, 50, 50], [0.0; 3], [3.0, 2.0, 0.0], 64),
        // Negative travel from that plane owns the air cell below it.
        segment([10240, 50, 50], [0.0; 3], [-3.0, 2.0, 0.0], 64),
    ]
}

struct Frame {
    hits: Vec<CmHit>,
    points: Vec<CmSurfacePoint>,
}

// Copy the active records recorded into `encoder`, submit and read back.
fn finish(
    software: &Software,
    mut encoder: wgpu::CommandEncoder,
    batch: &WideQ12Batch,
    pass: &WideSurfacePass,
    count: usize,
) -> Frame {
    let Software { device, queue } = software;
    let hits = HitReadback::encode(device, &mut encoder, batch.hits_buffer(), count);
    let points = destination(device, count as u64 * 32);
    encoder.copy_buffer_to_buffer(pass.points_buffer(), 0, &points, 0, count as u64 * 32);
    queue.submit([encoder.finish()]);
    let hits = hits.read(device);
    let points = read_bytes(device, &points)
        .as_chunks::<32>()
        .0
        .iter()
        .map(|bytes| bytemuck::pod_read_unaligned(bytes))
        .collect();
    Frame { hits, points }
}

fn check(frame: &Frame, packets: &[WideRayQ12], reference: &[CmHit]) {
    assert_eq!(frame.hits, reference[..frame.hits.len()]);
    for ((&packet, &hit), point) in packets.iter().zip(&frame.hits).zip(&frame.points) {
        assert_eq!(*point, wide_surface_point(packet, hit));
    }
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_wide_batch_and_surface_reuse_retained_packets() {
    let software = q12_software();
    let device = &software.device;
    let queue = &software.queue;
    let edge = WORLD_LIMIT_CM / 512;
    let near_grid = window([-12, -1, -1], [24, 1, 1]);
    let far_grid = window([edge - 24, edge - 1, -edge], [24, 1, 1]);
    let near_export = row(near_grid, 6).export(near_grid, LIMITS).unwrap();
    let near = WideSnapshotGpu::new(device, &near_export, WORDS);
    if !device.features().contains(wgpu::Features::SHADER_INT64) {
        assert!(matches!(near, Err(CmGpuError::Int64Required)));
        return;
    }
    let near = near.unwrap();
    let far_export = row(far_grid, 6).export(far_grid, LIMITS).unwrap();
    let edited_export = row(far_grid, 9).export(far_grid, LIMITS).unwrap();
    let far = near.with_snapshot(device, &far_export, WORDS).unwrap();
    let edited = near.with_snapshot(device, &edited_export, WORDS).unwrap();
    // Replacement uploads reuse the compiled pipeline.
    assert!(far.pipeline == near.pipeline && edited.pipeline == near.pipeline);
    assert_eq!((far.window(), edited.window()), (far_grid, far_grid));

    let input = packets(near_grid);
    assert_eq!(input, packets(far_grid), "local packets are anchor-free");
    let reference = near.trace(device, queue, &input).unwrap();
    let statuses = reference.iter().map(|hit| hit.kind()).collect::<Vec<_>>();
    use CmStatus::*;
    assert_eq!(
        statuses,
        [Hit, Hit, Miss, Budget, Pending, Hit, Miss]
            .map(Some)
            .to_vec()
    );
    assert_eq!(
        (reference[0].cell, reference[0].normal),
        ([10240, 256, 256], [-1, 0, 0])
    );
    assert_eq!((reference[1].cell, reference[1].material), (LEAF, 6));
    assert_eq!(
        (reference[5].cell, reference[5].normal, reference[5].t_num),
        ([10240, 50, 50], [0; 3], 0)
    );
    assert_eq!(reference[3].probes, 0);

    let mut batch = WideQ12Batch::new(device, &near, 8, input.len()).unwrap();
    let mut pass = WideSurfacePass::new(device, &batch).unwrap();
    let mut encoder = device.create_command_encoder(&Default::default());
    let receipt = pass
        .write_and_record(&mut batch, queue, &mut encoder, &input)
        .unwrap();
    let frame = finish(&software, encoder, &batch, &pass, receipt.count());
    assert!(receipt.belongs_to(&near) && !receipt.belongs_to(&far));
    assert_eq!((receipt.window(), receipt.count()), (near_grid, 7));
    check(&frame, &input, &reference);
    assert_eq!(
        frame.points[0].position(),
        Some([10240 * 4096, 256 * 4096 + 1024, 256 * 4096 + 3072])
    );

    // World-edge translation: the changed window needs a fresh upload of
    // the same local packets, then every record and point is identical.
    batch.rebind_snapshot(device, &far).unwrap();
    let mut encoder = device.create_command_encoder(&Default::default());
    assert!(matches!(
        batch.record_uploaded(&mut encoder),
        Err(CmGpuError::BatchUninitialized)
    ));
    let translated = pass
        .write_and_record(&mut batch, queue, &mut encoder, &input)
        .unwrap();
    let far_frame = finish(&software, encoder, &batch, &pass, translated.count());
    assert!(translated.belongs_to(&far) && !translated.same_snapshot(&receipt));
    assert_eq!(far_frame.hits, frame.hits);
    assert_eq!(far_frame.points, frame.points);

    // A same-window geometry update retraces retained packets without upload.
    batch.rebind_snapshot(device, &edited).unwrap();
    let mut encoder = device.create_command_encoder(&Default::default());
    let retraced = pass.record_uploaded(&batch, &mut encoder).unwrap();
    let edited_frame = finish(&software, encoder, &batch, &pass, retraced.count());
    assert_eq!(retraced.revision(), edited_export.revision());
    let edited_reference = edited.trace(device, queue, &input).unwrap();
    assert_eq!(edited_reference[1].material, 9);
    check(&edited_frame, &input, &edited_reference);

    // A smaller active count reuses the prefix after an explicit rebind.
    batch.set_count(device, 3).unwrap();
    let mut encoder = device.create_command_encoder(&Default::default());
    assert!(matches!(
        pass.record_uploaded(&batch, &mut encoder),
        Err(CmGpuError::SurfaceBinding)
    ));
    pass.rebind(device, &batch).unwrap();
    let prefix = pass.record_uploaded(&batch, &mut encoder).unwrap();
    let prefix_frame = finish(&software, encoder, &batch, &pass, prefix.count());
    assert_eq!(prefix.count(), 3);
    check(&prefix_frame, &input, &edited_reference);

    // Growth discards uploaded packets and stale downstream bindings.
    batch.set_count(device, input.len()).unwrap();
    batch.grow(device, 64).unwrap();
    assert_eq!(batch.capacity(), 64);
    let mut encoder = device.create_command_encoder(&Default::default());
    assert!(matches!(
        batch.record_uploaded(&mut encoder),
        Err(CmGpuError::BatchUninitialized)
    ));
    assert!(matches!(
        pass.write_and_record(&mut batch, queue, &mut encoder, &input),
        Err(CmGpuError::SurfaceBinding)
    ));
    pass.rebind(device, &batch).unwrap();
    let grown = pass
        .write_and_record(&mut batch, queue, &mut encoder, &input)
        .unwrap();
    let grown = finish(&software, encoder, &batch, &pass, grown.count());
    check(&grown, &input, &edited_reference);
    eprintln!("Wide batch reuse: 7 records, translated, retraced, prefix 3, grown to 64");
}
