use super::*;

#[test]
fn boundary_fixture_matches_scipy_polyphase_reference() {
    // Independent float64 SciPy 1.17 resample_poly(..., 320, 147), default
    // Kaiser beta 5 and zero extension. Only final f32 rounding is expected.
    let input = [0.0, 0.75, -0.25, 0.5, 0.0, 0.125, 0.0, 0.0];
    let expected = [
        5.610_277_181_351_544e-17,
        0.543_124_405_946_122_7,
        0.779_585_175_617_598_4,
        0.373_013_547_027_525_5,
        -0.171_934_472_361_106_8,
        -0.16754949836389565,
        0.30321604888417586,
        0.549_651_155_068_019_8,
        0.2772952504780174,
        -0.076_103_273_579_437_89,
        -0.069_368_765_016_351_43,
        0.14640654335463538,
        0.181970006322977,
        0.010994909332208376,
        -0.092_818_654_349_692_16,
        -0.025_250_584_197_730_65,
        0.053_339_134_246_944_99,
        0.027040070653901918,
    ];
    let output = Resampler::new(48_000)
        .unwrap()
        .render(&input, 1024)
        .unwrap();
    assert_eq!(output.len(), expected.len());
    for (&actual, wanted) in output.iter().zip(expected) {
        assert!(
            (f64::from(actual) - wanted).abs() < 3e-8,
            "{actual} != {wanted}"
        );
    }
}

#[test]
fn constant_interior_has_unity_gain_and_finite_boundaries() {
    let input = [0.25; 256];
    for rate in [22_050, 44_100, 48_000, 96_000] {
        let output = Resampler::new(rate).unwrap().render(&input, 8192).unwrap();
        let margin = (20 * rate / 22_050) as usize;
        assert!(
            output[margin..output.len() - margin]
                .iter()
                .all(|value| (*value - 0.25).abs() < 0.0002)
        );
        assert!(output.iter().all(|value| value.is_finite()));
    }
}

#[test]
fn resampling_admits_bytes_and_inputs_before_reservation() {
    let resampler = Resampler::new(48_000).unwrap();
    assert!(matches!(
        resampler.render(&[1.0; 32], 1),
        Err(BankError::MemoryBudget)
    ));
    assert!(matches!(
        resampler.render(&[f32::NAN], 128),
        Err(BankError::InvalidSource)
    ));
    assert!(matches!(
        Resampler::new(0),
        Err(BankError::UnsupportedSampleRate)
    ));
    assert!(resampler.render(&[], 0).unwrap().is_empty());
}

#[test]
fn native_rate_preserves_source_samples_without_filtering() {
    let input = [0.0, 0.25, -0.5, 0.75, 0.0];
    let output = Resampler::new(22_050).unwrap().render(&input, 20).unwrap();
    assert_eq!(output, input);
}
