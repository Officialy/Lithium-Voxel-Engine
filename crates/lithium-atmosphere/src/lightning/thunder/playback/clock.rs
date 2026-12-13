use super::PlaybackError;

const MICROSECONDS_PER_SECOND: u128 = 1_000_000;

/// A correspondence between simulation microseconds and device sample frames.
///
/// The rate is fixed for this epoch. Reopening a device, pausing its clock or
/// changing simulation speed requires an explicit new timeline; this value
/// performs no drift correction or wall-clock estimation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceClockEpoch {
    simulation_time_us: u64,
    device_frame: u64,
    sample_rate_hz: u32,
}

impl DeviceClockEpoch {
    /// Bind an integer simulation timestamp to an integer device sample frame.
    ///
    /// Supported rates match the immutable thunder source bank. The caller
    /// supplies the actual correspondence; no device clock is queried here.
    pub fn new(
        simulation_time_us: u64,
        device_frame: u64,
        sample_rate_hz: u32,
    ) -> Result<Self, PlaybackError> {
        if ![22_050, 44_100, 48_000, 96_000].contains(&sample_rate_hz) {
            return Err(PlaybackError::InvalidSampleRate);
        }
        Ok(Self {
            simulation_time_us,
            device_frame,
            sample_rate_hz,
        })
    }

    /// Convert a timestamp with exact signed integer arithmetic and round upward.
    ///
    /// The result is `ceil(epoch_frame + delta_us * rate / 1_000_000)`.
    /// Earlier timestamps subtract the floor of the positive magnitude, which
    /// preserves the same rounding rule. Values outside `u64` are errors.
    /// Event propagation already has its own frame quantization; this conversion
    /// adds less than one frame of epoch quantization, without float precision
    /// loss at large simulation/device timestamps.
    pub fn frame_at(self, simulation_time_us: u64) -> Result<u64, PlaybackError> {
        let delta = u128::from(simulation_time_us.abs_diff(self.simulation_time_us));
        let numerator = delta * u128::from(self.sample_rate_hz);
        if simulation_time_us >= self.simulation_time_us {
            let frames = numerator.div_ceil(MICROSECONDS_PER_SECOND);
            let frames = u64::try_from(frames).map_err(|_| PlaybackError::FrameOverflow)?;
            self.device_frame
                .checked_add(frames)
                .ok_or(PlaybackError::FrameOverflow)
        } else {
            let frames = numerator / MICROSECONDS_PER_SECOND;
            let frames = u64::try_from(frames).map_err(|_| PlaybackError::FrameOverflow)?;
            self.device_frame
                .checked_sub(frames)
                .ok_or(PlaybackError::FrameOverflow)
        }
    }

    /// Simulation timestamp at the exact epoch correspondence.
    pub fn simulation_time_us(self) -> u64 {
        self.simulation_time_us
    }

    /// Device frame at the epoch and the initial cursor of a new timeline.
    pub fn device_frame(self) -> u64 {
        self.device_frame
    }

    /// Fixed sample rate used by all events and frames in this timeline.
    pub fn sample_rate_hz(self) -> u32 {
        self.sample_rate_hz
    }
}
