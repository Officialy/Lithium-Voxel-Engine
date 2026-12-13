use super::*;

fn key(seed: u64) -> SourceKey {
    SourceKey {
        kind: SourceKind::Clap,
        seed,
    }
}

#[test]
fn admission_rejects_all_inputs_before_synthesis_work() {
    assert!(matches!(
        PreparedThunderBank::prepare(47_999, &[key(42)], BankLimits::default()),
        Err(BankError::UnsupportedSampleRate)
    ));
    assert!(matches!(
        PreparedThunderBank::prepare(48_000, &[key(42), key(42)], BankLimits::default()),
        Err(BankError::DuplicateSource)
    ));
    let limit = BankLimits {
        max_sources: 1,
        ..BankLimits::default()
    };
    assert!(matches!(
        PreparedThunderBank::prepare(48_000, &[key(42), key(43)], limit),
        Err(BankError::SourceBudget)
    ));
    let limit = BankLimits {
        max_bytes: 1024,
        source_limits: SourceLimits {
            max_events: 1,
            ..SourceLimits::default()
        },
        ..BankLimits::default()
    };
    // The retained-size gate must win over the deliberately exhausted source work gate.
    assert!(matches!(
        PreparedThunderBank::prepare(48_000, &[key(42)], limit),
        Err(BankError::MemoryBudget)
    ));
}

#[test]
fn empty_cache_is_valid_but_still_validates_source_limits() {
    let bank = PreparedThunderBank::prepare(48_000, &[], BankLimits::default()).unwrap();
    assert_eq!(bank.source_count(), 0);
    assert_eq!(bank.sample_rate_hz(), 48_000);
    assert_eq!(bank.allocated_bytes(), size_of::<PreparedThunderBank>());
    assert!(bank.source(key(0)).is_none());
    let limits = BankLimits {
        source_limits: SourceLimits {
            max_events: 0,
            ..SourceLimits::default()
        },
        ..BankLimits::default()
    };
    assert!(matches!(
        PreparedThunderBank::prepare(48_000, &[], limits),
        Err(BankError::Source(SourceError::InvalidLimits))
    ));
}

#[test]
fn native_cache_retains_pcm_identity_and_reports_actual_storage() {
    let bank = PreparedThunderBank::prepare(22_050, &[key(42)], BankLimits::default()).unwrap();
    let pcm = bank.source(key(42)).unwrap();
    assert_eq!(pcm.len(), 66_150);
    assert!(
        pcm.iter()
            .all(|sample| sample.is_finite() && (sample * 32768.0).fract() == 0.0)
    );
    assert!(pcm.iter().any(|sample| sample.abs() > 0.1));
    let info = bank.source_info().next().unwrap();
    assert_eq!(info.key, key(42));
    assert_eq!(info.frames, pcm.len());
    assert!(info.retained_bytes >= std::mem::size_of_val(pcm));
    assert_eq!(
        bank.allocated_bytes(),
        size_of::<PreparedThunderBank>()
            + bank.clips.capacity() * size_of::<SourceClip>()
            + info.retained_bytes
    );
    assert!(info.synthesis_allocated_bytes >= info.retained_bytes);
    assert!(info.stochastic_events > 0);
    assert!(bank.preparation_peak_bound_bytes() > bank.allocated_bytes());
}

#[test]
fn output_lengths_use_integer_ceiling_without_rate_drift() {
    for rate in [22_050, 44_100, 48_000, 96_000] {
        assert_eq!(output_frames(66_150, rate), 3 * rate as usize);
        let roll = output_frames(66_000, rate);
        assert!((roll as u64) * 22_050 >= 66_000 * u64::from(rate));
        assert!(((roll - 1) as u64) * 22_050 < 66_000 * u64::from(rate));
    }
}
