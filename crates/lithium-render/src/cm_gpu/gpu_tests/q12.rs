//! Exact Q12 parity and rejection tests on an explicitly selected CPU Vulkan adapter.

use super::*;
use lithium_core::cm_ray::{ExactRay, RayOrigin};

const Q: i32 = Q12_TICKS_PER_CM as i32;
const WORK: u32 = 16_384;

fn ray_q12(
    cell: [i32; 3],
    fraction_q12: [u32; 3],
    displacement_q12: [i32; 3],
    work: u32,
) -> CmRayQ12 {
    CmRayQ12 {
        cell,
        work,
        fraction_q12,
        pad0: 0,
        displacement_q12,
        pad1: 0,
    }
}

// Build the CPU oracle from integer ticks independently of the host adapter.
fn cpu_ray(window: ExportWindow, input: CmRayQ12) -> ExactRay {
    ExactRay::segment(
        RayOrigin::new(
            point(window, input.cell),
            input.fraction_q12.map(|v| f64::from(v) / f64::from(Q)),
        )
        .unwrap(),
        input.displacement_q12.map(|v| f64::from(v) / f64::from(Q)),
    )
    .unwrap()
}

pub(super) fn compare_q12(
    snapshot: &TreeSnapshot,
    window: ExportWindow,
    input: CmRayQ12,
    observed: CmHit,
    totals: &mut Totals,
) {
    totals.rays += 1;
    assert_eq!(observed.pad, 0);
    assert!(observed.probes <= input.work);
    assert!(observed.t_den > 0);
    let cpu = cpu_ray(window, input);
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
            assert!(observed.t_den <= (1024 * Q) as u32);
            if normals == [0; 3] {
                assert_eq!((observed.t_num, observed.t_den), (0, 1));
            } else {
                for (axis, normal) in normals.into_iter().enumerate() {
                    if normal == 0 {
                        continue;
                    }
                    let delta = input.displacement_q12[axis];
                    let plane = observed.cell[axis] + i32::from(delta < 0);
                    let start = i64::from(input.cell[axis]) * i64::from(Q)
                        + i64::from(input.fraction_q12[axis]);
                    let distance = (i64::from(plane) * i64::from(Q) - start).unsigned_abs();
                    assert_eq!(
                        u64::from(observed.t_num) * u64::from(delta.unsigned_abs()),
                        distance * u64::from(observed.t_den),
                        "exact Q12 entry parameter: {input:?} -> {observed:?}"
                    );
                }
            }
            let length_cm = input
                .displacement_q12
                .map(|v| {
                    let cm = f64::from(v) / f64::from(Q);
                    cm * cm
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

fn batch(
    software: &Software,
    gpu: &SnapshotGpu,
    snapshot: &TreeSnapshot,
    rays: &[CmRayQ12],
    totals: &mut Totals,
) -> Vec<CmHit> {
    assert_eq!(gpu.revision(), snapshot.revision());
    assert_eq!(gpu.registry(), snapshot.registry());
    let observed = gpu
        .trace_q12(&software.device, &software.queue, rays)
        .unwrap();
    assert_eq!(observed.len(), rays.len());
    for (&input, &hit) in rays.iter().zip(&observed) {
        compare_q12(snapshot, gpu.window(), input, hit, totals);
    }
    observed
}

#[derive(Debug)]
enum Expected {
    Miss,
    Hit([i32; 3], u32, [i32; 3]),
}

struct Case {
    input: CmRayQ12,
    expected: Expected,
}

fn rotate<T: Copy>(values: [T; 3], amount: usize) -> [T; 3] {
    std::array::from_fn(|axis| values[(axis + amount) % 3])
}

fn adversarial(window: ExportWindow) -> (TreeSnapshot, Vec<Case>) {
    let mut world = world();
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                region(&mut world, window, [x, y, z], 0);
            }
        }
    }
    let mut cases = Vec::new();
    let mut edits = Vec::new();
    for negative in [false, true] {
        for (index, plane) in [16, 512, 1023].into_iter().enumerate() {
            let m = plane * Q - i32::from(negative);
            let lower = (m as u64 - 1) * (m as u64 + 1);
            let higher = (m as u64) * (m as u64);
            assert_eq!(higher - lower, 1);
            assert!(higher < 1_u64 << 44);
            if !negative && plane == 16 {
                assert_eq!((lower, higher), ((1_u64 << 32) - 1, 1_u64 << 32));
            }
            if plane == 1023 {
                assert!(higher > (1_u64 << 44) - (1_u64 << 36));
            }
            let other = 64 + index as i32 * 8 + 32 * i32::from(negative);
            let cell = if negative {
                [plane, plane, other]
            } else {
                [0, 0, other]
            };
            let fraction = if negative {
                [4094, 4095, 2048]
            } else {
                [1, 0, 2048]
            };
            let sign = if negative { -1 } else { 1 };
            let delta = [sign * m, sign * (m + 1), 0];
            let first = if negative {
                [0, 1, other]
            } else {
                [plane, plane - 1, other]
            };
            let diagonal = if negative {
                [0, 0, other]
            } else {
                [plane, plane, other]
            };
            for rotation in 0..3 {
                for swapped in [false, true] {
                    let mut start = cell;
                    let mut fractions = fraction;
                    let mut displacement = delta;
                    let mut target = first;
                    let mut normal = [-sign, 0, 0];
                    if swapped {
                        start.swap(0, 1);
                        fractions.swap(0, 1);
                        displacement.swap(0, 1);
                        target.swap(0, 1);
                        normal.swap(0, 1);
                    }
                    let material = if swapped { 23 } else { 17 };
                    edits.push((point(window, rotate(target, rotation)), material));
                    cases.push(Case {
                        input: ray_q12(
                            rotate(start, rotation),
                            rotate(fractions, rotation),
                            rotate(displacement, rotation),
                            WORK,
                        ),
                        expected: Expected::Hit(
                            rotate(target, rotation),
                            u32::from(material),
                            rotate(normal, rotation),
                        ),
                    });
                }
                edits.push((point(window, rotate(diagonal, rotation)), 29));
                cases.push(Case {
                    input: ray_q12(
                        rotate(cell, rotation),
                        rotate([fraction[0], fraction[0], 2048], rotation),
                        rotate([sign * (m + 1), sign * (m + 1), 0], rotation),
                        WORK,
                    ),
                    expected: Expected::Hit(
                        rotate(diagonal, rotation),
                        29,
                        rotate([-sign, -sign, 0], rotation),
                    ),
                });
            }
        }
    }
    edits.extend([
        (point(window, [199, 200, 200]), 43),
        (point(window, [201, 200, 200]), 41),
        (point(window, [300; 3]), 47),
        (point(window, [300, 299, 299]), 51),
        (point(window, [299, 300, 299]), 52),
        (point(window, [299, 299, 300]), 53),
        (point(window, [319; 3]), 59),
        (point(window, [319, 320, 320]), 61),
        (point(window, [320, 319, 320]), 62),
        (point(window, [320, 320, 319]), 63),
    ]);
    for (start, fraction, delta, expected) in [
        (200, 4095, 1, Expected::Miss),
        (200, 4095, 2, Expected::Hit([201, 200, 200], 41, [-1, 0, 0])),
        (200, 1, -1, Expected::Miss),
        (200, 1, -2, Expected::Hit([199, 200, 200], 43, [1, 0, 0])),
        (200, 0, -1, Expected::Hit([199, 200, 200], 43, [0; 3])),
        (201, 0, -1, Expected::Miss),
        (201, 1, -1, Expected::Hit([201, 200, 200], 41, [0; 3])),
        (200, 0, 1, Expected::Miss),
    ] {
        cases.push(Case {
            input: ray_q12(
                [start, 200, 200],
                [fraction, 2048, 2048],
                [delta, 0, 0],
                WORK,
            ),
            expected,
        });
    }
    cases.extend([
        Case {
            input: ray_q12([299; 3], [4093, 4089, 4085], [6, 14, 22], WORK),
            expected: Expected::Hit([300; 3], 47, [-1; 3]),
        },
        Case {
            input: ray_q12([320; 3], [3, 7, 11], [-6, -14, -22], WORK),
            expected: Expected::Hit([319; 3], 59, [1; 3]),
        },
        Case {
            input: ray_q12([0, 0, 900], [0, 0, 2048], [1024 * Q, 1024 * Q, 0], WORK),
            expected: Expected::Miss,
        },
        Case {
            input: ray_q12(
                [1023, 1023, 900],
                [4095, 4095, 2048],
                [-1024 * Q + 1, -1024 * Q + 1, 0],
                WORK,
            ),
            expected: Expected::Miss,
        },
    ]);
    world.edit(world.snapshot().revision(), &edits).unwrap();
    (world.snapshot(), cases)
}

