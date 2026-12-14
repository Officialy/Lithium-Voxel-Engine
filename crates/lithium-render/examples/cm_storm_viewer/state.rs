//! Image admission and explicit invalidation for the synchronized storm view.

use crate::camera::Pose;
use glam::UVec2;
use lithium_core::cm_tree::ExportWindow;
use lithium_render::cm_gpu::CmRayQ12;

pub(super) const MAX_SIZE: UVec2 = UVec2::new(320, 240);
pub(super) const PIXELS: usize = MAX_SIZE.x as usize * MAX_SIZE.y as usize;
pub(super) const SEGMENT_TESTS: u64 = 64 << 20;

/// Fit the surface inside both image caps, with approximately one ray per 3×3
/// physical pixels. The same scale on both axes preserves the surface aspect.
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

/// A rejected image leaves the accepted camera and GPU output unchanged.
#[derive(Debug, thiserror::Error)]
pub(super) enum ViewError {
    #[error("storm image must be within 1×1 to 320×240 pixels")]
    Size,
    #[error("storm image exceeds GPU buffer, texture or dispatch limits")]
    DeviceLimit,
}

/// Check size-dependent GPU admission before constructing replacement resources.
pub(super) fn count(size: UVec2, limits: &wgpu::Limits) -> Result<usize, ViewError> {
    let n = size.x.checked_mul(size.y).ok_or(ViewError::Size)?;
    if n == 0 || n as usize > PIXELS || size.cmpgt(MAX_SIZE).any() {
        return Err(ViewError::Size);
    }
    let bytes = u64::from(n) * size_of::<CmRayQ12>() as u64;
    if bytes > limits.max_buffer_size
        || bytes > limits.max_storage_buffer_binding_size
        || size.max_element() > limits.max_texture_dimension_2d
        || size.max_element().div_ceil(8) > limits.max_compute_workgroups_per_dimension
        || n.div_ceil(64) > limits.max_compute_workgroups_per_dimension
    {
        return Err(ViewError::DeviceLimit);
    }
    Ok(n as usize)
}

/// Complete camera packet identity. Scene replacement is a separate explicit
/// input because equal revision numbers do not identify an immutable upload.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct View {
    pub pose: Pose,
    pub size: UVec2,
    pub window: ExportWindow,
    pub range_cm: f64,
    pub work: u32,
}

/// Most expensive image operation admitted for a submitted frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Work {
    Replace,
    Trace,
    Exposure,
    Present,
}

impl View {
    /// Select work without inferring snapshot identity from metadata.
    pub fn due(self, old: Self, snapshot_changed: bool, ready: bool, energy_changed: bool) -> Work {
        if snapshot_changed || self.window != old.window || self.size != old.size {
            Work::Replace
        } else if !ready
            || self.pose != old.pose
            || self.range_cm != old.range_cm
            || self.work != old.work
        {
            Work::Trace
        } else if energy_changed {
            Work::Exposure
        } else {
            Work::Present
        }
    }
}

/// Remember a rejected complete proposal while the accepted image keeps updating.
/// The caller retains its desired view, allowing several range reductions to
/// accumulate before a resized camera can be admitted.
#[derive(Default)]
pub(super) struct Recovery {
    rejected: Option<(View, u64)>,
}

impl Recovery {
    /// Retry only after a camera, size, range, allowance, or scene choice changes.
    pub fn should_try(&self, view: View, scene_id: u64) -> bool {
        self.rejected != Some((view, scene_id))
    }

    /// Suppress duplicate proposals without changing the caller's desired view.
    pub fn reject(&mut self, view: View, scene_id: u64) {
        self.rejected = Some((view, scene_id));
    }

    /// An explicit reset or accepted replacement ends the recovery state.
    pub fn clear(&mut self) {
        self.rejected = None;
    }
}

/// Cumulative recording counts, excluding driver internals and explicit readback.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct WorkCounts {
    pub replacements: u64,
    pub traces: u64,
    pub exposures: u64,
    pub presents: u64,
    pub submissions: u64,
    pub rejections: u64,
}

