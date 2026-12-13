use super::*;

use crate::lightning::graph::LeaderPolarity;
use crate::lightning::pulse::HeidlerConfig;
use crate::lightning::refinement::{RefinedChannel, RefinementConfig};

use super::super::prepared::SourceKind;

const CLAPS: [SourceKey; 1] = [SourceKey {
    kind: SourceKind::Clap,
    seed: 42,
}];
const ROLLS: [SourceKey; 2] = [
    SourceKey {
        kind: SourceKind::Roll,
        seed: 7,
    },
    SourceKey {
        kind: SourceKind::Roll,
        seed: 1234,
    },
];

fn palette() -> SourcePalette<'static> {
    SourcePalette {
        claps: &CLAPS,
        rolls: &ROLLS,
    }
}

fn graph() -> ChannelGraph {
    let mut graph = ChannelGraph::new([-123, 456, 789], [20.0; 3], 0, 4).unwrap();
    let a = graph
        .append(NodeId(0), [120.0, 20.0, 20.0], 10, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(a, [220.0, 20.0, 20.0], 20, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(a, [120.0, 120.0, 20.0], 20, LeaderPolarity::Negative)
        .unwrap();
    graph
}

fn pulse(peak: f64) -> MappingPulse {
    MappingPulse {
        pulse_id: 4,
        origin: NodeId(0),
        onset_time_us: 100,
        envelope: HeidlerPulse::new(HeidlerConfig {
            peak_current_a: peak,
            rise_time_s: 2.0e-6,
            decay_time_s: 50.0e-6,
            exponent: 4.0,
        })
        .unwrap(),
        propagation: MtleConfig {
            speed_m_per_s: 1.0e8,
            attenuation_length_m: 1.0e300,
        },
        integration_duration_s: 0.001,
        initial_current_share: 1.0,
    }
}

fn map(graph: &ChannelGraph, pulses: &[MappingPulse]) -> MappedThunder {
    MappedThunder::prepare(
        graph,
        pulses,
        palette(),
        MappingConfig::default(),
        MappingLimits::default(),
    )
    .unwrap()
}

#[test]
fn conserved_branch_current_gives_squared_heating_and_physical_support() {
    let graph = graph();
    let pulse = pulse(30_000.0);
    let result = map(&graph, &[pulse]);
    let integral = pulse.envelope.integral_current_squared(0.0, 0.001).unwrap();
    assert!((result.total_heating_proxy_a2_s_m() / (150.0 * integral) - 1.0).abs() < 1.0e-14);
    let region = &result.regions()[0];
    assert_eq!(region.edge_count, 3);
    assert_eq!(region.bounds_min_m, [20.0; 3]);
    assert_eq!(region.bounds_max_m, [220.0, 120.0, 20.0]);
    assert_eq!(region.max_edge_length_m, 100.0);
    assert!((region.position_m[0] - 95.0).abs() < 1.0e-12);
    assert!((region.position_m[1] - (20.0 + 50.0 / 6.0)).abs() < 1.0e-12);
    assert_eq!(result.anchor_cm(), graph.anchor_cm());
    assert_eq!(result.edge_visits(), 3);
    assert_eq!(region.source, CLAPS[0]);
    assert_eq!(result.emissions()[0].position_m, region.position_m);
}

#[test]
fn attachment_origin_reroots_current_splitting_and_delay() {
    let graph = graph();
    let mut input = pulse(30_000.0);
    input.origin = NodeId(2);
    let result = map(&graph, &[input]);
    let region = &result.regions()[0];
    let integral = input.envelope.integral_current_squared(0.0, 0.001).unwrap();
    assert!((region.heating_proxy_a2_s_m / (150.0 * integral) - 1.0).abs() < 1.0e-14);
    assert!((region.position_m[0] - 145.0).abs() < 1.0e-12);
    assert!((region.mean_arclength_m - (50.0 * 100.0 + 150.0 * 50.0) / 150.0).abs() < 1.0e-12);
    assert_eq!(region.emission_time_us, input.onset_time_us + 1);
}

#[test]
fn opposite_branches_use_distinct_signed_spatial_cells() {
    let mut graph = ChannelGraph::new([0; 3], [0.0; 3], 0, 3).unwrap();
    graph
        .append(NodeId(0), [100.0, 0.0, 0.0], 0, LeaderPolarity::Positive)
        .unwrap();
    graph
        .append(NodeId(0), [-100.0, 0.0, 0.0], 0, LeaderPolarity::Negative)
        .unwrap();
    let result = MappedThunder::prepare(
        &graph,
        &[pulse(30_000.0)],
        palette(),
        MappingConfig {
            cell_size_m: 100.0,
            max_edge_length_m: 100.0,
            ..MappingConfig::default()
        },
        MappingLimits::default(),
    )
    .unwrap();
    assert_eq!(result.regions().len(), 2);
    assert_eq!(result.regions()[0].cell, [-1, 0, 0]);
    assert_eq!(result.regions()[1].cell, [0, 0, 0]);
    assert_eq!(result.regions()[0].position_m, [-50.0, 0.0, 0.0]);
    assert_eq!(result.regions()[1].position_m, [50.0, 0.0, 0.0]);
    assert_eq!(
        result.regions()[0].heating_proxy_a2_s_m,
        result.regions()[1].heating_proxy_a2_s_m
    );
}

#[test]
fn current_scaling_preserves_geometry_identity_and_scales_pressure() {
    let graph = graph();
    let half = map(&graph, &[pulse(15_000.0)]);
    let full = map(&graph, &[pulse(30_000.0)]);
    assert_eq!(
        full.total_heating_proxy_a2_s_m(),
        half.total_heating_proxy_a2_s_m() * 4.0
    );
    for (a, b) in full.regions().iter().zip(half.regions()) {
        assert_eq!(a.source, b.source);
        assert_eq!(a.cell, b.cell);
        assert_eq!(a.position_m, b.position_m);
        assert_eq!(a.mean_arclength_m, b.mean_arclength_m);
        assert_eq!(a.emission_time_us, b.emission_time_us);
        assert_eq!(a.heating_proxy_a2_s_m, b.heating_proxy_a2_s_m * 4.0);
        assert_eq!(a.gain, b.gain * 2.0);
    }
}

#[test]
fn initial_current_share_is_squared_before_source_pressure_conversion() {
    let graph = graph();
    let whole = map(&graph, &[pulse(30_000.0)]);
    let mut half_input = pulse(30_000.0);
    half_input.initial_current_share = 0.5;
    let half = map(&graph, &[half_input]);
    assert_eq!(
        whole.total_heating_proxy_a2_s_m(),
        half.total_heating_proxy_a2_s_m() * 4.0
    );
    assert_eq!(whole.emissions()[0].gain, half.emissions()[0].gain * 2.0);
}

#[test]
fn visual_refinement_cannot_change_mapping_and_input_graph_remains_unchanged() {
    let graph = graph();
    let before = graph.clone();
    let result = map(&graph, &[pulse(30_000.0)]);
    for depth in [0, 1, 5] {
        let _visual = RefinedChannel::new(
            &graph,
            RefinementConfig {
                depth,
                seed: 789,
                ..RefinementConfig::default()
            },
        )
        .unwrap();
        assert_eq!(map(&graph, &[pulse(30_000.0)]), result);
        assert_eq!(graph, before);
    }
}

#[test]
fn pulse_input_order_is_canonicalized_and_duplicate_ids_rejected() {
    let graph = graph();
    let a = pulse(30_000.0);
    let b = MappingPulse {
        pulse_id: 2,
        onset_time_us: 200,
        origin: NodeId(2),
        ..pulse(15_000.0)
    };
    assert_eq!(map(&graph, &[a, b]), map(&graph, &[b, a]));
    assert_eq!(map(&graph, &[a, b]).regions()[0].pulse_id, 2);
    assert_eq!(
        MappedThunder::prepare(
            &graph,
            &[a, a],
            palette(),
            MappingConfig::default(),
            MappingLimits::default()
        )
        .unwrap_err(),
        MappingError::InvalidPulse
    );
}

#[test]
fn zero_current_zero_share_and_empty_input_publish_no_sources() {
    let graph = graph();
    for pulses in [
        vec![],
        vec![pulse(0.0)],
        vec![MappingPulse {
            initial_current_share: 0.0,
            ..pulse(30_000.0)
        }],
    ] {
        let result = map(&graph, &pulses);
        assert!(result.emissions().is_empty());
        assert!(result.regions().is_empty());
        assert_eq!(result.total_heating_proxy_a2_s_m(), 0.0);
        assert_eq!(result.allocated_bytes(), size_of::<MappedThunder>());
    }
}

#[test]
fn isolated_root_is_valid_and_has_no_heating_measure() {
    let graph = ChannelGraph::new([0; 3], [0.0; 3], 0, 1).unwrap();
    let result = map(&graph, &[pulse(30_000.0)]);
    assert!(result.emissions().is_empty());
    assert_eq!(result.edge_visits(), 0);
}

#[test]
fn physical_clap_roll_classification_uses_only_cached_palette_keys() {
    let graph = graph();
    let result = MappedThunder::prepare(
        &graph,
        &[pulse(30_000.0)],
        palette(),
        MappingConfig {
            clap_distance_m: 0.0,
            ..MappingConfig::default()
        },
        MappingLimits::default(),
    )
    .unwrap();
    assert!(
        result
            .regions()
            .iter()
            .all(|region| ROLLS.contains(&region.source))
    );
    assert!(
        map(&graph, &[pulse(30_000.0)])
            .regions()
            .iter()
            .all(|region| CLAPS.contains(&region.source))
    );
}

#[test]
fn physical_edge_proxies_are_conserved_across_spatial_groups() {
    let graph = graph();
    let input = MappingPulse {
        propagation: MtleConfig {
            speed_m_per_s: 1.0e8,
            attenuation_length_m: 250.0,
        },
        ..pulse(30_000.0)
    };
    let single = map(&graph, &[input]);
    let multiple = MappedThunder::prepare(
        &graph,
        &[input],
        palette(),
        MappingConfig {
            cell_size_m: 100.0,
            max_edge_length_m: 100.0,
            ..MappingConfig::default()
        },
        MappingLimits::default(),
    )
    .unwrap();
    assert!(multiple.regions().len() > single.regions().len());
    assert_eq!(
        multiple.total_heating_proxy_a2_s_m(),
        single.total_heating_proxy_a2_s_m()
    );
    let grouped: f64 = multiple
        .regions()
        .iter()
        .map(|region| region.heating_proxy_a2_s_m)
        .sum();
    assert!((grouped / multiple.total_heating_proxy_a2_s_m() - 1.0).abs() < 1.0e-14);
}

#[test]
fn finite_attenuation_integral_matches_independent_dense_quadrature() {
    let start = 600.0;
    let length = 150.0;
    let lambda = 2_000.0;
    let (integral, mean) = geometry::attenuation_integral(start, length, lambda);
    let count = 10_000;
    let dx = length / f64::from(count);
    let (mut numerical, mut first_moment) = (0.0, 0.0);
    for step in 0..count {
        let offset = (f64::from(step) + 0.5) * dx;
        let weight = (-2.0 * (start + offset) / lambda).exp() * dx;
        numerical += weight;
        first_moment += weight * offset;
    }
    assert!((integral / numerical - 1.0).abs() < 1.0e-10);
    assert!((mean - first_moment / numerical).abs() < 1.0e-6);
}

#[test]
fn attenuation_limits_avoid_cancellation_overflow_and_nonfinite_centres() {
    assert_eq!(
        geometry::attenuation_integral(100.0, 100.0, f64::MAX),
        (100.0, 50.0)
    );
    let tiny = f64::MIN_POSITIVE;
    assert_eq!(
        geometry::attenuation_integral(0.0, 100.0, tiny),
        (tiny * 0.5, tiny * 0.5)
    );
    assert_eq!(
        geometry::attenuation_integral(100.0, 100.0, tiny),
        (0.0, tiny * 0.5)
    );
    for lambda in [1.0e-6, 100.0, 200_000.0, 200_001.0, 1.0e20, f64::MAX] {
        let (integral, mean) = geometry::attenuation_integral(0.0, 100.0, lambda);
        assert!(integral.is_finite() && integral > 0.0 && integral <= 100.0);
        assert!(mean.is_finite() && (0.0..=50.0).contains(&mean));
    }
}

mod validation;
