//! Deliberately ignored validation on a CPU Vulkan adapter. The adapter is
//! checked before creating a device; these tests never select hardware GPUs.

use super::*;
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_leaf::{CompressedLeaf, DenseLeaf, LeafCodec};
use lithium_core::cm_scale::WORLD_LIMIT_CM;
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{
    CellBox, ExportLimits, ExportWindow, Query, TreeLimits, TreeSnapshot, TreeWorld,
};

#[path = "gpu_tests/codecs.rs"]
mod codecs;
#[path = "gpu_tests/corruption.rs"]
mod corruption;
#[path = "gpu_tests/frame.rs"]
mod frame;
#[path = "gpu_tests/material.rs"]
mod material;
#[path = "gpu_tests/q12.rs"]
mod q12;
#[path = "gpu_tests/surface.rs"]
mod surface;
#[path = "gpu_tests/wide.rs"]
mod wide;
#[path = "gpu_tests/wide_frame.rs"]
mod wide_frame;
#[path = "gpu_tests/wide_material.rs"]
mod wide_material;

struct Software {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn software() -> Software {
    software_with_features(wgpu::Features::empty())
}

fn software_with_features(required_features: wgpu::Features) -> Software {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        force_fallback_adapter: true,
        compatible_surface: None,
        apply_limit_buckets: false,
    }))
    .expect("software Vulkan adapter required by this ignored test");
    let info = adapter.get_info();
    assert_eq!(info.backend, wgpu::Backend::Vulkan);
    assert_eq!(info.device_type, wgpu::DeviceType::Cpu, "{info:?}");
    eprintln!("centimetre software Vulkan adapter: {info:?}");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("centimetre software parity tests"),
        required_features,
        required_limits: wgpu::Limits::default(),
        experimental_features: wgpu::ExperimentalFeatures::disabled(),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        trace: wgpu::Trace::Off,
    }))
    .expect("software Vulkan device");
    Software { device, queue }
}

// Keep baseline coverage on every CPU ICD. CI repeats these same tests
// with native arithmetic required, so a fallback cannot mask a regression.
fn q12_software() -> Software {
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
    eprintln!("Q12 trace SHADER_INT64 enabled: {native}");
    software
}

fn world() -> TreeWorld {
    world_with_registry(RegistryKey([0x51; 32]))
}

fn world_with_registry(registry: RegistryKey) -> TreeWorld {
    TreeWorld::new(
        registry,
        TreeLimits {
            leaf_bytes: 16 << 20,
            leaf_entries: 65_536,
            branches: 65_536,
            regions: 8,
            edits: 300_000,
        },
    )
}

fn window(min: [i64; 3], dims: [u32; 3]) -> ExportWindow {
    ExportWindow::new(RegionKey::new(min).unwrap(), dims).unwrap()
}

fn point(window: ExportWindow, local: [i32; 3]) -> WorldVoxel {
    WorldVoxel::new(std::array::from_fn(|axis| {
        window.anchor_cm()[axis] + i64::from(local[axis])
    }))
    .unwrap()
}

fn region(world: &mut TreeWorld, window: ExportWindow, local: [i64; 3], material: u8) {
    let key = RegionKey::new(std::array::from_fn(|axis| {
        window.anchor_cm()[axis] / 512 + local[axis]
    }))
    .unwrap();
    world
        .fill_region(world.snapshot().revision(), key, material)
        .unwrap();
}

fn edit(world: &mut TreeWorld, window: ExportWindow, local: [i32; 3], material: u8) {
    world
        .edit(
            world.snapshot().revision(),
            &[(point(window, local), material)],
        )
        .unwrap();
}

fn packed(snapshot: &TreeSnapshot, window: ExportWindow) -> PackedSnapshot {
    let export = snapshot
        .export(
            window,
            ExportLimits {
                roots: 8,
                branches: 65_536,
                child_refs: 1 << 20,
                leaves: 65_536,
                leaf_bytes: 16 << 20,
            },
        )
        .unwrap();
    PackedSnapshot::new(&export, 8 << 20).unwrap()
}

