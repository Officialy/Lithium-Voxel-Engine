use super::*;
use crate::cm_gpu::CmRay;
use glam::DVec3;
use lithium_core::centimetres::{RegionKey, WorldVoxel};

const Q: f64 = Q12_TICKS_PER_CM as f64;

fn window(min: [i64; 3], regions: [u32; 3]) -> ExportWindow {
    ExportWindow::new(RegionKey::new(min).unwrap(), regions).unwrap()
}

fn origin(cell: [i64; 3], fraction: [f64; 3]) -> RayOrigin {
    RayOrigin::new(WorldVoxel::new(cell).unwrap(), fraction).unwrap()
}

fn camera() -> Camera {
    Camera::new(DVec3::ZERO, 0.0, 0.0)
}

fn producer(camera: Camera, size: UVec2, range: f64) -> Result<PerspectiveQ12, CameraRayError> {
    PerspectiveQ12::new(
        window([0; 3], [2; 3]),
        origin([512; 3], [0.0; 3]),
        camera,
        size,
        range,
    )
}

#[test]
fn centre_ray_uses_split_origin_and_reconstructs_the_emitted_packet() {
    let mut camera = camera();
    camera.position = DVec3::splat(f64::NAN);
    camera.near = f32::NAN;
    let window = window([0; 3], [2; 3]);
    let source_origin = origin([512; 3], [0.25, 0.125, 0.75]);
    let producer = PerspectiveQ12::new(window, source_origin, camera, UVec2::ONE, 128.0).unwrap();
    let sample = producer.sample(UVec2::ZERO, 77).unwrap();
    assert_eq!(sample.source_direction, Vec3::NEG_Z);
    assert_eq!(sample.input.cell, [512; 3]);
    assert_eq!(sample.input.fraction_q12, [1024, 512, 3072]);
    assert_eq!(sample.input.displacement_q12, [0, 0, -524_288]);
    assert_eq!(sample.exact.origin(), source_origin);
    assert_eq!(sample.exact.displacement_cm(), [0.0, 0.0, -128.0]);
    assert_eq!(sample.origin_rounding_cm, [0.0; 3]);
    assert_eq!(sample.displacement_rounding_cm, [0.0; 3]);
    assert_eq!(
        CmRayQ12::from_exact(window, &sample.exact, 77).unwrap(),
        sample.input
    );
    assert_eq!(producer.sample(UVec2::ZERO, 0).unwrap().input.work, 0);
}

#[test]
fn origin_half_ticks_choose_even_and_carry_across_negative_cells() {
    let window = window([-1; 3], [2; 3]);
    let producer = PerspectiveQ12::new(
        window,
        origin([-1; 3], [4095.5 / Q, 0.5 / Q, 1.5 / Q]),
        camera(),
        UVec2::ONE,
        1.0,
    )
    .unwrap();
    let sample = producer.sample(UVec2::ZERO, 16).unwrap();
    assert_eq!(sample.input.cell, [512, 511, 511]);
    assert_eq!(sample.input.fraction_q12, [0, 0, 2]);
    assert_eq!(sample.exact.origin().cell().cm(), [0, -1, -1]);
    assert_eq!(sample.origin_rounding_cm, [0.5 / Q, -0.5 / Q, 0.5 / Q]);
    let even_down = PerspectiveQ12::new(
        window,
        origin([-1; 3], [2.5 / Q; 3]),
        camera(),
        UVec2::ONE,
        1.0,
    )
    .unwrap()
    .sample(UVec2::ZERO, 16)
    .unwrap();
    assert_eq!(even_down.input.fraction_q12, [2; 3]);
    assert_eq!(even_down.origin_rounding_cm, [-0.5 / Q; 3]);
}

#[test]
fn signed_displacement_ties_are_even_and_zero_collapse_is_an_error() {
    for (source, expected) in [
        ([1.5 / Q, 2.5 / Q, -3.5 / Q], [2, 2, -4]),
        ([-1.5 / Q, -2.5 / Q, 3.5 / Q], [-2, -2, 4]),
        ([0.5 / Q, -0.5 / Q, -1.0 / Q], [0, 0, -1]),
    ] {
        let (ticks, errors) = quantize_displacement(source).unwrap();
        assert_eq!(ticks, expected);
        assert!(errors.into_iter().all(|error| error.abs() <= 0.5 / Q));
    }
    for range in [0.5 / Q, f64::from_bits(1)] {
        assert!(matches!(
            producer(camera(), UVec2::ONE, range)
                .unwrap()
                .sample(UVec2::ZERO, 1),
            Err(CameraRayError::ZeroLength)
        ));
    }
    for (range, ticks) in [(1.5 / Q, -2), (2.5 / Q, -2), (3.5 / Q, -4)] {
        let sample = producer(camera(), UVec2::ONE, range)
            .unwrap()
            .sample(UVec2::ZERO, 1)
            .unwrap();
        assert_eq!(sample.input.displacement_q12, [0, 0, ticks]);
    }
}

