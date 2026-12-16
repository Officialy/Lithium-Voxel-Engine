//! A perspective lens given by exact integer ratios, reproducible bit for
//! bit on every IEEE-754 platform.

use super::CameraRayError;
use glam::{UVec2, Vec3};

/// Orientation and horizontal field of view as exact integer ratios.
///
/// [`crate::Camera::pixel_dir`] evaluates `tan`, `sin` and `cos`, whose
/// last bit can differ between platform math libraries. This lens takes
/// an orthogonal integer basis and the tangent of half the horizontal
/// field of view as a ratio instead. A direction then needs only binary64
/// addition, multiplication, division and square root, each correctly
/// rounded and evaluated in a fixed order, followed by one rounding to
/// `f32`. Every conforming platform produces identical directions, so
/// the perspective producers emit identical packets.
///
/// The camera looks along `forward`, with `right` towards increasing
/// pixel x and `up` towards decreasing pixel y, matching [`crate::Camera`].
/// The vectors need not have unit or equal length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RationalLens {
    right: [f64; 3],
    up: [f64; 3],
    forward: [f64; 3],
    tan_num: u32,
    tan_den: u32,
}

impl RationalLens {
    /// Check the basis and field of view exactly in integers.
    ///
    /// The three vectors must be nonzero and pairwise orthogonal, and
    /// `right × up` must point opposite to `forward`, as camera space has
    /// right +X, up +Y and view -Z. `tan_half_x = [num, den]` is the tangent
    /// of half the horizontal field of view; both terms must be positive.
    /// The vertical extent follows from the image aspect ratio.
    pub fn new(
        right: [i32; 3],
        up: [i32; 3],
        forward: [i32; 3],
        tan_half_x: [u32; 2],
    ) -> Result<Self, CameraRayError> {
        let wide = |v: [i32; 3]| v.map(i128::from);
        let (r, u, f) = (wide(right), wide(up), wide(forward));
        let dot = |a: [i128; 3], b: [i128; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let cross = [
            r[1] * u[2] - r[2] * u[1],
            r[2] * u[0] - r[0] * u[2],
            r[0] * u[1] - r[1] * u[0],
        ];
        if [r, u, f].iter().any(|v| dot(*v, *v) == 0)
            || dot(r, u) != 0
            || dot(r, f) != 0
            || dot(u, f) != 0
            || dot(cross, f) >= 0
        {
            return Err(CameraRayError::Basis);
        }
        let [tan_num, tan_den] = tan_half_x;
        if tan_num == 0 || tan_den == 0 {
            return Err(CameraRayError::FieldOfView);
        }
        Ok(Self {
            right: unit(right),
            up: unit(up),
            forward: unit(forward),
            tan_num,
            tan_den,
        })
    }

    /// Yaw about +Y, then pitch about the yawed +X, as in
    /// [`crate::Camera::rotation`] with no roll. Each angle is a Pythagorean
    /// triple `[sin, cos, hypotenuse]` with `sin² + cos² = hypotenuse²` and
    /// a positive hypotenuse, so the basis stays integral:
    /// right `(c h', 0, -s h')`, up `(s' s, c' h, s' c)` and forward
    /// `(-c' s, s' h, -c' c)`, where unprimed terms belong to the yaw.
    pub fn from_triples(
        yaw: [i32; 3],
        pitch: [i32; 3],
        tan_half_x: [u32; 2],
    ) -> Result<Self, CameraRayError> {
        let triple = |[s, c, h]: [i32; 3]| {
            let [s, c, h] = [s, c, h].map(i64::from);
            (h > 0 && s * s + c * c == h * h).then_some([s, c, h])
        };
        let ([s, c, h], [sp, cp, hp]) = triple(yaw)
            .zip(triple(pitch))
            .ok_or(CameraRayError::Basis)?;
        let basis = |v: [i64; 3]| -> Result<[i32; 3], CameraRayError> {
            let mut out = [0; 3];
            for (o, c) in out.iter_mut().zip(v) {
                *o = i32::try_from(c).map_err(|_| CameraRayError::Basis)?;
            }
            Ok(out)
        };
        Self::new(
            basis([c * hp, 0, -s * hp])?,
            basis([sp * s, cp * h, sp * c])?,
            basis([-cp * s, sp * h, -cp * c])?,
            tan_half_x,
        )
    }

    /// Unit direction through a pixel centre, with the [`crate::Camera`]
    /// pixel convention: half-pixel centres, horizontal extent
    /// `±tan_half_x` and the vertical extent scaled by `height / width`.
    /// Zero dimensions are treated as one, as by `Camera::pixel_dir`.
    pub fn pixel_dir(&self, pixel: UVec2, size: UVec2) -> Vec3 {
        let size = size.max(UVec2::ONE);
        let (w, num, den) = (
            f64::from(size.x),
            f64::from(self.tan_num),
            f64::from(self.tan_den),
        );
        // ndc = (2p + 1 - n) / n; the vertical term's n cancels the aspect.
        let x = 2.0 * f64::from(pixel.x) + 1.0 - w;
        let y = f64::from(size.y) - (2.0 * f64::from(pixel.y) + 1.0);
        let a = x * num / (w * den);
        let b = y * num / (w * den);
        let d: [f64; 3] =
            std::array::from_fn(|i| self.right[i] * a + self.up[i] * b + self.forward[i]);
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        Vec3::new(
            (d[0] / length) as f32,
            (d[1] / length) as f32,
            (d[2] / length) as f32,
        )
    }
}

fn unit(v: [i32; 3]) -> [f64; 3] {
    let v = v.map(f64::from);
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| c / length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Camera;
    use glam::DVec3;

    // Yaw with sine 3/5 and cosine 4/5, pitch with sine -3/5 and cosine
    // 4/5, scaled by 25 so every component is an integer.
    fn orbit_lens(tan: [u32; 2]) -> RationalLens {
        RationalLens::new([20, 0, -15], [-9, 20, -12], [-12, -15, -16], tan).unwrap()
    }

    #[test]
    fn matches_the_equivalent_angle_camera_to_f32_rounding() {
        let lens = orbit_lens([3, 4]);
        let mut camera = Camera::new(DVec3::ZERO, 3f32.atan2(4.0), -(3f32.atan2(4.0)));
        camera.fov_x = 2.0 * 0.75f32.atan();
        let size = UVec2::new(33, 19);
        for y in 0..size.y {
            for x in 0..size.x {
                let pixel = UVec2::new(x, y);
                let exact = lens.pixel_dir(pixel, size);
                let angles = camera.pixel_dir(pixel, size);
                assert!((exact - angles).abs().max_element() < 1e-6, "{pixel}");
                assert!((exact.length() - 1.0).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn triples_build_the_yaw_then_pitch_basis() {
        let lens = RationalLens::from_triples([3, 4, 5], [-3, 4, 5], [3, 4]).unwrap();
        assert_eq!(lens, orbit_lens([3, 4]));
        // Zero pitch keeps a horizontal forward vector.
        let level = RationalLens::from_triples([5, 12, 13], [0, 1, 1], [1, 1]).unwrap();
        let flat = RationalLens::new([12, 0, -5], [0, 13, 0], [-5, 0, -12], [1, 1]).unwrap();
        assert_eq!(level, flat);
        for (yaw, pitch) in [
            ([3, 4, 6], [0, 1, 1]),
            ([3, 4, -5], [0, 1, 1]),
            ([0, 0, 0], [0, 1, 1]),
            ([3, 4, 5], [1, 1, 1]),
        ] {
            assert!(matches!(
                RationalLens::from_triples(yaw, pitch, [1, 1]),
                Err(CameraRayError::Basis)
            ));
        }
    }

    #[test]
    fn centre_and_symmetric_pixels_are_exact() {
        let lens = orbit_lens([3, 4]);
        // An odd image's centre pixel is the forward vector itself.
        let centre = lens.pixel_dir(UVec2::new(16, 9), UVec2::new(33, 19));
        assert_eq!(centre, Vec3::new(-0.48, -0.6, -0.64));
        let axis = RationalLens::new([1, 0, 0], [0, 1, 0], [0, 0, -1], [1, 1]).unwrap();
        let size = UVec2::new(4, 2);
        let left = axis.pixel_dir(UVec2::new(0, 0), size);
        let right = axis.pixel_dir(UVec2::new(3, 1), size);
        assert_eq!((left.x, left.y, left.z), (-right.x, -right.y, right.z));
    }

    // Pinned bits guard against any platform-dependent evaluation.
    #[test]
    fn directions_are_pinned_bit_for_bit() {
        let lens = orbit_lens([3, 4]);
        let corner = lens.pixel_dir(UVec2::new(0, 0), UVec2::new(198, 114));
        assert_eq!(corner.to_array().map(f32::to_bits), PINNED_CORNER);
    }

    const PINNED_CORNER: [u32; 3] = [3_211_717_039, 3_192_386_464, 3_197_788_124];

    #[test]
    fn rejects_degenerate_skewed_or_mirrored_bases_and_fields() {
        let ok = ([1, 0, 0], [0, 1, 0], [0, 0, -1]);
        assert!(RationalLens::new(ok.0, ok.1, ok.2, [1, 1]).is_ok());
        for (r, u, f) in [
            ([0, 0, 0], ok.1, ok.2),
            (ok.0, [1, 1, 0], ok.2),
            (ok.0, ok.1, [0, 1, -1]),
            (ok.0, ok.1, [0, 0, 1]),
            ([i32::MAX, 0, 0], [0, i32::MIN, 0], [0, 0, -1]),
        ] {
            assert!(matches!(
                RationalLens::new(r, u, f, [1, 1]),
                Err(CameraRayError::Basis)
            ));
        }
        for tan in [[0, 1], [1, 0]] {
            assert!(matches!(
                RationalLens::new(ok.0, ok.1, ok.2, tan),
                Err(CameraRayError::FieldOfView)
            ));
        }
    }
}