fn ray(cell: [i32; 3], fraction_q: [u32; 3], displacement: [i32; 3], work: u32) -> CmRay {
    CmRay {
        cell,
        fraction_q,
        displacement,
        work,
        pad0: 0,
        pad1: 0,
    }
}

fn next_random(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state
}

#[derive(Default, Debug)]
struct Totals {
    lookups: usize,
    rays: usize,
    hits: usize,
    misses: usize,
    pending: usize,
    budget: usize,
}

fn compare_trace(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    input: CmRay,
    observed: CmHit,
    totals: &mut Totals,
) {
    totals.rays += 1;
    assert_eq!(observed.pad, 0);
    assert!(observed.probes <= input.work);
    assert!(observed.t_den > 0);
    let cpu = input.to_exact(window).unwrap();
    match snapshot.raycast(&cpu, input.work as usize) {
        Query::Ready(None) => {
            totals.misses += 1;
            assert_eq!(
                observed.kind(),
                Some(CmStatus::Miss),
                "{input:?}: {observed:?}"
            );
        }
        Query::Ready(Some(expected)) => {
            totals.hits += 1;
            assert_eq!(
                observed.kind(),
                Some(CmStatus::Hit),
                "{input:?}: {observed:?}"
            );
            assert_eq!(point(window, observed.cell), expected.cell, "{input:?}");
            assert_eq!(observed.material, u32::from(expected.material), "{input:?}");
            let normals = expected
                .faces
                .map_or([0; 3], |faces| faces.normals().map(i32::from));
            assert_eq!(observed.normal, normals, "{input:?}");
            assert!(observed.t_num < observed.t_den);
            if normals == [0; 3] {
                assert_eq!((observed.t_num, observed.t_den), (0, 1));
            } else {
                for (axis, normal) in normals.into_iter().enumerate() {
                    if normal == 0 {
                        continue;
                    }
                    let delta = input.displacement[axis];
                    let plane = observed.cell[axis] + i32::from(delta < 0);
                    let numerator = if delta > 0 {
                        4 * (plane - input.cell[axis]) - input.fraction_q[axis] as i32
                    } else {
                        4 * (input.cell[axis] - plane) + input.fraction_q[axis] as i32
                    };
                    let denominator = 4 * delta.unsigned_abs();
                    assert!(numerator >= 0);
                    assert_eq!(
                        u64::from(observed.t_num) * u64::from(denominator),
                        numerator as u64 * u64::from(observed.t_den),
                        "exact entry parameter: {input:?} -> {observed:?}"
                    );
                }
            }
            let length_cm = input
                .displacement
                .map(|value| {
                    let value = f64::from(value);
                    value * value
                })
                .iter()
                .sum::<f64>()
                .sqrt();
            let metres = f64::from(observed.t_num) / f64::from(observed.t_den) * length_cm / 100.0;
            assert!((metres - expected.t_m).abs() <= 64.0 * f64::EPSILON * (1.0 + expected.t_m));
            assert_eq!(expected.revision, snapshot.revision());
        }
        Query::Pending(expected) => {
            totals.pending += 1;
            assert_eq!(
                observed.kind(),
                Some(CmStatus::Pending),
                "{input:?}: {observed:?}"
            );
            assert_eq!(point(window, observed.cell).split().0, expected);
        }
        Query::BudgetExceeded => {
            totals.budget += 1;
            assert_eq!(
                observed.kind(),
                Some(CmStatus::Budget),
                "{input:?}: {observed:?}"
            );
            assert_eq!(observed.probes, input.work);
        }
    }
}