#[test]
fn two_by_two_pixels_have_perspective_sign_symmetry() {
    let producer = producer(camera(), UVec2::splat(2), 64.0).unwrap();
    let samples = [UVec2::ZERO, UVec2::X, UVec2::Y, UVec2::ONE]
        .map(|pixel| producer.sample(pixel, 8).unwrap());
    let [a, b, c, d] = samples
        .each_ref()
        .map(|sample| sample.input.displacement_q12);
    assert!(a[0] < 0 && a[1] > 0 && a[2] < 0);
    assert_eq!(b, [-a[0], a[1], a[2]]);
    assert_eq!(c, [a[0], -a[1], a[2]]);
    assert_eq!(d, [-a[0], -a[1], a[2]]);
    for sample in &samples {
        assert_eq!(sample.exact.origin(), samples[0].exact.origin());
    }
}

#[test]
fn repeated_pixels_and_range_changes_have_explicit_deterministic_results() {
    let a = producer(camera(), UVec2::splat(3), 8.25).unwrap();
    let b = producer(camera(), UVec2::splat(3), 16.5).unwrap();
    let first = a.sample(UVec2::ONE, 32).unwrap();
    let repeat = a.sample(UVec2::ONE, 32).unwrap();
    let farther = b.sample(UVec2::ONE, 32).unwrap();
    assert_eq!(first.input, repeat.input);
    assert_eq!(first.source_direction, repeat.source_direction);
    assert_eq!(first.origin_rounding_cm, repeat.origin_rounding_cm);
    assert_eq!(
        first.displacement_rounding_cm,
        repeat.displacement_rounding_cm
    );
    assert_eq!(first.input.displacement_q12, [0, 0, -33_792]);
    assert_eq!(farther.input.displacement_q12, [0, 0, -67_584]);
    assert_eq!(farther.source_direction, first.source_direction);
    let other_work = a.sample(UVec2::ONE, u32::MAX).unwrap();
    assert_eq!(
        other_work.input,
        CmRayQ12 {
            work: u32::MAX,
            ..first.input
        }
    );
    assert_ne!(
        a.sample(UVec2::ZERO, 32).unwrap().input.displacement_q12,
        first.input.displacement_q12
    );
}

#[test]
fn integer_window_translations_preserve_ticks_even_near_world_limits() {
    let mut baseline = None;
    for min in [[0; 3], [-1; 3], [-20_000_000, 20_000_000, 10_000_000]] {
        let window = window(min, [2; 3]);
        let anchor = window.anchor_cm();
        let source = origin(
            anchor.map(|value| value + 511),
            [0.123456789, 0.987654321, 0.333333333],
        );
        let mut camera = camera();
        camera.yaw = 0.7;
        camera.pitch = -0.2;
        camera.roll = 0.1;
        camera.position = DVec3::from_array(anchor.map(|value| value as f64));
        let producer =
            PerspectiveQ12::new(window, source, camera, UVec2::new(13, 9), 128.0).unwrap();
        let samples = [UVec2::ZERO, UVec2::new(6, 4), UVec2::new(12, 8)]
            .map(|pixel| producer.sample(pixel, 128).unwrap());
        let current = samples.each_ref().map(|sample| {
            (
                sample.input,
                sample.source_direction,
                sample.origin_rounding_cm,
                sample.displacement_rounding_cm,
            )
        });
        if let Some(previous) = baseline {
            assert_eq!(current, previous);
        } else {
            baseline = Some(current);
        }
        for sample in &samples {
            assert_eq!(
                sample.exact.origin().cell().cm(),
                anchor.map(|value| value + 511)
            );
        }
    }
}

#[test]
fn invalid_window_size_range_and_pixels_are_rejected() {
    assert!(matches!(
        PerspectiveQ12::new(
            window([0; 3], [3, 1, 1]),
            origin([1; 3], [0.0; 3]),
            camera(),
            UVec2::ONE,
            1.0
        ),
        Err(CameraRayError::Window)
    ));
    for size in [UVec2::ZERO, UVec2::new(0, 8), UVec2::new(8, 0)] {
        assert!(matches!(
            producer(camera(), size, 1.0),
            Err(CameraRayError::ImageSize)
        ));
    }
    for range in [
        0.0,
        -0.0,
        -1.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1024.0001,
    ] {
        assert!(matches!(
            producer(camera(), UVec2::ONE, range),
            Err(CameraRayError::Range)
        ));
    }
    let producer = producer(camera(), UVec2::new(3, 2), 1.0).unwrap();
    for pixel in [UVec2::new(3, 0), UVec2::new(0, 2), UVec2::splat(u32::MAX)] {
        assert!(matches!(
            producer.sample(pixel, 1),
            Err(CameraRayError::Pixel)
        ));
    }
}

