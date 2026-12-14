//! Install the dedicated stereo voice through the ordinary engine backend.

use super::ThunderVoice;
use crate::AudioEngine;
use crate::mixer::{AudioBackend, AudioError, EmitterDesc, EmitterId, Group, Placement};

/// Install a prepared stereo event voice without a second panner or low-pass.
///
/// The engine's Events volume and final limiter remain in the output path.
/// Its tracks stay active even during silence so the thunder sample clock runs.
pub fn install(
    backend: &mut dyn AudioBackend,
    voice: ThunderVoice,
) -> Result<EmitterId, AudioError> {
    backend.add_emitter(
        &EmitterDesc {
            name: "thunder".into(),
            placement: Placement::PreparedStereo,
            group: Group::Events,
        },
        Box::new(voice),
    )
}

impl AudioEngine {
    /// Add a worker-controlled thunder voice to this engine's output.
    ///
    /// The returned ID is intentionally outside the ambience and ordinary event
    /// pools; their updates cannot pause it or apply another spatial filter.
    pub fn install_thunder_voice(&mut self, voice: ThunderVoice) -> Result<EmitterId, AudioError> {
        install(self.backend.as_mut(), voice)
    }
}
