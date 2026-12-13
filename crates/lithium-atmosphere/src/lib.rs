//! CPU reference models for atmosphere transport, electrical channels and thunder.
//!
//! All distances at this boundary are metres; persistent channel anchors retain
//! integer centimetres. These offline/worker models own no engine clock, device,
//! audio output or authoritative world mutation. The existing renderer and audio
//! engine do not invoke them until an explicit integration adapter is installed.

#![forbid(unsafe_code)]

pub mod lightning;
pub mod transport;

/// Common types for laboratory and future engine adapters.
pub mod prelude {
    pub use crate::transport::{HomogeneousMedium, MediumSegment, TransportError};
}