impl WorkCounts {
    /// Count one actual owner submission, including any dependent trace/composite work.
    pub fn submitted(&mut self, work: Work, presented: bool) {
        self.submissions = self.submissions.saturating_add(1);
        if work == Work::Replace {
            self.replacements = self.replacements.saturating_add(1);
        }
        if matches!(work, Work::Replace | Work::Trace) {
            self.traces = self.traces.saturating_add(1);
        }
        if work != Work::Present {
            self.exposures = self.exposures.saturating_add(1);
        }
        if presented {
            self.presents = self.presents.saturating_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lithium_core::centimetres::RegionKey;

    #[test]
    fn image_caps_preserve_small_and_extreme_surface_aspects() {
        assert_eq!(internal_size(UVec2::new(0, 80)), None);
        assert_eq!(internal_size(UVec2::new(90, 0)), None);
        for (surface, expected) in [
            (UVec2::new(963, 723), UVec2::new(320, 240)),
            (UVec2::new(3840, 2160), UVec2::new(320, 180)),
            (UVec2::new(1, u32::MAX), UVec2::new(1, 240)),
            (UVec2::new(u32::MAX, 1), UVec2::new(320, 1)),
            (UVec2::ONE, UVec2::ONE),
        ] {
            assert_eq!(internal_size(surface), Some(expected));
            assert_eq!(
                count(expected, &wgpu::Limits::default()).unwrap(),
                expected.element_product() as usize
            );
        }
        for size in [
            UVec2::ZERO,
            UVec2::new(321, 1),
            UVec2::new(1, 241),
            UVec2::splat(u32::MAX),
        ] {
            assert!(matches!(
                count(size, &wgpu::Limits::default()),
                Err(ViewError::Size)
            ));
        }
    }

    #[test]
    fn admission_checks_buffer_texture_and_dispatch_limits() {
        let size = UVec2::new(320, 240);
        let bytes = PIXELS as u64 * size_of::<CmRayQ12>() as u64;
        for limits in [
            wgpu::Limits {
                max_buffer_size: bytes - 1,
                ..Default::default()
            },
            wgpu::Limits {
                max_storage_buffer_binding_size: bytes - 1,
                ..Default::default()
            },
            wgpu::Limits {
                max_texture_dimension_2d: 319,
                ..Default::default()
            },
            wgpu::Limits {
                max_compute_workgroups_per_dimension: 1199,
                ..Default::default()
            },
        ] {
            assert!(matches!(count(size, &limits), Err(ViewError::DeviceLimit)));
        }
    }

    #[test]
    fn invalidation_separates_replacement_trace_exposure_and_present() {
        let view = View {
            pose: Pose::default(),
            size: UVec2::new(32, 24),
            window: ExportWindow::new(RegionKey::new([0; 3]).unwrap(), [2; 3]).unwrap(),
            range_cm: 410.0,
            work: 8192,
        };
        assert_eq!(view.due(view, false, false, false), Work::Trace);
        assert_eq!(view.due(view, false, true, false), Work::Present);
        assert_eq!(view.due(view, false, true, true), Work::Exposure);
        assert_eq!(view.due(view, true, true, false), Work::Replace);
        let mut next = view;
        next.pose.ticks.x += 1;
        assert_eq!(next.due(view, false, true, true), Work::Trace);
        next = view;
        next.range_cm -= 1.0;
        assert_eq!(next.due(view, false, true, false), Work::Trace);
        next = view;
        next.work = 1;
        assert_eq!(next.due(view, false, true, false), Work::Trace);
        next.size.x += 1;
        assert_eq!(next.due(view, false, true, true), Work::Replace);
        next = view;
        next.window = ExportWindow::new(RegionKey::new([-1, 0, 0]).unwrap(), [2; 3]).unwrap();
        assert_eq!(next.due(view, false, true, false), Work::Replace);
    }

    #[test]
    fn recovery_suppresses_only_the_same_view_and_scene_proposal() {
        let view = View {
            pose: Pose::default(),
            size: UVec2::new(32, 24),
            window: ExportWindow::new(RegionKey::new([0; 3]).unwrap(), [2; 3]).unwrap(),
            range_cm: 410.0,
            work: 8192,
        };
        let mut recovery = Recovery::default();
        assert!(recovery.should_try(view, 1));
        recovery.reject(view, 1);
        assert!(!recovery.should_try(view, 1));
        assert!(recovery.should_try(view, 2));
        for changed in [
            View {
                range_cm: 360.0,
                ..view
            },
            View {
                size: UVec2::new(24, 32),
                ..view
            },
            View { work: 1, ..view },
            View {
                pose: Pose {
                    ticks: view.pose.ticks + glam::IVec3::X,
                    ..view.pose
                },
                ..view
            },
        ] {
            assert!(recovery.should_try(changed, 1));
        }
        recovery.clear();
        assert!(recovery.should_try(view, 1));
    }

    #[test]
    fn portrait_retry_keeps_successive_range_reductions_and_accepted_camera() {
        use crate::camera::PoseError;
        use glam::{DVec3, IVec3};
        use lithium_render::{Camera, cm_camera::CameraRayError};

        let accepted = View {
            pose: Pose {
                ticks: IVec3::new(512, 800, 512) * 4096,
                lens: Camera::new(DVec3::ZERO, 0.0, 0.0),
            },
            size: UVec2::new(33, 3),
            window: ExportWindow::new(RegionKey::new([0; 3]).unwrap(), [2; 3]).unwrap(),
            range_cm: 410.0,
            work: 8192,
        };
        let mut packets = Vec::with_capacity(99);
        let mut fill = |view: View| {
            view.pose.fill(
                view.window,
                view.size,
                view.range_cm,
                view.work,
                &mut packets,
            )
        };
        fill(accepted).unwrap();
        let mut desired = View {
            size: UVec2::new(3, 33),
            ..accepted
        };
        let mut recovery = Recovery::default();
        for range in [410.0, 360.0, 310.0, 260.0] {
            assert_eq!(desired.range_cm, range);
            assert!(recovery.should_try(desired, 1));
            assert!(matches!(
                fill(desired),
                Err(PoseError::Camera(CameraRayError::Endpoint { axis: 1 }))
            ));
            recovery.reject(desired, 1);
            assert!(!recovery.should_try(desired, 1));
            // The accepted image can keep advancing exposure while resize is deferred.
            fill(accepted).unwrap();
            desired.range_cm -= 50.0;
        }
        assert_eq!(desired.range_cm, 210.0);
        assert!(recovery.should_try(desired, 1));
        fill(desired).unwrap();
        recovery.clear();
        assert!(recovery.should_try(desired, 1));
    }
}
