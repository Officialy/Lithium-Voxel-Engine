use super::{MAX_DUE_EVENTS, ScheduleConfig, ScheduleError, ScheduleSnapshot, interval};

const MAGIC: [u8; 8] = *b"LSCHED\0\0";
const VERSION: u16 = 1;

impl ScheduleSnapshot {
    /// Fixed byte size of the version-one little-endian schedule snapshot.
    pub const ENCODED_BYTES: usize = 80;

    /// Immutable schedule controls.
    pub fn config(&self) -> ScheduleConfig {
        self.config
    }

    /// Serial of the next unconsumed event.
    pub fn next_serial(&self) -> u64 {
        self.next_serial
    }

    /// Original simulation time of the next unconsumed event.
    pub fn next_time_us(&self) -> u64 {
        self.next_time_us
    }

    /// Most recent successful poll time, if polling has begun.
    pub fn last_poll_us(&self) -> Option<u64> {
        self.last_poll_us
    }

    /// Encode exact continuation in a fixed-size versioned little-endian record.
    pub fn to_bytes(self) -> [u8; Self::ENCODED_BYTES] {
        let mut bytes = [0; Self::ENCODED_BYTES];
        bytes[..8].copy_from_slice(&MAGIC);
        bytes[8..10].copy_from_slice(&VERSION.to_le_bytes());
        bytes[10..12].copy_from_slice(&u16::from(self.last_poll_us.is_some()).to_le_bytes());
        let values = [
            self.config.lineage,
            self.config.seed,
            self.config.first_time_us,
            self.config.interval_us,
            self.config.jitter_us,
        ];
        for (index, value) in values.into_iter().enumerate() {
            bytes[12 + index * 8..20 + index * 8].copy_from_slice(&value.to_le_bytes());
        }
        bytes[52..56].copy_from_slice(&(self.config.max_due_per_poll as u32).to_le_bytes());
        bytes[56..64].copy_from_slice(&self.next_serial.to_le_bytes());
        bytes[64..72].copy_from_slice(&self.next_time_us.to_le_bytes());
        bytes[72..80].copy_from_slice(&self.last_poll_us.unwrap_or(0).to_le_bytes());
        bytes
    }

    /// Decode exact length/version and validate bounded controls and continuation.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ScheduleError> {
        if bytes.len() != Self::ENCODED_BYTES || bytes[..8] != MAGIC {
            return Err(ScheduleError::InvalidEncoding);
        }
        let version = u16::from_le_bytes([bytes[8], bytes[9]]);
        if version != VERSION {
            return Err(ScheduleError::UnsupportedVersion(version));
        }
        let flags = u16::from_le_bytes([bytes[10], bytes[11]]);
        if flags > 1 {
            return Err(ScheduleError::InvalidEncoding);
        }
        let read = |start: usize| -> Result<u64, ScheduleError> {
            Ok(u64::from_le_bytes(
                bytes[start..start + 8]
                    .try_into()
                    .map_err(|_| ScheduleError::InvalidEncoding)?,
            ))
        };
        let max_due_per_poll = u32::from_le_bytes(
            bytes[52..56]
                .try_into()
                .map_err(|_| ScheduleError::InvalidEncoding)?,
        ) as usize;
        let last_poll = read(72)?;
        if flags == 0 && last_poll != 0 {
            return Err(ScheduleError::InvalidEncoding);
        }
        let state = Self {
            config: ScheduleConfig {
                lineage: read(12)?,
                seed: read(20)?,
                first_time_us: read(28)?,
                interval_us: read(36)?,
                jitter_us: read(44)?,
                max_due_per_poll,
            },
            next_serial: read(56)?,
            next_time_us: read(64)?,
            last_poll_us: (flags == 1).then_some(last_poll),
        };
        state.validate()?;
        Ok(state)
    }

    pub(super) fn validate(self) -> Result<(), ScheduleError> {
        let config = self.config;
        if !(1..=MAX_DUE_EVENTS).contains(&config.max_due_per_poll)
            || config.interval_us == 0
            || config.jitter_us >= config.interval_us
            || config
                .jitter_us
                .checked_mul(2)
                .and_then(|v| v.checked_add(1))
                .is_none()
            || config.interval_us.checked_add(config.jitter_us).is_none()
        {
            return Err(ScheduleError::InvalidConfiguration);
        }
        let minimum = u128::from(config.first_time_us)
            + u128::from(self.next_serial) * u128::from(config.interval_us - config.jitter_us);
        let maximum = u128::from(config.first_time_us)
            + u128::from(self.next_serial) * u128::from(config.interval_us + config.jitter_us);
        if !(minimum..=maximum).contains(&u128::from(self.next_time_us)) {
            return Err(ScheduleError::InvalidConfiguration);
        }
        if self.next_serial == 0
            && self
                .last_poll_us
                .is_some_and(|last| last >= config.first_time_us)
        {
            return Err(ScheduleError::InvalidConfiguration);
        }
        if self.next_serial > 0 {
            let previous = self
                .next_time_us
                .checked_sub(interval(config, self.next_serial - 1));
            if !matches!((previous, self.last_poll_us), (Some(time), Some(last)) if time <= last) {
                return Err(ScheduleError::InvalidConfiguration);
            }
        }
        Ok(())
    }
}
