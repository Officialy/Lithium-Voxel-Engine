//! Application budgets and the complete invalidation key for one view.

use crate::camera::{Pose, RANGE_CM, WORK};
use crate::cm_preview::Result;
use glam::UVec2;
use lithium_core::centimetres::RegionKey;
use lithium_core::cm_tree::ExportWindow;
use lithium_render::cm_gpu::CmRayQ12;

const MAX_SIZE: UVec2 = UVec2::new(480, 360);
pub(super) const PIXELS: usize = MAX_SIZE.x as usize * MAX_SIZE.y as usize;

/// Use physical pixels, roughly one sample per 3×3 block. Fit larger surfaces
/// inside both caps with one common scale. Zero means no drawable surface.
pub(super) fn internal_size(surface: UVec2) -> Option<UVec2> {
    if surface.min_element() == 0 {
        return None;
    }
    let ratio = (surface.as_dvec2() / MAX_SIZE.as_dvec2())
        .max_element()
        .max(3.0);
    Some(
        (surface.as_dvec2() / ratio)
            .round()
            .as_uvec2()
            .max(UVec2::ONE),
    )
}

/// Preflight every size-dependent limit before replacing any live resource.
/// The batch and image constructors also check fixed workgroup and binding limits.
pub(super) fn count(size: UVec2, limits: &wgpu::Limits) -> Result<usize> {
    let n = size.x.checked_mul(size.y).ok_or("pixel count overflow")?;
    if n == 0 || n as usize > PIXELS || size.cmpgt(MAX_SIZE).any() {
        return Err("viewer image outside 1×1 to 480×360".into());
    }
    let bytes = u64::from(n) * size_of::<CmRayQ12>() as u64;
    if bytes > limits.max_buffer_size
        || bytes > limits.max_storage_buffer_binding_size
        || size.max_element() > limits.max_texture_dimension_2d
        || size.max_element().div_ceil(8) > limits.max_compute_workgroups_per_dimension
        || n.div_ceil(64) > limits.max_compute_workgroups_per_dimension
    {
        return Err("viewer image exceeds GPU buffer, texture or dispatch limits".into());
    }
    Ok(n as usize)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct View {
    pub pose: Pose,
    pub size: UVec2,
    pub window: ExportWindow,
    pub range_cm: f64,
    pub work: u32,
    pub bar: bool,
    pub missing: bool,
    pub material: bool,
    pub alternate: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Work {
    Upload,
    Retrace,
    Recolor,
    Present,
}

impl View {
    pub fn initial(size: UVec2) -> Result<Self> {
        Ok(Self {
            pose: Pose::default(),
            size,
            window: ExportWindow::new(RegionKey::new([0; 3])?, [2; 3])?,
            range_cm: RANGE_CM,
            work: WORK,
            bar: true,
            missing: false,
            material: false,
            alternate: false,
        })
    }

    pub fn needs_snapshot(self, old: Self) -> bool {
        self.window != old.window
            || self.missing != old.missing
            || (!self.missing && self.bar != old.bar)
    }

    pub fn due(self, old: Self) -> Work {
        if self.pose != old.pose
            || self.size != old.size
            || self.window != old.window
            || self.range_cm != old.range_cm
            || self.work != old.work
        {
            Work::Upload
        } else if self.needs_snapshot(old) {
            Work::Retrace
        } else if self.material != old.material || self.alternate != old.alternate {
            Work::Recolor
        } else {
            Work::Present
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_resize_suspends_at_zero_and_bounds_extreme_aspects() {
        assert_eq!(internal_size(UVec2::new(0, 80)), None);
        assert_eq!(internal_size(UVec2::new(90, 0)), None);
        assert_eq!(
            internal_size(UVec2::new(963, 723)),
            Some(UVec2::new(321, 241))
        );
        assert_eq!(
            internal_size(UVec2::new(3840, 2160)),
            Some(UVec2::new(480, 270))
        );
        assert_eq!(
            internal_size(UVec2::new(1, u32::MAX)),
            Some(UVec2::new(1, 360))
        );
    }

    #[test]
    fn rejection_checks_both_bindings_texture_and_dispatch_before_growth() {
        let mut limits = wgpu::Limits::default();
        for size in [
            UVec2::ZERO,
            UVec2::splat(u32::MAX),
            UVec2::new(481, 1),
            UVec2::new(1, 361),
        ] {
            assert!(count(size, &limits).is_err());
        }
        assert_eq!(count(MAX_SIZE, &limits).unwrap(), PIXELS);
        let bytes = (48 * PIXELS) as u64;
        limits.max_storage_buffer_binding_size = bytes - 1;
        assert!(count(MAX_SIZE, &limits).is_err());
        limits.max_storage_buffer_binding_size = bytes;
        limits.max_buffer_size = bytes - 1;
        assert!(count(MAX_SIZE, &limits).is_err());
        limits.max_buffer_size = bytes;
        limits.max_texture_dimension_2d = 479;
        assert!(count(MAX_SIZE, &limits).is_err());
        limits.max_texture_dimension_2d = 480;
        limits.max_compute_workgroups_per_dimension = 2699;
        assert!(count(MAX_SIZE, &limits).is_err());
        limits.max_compute_workgroups_per_dimension = 59;
        assert!(count(UVec2::new(480, 1), &limits).is_err());
    }

    #[test]
    fn material_mode_reuses_geometry_unless_a_stronger_change_is_pending() -> Result<()> {
        let initial = View::initial(UVec2::new(320, 240))?;
        assert!(!initial.material);
        let unlit = View {
            material: true,
            ..initial
        };
        assert_eq!(unlit.due(initial), Work::Recolor);
        assert_eq!(initial.due(unlit), Work::Recolor);
        assert_eq!(unlit.due(unlit), Work::Present);
        assert!(!unlit.needs_snapshot(initial));

        let alternate = View {
            alternate: true,
            ..unlit
        };
        assert_eq!(alternate.due(initial), Work::Recolor);
        assert_eq!(alternate.due(unlit), Work::Recolor);
        let missing = View {
            missing: true,
            ..alternate
        };
        assert_eq!(missing.due(initial), Work::Retrace);
        let budget = View { work: 1, ..missing };
        assert_eq!(budget.due(initial), Work::Upload);
        Ok(())
    }

    #[test]
    fn invalidation_includes_all_packet_inputs_and_combined_changes() -> Result<()> {
        let old = View::initial(UVec2::new(65, 49))?;
        assert_eq!(old.due(old), Work::Present);
        let palette = View {
            alternate: true,
            ..old
        };
        assert_eq!(palette.due(old), Work::Recolor);
        let edit = View {
            bar: false,
            ..palette
        };
        assert_eq!(edit.due(old), Work::Retrace);
        let missing = View {
            missing: true,
            ..old
        };
        assert_eq!(missing.due(old), Work::Retrace);
        assert_eq!(
            View {
                bar: false,
                ..missing
            }
            .due(missing),
            Work::Present
        );
        let mut moved = old;
        moved.pose.ticks.x += 1;
        let mut turned = old;
        turned.pose.lens.pitch += 0.1;
        let mut zoomed = old;
        zoomed.pose.lens.fov_x -= 0.1;
        let shifted = View {
            window: ExportWindow::new(RegionKey::new([1, 0, 0])?, [2; 3])?,
            ..old
        };
        assert!(shifted.needs_snapshot(old));
        for next in [
            moved,
            turned,
            zoomed,
            shifted,
            View { work: 1, ..old },
            View {
                range_cm: 300.0,
                ..old
            },
            View {
                size: UVec2::new(old.size.y, old.size.x),
                ..edit
            },
        ] {
            assert_eq!(next.due(old), Work::Upload);
        }
        Ok(())
    }
}
