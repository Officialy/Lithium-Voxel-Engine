//! Bounded event scheduling against an explicit integer device-clock epoch.
//!
//! A single owner prepares, inserts and reclaims events outside rendering.
//! Rendering advances a contiguous device-frame cursor and marks completion,
//! but never transfers or destroys event ownership. This is a synchronous
//! reference boundary, not an asynchronous publication queue or device driver.

mod clock;
mod timeline;

pub use clock::DeviceClockEpoch;
pub use timeline::{
    PlaybackCounts, PlaybackError, PlaybackLimits, PlaybackState, ScheduledEventInfo,
    ThunderPlayback,
};

#[cfg(test)]
mod tests;
