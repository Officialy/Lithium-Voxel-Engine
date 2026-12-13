//! Integer-clock capture and explicit off-render event reclamation.

use std::error::Error;
use std::mem::size_of;
use std::time::Instant;

use lithium_atmosphere::lightning::thunder::playback::{
    DeviceClockEpoch, PlaybackCounts, PlaybackLimits, ScheduledEventInfo, ThunderPlayback,
};
use lithium_atmosphere::lightning::thunder::prepared::{
    EmissionInfo, EventLimits, ListenerPose, PreparedThunderBank, PreparedThunderEvent,
    PropagationConfig, TextureEmission,
};

pub(super) const SAMPLE_RATE: u32 = 48_000;
pub(super) const BLOCK_FRAMES: usize = 257;
pub(super) const SIMULATION_EPOCH_US: u64 = 9_007_199_254_741_225;
pub(super) const DEVICE_EPOCH_FRAME: u64 = 9_007_199_254_742_329;
pub(super) const EVENT_SIMULATION_US: u64 = SIMULATION_EPOCH_US + 1_000_003;
const AUDITION_LEAD_FRAMES: u64 = 21_600;
const QUIET_TAIL_FRAMES: u64 = 12_000;
const MAX_CAPTURE_FRAMES: usize = SAMPLE_RATE as usize * 30;
const EVENT_ID: u64 = 1;

pub(super) struct Capture {
    pub samples: Vec<[f32; 2]>,
    pub removed_leading_frames: usize,
    pub event_info: ScheduledEventInfo,
    pub emissions: Vec<EmissionInfo>,
    pub retained_event_bytes: usize,
    pub retained_capture_bytes: usize,
    pub playback_empty_bytes: usize,
    pub playback_retained_bytes: usize,
    pub playback_after_reclaim_bytes: usize,
    pub completed_counts: PlaybackCounts,
    pub reclaimed_counts: PlaybackCounts,
    pub preparation_ms: f64,
    pub render_ms: f64,
    pub raw_peak: f32,
}

impl Capture {
    pub fn audible_samples(&self) -> &[[f32; 2]] {
        &self.samples[self.removed_leading_frames..]
    }

    pub fn audition_first_device_frame(&self) -> u64 {
        DEVICE_EPOCH_FRAME + self.removed_leading_frames as u64
    }
}

pub(super) fn capture(
    bank: &PreparedThunderBank,
    emissions: &[TextureEmission],
    listener: ListenerPose,
    propagation: PropagationConfig,
    block_frames: usize,
) -> Result<Capture, Box<dyn Error>> {
    if block_frames == 0 || block_frames > 2048 {
        return Err("capture block size must be between one and 2048 frames".into());
    }
    let prepare_start = Instant::now();
    let event = PreparedThunderEvent::prepare(
        bank,
        emissions,
        listener,
        propagation,
        EventLimits {
            max_emissions: 32,
            max_bytes: 32 * 1024 * 1024,
        },
    )?;
    let retained_event_bytes = event.allocated_bytes();
    let mut emission_info = Vec::new();
    emission_info.try_reserve_exact(event.emission_count())?;
    for i in 0..event.emission_count() {
        emission_info.push(event.emission_info(i).ok_or("missing event emission")?);
    }
    let epoch = DeviceClockEpoch::new(SIMULATION_EPOCH_US, DEVICE_EPOCH_FRAME, SAMPLE_RATE)?;
    let event_frame = epoch.frame_at(EVENT_SIMULATION_US)?;
    if event_frame != DEVICE_EPOCH_FRAME + 48_001 {
        return Err(
            "integer clock mapping did not preserve the three-microsecond remainder".into(),
        );
    }
    let mut playback = ThunderPlayback::new(epoch, PlaybackLimits::default())?;
    let playback_empty_bytes = playback.allocated_bytes();
    let mut pending = Some(event);
    playback.schedule(EVENT_ID, EVENT_SIMULATION_US, &mut pending)?;
    if pending.is_some() {
        return Err("scheduled event remained in the caller's pending owner".into());
    }
    let event_info = playback
        .event_info(EVENT_ID)
        .ok_or("scheduled event missing")?;
    let playback_retained_bytes = playback.allocated_bytes();
    let preparation_ms = prepare_start.elapsed().as_secs_f64() * 1000.0;
    let earliest = event_info
        .first_arrival_frame
        .ok_or("mapped event is silent")?;
    let removed_leading_frames = usize::try_from(
        earliest
            .checked_sub(DEVICE_EPOCH_FRAME)
            .ok_or("event arrives before the capture epoch")?
            .saturating_sub(AUDITION_LEAD_FRAMES),
    )?;
    let full_frames = usize::try_from(
        event_info
            .end_frame
            .checked_sub(DEVICE_EPOCH_FRAME)
            .and_then(|frames| frames.checked_add(QUIET_TAIL_FRAMES))
            .ok_or("capture frame interval overflow")?,
    )?;
    if full_frames > MAX_CAPTURE_FRAMES || removed_leading_frames >= full_frames {
        return Err("capture exceeds its 30-second buffer budget or has no audible support".into());
    }
    let mut samples = Vec::new();
    samples.try_reserve_exact(full_frames)?;
    if samples.capacity() > MAX_CAPTURE_FRAMES {
        return Err("capture allocation exceeds its frame budget".into());
    }
    samples.resize(full_frames, [0.0; 2]);
    let retained_capture_bytes = samples.capacity() * size_of::<[f32; 2]>();
    let render_start = Instant::now();
    for block in samples.chunks_mut(block_frames) {
        playback.render_add(playback.next_frame(), block)?;
    }
    let render_ms = render_start.elapsed().as_secs_f64() * 1000.0;
    let support_end = usize::try_from(event_info.end_frame - DEVICE_EPOCH_FRAME)?;
    if samples[..removed_leading_frames]
        .iter()
        .chain(&samples[support_end..])
        .flatten()
        .any(|sample| *sample != 0.0)
    {
        return Err("trimmed travel silence or post-event quiet tail contains sound".into());
    }
    let completed_counts = playback.counts();
    if completed_counts.completed != 1
        || completed_counts.pending != 0
        || completed_counts.active != 0
    {
        return Err("completed event was not retained outside the active set".into());
    }
    if playback.allocated_bytes() != playback_retained_bytes {
        return Err("render changed retained owner accounting".into());
    }
    // Reclaim and destroy the event only after the callback-equivalent loop.
    drop(playback.take_completed(EVENT_ID)?);
    let playback_after_reclaim_bytes = playback.allocated_bytes();
    let reclaimed_counts = playback.counts();
    if playback_after_reclaim_bytes != playback_empty_bytes
        || reclaimed_counts.pending != 0
        || reclaimed_counts.active != 0
        || reclaimed_counts.completed != 0
    {
        return Err("control-side reclamation did not restore the empty slot budget".into());
    }
    if samples.iter().flatten().any(|sample| !sample.is_finite()) {
        return Err("generated capture has nonfinite PCM".into());
    }
    let raw_peak = samples
        .iter()
        .flatten()
        .copied()
        .map(f32::abs)
        .fold(0.0, f32::max);
    if raw_peak == 0.0 {
        return Err("generated capture has no audible samples".into());
    }
    Ok(Capture {
        samples,
        removed_leading_frames,
        event_info,
        emissions: emission_info,
        retained_event_bytes,
        retained_capture_bytes,
        playback_empty_bytes,
        playback_retained_bytes,
        playback_after_reclaim_bytes,
        completed_counts,
        reclaimed_counts,
        preparation_ms,
        render_ms,
        raw_peak,
    })
}
