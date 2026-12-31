use super::*;

fn corruptions(base: &[u32]) -> Vec<(&'static str, Vec<u32>)> {
    let mut cases = Vec::new();
    for (name, index, value) in [
        ("magic", 0, 0),
        ("version", 1, 2),
        ("total", 2, u32::MAX),
        ("root count", 3, 0),
        ("zero dimension", 4, 0),
        ("large dimension", 5, 3),
        ("section offset", 7, u32::MAX),
        ("node count", 8, u32::MAX),
        ("child count", 10, u32::MAX),
        ("leaf count", 12, u32::MAX),
        ("reserved header", 15, 1),
        ("uniform payload", 16, 256),
        ("leaf at root", 16, 2 << 30),
        ("unknown payload", 16, (3 << 30) | 1),
        ("child span offset", 17, u32::MAX),
        ("child span mask", 18, u32::MAX),
        ("default material", 20, 256),
        ("unknown child", 29, 3 << 30),
        ("branch cycle", 29, 1 << 30),
        ("leaf index", 31, (2 << 30) | 1),
        ("payload offset", 32, u32::MAX),
        ("record length", 33, u32::MAX),
        ("unaligned record", 33, 15),
        ("leaf version", 34, (2 << 16) | (5 << 8) | 2),
        ("leaf codec", 34, (2 << 16) | (255 << 8) | 1),
        ("empty sparse list", 34, (5 << 8) | 1),
        ("sparse header padding", 35, 7 | (1 << 8)),
        ("sparse index", 36, 512 | (255 << 16)),
        ("sparse material equals default", 36, 3 | (7 << 16)),
        ("sparse entry padding", 36, 3 | (255 << 16) | (1 << 24)),
        ("duplicate sparse index", 37, 3),
    ] {
        let mut words = base.to_vec();
        words[index] = value;
        cases.push((name, words));
    }
    cases.push(("short header", base[..15].to_vec()));
    cases.push(("one word", vec![0]));
    let mut words = base.to_vec();
    words.pop();
    words[2] = words.len() as u32;
    words[14] -= 1;
    cases.push(("descriptor beyond truncated payload", words));
    let palette = CompressedLeaf::encode(&std::array::from_fn(|i| (i % 3) as u8));
    let mut words = super::codecs::leaf_words(&palette);
    words[36] = (words[36] & !3) | 3;
    cases.push(("addressed selector outside palette", words));
    let mut words = super::codecs::leaf_words(&palette);
    words[35] = (words[35] & !255) | 2;
    cases.push(("unordered palette", words));
    let mut words = super::codecs::leaf_words(&palette);
    words[35] |= 1 << 24;
    cases.push(("palette padding", words));
    cases
}

#[test]
#[ignore = "requires a CPU Vulkan fallback adapter; never selects a hardware GPU"]
fn software_vulkan_reports_malformed_snapshot_and_ray_inputs() {
    let software = software();
    let window = window([0; 3], [1; 3]);
    let mut world = world();
    region(&mut world, window, [0; 3], 0);
    let packed = packed(&world.snapshot(), window);
    let mut dense = [7; 512];
    dense[3] = 255;
    dense[511] = 0;
    let base = super::codecs::leaf_words(&CompressedLeaf::encode(&dense));
    let cases = corruptions(&base);
    let lookup = [ray([0; 3], [0; 3], [0; 3], 100)];
    let trace = [ray([0; 3], [2; 3], [1, 0, 0], 100)];
    for (name, words) in &cases {
        let gpu = SnapshotGpu::upload(&software.device, &packed, words).unwrap();
        let lookup = gpu
            .lookup(&software.device, &software.queue, &lookup)
            .unwrap();
        let trace = gpu
            .trace(&software.device, &software.queue, &trace)
            .unwrap();
        assert_eq!(
            lookup[0].kind(),
            Some(CmStatus::InvalidSnapshot),
            "lookup {name}: {:?}",
            lookup[0]
        );
        assert_eq!(
            trace[0].kind(),
            Some(CmStatus::InvalidSnapshot),
            "trace {name}: {:?}",
            trace[0]
        );
    }
    let gpu = SnapshotGpu::new(&software.device, &packed).unwrap();
    let ordinary = ray([1; 3], [0; 3], [1, 0, 0], 100);
    let mut bad = Vec::new();
    for cell in [[-1, 0, 0], [512, 0, 0], [i32::MIN, 0, 0], [i32::MAX, 0, 0]] {
        bad.push(CmRay { cell, ..ordinary });
    }
    bad.extend([
        CmRay {
            fraction_q: [4, 0, 0],
            ..ordinary
        },
        CmRay {
            pad0: 1,
            ..ordinary
        },
        CmRay {
            pad1: 1,
            ..ordinary
        },
        CmRay {
            displacement: [1025, 0, 0],
            ..ordinary
        },
        CmRay {
            displacement: [i32::MIN, 0, 0],
            ..ordinary
        },
        CmRay {
            displacement: [-2, 0, 0],
            ..ordinary
        },
        CmRay {
            cell: [511, 1, 1],
            displacement: [2, 0, 0],
            ..ordinary
        },
    ]);
    for input in &bad {
        assert!(input.to_exact(window).is_err(), "{input:?}");
    }
    let lookups = gpu.lookup(&software.device, &software.queue, &bad).unwrap();
    let traces = gpu.trace(&software.device, &software.queue, &bad).unwrap();
    for ((input, lookup), trace) in bad.iter().zip(lookups).zip(traces) {
        assert_eq!(lookup.kind(), Some(CmStatus::InvalidRay), "{input:?}");
        assert_eq!(trace.kind(), Some(CmStatus::InvalidRay), "{input:?}");
        assert_eq!(lookup.probes, 0);
        assert_eq!(trace.probes, 0);
    }
    let zero = [CmRay {
        displacement: [0; 3],
        ..ordinary
    }];
    assert_eq!(
        gpu.lookup(&software.device, &software.queue, &zero)
            .unwrap()[0]
            .kind(),
        Some(CmStatus::Hit)
    );
    assert_eq!(
        gpu.trace(&software.device, &software.queue, &zero).unwrap()[0].kind(),
        Some(CmStatus::InvalidRay)
    );
    eprintln!(
        "centimetre software Vulkan rejection: {} corrupt snapshots ×2 entry points; {} malformed rays ×2 entry points; zero displacement has distinct lookup/trace semantics",
        cases.len(),
        bad.len()
    );
}
