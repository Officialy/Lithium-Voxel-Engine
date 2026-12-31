//! Native Q12 limits and isolation from the V1 query pipeline.

use super::*;
use crate::cm_gpu::wide::WIDE_VERSION;
use lithium_core::cm_ray::{ExactRay, RayOrigin};

const LIMITS: ExportLimits = ExportLimits {
    roots: 24 * 24 * 24,
    branches: 16,
    child_refs: 1024,
    leaves: 4,
    leaf_bytes: 4096,
};

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_wide_q12_requires_int64_and_preserves_far_ties() {
    let Software { device, queue } = q12_software();
    let grid = window([-12; 3], [24; 3]);
    let mut tree = TreeWorld::new(
        RegistryKey([0x24; 32]),
        TreeLimits {
            regions: 48,
            branches: 64,
            leaf_entries: 8,
            leaf_bytes: 8192,
            edits: 8,
        },
    );
    // A thin diagonal corridor ends in a solid root. The X axis is
    // entirely air. All remaining roots are unknown, including [1,0,1].
    for i in 0..24 {
        region(&mut tree, grid, [i; 3], if i == 23 { 7 } else { 0 });
        if i != 0 {
            region(&mut tree, grid, [i, 0, 0], 0);
        }
    }
    // One mixed palette leaf in known air checks V2 leaf decoding.
    region(&mut tree, grid, [0, 1, 0], 0);
    edit(&mut tree, grid, [100, 700, 100], 5);
    edit(&mut tree, grid, [101, 700, 100], 9);
    let scene = tree.snapshot();
    let export = scene.export(grid, LIMITS).unwrap();
    assert_eq!(export.leaves().len(), 1);
    let words = snapshot::pack_words(&export, usize::MAX, WIDE_VERSION)
        .unwrap()
        .len();
    let gpu = WideSnapshotGpu::new(&device, &export, words);
    if !device.features().contains(wgpu::Features::SHADER_INT64) {
        assert!(matches!(gpu, Err(CmGpuError::Int64Required)));
        return;
    }
    let gpu = gpu.unwrap();
    assert!(matches!(
        WideSnapshotGpu::new(&device, &export, words - 1),
        Err(CmGpuError::WordBudget)
    ));
    let origin = RayOrigin::new(point(grid, [0; 3]), [0.0; 3]).unwrap();
    let packet = |delta, work| {
        let exact = ExactRay::segment(origin, delta).unwrap();
        let input = WideRayQ12::from_exact(grid, &exact, work).unwrap();
        assert_eq!(input.to_exact(grid).unwrap().displacement_cm(), delta);
        input
    };
    let edge = 24.0 * 512.0;
    let tick = 1.0 / f64::from(Q12_TICKS_PER_CM);
    let diagonal = packet([edge; 3], 24);
    let inputs = [
        diagonal,
        packet([edge; 3], 23),
        packet([edge, edge - tick, edge], 24),
        packet([edge, 0.0, 0.0], 24),
    ];
    let hits = gpu.trace(&device, &queue, &inputs).unwrap();
    let [hit, short, pending, miss] = hits.as_slice() else {
        panic!("expected four wide results");
    };
    assert_eq!(hit.kind(), Some(CmStatus::Hit));
    assert_eq!((hit.material, hit.probes), (7, 24));
    assert_eq!(hit.cell, [23 * 512; 3]);
    assert_eq!(hit.normal, [-1; 3]);
    let root = 512 * Q12_TICKS_PER_CM;
    assert_eq!((hit.t_num, hit.t_den), (23 * root, 24 * root));
    assert!(u64::from(hit.t_num) * u64::from(hit.t_den) > 1 << 44);
    assert_eq!((short.kind(), short.probes), (Some(CmStatus::Budget), 23));
    assert_eq!(
        (pending.kind(), pending.probes),
        (Some(CmStatus::Pending), 2)
    );
    assert_eq!(pending.cell, [512, 511, 512]);
    assert_eq!((miss.kind(), miss.probes), (Some(CmStatus::Miss), 24));

    let leaf_rays = [100, 101].map(|x| {
        let origin = RayOrigin::new(point(grid, [x, 600, 100]), [0.5, 0.0, 0.5]).unwrap();
        ExactRay::segment(origin, [0.0, 200.0, 0.0]).unwrap()
    });
    let leaf_inputs = leaf_rays
        .each_ref()
        .map(|exact| WideRayQ12::from_exact(grid, exact, 64).unwrap());
    let leaf_hits = gpu.trace(&device, &queue, &leaf_inputs).unwrap();
    for ((exact, hit), (x, material)) in leaf_rays.iter().zip(&leaf_hits).zip([(100, 5), (101, 9)])
    {
        assert_eq!(hit.kind(), Some(CmStatus::Hit));
        assert_eq!((hit.cell, hit.material), ([x, 700, 100], material));
        assert_eq!((hit.normal, 2 * hit.t_num), ([0, -1, 0], hit.t_den));
        let probes = hit.probes as usize;
        let Query::Ready(Some(cpu)) = scene.raycast(exact, probes) else {
            panic!("CPU trace did not resolve with the GPU probe count");
        };
        assert_eq!(
            (cpu.cell, u32::from(cpu.material)),
            (point(grid, [x, 700, 100]), material)
        );
        assert_eq!(scene.raycast(exact, probes - 1), Query::BudgetExceeded);
    }

    let mut bad = [diagonal; 7];
    bad[0].0.displacement_q12[0] += 1;
    bad[1].0.displacement_q12[1] = i32::MIN;
    bad[2].0.fraction_q12[2] = Q12_TICKS_PER_CM;
    bad[3].0.cell[0] = i32::MAX;
    bad[4].0.pad1 = 1;
    bad[5].0.displacement_q12 = [0; 3];
    bad[6].0.fraction_q12[0] = 1;
    assert!(bad.iter().all(|input| input.to_exact(grid).is_err()));
    let rejected = gpu.trace(&device, &queue, &bad).unwrap();
    assert_eq!(rejected.len(), bad.len());
    for result in rejected {
        assert_eq!(
            (result.kind(), result.probes),
            (Some(CmStatus::InvalidRay), 0)
        );
    }

    // A matching root count alone cannot admit an oversized axis.
    let mut oversized = snapshot::pack_words(&export, words, WIDE_VERSION).unwrap();
    oversized[4..7].copy_from_slice(&[32, 18, 24]);
    let invalid_grid = WideSnapshotGpu::upload(&device, &export, &oversized).unwrap();

    // Use a single root and short ray so that only the version differs.
    let small = window([-12; 3], [1; 3]);
    let export = scene.export(small, LIMITS).unwrap();
    let v1 = PackedSnapshot::new(&export, HEADER_WORDS + 1).unwrap();
    let v2 = snapshot::pack_words(&export, HEADER_WORDS + 1, WIDE_VERSION).unwrap();
    let input = packet([1.0; 3], 1);
    let wrong = WideSnapshotGpu::upload(&device, &export, v1.words()).unwrap();
    let legacy = SnapshotGpu::upload(&device, &v1, &v2).unwrap();
    for result in [
        invalid_grid.trace(&device, &queue, &[input]).unwrap()[0],
        wrong.trace(&device, &queue, &[input]).unwrap()[0],
        legacy.trace_q12(&device, &queue, &[input.0]).unwrap()[0],
    ] {
        assert_eq!(
            (result.kind(), result.probes),
            (Some(CmStatus::InvalidSnapshot), 0)
        );
    }
    eprintln!("Wide Q12 native records: 6 resolved, 7 malformed rays, 3 invalid snapshots");
}
