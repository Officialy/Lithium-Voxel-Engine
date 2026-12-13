//! Admission and native-source contracts, not listening-quality assertions.

use super::*;

#[test]
fn invalid_limits_are_rejected_before_preparation() {
    for limits in [
        SourceLimits {
            max_allocated_bytes: 0,
            ..SourceLimits::default()
        },
        SourceLimits {
            max_allocated_bytes: HARD_BYTES + 1,
            ..SourceLimits::default()
        },
        SourceLimits {
            max_events: 0,
            ..SourceLimits::default()
        },
        SourceLimits {
            max_events: HARD_EVENTS + 1,
            ..SourceLimits::default()
        },
    ] {
        assert!(matches!(
            render(SourceKind::Clap, 42, limits),
            Err(SourceError::InvalidLimits)
        ));
    }
}

#[test]
fn source_frame_requirement_is_preflighted() {
    for kind in [SourceKind::Clap, SourceKind::Roll] {
        let bytes = frame_count(kind) * size_of::<f32>();
        let limits = SourceLimits {
            max_allocated_bytes: bytes - 1,
            ..SourceLimits::default()
        };
        assert!(
            matches!(render(kind, 42, limits), Err(SourceError::MemoryBudget { requested_bytes, limit_bytes }) if requested_bytes == bytes && limit_bytes == bytes - 1)
        );
    }
}

#[test]
fn cumulative_capacity_does_not_receive_drop_credits() {
    let mut budget = Budget::new(SourceLimits {
        max_allocated_bytes: 32,
        max_events: 1,
    })
    .expect("valid test limits");
    let vector = budget.filled(8, 0u32).expect("eight u32 values fit");
    assert_eq!(budget.allocated_bytes, vector.capacity() * size_of::<u32>());
    drop(vector);
    assert!(matches!(
        budget.vector::<u32>(1),
        Err(SourceError::MemoryBudget { .. })
    ));
}

#[test]
fn stochastic_work_exhaustion_returns_an_error() {
    for kind in [SourceKind::Clap, SourceKind::Roll] {
        let limits = SourceLimits {
            max_events: 1,
            ..SourceLimits::default()
        };
        assert!(matches!(
            render(kind, 42, limits),
            Err(SourceError::WorkBudget { limit: 1 })
        ));
    }
}

#[test]
fn accepted_sources_have_native_quantized_samples_and_accounting() {
    for (kind, seed) in [
        (SourceKind::Clap, 42),
        (SourceKind::Roll, 7),
        (SourceKind::Roll, 1234),
    ] {
        let source = render(kind, seed, SourceLimits::default())
            .expect("accepted audition seeds fit default limits");
        assert_eq!(source.samples.len(), frame_count(kind));
        assert!(
            source
                .samples
                .iter()
                .all(|v| v.is_finite() && v.abs() < 1.0 && (v * 32768.0).fract() == 0.0)
        );
        assert_eq!(source.samples.last(), Some(&0.0));
        assert!(source.samples.iter().any(|v| v.abs() > 0.01));
        assert!(source.allocated_bytes >= source.samples.capacity() * size_of::<f32>());
        assert!(source.allocated_bytes <= SourceLimits::default().max_allocated_bytes);
        assert!(
            source.stochastic_events > 0
                && source.stochastic_events <= SourceLimits::default().max_events
        );
    }
}

#[test]
fn exact_work_boundary_preserves_the_waveform_and_lower_cap_rejects() {
    let reference =
        render(SourceKind::Clap, 42, SourceLimits::default()).expect("accepted seed fits");
    let limits = SourceLimits {
        max_events: reference.stochastic_events,
        ..SourceLimits::default()
    };
    let exact = render(SourceKind::Clap, 42, limits).expect("exact event count is admitted");
    assert_eq!(reference.samples, exact.samples);
    assert_eq!(reference.stochastic_events, exact.stochastic_events);
    let below = SourceLimits {
        max_events: reference.stochastic_events - 1,
        ..limits
    };
    assert!(matches!(
        render(SourceKind::Clap, 42, below),
        Err(SourceError::WorkBudget { .. })
    ));
}

#[test]
fn actual_capacity_boundary_is_enforced() {
    let reference =
        render(SourceKind::Roll, 7, SourceLimits::default()).expect("accepted seed fits");
    let limits = SourceLimits {
        max_allocated_bytes: reference.allocated_bytes,
        ..SourceLimits::default()
    };
    let exact = render(SourceKind::Roll, 7, limits).expect("exact cumulative capacities fit");
    assert_eq!(reference.samples, exact.samples);
    assert_eq!(reference.allocated_bytes, exact.allocated_bytes);
    let below = SourceLimits {
        max_allocated_bytes: reference.allocated_bytes - 1,
        ..limits
    };
    assert!(matches!(
        render(SourceKind::Roll, 7, below),
        Err(SourceError::MemoryBudget { .. })
    ));
}

#[test]
fn adjacent_seed_changes_the_source_without_changing_its_format() {
    let first = render(SourceKind::Roll, 7, SourceLimits::default()).expect("seed fits");
    let other = render(SourceKind::Roll, 8, SourceLimits::default()).expect("adjacent seed fits");
    assert_eq!(first.samples.len(), other.samples.len());
    assert_ne!(first.samples, other.samples);
}
