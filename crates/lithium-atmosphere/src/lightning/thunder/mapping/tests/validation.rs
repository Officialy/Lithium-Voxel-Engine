use super::*;

#[test]
fn pressure_conversion_avoids_an_overflowing_intermediate_heating_ratio() {
    let graph = graph();
    let input = pulse(30_000.0);
    let baseline = map(&graph, &[input]);
    let reference = f64::MIN_POSITIVE;
    assert!((baseline.total_heating_proxy_a2_s_m() / reference).is_infinite());
    let result = MappedThunder::prepare(
        &graph,
        &[input],
        palette(),
        MappingConfig {
            reference_heating_a2_s_m: reference,
            pressure_scale: 1.0e-158,
            ..MappingConfig::default()
        },
        MappingLimits::default(),
    )
    .unwrap();
    assert!(result.emissions()[0].gain.is_finite());
    assert!(result.emissions()[0].gain > 0.0);
    assert!(result.emissions()[0].gain < 1.0);
}

#[test]
fn input_work_region_and_byte_limits_reject_complete_mapping() {
    let graph = graph();
    let input = pulse(30_000.0);
    for (limits, error) in [
        (
            MappingLimits {
                max_nodes: 3,
                ..MappingLimits::default()
            },
            MappingError::InputBudget,
        ),
        (
            MappingLimits {
                max_edge_visits: 2,
                ..MappingLimits::default()
            },
            MappingError::WorkBudget,
        ),
        (
            MappingLimits {
                max_bytes: size_of::<MappedThunder>(),
                ..MappingLimits::default()
            },
            MappingError::MemoryBudget,
        ),
    ] {
        assert_eq!(
            MappedThunder::prepare(
                &graph,
                &[input],
                palette(),
                MappingConfig::default(),
                limits
            )
            .unwrap_err(),
            error
        );
    }
    assert_eq!(
        MappedThunder::prepare(
            &graph,
            &[input],
            palette(),
            MappingConfig {
                cell_size_m: 100.0,
                max_edge_length_m: 100.0,
                ..MappingConfig::default()
            },
            MappingLimits {
                max_regions: 1,
                ..MappingLimits::default()
            }
        )
        .unwrap_err(),
        MappingError::RegionBudget
    );
    let limits = MappingLimits {
        max_regions: 1,
        ..MappingLimits::default()
    };
    let result = MappedThunder::prepare(
        &graph,
        &[input],
        palette(),
        MappingConfig::default(),
        limits,
    )
    .unwrap();
    assert!(result.allocated_bytes() < result.preparation_peak_bound_bytes());
    assert_eq!(
        MappedThunder::prepare(
            &graph,
            &[input],
            palette(),
            MappingConfig::default(),
            MappingLimits {
                max_bytes: result.preparation_peak_bound_bytes() - 1,
                ..limits
            }
        )
        .unwrap_err(),
        MappingError::MemoryBudget
    );
}

#[test]
fn geometry_scale_and_edge_length_are_admitted_explicitly() {
    let graph = graph();
    assert_eq!(
        MappedThunder::prepare(
            &graph,
            &[pulse(30_000.0)],
            palette(),
            MappingConfig {
                max_edge_length_m: 99.0,
                ..MappingConfig::default()
            },
            MappingLimits::default()
        )
        .unwrap_err(),
        MappingError::EdgeLengthLimit
    );
    let distant = ChannelGraph::new([0; 3], [1.0e10, 0.0, 0.0], 0, 1).unwrap();
    assert_eq!(
        MappedThunder::prepare(
            &distant,
            &[],
            palette(),
            MappingConfig::default(),
            MappingLimits::default()
        )
        .unwrap_err(),
        MappingError::InvalidGeometry
    );
}

#[test]
fn gain_excess_fails_without_per_event_normalization() {
    let graph = graph();
    let input = pulse(30_000.0);
    let gain = f64::from(map(&graph, &[input]).emissions()[0].gain);
    assert_eq!(
        MappedThunder::prepare(
            &graph,
            &[input],
            palette(),
            MappingConfig {
                max_total_pressure_gain: gain * 0.5,
                ..MappingConfig::default()
            },
            MappingLimits::default()
        )
        .unwrap_err(),
        MappingError::GainBudget
    );
    assert_eq!(
        MappedThunder::prepare(
            &graph,
            &[input],
            palette(),
            MappingConfig {
                reference_heating_a2_s_m: f64::MIN_POSITIVE,
                ..MappingConfig::default()
            },
            MappingLimits::default()
        )
        .unwrap_err(),
        MappingError::GainBudget
    );
}

#[test]
fn pulse_validation_rejects_unknown_origins_future_geometry_and_bad_parameters() {
    let graph = graph();
    for (input, error) in [
        (
            MappingPulse {
                origin: NodeId(99),
                ..pulse(30_000.0)
            },
            MappingError::InvalidPulse,
        ),
        (
            MappingPulse {
                onset_time_us: 19,
                ..pulse(30_000.0)
            },
            MappingError::ChannelNotBorn,
        ),
        (
            MappingPulse {
                onset_time_us: MAX_TIME_US + 1,
                ..pulse(30_000.0)
            },
            MappingError::InvalidPulse,
        ),
        (
            MappingPulse {
                integration_duration_s: 0.0,
                ..pulse(30_000.0)
            },
            MappingError::InvalidPulse,
        ),
        (
            MappingPulse {
                initial_current_share: f64::NAN,
                ..pulse(30_000.0)
            },
            MappingError::InvalidPulse,
        ),
        (
            MappingPulse {
                propagation: MtleConfig {
                    speed_m_per_s: 1.0e-9,
                    attenuation_length_m: 2_000.0,
                },
                ..pulse(30_000.0)
            },
            MappingError::TimeOverflow,
        ),
    ] {
        assert_eq!(
            MappedThunder::prepare(
                &graph,
                &[input],
                palette(),
                MappingConfig::default(),
                MappingLimits::default()
            )
            .unwrap_err(),
            error
        );
    }
}

#[test]
fn invalid_configuration_and_palette_are_rejected_before_synthesis() {
    let graph = graph();
    for config in [
        MappingConfig {
            cell_size_m: f64::NAN,
            ..MappingConfig::default()
        },
        MappingConfig {
            max_edge_length_m: 501.0,
            ..MappingConfig::default()
        },
        MappingConfig {
            reference_heating_a2_s_m: 0.0,
            ..MappingConfig::default()
        },
        MappingConfig {
            pressure_scale: -1.0,
            ..MappingConfig::default()
        },
    ] {
        assert_eq!(
            MappedThunder::prepare(&graph, &[], palette(), config, MappingLimits::default())
                .unwrap_err(),
            MappingError::InvalidConfiguration
        );
    }
    for palette in [
        SourcePalette {
            claps: &[],
            rolls: &ROLLS,
        },
        SourcePalette {
            claps: &ROLLS,
            rolls: &ROLLS,
        },
        SourcePalette {
            claps: &[CLAPS[0], CLAPS[0]],
            rolls: &ROLLS,
        },
    ] {
        assert_eq!(
            MappedThunder::prepare(
                &graph,
                &[],
                palette,
                MappingConfig::default(),
                MappingLimits::default()
            )
            .unwrap_err(),
            MappingError::InvalidPalette
        );
    }
}
