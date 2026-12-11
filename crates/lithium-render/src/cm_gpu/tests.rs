use super::*;
use lithium_core::centimetres::{RegionKey, WorldVoxel};
use lithium_core::cm_ray::{ExactRay, RayOrigin};
use lithium_core::cm_store::RegistryKey;
use lithium_core::cm_tree::{ExportLimits, ExportWindow, TreeLimits, TreeWorld};

fn world() -> TreeWorld {
    TreeWorld::new(
        RegistryKey([43; 32]),
        TreeLimits {
            leaf_bytes: 1 << 20,
            leaf_entries: 1024,
            branches: 1024,
            regions: 8,
            edits: 8192,
        },
    )
}

fn window(anchor: [i64; 3], dimensions: [u32; 3]) -> ExportWindow {
    ExportWindow::new(RegionKey::new(anchor).unwrap(), dimensions).unwrap()
}

fn export_limits() -> ExportLimits {
    ExportLimits {
        roots: 8,
        branches: 1024,
        child_refs: 4096,
        leaves: 1024,
        leaf_bytes: 1 << 20,
    }
}

#[test]
fn cm_snapshot_shader_validates_and_has_the_rust_io_layout() {
    let source = shader_source();
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .expect("cm source must need only baseline WGSL capabilities");
    let names: Vec<_> = module
        .entry_points
        .iter()
        .map(|entry| entry.name.as_str())
        .collect();
    assert_eq!(names, ["cm_lookup_main", "cm_trace_main"]);
    for (name, expected) in [
        ("CmRay", &[0, 12, 16, 28, 32, 44][..]),
        ("CmHit", &[0, 4, 8, 12, 16, 28, 32, 44][..]),
    ] {
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some(name))
            .unwrap();
        let naga::TypeInner::Struct { members, span } = &ty.inner else {
            panic!("{name} must be a structure");
        };
        assert_eq!(*span, 48);
        let offsets: Vec<_> = members.iter().map(|member| member.offset).collect();
        assert_eq!(offsets, expected, "{name}");
    }
}

#[test]
fn cm_pack_unknown_and_air_have_distinct_golden_words() {
    let mut world = world();
    world
        .fill_region(0, RegionKey::new([-1, 0, 0]).unwrap(), 0)
        .unwrap();
    let window = window([-1, 0, 0], [2, 1, 1]);
    let snapshot = world.snapshot();
    let export = snapshot.export(window, export_limits()).unwrap();
    let packed = PackedSnapshot::new(&export, 18).unwrap();
    assert_eq!(
        packed.words(),
        &[
            0x434d_3634,
            1,
            18,
            2,
            2,
            1,
            1,
            18,
            0,
            18,
            0,
            18,
            0,
            18,
            0,
            0,
            0,
            0xc000_0000,
        ]
    );
    assert_eq!(packed.registry(), RegistryKey([43; 32]));
    assert_eq!(packed.revision(), snapshot.revision());
    assert_eq!(packed.window().anchor_cm(), [-512, 0, 0]);
    assert!(matches!(
        PackedSnapshot::new(&export, 17),
        Err(CmGpuError::WordBudget)
    ));
}