fn trace_batch(
    software: &Software,
    gpu: &SnapshotGpu,
    snapshot: &TreeSnapshot,
    input: &[CmRay],
    totals: &mut Totals,
) {
    assert_eq!(gpu.revision(), snapshot.revision());
    assert_eq!(gpu.registry(), snapshot.registry());
    let observed = gpu.trace(&software.device, &software.queue, input).unwrap();
    assert_eq!(observed.len(), input.len());
    for (&input, observed) in input.iter().zip(observed) {
        compare_trace(snapshot, gpu.window(), input, observed, totals);
    }
}

fn lookup_batch(
    software: &Software,
    gpu: &SnapshotGpu,
    snapshot: &TreeSnapshot,
    input: &[CmRay],
    totals: &mut Totals,
) {
    let observed = gpu
        .lookup(&software.device, &software.queue, input)
        .unwrap();
    assert_eq!(observed.len(), input.len());
    totals.lookups += input.len();
    for (&input, observed) in input.iter().zip(observed) {
        assert!(observed.probes <= input.work);
        assert_eq!(observed.cell, input.cell);
        assert_eq!(observed.pad, 0);
        match snapshot.voxel(point(gpu.window(), input.cell)) {
            Query::Ready(material) => {
                assert_eq!(
                    observed.kind(),
                    Some(CmStatus::Hit),
                    "{input:?}: {observed:?}"
                );
                assert_eq!(observed.material, u32::from(material));
            }
            Query::Pending(key) => {
                assert_eq!(observed.kind(), Some(CmStatus::Pending));
                assert_eq!(point(gpu.window(), observed.cell).split().0, key);
            }
            Query::BudgetExceeded => panic!("point lookup has no work budget"),
        }
    }
}

fn random_fixture(window: ExportWindow) -> TreeSnapshot {
    let mut world = world();
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                region(&mut world, window, [x, y, z], 0);
            }
        }
    }
    let mut seed = 0xbb91_847a_6352_142d;
    let mut edits = Vec::new();
    for z in 480..544 {
        for y in 480..544 {
            for x in 480..544 {
                let sample = next_random(&mut seed);
                let material = if x == 511 && (488..536).contains(&y) && (488..536).contains(&z) {
                    7
                } else if (sample >> 32) & 63 == 0 {
                    1 + ((sample >> 40) % 251) as u8
                } else {
                    0
                };
                if material != 0 {
                    edits.push((point(window, [x, y, z]), material));
                }
            }
        }
    }
    for (cell, material) in [
        ([0, 1, 1], 6),
        ([1, 0, 1], 8),
        ([2, 2, 1], 9),
        ([20, 1, 1], 13),
        ([7, 12, 12], 11),
        ([8, 12, 12], 12),
    ] {
        edits.push((point(window, cell), material));
    }
    world.edit(world.snapshot().revision(), &edits).unwrap();
    world.snapshot()
}

fn corpus() -> Vec<CmRay> {
    let mut seed = 0xcba9_0423_8765_13ef;
    let mut rays = Vec::new();
    for case in 0..2048 {
        let cell = std::array::from_fn(|_| ((next_random(&mut seed) >> 32) % 160) as i32 + 432);
        let endpoint: [i32; 3] =
            std::array::from_fn(|_| ((next_random(&mut seed) >> 32) % 160) as i32 + 432);
        let fraction = std::array::from_fn(|_| ((next_random(&mut seed) >> 32) % 4) as u32);
        let mut displacement = std::array::from_fn(|axis| endpoint[axis] - cell[axis]);
        if case % 5 == 0 {
            displacement[case % 3] = 0;
        }
        if case % 11 == 0 {
            displacement[(case + 1) % 3] = 0;
        }
        if displacement == [0; 3] {
            displacement[0] = 1;
        }
        rays.push(ray(cell, fraction, displacement, 16_384));
    }
    rays.extend([
        ray([0, 0, 1], [0, 0, 2], [1023, 1024, 0], 16_384),
        ray([0, 0, 1], [0, 0, 2], [1024, 1023, 0], 16_384),
        ray([0, 0, 1], [0, 0, 2], [1024, 1024, 0], 16_384),
        ray([17, 1, 1], [0, 2, 2], [3, 0, 0], 16_384),
        ray([17, 1, 1], [0, 2, 2], [4, 0, 0], 16_384),
        ray([20, 1, 1], [0, 2, 2], [1, 0, 0], 16_384),
        ray([20, 1, 1], [0, 2, 2], [-1, 0, 0], 16_384),
        ray([21, 1, 1], [0, 2, 2], [-1, 0, 0], 16_384),
        ray([6, 12, 12], [2; 3], [5, 0, 0], 16_384),
        ray([10, 12, 12], [2; 3], [-5, 0, 0], 16_384),
        ray([510; 3], [2; 3], [4; 3], 16_384),
        ray([514; 3], [0; 3], [-4; 3], 16_384),
        ray([480, 512, 512], [0; 3], [64, 0, 0], 16_384),
        ray([544, 512, 512], [0; 3], [-64, 0, 0], 16_384),
    ]);
    rays
}