fn q12_corpus() -> Vec<CmRayQ12> {
    let mut seed = 0x458b_9e0c_3ac5_734a;
    (0..1024)
        .map(|case| {
            let cell = std::array::from_fn(|_| ((next_random(&mut seed) >> 32) % 160) as i32 + 432);
            let fraction = std::array::from_fn(|_| ((next_random(&mut seed) >> 32) % 4096) as u32);
            let endpoint: [i32; 3] = std::array::from_fn(|_| {
                432 * Q + ((next_random(&mut seed) >> 32) % (160 * Q) as u64) as i32
            });
            let mut delta =
                std::array::from_fn(|axis| endpoint[axis] - cell[axis] * Q - fraction[axis] as i32);
            if case % 5 == 0 {
                delta[case % 3] = 0;
            }
            if case % 11 == 0 {
                delta[(case + 1) % 3] = 0;
            }
            if delta == [0; 3] {
                delta[0] = 1;
            }
            ray_q12(cell, fraction, delta, WORK)
        })
        .collect()
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_q12_adversarial_and_translated_parity() {
    let software = q12_software();
    let mut totals = Totals::default();
    let window = window([0; 3], [2; 3]);
    let (snapshot, cases) = adversarial(window);
    let gpu = SnapshotGpu::new(&software.device, &packed(&snapshot, window)).unwrap();
    let rays: Vec<_> = cases.iter().map(|case| case.input).collect();
    let hits = batch(&software, &gpu, &snapshot, &rays, &mut totals);
    // Native runs also compare complete records with a separate device
    // that cannot compile the native module. This includes the crossing
    // products that differ by just one near 2^32 and 2^44.
    if software
        .device
        .features()
        .contains(wgpu::Features::SHADER_INT64)
    {
        let baseline = super::software();
        let other = SnapshotGpu::new(&baseline.device, &packed(&snapshot, window)).unwrap();
        let fallback = other
            .trace_q12(&baseline.device, &baseline.queue, &rays)
            .unwrap();
        assert_eq!(
            hits, fallback,
            "native and baseline Q12 adversarial records"
        );
        eprintln!(
            "Q12 native and baseline parity: {} adversarial records",
            hits.len()
        );
    }
    for (case, observed) in cases.iter().zip(hits) {
        match case.expected {
            Expected::Miss => assert_eq!(observed.kind(), Some(CmStatus::Miss), "{:?}", case.input),
            Expected::Hit(cell, material, normal) => {
                assert_eq!(
                    (observed.cell, observed.material, observed.normal),
                    (cell, material, normal),
                    "{:?}",
                    case.input
                );
            }
        }
    }
    let rays = q12_corpus();
    let mut reference: Option<Vec<CmHit>> = None;
    for (index, anchor) in [
        [-1; 3],
        [WORLD_LIMIT_CM / 512 - 3; 3],
        [-WORLD_LIMIT_CM / 512; 3],
    ]
    .into_iter()
    .enumerate()
    {
        let window = super::window(anchor, [2; 3]);
        let snapshot = random_fixture(window);
        let gpu = SnapshotGpu::new(&software.device, &packed(&snapshot, window)).unwrap();
        let hits = batch(&software, &gpu, &snapshot, &rays, &mut totals);
        if let Some(previous) = &reference {
            assert_eq!(
                bytemuck::cast_slice::<CmHit, u8>(&hits),
                bytemuck::cast_slice::<CmHit, u8>(previous),
                "integer-anchor translation"
            );
        } else {
            reference = Some(hits);
        }
        if index == 0 {
            let old = corpus();
            let old = &old[..128];
            let new: Vec<_> = old
                .iter()
                .map(|r| {
                    ray_q12(
                        r.cell,
                        r.fraction_q.map(|q| q * 1024),
                        r.displacement.map(|d| d * Q),
                        r.work,
                    )
                })
                .collect();
            let old_hits = gpu.trace(&software.device, &software.queue, old).unwrap();
            let new_hits = batch(&software, &gpu, &snapshot, &new, &mut totals);
            for (old, new) in old_hits.into_iter().zip(new_hits) {
                assert_eq!(
                    (old.status, old.material, old.cell, old.normal, old.probes),
                    (new.status, new.material, new.cell, new.normal, new.probes)
                );
                assert_eq!(
                    u64::from(old.t_num) * u64::from(new.t_den),
                    u64::from(new.t_num) * u64::from(old.t_den)
                );
            }
        }
    }
    assert_eq!(cases.len(), 66);
    assert_eq!(totals.rays, 66 + 3 * 1024 + 128);
    assert!(totals.hits > 0 && totals.misses > 0);
    eprintln!(
        "centimetre Q12 strict parity: {totals:?}; 66 explicit adversarial rays, 1024 seeded rays at three anchors, 128 legacy overlaps"
    );
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_q12_decodes_every_leaf_codec() {
    let software = q12_software();
    let window = window([0; 3], [1; 3]);
    let mut sparse = [7; 512];
    sparse[3] = 255;
    sparse[511] = 0;
    let cases: [(&str, DenseLeaf, LeafCodec); 7] = [
        ("uniform", [11; 512], LeafCodec::Uniform),
        (
            "binary",
            std::array::from_fn(|i| 5 + (i % 2) as u8),
            LeafCodec::Binary,
        ),
        (
            "palette2",
            std::array::from_fn(|i| (i % 3) as u8),
            LeafCodec::Palette2,
        ),
        (
            "palette4-five",
            std::array::from_fn(|i| (i % 5) as u8),
            LeafCodec::Palette4,
        ),
        (
            "palette4-sixteen",
            std::array::from_fn(|i| (i % 16) as u8),
            LeafCodec::Palette4,
        ),
        (
            "raw",
            std::array::from_fn(|i| (i % 17) as u8),
            LeafCodec::Raw8,
        ),
        ("sparse-solid-default", sparse, LeafCodec::Sparse),
    ];
    let mut totals = Totals::default();
    for (name, cells, codec) in cases {
        let leaf = CompressedLeaf::encode(&cells);
        assert_eq!(leaf.codec(), codec, "{name}");
        let mut world = world();
        region(&mut world, window, [0; 3], 0);
        let edits: Vec<_> = cells
            .iter()
            .enumerate()
            .map(|(i, &material)| {
                (
                    point(
                        window,
                        [(i & 7) as i32, ((i >> 3) & 7) as i32, (i >> 6) as i32],
                    ),
                    material,
                )
            })
            .collect();
        world.edit(world.snapshot().revision(), &edits).unwrap();
        let snapshot = world.snapshot();
        let packed = packed(&snapshot, window);
        let gpu = SnapshotGpu::upload(&software.device, &packed, &super::codecs::leaf_words(&leaf))
            .unwrap();
        let rays: Vec<_> = (0..64)
            .flat_map(|i| {
                let fraction = ((i * 67 + 1) % 4096) as u32;
                [
                    ray_q12(
                        [0, i & 7, i >> 3],
                        [1, fraction, 4095],
                        [8 * Q - 1, 0, 0],
                        100,
                    ),
                    ray_q12(
                        [7, i & 7, i >> 3],
                        [4095, fraction, 1],
                        [-8 * Q + 1, 0, 0],
                        100,
                    ),
                ]
            })
            .collect();
        batch(&software, &gpu, &snapshot, &rays, &mut totals);
    }
    assert_eq!(totals.rays, 7 * 128);
    assert_eq!(totals.hits, totals.rays);
    eprintln!("centimetre Q12 codec parity: {totals:?}");
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_q12_statuses_and_malformed_inputs() {
    let software = q12_software();
    let window = window([0; 3], [2; 3]);
    let mut world = world();
    region(&mut world, window, [0; 3], 7);
    region(&mut world, window, [1; 3], 0);
    edit(&mut world, window, [200; 3], 0);
    let snapshot = world.snapshot();
    let packed = packed(&snapshot, window);
    let gpu = SnapshotGpu::new(&software.device, &packed).unwrap();
    let mut totals = Totals::default();
    for (cell, probes, status) in [
        ([200; 3], 4, CmStatus::Miss),
        ([201, 200, 200], 4, CmStatus::Hit),
        ([400; 3], 2, CmStatus::Hit),
        ([600; 3], 1, CmStatus::Miss),
        ([600, 100, 100], 1, CmStatus::Pending),
    ] {
        let inputs: Vec<_> = (0..=5)
            .map(|work| ray_q12(cell, [1; 3], [1, 0, 0], work))
            .collect();
        let hits = batch(&software, &gpu, &snapshot, &inputs, &mut totals);
        for (input, hit) in inputs.into_iter().zip(hits) {
            assert_eq!(hit.probes, input.work.min(probes));
            assert_eq!(
                hit.kind(),
                Some(if input.work < probes {
                    CmStatus::Budget
                } else {
                    status
                })
            );
        }
    }
    let ordinary = ray_q12([1; 3], [0; 3], [1, 0, 0], 100);
    let mut bad = Vec::new();
    for cell in [[-1, 0, 0], [1024, 0, 0], [i32::MIN, 0, 0], [i32::MAX, 0, 0]] {
        bad.push(CmRayQ12 { cell, ..ordinary });
    }
    for fraction in [4096, u32::MAX] {
        bad.push(CmRayQ12 {
            fraction_q12: [fraction, 0, 0],
            ..ordinary
        });
    }
    for delta in [1024 * Q + 1, -1024 * Q - 1, i32::MIN, i32::MAX] {
        bad.push(CmRayQ12 {
            displacement_q12: [delta, 0, 0],
            ..ordinary
        });
    }
    bad.extend([
        CmRayQ12 {
            pad0: 1,
            ..ordinary
        },
        CmRayQ12 {
            pad1: 1,
            ..ordinary
        },
        CmRayQ12 {
            displacement_q12: [0; 3],
            ..ordinary
        },
        ray_q12([0, 1, 1], [0; 3], [-1, 0, 0], 100),
        ray_q12([1023, 1, 1], [4095, 0, 0], [2, 0, 0], 100),
    ]);
    for input in &bad {
        assert!(input.to_exact(window).is_err(), "{input:?}");
    }
    for (input, hit) in bad.iter().zip(
        gpu.trace_q12(&software.device, &software.queue, &bad)
            .unwrap(),
    ) {
        assert_eq!(hit.kind(), Some(CmStatus::InvalidRay), "{input:?}");
        assert_eq!(hit.probes, 0);
    }
    let base = packed.words();
    let corruptions = [
        ("magic", 0, 0),
        ("version", 1, 2),
        ("total words", 2, u32::MAX),
        ("root count", 3, 0),
        ("zero extent", 4, 0),
        ("oversized extent", 5, 3),
        ("section offset", 7, u32::MAX),
        ("reserved header", 15, 1),
        ("uniform material", 16, 256),
        ("leaf at root", 16, 2 << 30),
        ("unknown payload", 16, (3 << 30) | 1),
        (
            "branch index outside table",
            base[9] as usize,
            (1 << 30) | base[8],
        ),
        ("payload offset", base[11] as usize, u32::MAX),
        (
            "leaf version",
            base[13] as usize,
            base[base[13] as usize] & !255,
        ),
    ];
    let probe = ray_q12([200; 3], [1; 3], [1, 0, 0], 100);
    for (name, index, value) in corruptions {
        let mut words = base.to_vec();
        words[index] = value;
        let broken = SnapshotGpu::upload(&software.device, &packed, &words).unwrap();
        let hit = broken
            .trace_q12(&software.device, &software.queue, &[probe])
            .unwrap()[0];
        assert_eq!(
            hit.kind(),
            Some(CmStatus::InvalidSnapshot),
            "{name}: {hit:?}"
        );
    }
    let short = SnapshotGpu::upload(&software.device, &packed, &base[..15]).unwrap();
    let hit = short
        .trace_q12(&software.device, &software.queue, &[bad[0]])
        .unwrap()[0];
    assert_eq!(
        hit.kind(),
        Some(CmStatus::InvalidSnapshot),
        "snapshot errors precede malformed rays"
    );
    assert!(totals.hits > 0 && totals.misses > 0 && totals.pending > 0 && totals.budget > 0);
    eprintln!(
        "centimetre Q12 statuses: {totals:?}; {} malformed packets and {} corrupt snapshots",
        bad.len(),
        corruptions.len() + 1
    );
}
