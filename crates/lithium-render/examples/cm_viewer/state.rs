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

/// Presentation choice retained while diagnostic colors are visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lighting {
    Unlit,
    Directional,
}

impl Lighting {
    pub fn toggled(self) -> Self {
        match self {
            Self::Unlit => Self::Directional,
            Self::Directional => Self::Unlit,
        }
    }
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
    pub lighting: Lighting,
    pub alternate: bool,
}

/// Remember only enough of a rejected view to handle redraws and range
/// retries. The frame owner retains the last accepted camera and image.
#[derive(Default)]
pub(super) struct Recovery {
    rejected: Option<(UVec2, f64)>,
}

impl Recovery {
    pub fn active(&self) -> bool {
        self.rejected.is_some()
    }

    pub fn clear(&mut self) {
        self.rejected = None;
    }

    /// A resized surface can require several explicit range reductions.
    /// A rejected movement at the accepted size always rolls back fully.
    pub fn shorten(&self, next: &mut View) {
        if let Some((size, range)) = self.rejected
            && size != next.size
        {
            next.range_cm = next.range_cm.min(range);
        }
        next.range_cm = (next.range_cm - 50.0).max(60.0);
    }

    /// An expose after rejection presents the retained image without
    /// testing the same resize again. A new size or input retries it.
    pub fn prepare(&mut self, next: &mut View, accepted: View, size: UVec2) {
        if let Some((rejected_size, _)) = self.rejected {
            if size != rejected_size {
                self.clear();
            } else if *next == accepted {
                return;
            }
        }
        next.size = size;
    }

    /// Roll back every proposed change together. Report each distinct
    /// attempted size and range once while the failure persists.
    pub fn reject(&mut self, next: &mut View, accepted: View) -> bool {
        let attempt = (next.size, next.range_cm);
        *next = accepted;
        self.rejected.replace(attempt) != Some(attempt)
    }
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
            lighting: Lighting::Unlit,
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
            // A light change selects another presenter over the same textures.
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
    fn rejected_resize_can_be_shortened_across_separate_redraws() -> Result<()> {
        use crate::camera::PoseError;
        use glam::IVec3;
        use lithium_render::cm_camera::CameraRayError;
        use lithium_render::cm_gpu::Q12_TICKS_PER_CM;

        // A horizontal lens has 224 cm of headroom. A wide image fits
        // at full range, but a tall one contains near-vertical rays.
        let mut accepted = View::initial(UVec2::new(33, 3))?;
        accepted.pose.ticks = IVec3::new(512, 800, 512) * Q12_TICKS_PER_CM as i32;
        accepted.pose.lens.pitch = 0.0;
        let portrait = UVec2::new(3, 33);
        let mut packets = Vec::with_capacity(99);
        let mut fill = |v: View| {
            v.pose
                .fill(v.window, v.size, v.range_cm, v.work, &mut packets)
        };
        fill(accepted)?;
        let mut next = accepted;
        let mut recovery = Recovery::default();
        for range in [410.0, 360.0, 310.0, 260.0] {
            recovery.prepare(&mut next, accepted, portrait);
            assert_eq!(next.range_cm, range);
            assert!(matches!(
                fill(next),
                Err(PoseError::Camera(CameraRayError::Endpoint { axis: 1 }))
            ));
            assert!(recovery.reject(&mut next, accepted));
            assert_eq!(next, accepted);

            // An intervening expose must neither retry nor lose progress.
            recovery.prepare(&mut next, accepted, portrait);
            assert_eq!(next.due(accepted), Work::Present);
            assert!(recovery.active());
            recovery.shorten(&mut next);
        }
        recovery.prepare(&mut next, accepted, portrait);
        assert_eq!(next.size, portrait);
        assert_eq!(next.range_cm, 210.0);
        assert_eq!(next.due(accepted), Work::Upload);
        fill(next)?;
        Ok(())
    }

    #[test]
    fn restoring_the_accepted_size_clears_the_rejection_and_retry_range() -> Result<()> {
        let accepted = View::initial(UVec2::new(65, 49))?;
        let mut next = View {
            size: UVec2::new(49, 65),
            range_cm: 260.0,
            material: true,
            bar: false,
            ..accepted
        };
        let mut recovery = Recovery::default();
        assert!(recovery.reject(&mut next, accepted));
        assert_eq!(next, accepted);
        recovery.prepare(&mut next, accepted, accepted.size);
        assert!(!recovery.active());
        assert_eq!(next.due(accepted), Work::Present);
        recovery.shorten(&mut next);
        assert_eq!(next.range_cm, 360.0);
        Ok(())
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
        assert_eq!(unlit.lighting, Lighting::Unlit);
        let shaded = View {
            lighting: unlit.lighting.toggled(),
            ..unlit
        };
        assert_eq!(shaded.lighting, Lighting::Directional);
        assert_eq!(shaded.lighting.toggled(), Lighting::Unlit);
        assert_eq!(shaded.due(unlit), Work::Present);
        assert_eq!(unlit.due(shaded), Work::Present);
        assert_eq!(shaded.due(initial), Work::Recolor);
        assert!(!shaded.needs_snapshot(unlit));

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