#[test]
fn cm_pack_preserves_all_canonical_leaf_payloads_and_indices() {
    let mut world = world();
    world
        .fill_region(0, RegionKey::new([0; 3]).unwrap(), 17)
        .unwrap();
    let mut edits = Vec::new();
    for leaf in 0..5 {
        for cell in 0..512 {
            let material = match leaf {
                0 => {
                    if cell % 2 == 0 {
                        2
                    } else {
                        9
                    }
                }
                1 => (cell % 3 + 1) as u8,
                2 => (cell % 11 + 1) as u8,
                3 => (cell % 251 + 1) as u8,
                _ => {
                    if cell == 511 {
                        0
                    } else {
                        23
                    }
                }
            };
            let xyz = [leaf * 8 + cell % 8, cell / 8 % 8, cell / 64];
            edits.push((WorldVoxel::new(xyz).unwrap(), material));
        }
    }
    world.edit(world.snapshot().revision(), &edits).unwrap();
    let snapshot = world.snapshot();
    let export = snapshot
        .export(window([0; 3], [1; 3]), export_limits())
        .unwrap();
    assert_eq!(export.leaves().len(), 5);
    let packed = PackedSnapshot::new(&export, 1 << 18).unwrap();
    let words = packed.words();
    assert_eq!(words[2] as usize, words.len());
    assert_eq!(words[8] as usize, export.branches().len());
    assert_eq!(words[10] as usize, export.children().len());
    assert_eq!(words[12] as usize, export.leaves().len());
    let descriptors = words[11] as usize;
    let payload = words[13] as usize;
    let mut seen = Vec::new();
    for (index, leaf) in export.leaves().iter().enumerate() {
        let offset = words[descriptors + 2 * index] as usize;
        let bytes = words[descriptors + 2 * index + 1] as usize;
        let actual: Vec<u8> = words[payload + offset..payload + offset + bytes / 4]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        assert_eq!(actual, leaf.as_bytes());
        seen.push(actual[1]);
    }
    seen.sort_unstable();
    assert_eq!(seen, [1, 2, 3, 4, 5]);
    assert!(matches!(
        PackedSnapshot::new(&export, words.len() - 1),
        Err(CmGpuError::WordBudget)
    ));
    assert_eq!(
        PackedSnapshot::new(&export, words.len()).unwrap().words(),
        words
    );
}

#[test]
fn cm_ray_adapter_preserves_quarters_at_far_and_negative_anchors() {
    for anchor in [[-2, -2, -2], [26_171_872, -26_171_873, 19_000_000]] {
        let window = window(anchor, [2; 3]);
        let origin = WorldVoxel::new(window.anchor_cm().map(|value| value + 511)).unwrap();
        let ray = ExactRay::segment(
            RayOrigin::new(origin, [0.25, 0.5, 0.75]).unwrap(),
            [512.0, -511.0, 0.0],
        )
        .unwrap();
        let input = CmRay::from_exact(window, &ray, 77).unwrap();
        assert_eq!(input.cell, [511; 3]);
        assert_eq!(input.fraction_q, [1, 2, 3]);
        assert_eq!(input.displacement, [512, -511, 0]);
        let roundtrip = input.to_exact(window).unwrap();
        assert_eq!(roundtrip.origin(), ray.origin());
        assert_eq!(roundtrip.displacement_cm(), ray.displacement_cm());
    }
}

#[test]
fn cm_ray_adapter_rejects_rounding_outside_endpoints_and_oversized_windows() {
    let window = window([0; 3], [2; 3]);
    let origin = WorldVoxel::new([1; 3]).unwrap();
    for (fraction, delta) in [
        ([0.1, 0.0, 0.0], [1.0, 0.0, 0.0]),
        ([0.0; 3], [0.5, 0.0, 0.0]),
        ([0.0; 3], [1024.0, 0.0, 0.0]),
        ([0.0; 3], [-2.0, 0.0, 0.0]),
    ] {
        let ray = ExactRay::segment(RayOrigin::new(origin, fraction).unwrap(), delta).unwrap();
        assert!(matches!(
            CmRay::from_exact(window, &ray, 10),
            Err(CmGpuError::Ray)
        ));
    }
    let ray = ExactRay::segment(
        RayOrigin::new(origin, [0.0; 3]).unwrap(),
        [1023.0, -1.0, 0.0],
    )
    .unwrap();
    assert!(
        CmRay::from_exact(window, &ray, 10).is_ok(),
        "excluded endpoint may lie on window edge"
    );
    let wide = ExportWindow::new(RegionKey::new([0; 3]).unwrap(), [3, 1, 1]).unwrap();
    assert!(matches!(
        CmRay::from_exact(wide, &ray, 10),
        Err(CmGpuError::Window)
    ));
    let export = world().snapshot().export(wide, export_limits()).unwrap();
    assert!(matches!(
        PackedSnapshot::new(&export, 100),
        Err(CmGpuError::Window)
    ));
    let mut bad = CmRay::from_exact(window, &ray, 10).unwrap();
    bad.pad0 = 1;
    assert!(bad.to_exact(window).is_err());
    bad.pad0 = 0;
    bad.cell[0] = -1;
    assert!(bad.to_exact(window).is_err());
}