fn translated_corpus(software: &Software, totals: &mut Totals) {
    let rays = corpus();
    for anchor in [
        [-1; 3],
        [WORLD_LIMIT_CM / 512 - 3; 3],
        [-WORLD_LIMIT_CM / 512; 3],
    ] {
        let window = window(anchor, [2; 3]);
        let snapshot = random_fixture(window);
        let packed = packed(&snapshot, window);
        let gpu = SnapshotGpu::new(&software.device, &packed).unwrap();
        let mut seed = 0xf34a_e189_ab53_0241;
        let lookups: Vec<_> = (0..512)
            .map(|_| {
                let local =
                    std::array::from_fn(|_| ((next_random(&mut seed) >> 32) % 64) as i32 + 480);
                CmRay::lookup(window, point(window, local), 4).unwrap()
            })
            .collect();
        lookup_batch(software, &gpu, &snapshot, &lookups, totals);
        assert_eq!(gpu.revision(), snapshot.revision());
        assert_eq!(gpu.registry(), snapshot.registry());
        let observed = gpu.trace(&software.device, &software.queue, &rays).unwrap();
        assert_eq!(observed.len(), rays.len());
        for (&input, &observed) in rays.iter().zip(&observed) {
            compare_trace(&snapshot, window, input, observed, totals);
        }
        let examples = &observed[2048..2053];
        assert_eq!(examples[0].cell, [0, 1, 1]);
        assert_eq!(examples[1].cell, [1, 0, 1]);
        assert_eq!(examples[2].cell, [2, 2, 1]);
        assert_eq!(examples[2].normal, [-1, -1, 0]);
        assert_eq!(examples[3].kind(), Some(CmStatus::Miss));
        assert_eq!(examples[4].cell, [20, 1, 1]);
    }
}

