//! Uncompressed listening-capture encoding; source synthesis stays in the library.

use std::io::{self, Write};

/// Write interleaved stereo PCM24 with a single, explicit capture-wide gain.
///
/// Twenty-four-bit export preserves quiet tails without adding a time-varying
/// limiter. The source remains floating point; this function does not change
/// its spectrum, source weighting, timing or acoustic model. Samples beyond
/// full scale are saturated. The laboratory selects its gain before encoding.
pub(super) fn write_stereo_pcm24<W: Write>(
    writer: &mut W,
    samples: &[[f32; 2]],
    sample_rate: u32,
    gain: f32,
) -> io::Result<()> {
    let invalid = |message| io::Error::new(io::ErrorKind::InvalidInput, message);
    if !gain.is_finite() || gain <= 0.0 || sample_rate == 0 {
        return Err(invalid(
            "PCM capture needs a finite positive gain and sample rate",
        ));
    }
    if samples.iter().flatten().any(|sample| !sample.is_finite()) {
        return Err(invalid("PCM capture samples must be finite"));
    }
    let data_bytes = samples
        .len()
        .checked_mul(6)
        .and_then(|length| u32::try_from(length).ok())
        .ok_or_else(|| invalid("PCM data length exceeds RIFF capacity"))?;
    let riff_bytes = data_bytes
        .checked_add(36)
        .ok_or_else(|| invalid("RIFF length overflow"))?;
    let byte_rate = sample_rate
        .checked_mul(6)
        .ok_or_else(|| invalid("PCM byte rate overflow"))?;

    writer.write_all(b"RIFF")?;
    writer.write_all(&riff_bytes.to_le_bytes())?;
    writer.write_all(b"WAVEfmt ")?;
    writer.write_all(&16_u32.to_le_bytes())?;
    writer.write_all(&1_u16.to_le_bytes())?;
    writer.write_all(&2_u16.to_le_bytes())?;
    writer.write_all(&sample_rate.to_le_bytes())?;
    writer.write_all(&byte_rate.to_le_bytes())?;
    writer.write_all(&6_u16.to_le_bytes())?;
    writer.write_all(&24_u16.to_le_bytes())?;
    writer.write_all(b"data")?;
    writer.write_all(&data_bytes.to_le_bytes())?;
    for frame in samples {
        for &sample in frame {
            // Signed PCM has 2^23 steps per normalized unit. Use f64 for the
            // final multiply and saturate the asymmetric integer endpoints.
            let normalized = (f64::from(sample) * f64::from(gain)).clamp(-1.0, 1.0);
            let pcm = (normalized * 8_388_608.0)
                .round()
                .clamp(-8_388_608.0, 8_388_607.0) as i32;
            writer.write_all(&pcm.to_le_bytes()[..3])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm24_round_trip_preserves_stereo_order_and_quiet_samples() {
        let samples = [[0.0, 1.0], [-1.0, 0.25], [0.000_000_7, -0.000_001_3]];
        let gain = 0.82_f32;
        let mut bytes = Vec::new();
        write_stereo_pcm24(&mut bytes, &samples, 48_000, gain).unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize,
            bytes.len() - 8
        );
        assert_eq!(u16::from_le_bytes(bytes[20..22].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(bytes[22..24].try_into().unwrap()), 2);
        assert_eq!(
            u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
            48_000
        );
        assert_eq!(
            u32::from_le_bytes(bytes[28..32].try_into().unwrap()),
            288_000
        );
        assert_eq!(u16::from_le_bytes(bytes[32..34].try_into().unwrap()), 6);
        assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 24);
        assert_eq!(&bytes[36..40], b"data");
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 18);
        assert_eq!(bytes.len(), 44 + samples.len() * 6);
        for (encoded, &original) in bytes[44..]
            .as_chunks::<3>()
            .0
            .iter()
            .zip(samples.iter().flatten())
        {
            let raw = i32::from_le_bytes([0, encoded[0], encoded[1], encoded[2]]) >> 8;
            let decoded = f64::from(raw) / 8_388_608.0;
            let expected = f64::from(original) * f64::from(gain);
            assert!((decoded - expected).abs() <= 0.500_000_1 / 8_388_608.0);
            if original != 0.0 {
                assert_ne!(raw, 0);
            }
        }
    }

    #[test]
    fn pcm24_full_scale_uses_standard_asymmetric_signed_endpoints() {
        let mut bytes = Vec::new();
        write_stereo_pcm24(&mut bytes, &[[1.0, -1.0], [0.75, -0.75]], 48_000, 1.0).unwrap();
        let codes: Vec<i32> = bytes[44..]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|b| i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8)
            .collect();
        assert_eq!(codes, [8_388_607, -8_388_608, 6_291_456, -6_291_456]);
    }

    #[test]
    fn invalid_capture_is_rejected_before_header_is_written() {
        let mut bytes = Vec::new();
        assert!(write_stereo_pcm24(&mut bytes, &[[f32::NAN, 0.0]], 48_000, 1.0).is_err());
        assert!(bytes.is_empty());
        assert!(write_stereo_pcm24(&mut bytes, &[[0.0; 2]], 48_000, f32::INFINITY).is_err());
        assert!(bytes.is_empty());
        assert!(write_stereo_pcm24(&mut bytes, &[[0.0; 2]], u32::MAX, 1.0).is_err());
        assert!(bytes.is_empty());
    }
}
