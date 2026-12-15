//! Local coordinates keep the furrows continuous across 8 cm and 512 cm seams.
use super::VoxelSampler;
use crate::arbor::Species;
use crate::math::sin;
use glam::Vec3;

impl VoxelSampler<'_> {
    /// Enable sculpted stem surfaces for display bakes. Keep the default
    /// conservative sampler for connectivity audits and analytic fixtures.
    /// Include this choice in any persistent asset cache key.
    pub fn with_bark_relief(mut self) -> Self {
        self.relief = true;
        self
    }

    pub(super) fn stem(&self, p: Vec3, radial: Vec3, radius: f32, wood: bool) -> u8 {
        let r = &self.asset.recipe;
        let oak = r.species == Species::PedunculateOak;
        let phase = (r.seed % 8192) as f32 * 0.00076699;
        // Only damaged veteran-sized boles can develop an opening. Cut a
        // tapered arch through one side, leaving the opposite wall intact.
        if r.damage >= 0.5 && r.dbh_m >= 0.8 && p.y > 0.0 && p.y < r.dbh_m * 1.6 {
            let t = p.y / (r.dbh_m * 1.6);
            let width = r.dbh_m * r.damage * (if oak { 0.32 } else { 0.21 }) * (1. - t * t);
            let x = radial.x * crate::math::cos(phase) - radial.z * sin(phase);
            let z = radial.z * crate::math::cos(phase) + radial.x * sin(phase);
            if (x + 0.035 * sin(4.0 * p.y)).abs() < width && z > -width {
                return 0;
            }
        }
        if wood {
            return 1;
        }
        // Integer angular frequencies avoid a seam at atan2's branch cut.
        let theta = libm::atan2f(radial.z, radial.x);
        let ridges = (r.dbh_m * if oak { 31. } else { 17. })
            .round()
            .clamp(9., 96.);
        let u = theta * ridges + phase;
        let y = p.y;
        let (pattern, depth) = if oak {
            let bend = 1.5 * sin(y * 4.5 + 3. * theta) + 0.55 * sin(y * 12. + theta);
            let cross = sin(y * 16. + 2. * sin(u + bend));
            (
                (sin(u + bend) + 0.55 * cross + 0.3 * sin(3. * u - y * 6.)).max(0.),
                0.020,
            )
        } else {
            let v = u + 1.2 * sin(y * 1.6 + 4. * theta) + 0.34 * sin(y * 5. + theta);
            (
                (sin(v) + 0.46 * sin(3. * v + y) + 0.32 * sin(7. * v - y * 2.)).max(0.),
                0.046,
            )
        };
        let cut = (depth * pattern).min(radius * 0.095).min(0.073);
        if cut > 0.002 && radial.length() > radius + 0.005 - cut {
            0
        } else {
            2
        }
    }
}
