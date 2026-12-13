//! Check the borrowed renderer with both shared and worker-filtered sources.
//!
//! assert_no_alloc's default disable_release feature removes its allocator in
//! release builds. This debug-only guard checks allocation and deallocation;
//! production scheduling, locks and device deadlines require separate profiling.
#![cfg(debug_assertions)]

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use lithium_atmosphere::lightning::thunder::prepared::{
    BankLimits, EventLimits, ListenerPose, PreparedThunderBank, PreparedThunderEvent,
    PropagationConfig, SourceKey, SourceKind, TextureEmission,
};

#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

#[test]
fn prepared_playback_does_not_allocate_or_deallocate() {
    let keys = [
        SourceKey {
            kind: SourceKind::Clap,
            seed: 42,
        },
        SourceKey {
            kind: SourceKind::Roll,
            seed: 7,
        },
    ];
    let bank = PreparedThunderBank::prepare(48_000, &keys, BankLimits::default()).unwrap();
    let sources = [
        TextureEmission {
            source: keys[0],
            position_m: [0.0, 0.0, 343.0],
            emission_time_us: 0,
            gain: 0.5,
        },
        TextureEmission {
            source: keys[1],
            position_m: [343.0, 0.0, 343.0],
            emission_time_us: 1_000_000,
            gain: 0.2,
        },
    ];
    for filter in [None, Some(12_000.0)] {
        let config = PropagationConfig {
            near_distance_m: 100.0,
            distance_lowpass_hz: filter,
            ..PropagationConfig::default()
        };
        let event = PreparedThunderEvent::prepare(
            &bank,
            &sources,
            ListenerPose::default(),
            config,
            EventLimits::default(),
        )
        .unwrap();
        let retained = event.allocated_bytes();
        let mut block = [[0.0; 2]; 257];
        let mut peak = 0.0_f32;
        for first in (0..event.end_frame() + 1024).step_by(block.len()) {
            block.fill([0.0; 2]);
            let result = assert_no_alloc(|| event.render_add(first, &mut block));
            result.unwrap();
            peak = block
                .iter()
                .flatten()
                .fold(peak, |maximum, value| maximum.max(value.abs()));
        }
        assert!(peak > 0.0);
        assert_eq!(event.allocated_bytes(), retained);
        let unchanged = block;
        let result = assert_no_alloc(|| event.render_add(u64::MAX, &mut block));
        assert!(result.is_err());
        assert_eq!(block, unchanged);
        // event and owned filter copies are deliberately destroyed outside the guard.
    }
}
