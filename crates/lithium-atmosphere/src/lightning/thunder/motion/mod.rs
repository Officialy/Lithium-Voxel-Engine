//! Bounded listener updates over immutable, dry B-model source textures.
//!
//! Workers calculate targets from explicit listener and propagation snapshots.
//! The audio-side state only ramps gains/filter coefficients and reads existing
//! PCM. Once a component starts, its source clock is preserved: listener motion
//! changes presentation without replay, time stretching or synthetic pan wobble.
//! Pending travel delays may change. This tier does not model Doppler or moving
//! wavefront interception after a source has started.

mod render;
mod update;

pub use render::MovingThunderState;
pub use update::{MotionDescription, MotionUpdate};

use thiserror::Error;

use super::prepared::{OwnedThunderEvent, SourceKey, SourceKind};

const MAX_COMPONENTS: usize = 64;
const MAX_BLOCK_FRAMES: usize = 65_536;
const FILTER_TAIL_SECONDS: f64 = 0.05;

/// Worker-computed material transfer for one complete, known geometric path.
///
/// Missing geometry or exhausted work must be handled by the host explicitly;
/// neither outcome is equivalent to this type's open-path default. Reflection,
/// diffraction and scattering are outside this direct-path approximation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathTransfer {
    /// Linear pressure transmission in `[0, 1]`, separate from distance loss.
    pub pressure_gain: f32,
    /// Optional authored low-pass cutoff in `[80, 96_000]` Hz.
    pub lowpass_hz: Option<f64>,
}

impl Default for PathTransfer {
    fn default() -> Self {
        Self {
            pressure_gain: 1.0,
            lowpass_hz: None,
        }
    }
}

/// A motion update/render rejected before changing state or output.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum MotionError {
    /// Moving playback requires at most 64 dry components and a supported rate.
    #[error("moving thunder requires a bounded unfiltered prepared event")]
    UnsupportedEvent,
    /// Source identities, count or rate do not match the admitted event.
    #[error("moving thunder update and event identities differ")]
    EventMismatch,
    /// Listener, emission, propagation or transfer values are unsupported.
    #[error("moving thunder propagation parameters are invalid")]
    InvalidParameters,
    /// Every update must ramp for one frame to at most one device-rate second.
    #[error("moving thunder transition exceeds its bounded frame range")]
    TransitionLimit,
    /// Callback blocks exceed the finite supported frame count.
    #[error("moving thunder callback block exceeds its frame budget")]
    BlockLimit,
    /// Rendering or applying an update would replay or skip an existing cursor.
    #[error("moving thunder operations must use the contiguous event frame cursor")]
    DiscontinuousCursor,
    /// A required output or source frame interval cannot be represented.
    #[error("moving thunder frame interval overflows")]
    TimeOverflow,
}

#[derive(Clone, Copy, Debug)]
struct Target {
    source: SourceKey,
    arrival_frame: u64,
    stereo_gain: [f32; 2],
    pole: f64,
}

const EMPTY_TARGET: Target = Target {
    source: SourceKey {
        kind: SourceKind::Clap,
        seed: 0,
    },
    arrival_frame: 0,
    stereo_gain: [0.0; 2],
    pole: 0.0,
};

fn validate_event(event: &OwnedThunderEvent) -> Result<(), MotionError> {
    if event.emission_count() > MAX_COMPONENTS
        || ![22_050, 44_100, 48_000, 96_000].contains(&event.sample_rate_hz())
    {
        return Err(MotionError::UnsupportedEvent);
    }
    for index in 0..event.emission_count() {
        let info = event
            .emission_info(index)
            .ok_or(MotionError::EventMismatch)?;
        if info.filtered
            || event
                .component_samples(index)
                .is_none_or(|samples| samples.is_empty())
        {
            return Err(MotionError::UnsupportedEvent);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