fn defaults_and_budgets(software: &Software, totals: &mut Totals) {
    let window = window([0; 3], [2; 3]);
    let mut world = world();
    region(&mut world, window, [0; 3], 7);
    region(&mut world, window, [1; 3], 0);
    for child in [0, 31, 32, 63] {
        let lo = [child & 3, (child >> 2) & 3, child >> 4].map(|v| i64::from(v) * 128);
        let hi = lo.map(|v| v + 128);
        world
            .fill_box(
                world.snapshot().revision(),
                CellBox::new(lo, hi).unwrap(),
                0,
                20,
            )
            .unwrap();
    }
    edit(&mut world, window, [200; 3], 0);
    let snapshot = world.snapshot();
    let gpu = SnapshotGpu::new(&software.device, &packed(&snapshot, window)).unwrap();
    let samples = [
        ([10; 3], 2),
        ([394, 394, 138], 2),
        ([10, 10, 266], 2),
        ([394; 3], 2),
        ([300, 10, 10], 2),
        ([200; 3], 4),
        ([600; 3], 1),
        ([600, 10, 10], 1),
    ];
    for (cell, probes) in samples {
        let inputs: Vec<_> = (0..=4)
            .map(|work| CmRay::lookup(window, point(window, cell), work).unwrap())
            .collect();
        let outputs = gpu
            .lookup(&software.device, &software.queue, &inputs)
            .unwrap();
        totals.lookups += outputs.len();
        for (input, observed) in inputs.into_iter().zip(outputs) {
            assert_eq!(observed.probes, input.work.min(probes));
            if input.work < probes {
                assert_eq!(observed.kind(), Some(CmStatus::Budget));
            } else {
                match snapshot.voxel(point(window, cell)) {
                    Query::Ready(material) => {
                        assert_eq!(observed.kind(), Some(CmStatus::Hit));
                        assert_eq!(observed.material, u32::from(material));
                    }
                    Query::Pending(_) => assert_eq!(observed.kind(), Some(CmStatus::Pending)),
                    Query::BudgetExceeded => unreachable!(),
                }
            }
        }
    }
    let mut rays = Vec::new();
    for work in 0..=4 {
        for (cell, _) in samples {
            rays.push(ray(cell, [1; 3], [1, 0, 0], work));
        }
    }
    rays.extend([
        ray([10; 3], [0; 3], [400, 0, 0], 100),
        ray([511; 3], [2; 3], [-400, 0, 0], 100),
        ray([200; 3], [1; 3], [1, 0, 0], 100),
    ]);
    trace_batch(software, &gpu, &snapshot, &rays, totals);
}

fn unknowns_and_retained_uploads(software: &Software, totals: &mut Totals) {
    let window = window([-1; 3], [2; 3]);
    let mut world = world();
    region(&mut world, window, [1, 0, 0], 9);
    let snapshot = world.snapshot();
    let gpu = SnapshotGpu::new(&software.device, &packed(&snapshot, window)).unwrap();
    trace_batch(
        software,
        &gpu,
        &snapshot,
        &[ray([100, 10, 10], [2; 3], [600, 0, 0], 100)],
        totals,
    );
    region(&mut world, window, [1, 0, 0], 0);
    region(&mut world, window, [0; 3], 0);
    region(&mut world, window, [1, 1, 0], 9);
    // X-positive tangent root is known air; Y-positive tangent root stays unknown.
    let snapshot = world.snapshot();
    let gpu = SnapshotGpu::new(&software.device, &packed(&snapshot, window)).unwrap();
    trace_batch(
        software,
        &gpu,
        &snapshot,
        &[ray([511, 511, 10], [2; 3], [2, 2, 0], 100)],
        totals,
    );
    edit(&mut world, window, [3, 1, 1], 7);
    let before = world.snapshot();
    let old_gpu = SnapshotGpu::new(&software.device, &packed(&before, window)).unwrap();
    edit(&mut world, window, [3, 1, 1], 0);
    edit(&mut world, window, [5, 1, 1], 9);
    let after = world.snapshot();
    let new_gpu = SnapshotGpu::new(&software.device, &packed(&after, window)).unwrap();
    let input = [ray([1; 3], [2; 3], [8, 0, 0], 100)];
    trace_batch(software, &old_gpu, &before, &input, totals);
    trace_batch(software, &new_gpu, &after, &input, totals);
    let cells =
        [[3, 1, 1], [5, 1, 1]].map(|cell| CmRay::lookup(window, point(window, cell), 4).unwrap());
    lookup_batch(software, &old_gpu, &before, &cells, totals);
    lookup_batch(software, &new_gpu, &after, &cells, totals);
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_snapshot_and_ray_parity() {
    let software = software();
    let mut totals = Totals::default();
    translated_corpus(&software, &mut totals);
    defaults_and_budgets(&software, &mut totals);
    unknowns_and_retained_uploads(&software, &mut totals);
    assert!(totals.hits > 100 && totals.misses > 100 && totals.pending > 0 && totals.budget > 0);
    eprintln!("centimetre strict CPU/software-Vulkan parity: {totals:?}");
}
