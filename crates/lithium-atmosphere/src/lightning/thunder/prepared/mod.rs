//! Worker-prepared B-model textures and bounded fixed-listener event playback.
//!
//! Synthesis and resampling allocate only while preparing an immutable bank.
//! Propagation preparation may own filtered copies; playback only borrows them.
//! This does not install an audio-device callback or asynchronous retirement path.

mod bank;
mod event;
mod resample;

pub use super::source::{SourceError, SourceKind, SourceLimits};
#[cfg(test)]
pub(crate) use bank::testing_bank;
pub use bank::{BankError, BankLimits, PreparedThunderBank, SourceInfo, SourceKey};
pub use event::{
    EmissionInfo, EventError, EventLimits, ListenerPose, OwnedThunderEvent, PreparedThunderEvent,
    PropagationConfig, TextureEmission,
};

/// Cache identity for the pinned, bounded, PCM16-equivalent B source model.
///
/// Persist this alongside source kind/seed and output rate when replaying a
/// source description. This is not a versioned save/network event schema.
pub const SOURCE_MODEL_REVISION: &str = "thunder-synth-55f6059-bounded-v1-pcm16";
