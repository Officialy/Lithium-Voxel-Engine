//! Checked conversion between the voice's rendered sample cursor and media time.

use lithium_atmosphere::lightning::thunder::playback::DeviceClockEpoch;

const MICROSECONDS: u128 = 1_000_000;

/// A timestamp and its actual upward-rounded device address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScheduledInstant {
    pub simulation_us: u64,
    pub device_frame: u64,
}

/// Clock inputs which cannot describe an admitted monotonic voice timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum ClockError {
    #[error("storm clock supports 22050, 44100, 48000 or 96000 Hz")]
    UnsupportedRate,
    #[error("storm voice cursor precedes its device epoch")]
    BeforeEpoch,
    #[error("storm clock timestamp or frame arithmetic overflowed")]
    Overflow,
}

/// Schedule beyond the observed cursor; use the returned frame for both media.
pub(super) fn schedule_after(
    epoch: DeviceClockEpoch,
    current_frame: u64,
    lead_us: u64,
) -> Result<ScheduledInstant, ClockError> {
    let rate = u128::from(epoch.sample_rate_hz());
    let lead_frames = checked_u64((u128::from(lead_us) * rate).div_ceil(MICROSECONDS))?;
    let target = current_frame
        .checked_add(lead_frames)
        .ok_or(ClockError::Overflow)?;
    let delta_frames = target
        .checked_sub(epoch.device_frame())
        .ok_or(ClockError::BeforeEpoch)?;
    if current_frame < epoch.device_frame() {
        return Err(ClockError::BeforeEpoch);
    }
    let delta_us = checked_u64((u128::from(delta_frames) * MICROSECONDS).div_ceil(rate))?;
    let simulation_us = epoch
        .simulation_time_us()
        .checked_add(delta_us)
        .ok_or(ClockError::Overflow)?;
    let device_frame = epoch
        .frame_at(simulation_us)
        .map_err(|_| ClockError::Overflow)?;
    Ok(ScheduledInstant {
        simulation_us,
        device_frame,
    })
}

/// Completed microseconds since the common start; `None` means still scheduled.
pub(super) fn elapsed_us(
    start_device_frame: u64,
    current_device_frame: u64,
    sample_rate_hz: u32,
) -> Result<Option<u64>, ClockError> {
    if ![22_050, 44_100, 48_000, 96_000].contains(&sample_rate_hz) {
        return Err(ClockError::UnsupportedRate);
    }
    let Some(frames) = current_device_frame.checked_sub(start_device_frame) else {
        return Ok(None);
    };
    checked_u64(u128::from(frames) * MICROSECONDS / u128::from(sample_rate_hz)).map(Some)
}

fn checked_u64(value: u128) -> Result<u64, ClockError> {
    u64::try_from(value).map_err(|_| ClockError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn future_timestamp_uses_the_same_rounded_frame_at_every_supported_rate() {
        for rate in [22_050, 44_100, 48_000, 96_000] {
            let epoch = DeviceClockEpoch::new(91, 37, rate).unwrap();
            for current in [37, 38, 59, 1_234_567, 1u64 << 52] {
                let start = schedule_after(epoch, current, 500_000).unwrap();
                let target = current + u64::from(rate / 2);
                assert!((target..=target + 1).contains(&start.device_frame));
                assert_eq!(
                    epoch.frame_at(start.simulation_us).unwrap(),
                    start.device_frame
                );
                assert_eq!(
                    elapsed_us(start.device_frame, start.device_frame - 1, rate),
                    Ok(None)
                );
                assert_eq!(
                    elapsed_us(start.device_frame, start.device_frame, rate),
                    Ok(Some(0))
                );
                assert_eq!(
                    elapsed_us(
                        start.device_frame,
                        start.device_frame + u64::from(rate),
                        rate
                    ),
                    Ok(Some(1_000_000))
                );
            }
        }
    }

    #[test]
    fn rational_conversion_floors_media_time_without_float_precision_loss() {
        assert_eq!(elapsed_us(100, 101, 48_000), Ok(Some(20)));
        assert_eq!(elapsed_us(100, 102, 48_000), Ok(Some(41)));
        let start = (1u64 << 54) + 3;
        assert_eq!(
            elapsed_us(start, start + 48_000, 48_000),
            Ok(Some(1_000_000))
        );
        let epoch = DeviceClockEpoch::new(10, 0, 44_100).unwrap();
        let scheduled = schedule_after(epoch, 1, 0).unwrap();
        assert_eq!(scheduled.simulation_us, 33);
        assert_eq!(scheduled.device_frame, 2);
    }

    #[test]
    fn invalid_origins_rates_and_overflow_fail_before_scheduling() {
        let epoch = DeviceClockEpoch::new(0, 5, 48_000).unwrap();
        assert_eq!(
            schedule_after(epoch, 4, 500_000),
            Err(ClockError::BeforeEpoch)
        );
        assert_eq!(
            schedule_after(epoch, u64::MAX, 500_000),
            Err(ClockError::Overflow)
        );
        let late_epoch = DeviceClockEpoch::new(u64::MAX, 0, 48_000).unwrap();
        assert_eq!(schedule_after(late_epoch, 0, 1), Err(ClockError::Overflow));
        assert_eq!(elapsed_us(0, u64::MAX, 22_050), Err(ClockError::Overflow));
        assert_eq!(elapsed_us(0, 1, 0), Err(ClockError::UnsupportedRate));
    }
}
