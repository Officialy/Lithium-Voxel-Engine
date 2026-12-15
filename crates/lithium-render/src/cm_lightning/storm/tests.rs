use super::super::{
    LightningEnergy, LightningError, LightningLimits, LightningStyle, PreparedLightning,
};
use super::*;
use crate::cm_gpu::{CmHit, CmRayQ12, CmStatus, surface_point};
use bytemuck::Zeroable;
use glam::UVec2;
use lithium_atmosphere::lightning::{
    graph::{ChannelGraph, LeaderPolarity, NodeId},
    refinement::RefinementConfig,
};
use lithium_core::{
    centimetres::RegionKey,
    cm_store::RegistryKey,
    cm_tree::{CellBox, Query, TreeLimits, TreeSnapshot, TreeWorld},
};

pub(super) fn prepared() -> PreparedLightning {
    let mut graph = ChannelGraph::new([0; 3], [2.0, 3.0, 2.50], 0, 2).unwrap();
    graph
        .append(NodeId(0), [2.0, 3.0, 2.62], 1, LeaderPolarity::Positive)
        .unwrap();
    PreparedLightning::new(
        &graph,
        &[super::super::tests::pulse()],
        super::super::tests::window(),
        RefinementConfig {
            depth: 2,
            roughness: 0.0,
            ..Default::default()
        },
        LightningStyle {
            radius_cm: 1.0,
            surface_gain_cm2: 100_000.0,
            ..Default::default()
        },
        LightningLimits::default(),
    )
    .unwrap()
}

pub(super) fn config() -> StormTransportConfig {
    StormTransportConfig {
        cloud: StormCloud {
            center_cm: [256.0; 3],
            radii_cm: [150.0; 3],
            gain_cm2: 50_000.0,
            ..Default::default()
        },
        grid: [6; 3],
        emitter_bins: 1,
        march_steps: 48,
        trace_work: 4096,
        ..Default::default()
    }
}

pub(super) fn worlds() -> (TreeSnapshot, TreeSnapshot, TreeSnapshot) {
    let mut world = TreeWorld::new(
        RegistryKey([0x85; 32]),
        TreeLimits {
            leaf_bytes: 1 << 20,
            leaf_entries: 8192,
            branches: 8192,
            regions: 1,
            edits: 100_000,
        },
    );
    let unknown = world.snapshot();
    world
        .fill_region(
            world.snapshot().revision(),
            RegionKey::new([0; 3]).unwrap(),
            0,
        )
        .unwrap();
    world
        .fill_box(
            world.snapshot().revision(),
            CellBox::new([180, 90, 240], [220, 100, 272]).unwrap(),
            1,
            100_000,
        )
        .unwrap();
    let open = world.snapshot();
    world
        .fill_box(
            world.snapshot().revision(),
            CellBox::new([190, 190, 240], [211, 211, 271]).unwrap(),
            1,
            100_000,
        )
        .unwrap();
    (open, world.snapshot(), unknown)
}

pub(super) fn trace(snapshot: &TreeSnapshot, ray: CmRayQ12) -> CmStatus {
    let Ok(exact) = ray.to_exact(super::super::tests::window()) else {
        return CmStatus::InvalidRay;
    };
    match snapshot.raycast(&exact, ray.work as usize) {
        Query::Ready(None) => CmStatus::Miss,
        Query::Ready(Some(_)) => CmStatus::Hit,
        Query::Pending(_) => CmStatus::Pending,
        Query::BudgetExceeded => CmStatus::Budget,
    }
}

pub(super) fn surface() -> (CmRayQ12, CmHit) {
    let ray = CmRayQ12 {
        cell: [200, 150, 256],
        displacement_q12: [0, -100 * 4096, 0],
        work: 8192,
        ..CmRayQ12::zeroed()
    };
    let hit = CmHit {
        status: CmStatus::Hit as u32,
        material: 1,
        t_num: 1,
        t_den: 2,
        cell: [200, 99, 256],
        normal: [0, 1, 0],
        ..CmHit::zeroed()
    };
    (ray, hit)
}

