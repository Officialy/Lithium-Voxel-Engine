use super::*;
use bytemuck::Zeroable;
use lithium_atmosphere::lightning::{
    graph::{ChannelGraph, LeaderPolarity, NodeId},
    pulse::{HeidlerConfig, HeidlerPulse, MtleConfig},
    refinement::RefinementConfig,
    thunder::mapping::MappingPulse,
};
use lithium_core::{centimetres::RegionKey, cm_tree::ExportWindow};

pub(super) fn window() -> ExportWindow {
    ExportWindow::new(RegionKey::new([0; 3]).unwrap(), [1; 3]).unwrap()
}

pub(super) fn pulse() -> MappingPulse {
    MappingPulse {
        pulse_id: 1,
        origin: NodeId(0),
        onset_time_us: 100_000,
        envelope: HeidlerPulse::new(HeidlerConfig {
            peak_current_a: 30_000.0,
            rise_time_s: 2e-6,
            decay_time_s: 50e-6,
            exponent: 4.0,
        })
        .unwrap(),
        propagation: MtleConfig {
            speed_m_per_s: 1e8,
            attenuation_length_m: 1e8,
        },
        integration_duration_s: 0.1,
        initial_current_share: 1.0,
    }
}

fn graph() -> ChannelGraph {
    let mut graph = ChannelGraph::new([0; 3], [1.0, 1.0, 1.0], 0, 4).unwrap();
    let junction = graph
        .append(NodeId(0), [2.0, 1.0, 1.0], 1, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(junction, [2.0, 2.0, 1.0], 2, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(junction, [2.0, 0.1, 1.0], 3, LeaderPolarity::Negative)
        .unwrap();
    graph
}

fn prepare(graph: &ChannelGraph, pulses: &[MappingPulse], depth: u8) -> PreparedLightning {
    PreparedLightning::new(
        graph,
        pulses,
        window(),
        RefinementConfig {
            depth,
            ..Default::default()
        },
        LightningStyle::default(),
        LightningLimits::default(),
    )
    .unwrap()
}

#[test]
fn squared_branch_shares_and_refinement_independent_exposure() {
    let graph = graph();
    let coarse = prepare(&graph, &[pulse()], 0);
    let fine = prepare(&graph, &[pulse()], 3);
    let mut a = vec![LightningEnergy::zeroed(); coarse.edge_count()];
    let mut b = a.clone();
    coarse.write_exposure(100_000, 116_667, &mut a).unwrap();
    fine.write_exposure(100_000, 116_667, &mut b).unwrap();
    assert_eq!(a, b);
    assert_eq!(fine.segments().len(), 8 * coarse.segments().len());
    assert!((a[0].value / a[1].value - 4.0).abs() < 1e-5);
    assert!((a[1].value / a[2].value - 1.0).abs() < 1e-5);
    for edge in 0..3 {
        assert_eq!(
            fine.segments()
                .iter()
                .filter(|s| s.edge == edge)
                .map(|s| s.end_fraction_cm[3])
                .sum::<f32>(),
            1.0
        );
    }
}

#[test]
fn exposure_is_causal_additive_and_two_pulses_remain_separate() {
    let mut second = pulse();
    second.pulse_id = 2;
    second.onset_time_us += 40_000;
    let prepared = prepare(&graph(), &[pulse(), second], 0);
    let mut whole = vec![LightningEnergy::zeroed(); 3];
    let mut first = whole.clone();
    let mut last = whole.clone();
    prepared.write_exposure(0, 99_999, &mut whole).unwrap();
    assert!(whole.iter().all(|e| e.value == 0.0));
    prepared
        .write_exposure(100_000, 160_000, &mut whole)
        .unwrap();
    prepared
        .write_exposure(100_000, 140_000, &mut first)
        .unwrap();
    prepared
        .write_exposure(140_000, 160_000, &mut last)
        .unwrap();
    for i in 0..3 {
        assert!((whole[i].value - first[i].value - last[i].value).abs() < 1e-5);
    }
    prepared
        .write_exposure(u64::MAX - 100, u64::MAX, &mut whole)
        .unwrap();
    assert!(whole.iter().all(|e| e.value == 0.0));
}

#[test]
fn rerooting_conserves_equal_outward_current_at_the_new_origin() {
    let mut p = pulse();
    p.origin = NodeId(1);
    let prepared = prepare(&graph(), &[p], 0);
    let mut values = vec![LightningEnergy::zeroed(); 3];
    prepared
        .write_exposure(100_000, 120_000, &mut values)
        .unwrap();
    for value in &values[1..] {
        assert!((value.value / values[0].value - 1.0).abs() < 1e-5);
    }
}

#[test]
fn rounded_equal_arclengths_do_not_reverse_a_short_physical_edge() {
    let mut graph = ChannelGraph::new([0; 3], [1.0, 0.0, 0.0], 0, 4).unwrap();
    let junction = graph
        .append(NodeId(0), [2.0, 0.0, 0.0], 0, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(junction, [2.0, 1e-20, 0.0], 0, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(junction, [2.0, 0.0, 1.0], 0, LeaderPolarity::Positive)
        .unwrap();
    let prepared = prepare(&graph, &[pulse()], 0);
    let mut energy = [LightningEnergy::zeroed(); 3];
    prepared
        .write_exposure(100_000, 120_000, &mut energy)
        .unwrap();
    assert!((energy[0].value / energy[1].value - 4.0).abs() < 1e-5);
    assert!((energy[1].value / energy[2].value - 1.0).abs() < 1e-5);
}

#[test]
fn invalid_admission_never_publishes_partial_geometry() {
    let graph = graph();
    let build = |pulses: &[MappingPulse], limits: LightningLimits| {
        PreparedLightning::new(
            &graph,
            pulses,
            window(),
            RefinementConfig {
                depth: 2,
                ..Default::default()
            },
            LightningStyle::default(),
            limits,
        )
    };
    assert!(matches!(
        build(
            &[pulse()],
            LightningLimits {
                max_segments: 11,
                ..Default::default()
            }
        ),
        Err(LightningError::Budget)
    ));
    assert!(matches!(
        build(
            &[pulse()],
            LightningLimits {
                max_bytes: 1,
                ..Default::default()
            }
        ),
        Err(LightningError::Budget)
    ));
    assert!(matches!(
        build(&[pulse(), pulse()], LightningLimits::default()),
        Err(LightningError::Invalid)
    ));
    let mut unborn = pulse();
    unborn.onset_time_us = 0;
    assert!(matches!(
        build(&[unborn], LightningLimits::default()),
        Err(LightningError::Invalid)
    ));
    let prepared = prepare(&graph, &[pulse()], 0);
    assert!(matches!(
        prepared.write_exposure(1, 2, &mut []),
        Err(LightningError::ExposureCount)
    ));
    assert!(matches!(
        prepared.write_exposure(2, 1, &mut [LightningEnergy::zeroed(); 3]),
        Err(LightningError::Invalid)
    ));
}

#[test]
fn wgsl_validates_with_baseline_features_and_matches_struct_sizes() {
    let module = naga::front::wgsl::parse_str(shader_source()).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap();
    for (name, expected) in [
        ("LightningSegment", 48),
        ("LightningEnergy", 16),
        ("LightningUniform", 32),
        ("LightningEdgeBounds", 48),
    ] {
        let span = module
            .types
            .iter()
            .find_map(|(_, ty)| (ty.name.as_deref() == Some(name)).then_some(&ty.inner))
            .unwrap();
        assert!(matches!(span, naga::TypeInner::Struct { span, .. } if *span == expected));
    }
}

#[test]
fn conservative_edge_culling_matches_baseline_and_reduces_closest_tests() {
    use crate::cm_gpu::{CmHit, CmRayQ12, CmStatus, surface_point};
    let prepared = prepare(&graph(), &[pulse()], 4);
    let energy = vec![
        LightningEnergy {
            value: 0.5,
            reserved: [0; 3]
        };
        prepared.edge_count()
    ];
    let mut closest = 0u64;
    let mut baseline = 0u64;
    for y in (1..500).step_by(7) {
        for z in (1..500).step_by(11) {
            for face in [false, true] {
                let ray = CmRayQ12 {
                    cell: [0, y, z],
                    fraction_q12: [2048; 3],
                    displacement_q12: [450 * 4096, 0, 0],
                    work: 8192,
                    ..CmRayQ12::zeroed()
                };
                let hit = if face {
                    CmHit {
                        status: CmStatus::Hit as u32,
                        material: 1,
                        t_num: 799,
                        t_den: 900,
                        cell: [400, y, z],
                        normal: [-1, 0, 0],
                        ..CmHit::zeroed()
                    }
                } else {
                    CmHit {
                        status: CmStatus::Miss as u32,
                        t_den: 1,
                        ..CmHit::zeroed()
                    }
                };
                let point = surface_point(ray, hit);
                let input = [12, 23, 34, if face { 255 } else { 0 }];
                let flat = lightning_pixel(
                    input,
                    ray,
                    hit,
                    point,
                    prepared.segments(),
                    &energy,
                    prepared.style(),
                );
                let (fast, visits) =
                    lightning_pixel_accelerated(input, ray, hit, point, &prepared, &energy);
                assert_eq!(fast, flat, "y={y} z={z} face={face}");
                closest += u64::from(visits.closest_segments);
                baseline += prepared.segments().len() as u64;
                if face {
                    assert_eq!(visits.surface_segments as usize, prepared.segments().len());
                }
            }
        }
    }
    eprintln!("R08 conservative culling: {closest} closest-point tests / {baseline} baseline");
    assert!(
        closest * 4 < baseline,
        "culling must save real primitive work"
    );
}

#[test]
fn straight_curve_subdivision_does_not_brighten_shared_end_caps() {
    use crate::cm_gpu::{CmHit, CmRayQ12, CmStatus, surface_point};
    let mut graph = ChannelGraph::new([0; 3], [2.0, 0.5, 0.5], 0, 2).unwrap();
    graph
        .append(NodeId(0), [2.0, 3.5, 0.5], 1, LeaderPolarity::Positive)
        .unwrap();
    let build = |depth| {
        PreparedLightning::new(
            &graph,
            &[pulse()],
            window(),
            RefinementConfig {
                depth,
                roughness: 0.0,
                ..Default::default()
            },
            LightningStyle {
                radius_cm: 1.0,
                surface_gain_cm2: 0.0,
                ..Default::default()
            },
            LightningLimits::default(),
        )
        .unwrap()
    };
    let coarse = build(0);
    let fine = build(4);
    let energy = [LightningEnergy {
        value: 0.5,
        reserved: [0; 3],
    }];
    let hit = CmHit {
        status: CmStatus::Miss as u32,
        t_den: 1,
        ..CmHit::zeroed()
    };
    for y in [50, 125, 200, 275, 350] {
        let ray = CmRayQ12 {
            cell: [0, y, 50],
            fraction_q12: [0, 0, 2048],
            displacement_q12: [400 * 4096, 0, 0],
            work: 8192,
            ..CmRayQ12::zeroed()
        };
        let a = lightning_pixel(
            [0; 4],
            ray,
            hit,
            surface_point(ray, hit),
            coarse.segments(),
            &energy,
            coarse.style(),
        );
        let b = lightning_pixel(
            [0; 4],
            ray,
            hit,
            surface_point(ray, hit),
            fine.segments(),
            &energy,
            fine.style(),
        );
        assert_eq!(a, b, "straight curve at y={y}");
    }
}
