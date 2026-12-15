use super::*;

fn config() -> ScheduleConfig {
    ScheduleConfig {
        lineage: 21,
        seed: 7,
        first_time_us: 100,
        interval_us: 100,
        jitter_us: 20,
        max_due_per_poll: 3,
    }
}

#[test]
fn bounded_fifo_catchup_preserves_the_same_events_as_frequent_polling() {
    let mut frequent = StormSchedule::new(config()).unwrap();
    let mut expected = Vec::new();
    for now in (0..=10_000).step_by(10) {
        let result = frequent.poll(now).unwrap();
        assert!(!result.backlog);
        expected.extend_from_slice(result.events);
    }
    let mut delayed = StormSchedule::new(config()).unwrap();
    let capacity = delayed.due.capacity();
    let mut actual = Vec::new();
    loop {
        let result = delayed.poll(10_000).unwrap();
        assert!(result.events.len() <= 3);
        actual.extend_from_slice(result.events);
        if !result.backlog {
            break;
        }
        assert!(result.next_time_us <= 10_000);
    }
    assert_eq!(actual, expected);
    assert_eq!(delayed.due.capacity(), capacity);
    assert!(actual.len() > 90);
    for pair in actual.windows(2) {
        assert_eq!(pair[1].key.serial, pair[0].key.serial + 1);
        assert!((80..=120).contains(&(pair[1].time_us - pair[0].time_us)));
        assert_ne!(pair[1].source_seed, pair[0].source_seed);
    }
    assert!(delayed.poll(10_000).unwrap().events.is_empty());
}

#[test]
fn versioned_snapshot_restores_identical_backlogged_continuation() {
    let mut original = StormSchedule::new(config()).unwrap();
    assert!(original.poll(1200).unwrap().backlog);
    let snapshot = original.snapshot();
    let bytes = snapshot.to_bytes();
    assert_eq!(ScheduleSnapshot::from_bytes(&bytes).unwrap(), snapshot);
    let mut restored =
        StormSchedule::restore(ScheduleSnapshot::from_bytes(&bytes).unwrap()).unwrap();
    for now in [1200, 1200, 1200, 1201, 1300, 4000, 4000, 4000] {
        let a = original.poll(now).unwrap();
        let b = restored.poll(now).unwrap();
        assert_eq!(a.events, b.events);
        assert_eq!((a.backlog, a.next_time_us), (b.backlog, b.next_time_us));
        assert_eq!(original.snapshot(), restored.snapshot());
    }
}

#[test]
fn backwards_clock_and_overflow_do_not_publish_partial_batches_or_advance_state() {
    let mut schedule = StormSchedule::new(config()).unwrap();
    schedule.poll(500).unwrap();
    let before = schedule.snapshot();
    assert!(matches!(
        schedule.poll(499),
        Err(ScheduleError::BackwardsTime)
    ));
    assert_eq!(schedule.snapshot(), before);

    let mut end = StormSchedule::new(ScheduleConfig {
        first_time_us: u64::MAX - 150,
        interval_us: 100,
        jitter_us: 0,
        ..config()
    })
    .unwrap();
    let before = end.snapshot();
    // The first event fits, but the second has no representable continuation.
    assert!(matches!(end.poll(u64::MAX), Err(ScheduleError::Overflow)));
    assert!(end.due.is_empty());
    assert_eq!(end.snapshot(), before);
}

#[test]
fn interval_and_preparation_streams_are_stable_and_lineage_bound() {
    let mut first = StormSchedule::new(config()).unwrap();
    let mut second = StormSchedule::new(ScheduleConfig {
        lineage: 22,
        ..config()
    })
    .unwrap();
    let a = first.poll(1000).unwrap().events.to_vec();
    let b = second.poll(1000).unwrap().events.to_vec();
    assert_eq!(a[0].time_us, b[0].time_us);
    assert_ne!(a[0].key, b[0].key);
    assert_ne!(a[0].source_seed, b[0].source_seed);
    for event in a {
        assert_eq!(
            event.source_seed,
            stream_value(config(), event.key.serial, 0xa13f_7328_25ba_9c17)
        );
    }
}

#[test]
fn invalid_limits_and_malformed_or_unknown_snapshot_versions_are_rejected() {
    for bad in [
        ScheduleConfig {
            max_due_per_poll: 0,
            ..config()
        },
        ScheduleConfig {
            max_due_per_poll: MAX_DUE_EVENTS + 1,
            ..config()
        },
        ScheduleConfig {
            interval_us: 0,
            ..config()
        },
        ScheduleConfig {
            jitter_us: 100,
            ..config()
        },
        ScheduleConfig {
            interval_us: u64::MAX,
            jitter_us: 1,
            ..config()
        },
    ] {
        assert!(matches!(
            StormSchedule::new(bad),
            Err(ScheduleError::InvalidConfiguration)
        ));
    }
    let bytes = StormSchedule::new(config()).unwrap().snapshot().to_bytes();
    let mut version = bytes;
    version[8..10].copy_from_slice(&2_u16.to_le_bytes());
    assert_eq!(
        ScheduleSnapshot::from_bytes(&version),
        Err(ScheduleError::UnsupportedVersion(2))
    );
    assert_eq!(
        ScheduleSnapshot::from_bytes(&bytes[..79]),
        Err(ScheduleError::InvalidEncoding)
    );
    let mut malformed = bytes;
    malformed[64..72].copy_from_slice(&101_u64.to_le_bytes());
    assert_eq!(
        ScheduleSnapshot::from_bytes(&malformed),
        Err(ScheduleError::InvalidConfiguration)
    );
    let mut impossible_poll = bytes;
    impossible_poll[10..12].copy_from_slice(&1_u16.to_le_bytes());
    impossible_poll[72..80].copy_from_slice(&config().first_time_us.to_le_bytes());
    assert_eq!(
        ScheduleSnapshot::from_bytes(&impossible_poll),
        Err(ScheduleError::InvalidConfiguration)
    );
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    assert_eq!(
        ScheduleSnapshot::from_bytes(&trailing),
        Err(ScheduleError::InvalidEncoding)
    );
}