#[test]
fn real_voxel_visibility_separates_open_blocked_unknown_and_budget() {
    let lightning = prepared();
    let (open, blocked, unknown) = worlds();
    let (ray, hit) = surface();
    let point = surface_point(ray, hit);
    let energy = [LightningEnergy {
        value: 0.5,
        reserved: [0; 3],
    }];
    let mut results = Vec::new();
    for snapshot in [&open, &blocked, &unknown] {
        let prepared = PreparedStormTransport::new(&lightning, UVec2::new(1, 1), config()).unwrap();
        let mut oracle = StormReference::new(prepared, |r| trace(snapshot, r)).unwrap();
        oracle.write_exposure(&energy).unwrap();
        results.push(oracle.surface_light(point, |r| trace(snapshot, r)));
    }
    assert!(results[0].0 > 0.0);
    assert_eq!(results[0].1, StormStatus(0));
    assert_eq!(results[1], (0.0, StormStatus(0)));
    assert_eq!(results[2], (0.0, StormStatus(StormStatus::PENDING)));
    let prepared = PreparedStormTransport::new(&lightning, UVec2::new(1, 1), config()).unwrap();
    let mut oracle = StormReference::new(prepared, |_| CmStatus::Budget).unwrap();
    oracle.write_exposure(&energy).unwrap();
    assert_eq!(
        oracle.surface_light(point, |_| CmStatus::Budget),
        (0.0, StormStatus(StormStatus::BUDGET))
    );
}

#[test]
fn in_cloud_flash_is_visible_off_the_channel_and_zero_is_exact() {
    let lightning = prepared();
    let (open, _, _) = worlds();
    let mut oracle = StormReference::new(
        PreparedStormTransport::new(&lightning, UVec2::new(1, 1), config()).unwrap(),
        |r| trace(&open, r),
    )
    .unwrap();
    let ray = CmRayQ12 {
        cell: [0, 250, 256],
        displacement_q12: [500 * 4096, 0, 0],
        work: 8192,
        ..CmRayQ12::zeroed()
    };
    let hit = CmHit {
        status: CmStatus::Miss as u32,
        t_den: 1,
        ..CmHit::zeroed()
    };
    let point = surface_point(ray, hit);
    let base = [2, 3, 4, 0];
    oracle
        .write_exposure(&[LightningEnergy {
            value: 0.5,
            reserved: [0; 3],
        }])
        .unwrap();
    let (lit, status) = oracle.pixel(base, ray, hit, point, |r| trace(&open, r));
    assert_eq!(status, StormStatus(0));
    assert!(lit[2] > base[2] + 20, "in-cloud glow {lit:?}");
    assert_eq!(lit[3], 255);
    oracle.write_exposure(&[LightningEnergy::zeroed()]).unwrap();
    assert_eq!(
        oracle.pixel(base, ray, hit, point, |_| panic!("zero must not query")),
        (base, StormStatus(0))
    );
}

#[test]
fn strict_admission_and_quantized_shadow_contract() {
    let lightning = prepared();
    for limited in [
        StormTransportConfig {
            max_bytes: 1,
            ..config()
        },
        StormTransportConfig {
            max_trace_probes: 1,
            ..config()
        },
    ] {
        assert!(matches!(
            PreparedStormTransport::new(&lightning, UVec2::new(16, 16), limited),
            Err(LightningError::Budget)
        ));
    }
    assert!(matches!(
        PreparedStormTransport::new(&lightning, UVec2::new(u32::MAX, u32::MAX), config()),
        Err(LightningError::Budget)
    ));
    let window = super::super::tests::window();
    let ray = shadow_ray_q12(
        window,
        [200 * 4096, 100 * 4096 + 1, 256 * 4096],
        [200 * 4096, 300 * 4096, 256 * 4096],
        4096,
    )
    .unwrap();
    assert_eq!(ray.fraction_q12, [0, 1, 0]);
    assert!(ray.to_exact(window).is_ok());
    assert!(shadow_ray_q12(window, [-1, 0, 0], [1; 3], 1).is_err());
    assert!(shadow_ray_q12(window, [0; 3], [0; 3], 1).is_err());
    assert!(shadow_ray_q12(window, [512 * 4096, 0, 0], [0; 3], 1).is_err());
}

#[test]
fn composed_q12_transport_shader_validates_and_matches_wire_abi() {
    let source = shader_source();
    let module = naga::front::wgsl::parse_str(&source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
    for (name, size) in [
        ("StormEmitter", 32),
        ("StormCell", 16),
        ("StormUniform", 112),
    ] {
        let (_, ty) = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some(name))
            .unwrap();
        assert!(matches!(ty.inner, naga::TypeInner::Struct { span, .. } if span == size));
    }
}