#[test]
fn orientation_and_lens_validation_precedes_sampling() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for axis in 0..3 {
            let mut camera = camera();
            match axis {
                0 => camera.yaw = bad,
                1 => camera.pitch = bad,
                _ => camera.roll = bad,
            }
            assert!(matches!(
                producer(camera, UVec2::ONE, 1.0),
                Err(CameraRayError::Orientation)
            ));
        }
    }
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for scale in [false, true] {
            let mut camera = camera();
            if scale {
                camera.fov_scale = bad;
            } else {
                camera.fov_x = bad;
            }
            assert!(matches!(
                producer(camera, UVec2::ONE, 1.0),
                Err(CameraRayError::FieldOfView)
            ));
        }
    }
    let mut camera = camera();
    camera.fov_x = f32::MAX;
    camera.fov_scale = 2.0;
    assert!(matches!(
        producer(camera, UVec2::ONE, 1.0),
        Err(CameraRayError::FieldOfView)
    ));
}

#[test]
fn field_of_view_uses_the_existing_positive_input_clamp() {
    for (requested, clamped) in [(0.001, 0.1), (10.0, 3.0)] {
        let mut camera = camera();
        camera.fov_x = requested;
        let a = producer(camera, UVec2::splat(3), 16.0)
            .unwrap()
            .sample(UVec2::ZERO, 1)
            .unwrap();
        camera.fov_x = clamped;
        let b = producer(camera, UVec2::splat(3), 16.0)
            .unwrap()
            .sample(UVec2::ZERO, 1)
            .unwrap();
        assert_eq!(a.input, b.input);
        assert_eq!(a.source_direction, b.source_direction);
    }
}

#[test]
fn source_origin_and_rounding_carry_must_each_stay_inside_the_window() {
    let window = window([0; 3], [1; 3]);
    for cell in [[-1, 1, 1], [512, 1, 1]] {
        assert!(matches!(
            PerspectiveQ12::new(
                window,
                origin(cell, [4095.75 / Q, 0.0, 0.0]),
                camera(),
                UVec2::ONE,
                1.0
            ),
            Err(CameraRayError::OriginOutside { axis: 0 })
        ));
    }
    assert!(matches!(
        PerspectiveQ12::new(
            window,
            origin([511, 1, 1], [4095.75 / Q, 0.0, 0.0]),
            camera(),
            UVec2::ONE,
            1.0
        ),
        Err(CameraRayError::OriginCarry { axis: 0 })
    ));
}

#[test]
fn emitted_endpoint_may_touch_boundary_but_one_tick_outside_is_rejected() {
    let window = window([0; 3], [1; 3]);
    for range in [1.0, 1.0 + 0.25 / Q] {
        let sample = PerspectiveQ12::new(
            window,
            origin([1; 3], [0.0; 3]),
            camera(),
            UVec2::ONE,
            range,
        )
        .unwrap()
        .sample(UVec2::ZERO, 1)
        .unwrap();
        assert_eq!(sample.input.displacement_q12, [0, 0, -4096]);
        assert_eq!(sample.displacement_rounding_cm[2], range - 1.0);
    }
    let producer = PerspectiveQ12::new(
        window,
        origin([1; 3], [0.0; 3]),
        camera(),
        UVec2::ONE,
        1.0 + 1.0 / Q,
    )
    .unwrap();
    assert!(matches!(
        producer.sample(UVec2::ZERO, 1),
        Err(CameraRayError::Endpoint { axis: 2 })
    ));
}

#[test]
fn pixel_grid_obeys_component_error_bounds_and_exact_packet_round_trips() {
    let window = window([0; 3], [2; 3]);
    let source_origin = origin([512; 3], [0.123456789, 0.987654321, 0.333333333]);
    let mut camera = camera();
    camera.yaw = -0.65;
    camera.pitch = 0.22;
    camera.roll = -0.13;
    camera.fov_x = 60.0_f32.to_radians();
    let size = UVec2::new(17, 13);
    let range = 333.3;
    let producer = PerspectiveQ12::new(window, source_origin, camera, size, range).unwrap();
    for y in 0..size.y {
        for x in 0..size.x {
            let pixel = UVec2::new(x, y);
            let sample = producer.sample(pixel, 8192).unwrap();
            assert_eq!(sample.source_direction, camera.pixel_dir(pixel, size));
            assert_eq!(
                CmRayQ12::from_exact(window, &sample.exact, 8192).unwrap(),
                sample.input
            );
            for axis in 0..3 {
                let source_displacement = f64::from(sample.source_direction[axis]) * range;
                let delta = sample.exact.displacement_cm()[axis] - source_displacement;
                assert_eq!(delta, sample.displacement_rounding_cm[axis]);
                assert!(delta.abs() <= 0.5 / Q);
                let cell_delta =
                    sample.exact.origin().cell().cm()[axis] - source_origin.cell().cm()[axis];
                let origin_delta = cell_delta as f64 + sample.exact.origin().fraction_cm()[axis]
                    - source_origin.fraction_cm()[axis];
                assert_eq!(origin_delta, sample.origin_rounding_cm[axis]);
                assert!(origin_delta.abs() <= 0.5 / Q);
            }
        }
    }
    let sample = producer.sample(UVec2::ZERO, 1).unwrap();
    assert!(CmRay::from_exact(window, &sample.exact, 1).is_err());
}
