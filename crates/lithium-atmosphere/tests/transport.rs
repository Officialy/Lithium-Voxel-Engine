use lithium_atmosphere::transport::{HomogeneousMedium, MediumSegment};

#[test]
fn vacuum_and_zero_extinction_emission_have_the_correct_limit() {
    let vacuum = HomogeneousMedium::new([0.0; 3], [0.0; 3]).unwrap();
    assert_eq!(vacuum.integrate(1000.0).unwrap(), MediumSegment::identity());
    let emissive = HomogeneousMedium::new([0.0; 3], [2.0, 3.0, 4.0]).unwrap();
    let result = emissive.integrate(5.0).unwrap();
    assert_eq!(result.radiance(), [10.0, 15.0, 20.0]);
    assert_eq!(result.transmittance(), [1.0; 3]);
}

#[test]
fn rgb_slab_obeys_beer_lambert_and_subdivision() {
    let sigma = [0.02, 0.1, 0.7];
    let medium = HomogeneousMedium::new(sigma, [0.4, 0.3, 0.1]).unwrap();
    let whole = medium.integrate(10.0).unwrap();
    let split = medium
        .integrate(3.0)
        .unwrap()
        .then(medium.integrate(7.0).unwrap())
        .unwrap();
    for (c, extinction) in sigma.into_iter().enumerate() {
        assert!((whole.transmittance()[c] - (-extinction * 10.0).exp()).abs() < 1e-14);
        assert!((whole.radiance()[c] - split.radiance()[c]).abs() < 1e-13);
        assert!((whole.transmittance()[c] - split.transmittance()[c]).abs() < 1e-14);
    }
}

#[test]
fn ordered_composition_keeps_near_emission_in_front_of_far_emission() {
    let near = MediumSegment::new([1.0; 3], [0.25; 3]).unwrap();
    let far = MediumSegment::new([8.0; 3], [0.5; 3]).unwrap();
    assert_eq!(near.then(far).unwrap().radiance(), [3.0; 3]);
    assert_eq!(near.then(far).unwrap().transmittance(), [0.125; 3]);
    assert_eq!(far.then(near).unwrap().radiance(), [8.5; 3]);
}

#[test]
fn tiny_optical_depth_does_not_lose_emission_to_cancellation() {
    let medium = HomogeneousMedium::new([1e-20; 3], [2.0; 3]).unwrap();
    let result = medium.integrate(1.0).unwrap();
    assert!((result.radiance()[0] - 2.0).abs() < 1e-14);
    let underflow = HomogeneousMedium::new([1e-300; 3], [1e300; 3]).unwrap();
    assert!((underflow.integrate(1e-300).unwrap().radiance()[0] - 1.0).abs() < 1e-14);
}

#[test]
fn invalid_coefficients_distances_and_overflow_are_rejected() {
    assert!(HomogeneousMedium::new([-1.0; 3], [1.0; 3]).is_err());
    assert!(HomogeneousMedium::new([1.0; 3], [f64::NAN; 3]).is_err());
    let medium = HomogeneousMedium::new([0.0; 3], [f64::MAX; 3]).unwrap();
    assert!(medium.integrate(-1.0).is_err());
    assert!(medium.integrate(f64::INFINITY).is_err());
    assert!(medium.integrate(2.0).is_err());
    assert!(MediumSegment::new([1.0; 3], [1.1; 3]).is_err());
}
