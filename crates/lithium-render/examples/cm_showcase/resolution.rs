//! Physical render sizes. Limit the pixel grid, never the monitor mode.
use crate::Result;
use glam::UVec2;
use lithium_render::cm_gpu::{CmHit, WideRayQ12};

const SIZES: [UVec2; 7] = [
    UVec2::new(320, 180),
    UVec2::new(480, 270),
    UVec2::new(640, 360),
    UVec2::new(960, 540),
    UVec2::new(1280, 720),
    UVec2::new(1920, 1080),
    UVec2::new(2560, 1440),
];

pub(super) const MAX_PIXELS: usize = Preset::QHD.pixels();
pub(super) const MAX_BINDING: u64 = Preset::QHD.binding_bytes();

// The two largest bindings are a packet and a hit per pixel.
const _: () = assert!(size_of::<WideRayQ12>() == size_of::<CmHit>());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Preset(usize);

impl Preset {
    pub const DEFAULT: Self = Self(2);
    pub const P720: Self = Self(4);
    pub const HD: Self = Self(5);
    pub const QHD: Self = Self(6);

    pub fn parse(name: &str) -> Option<Self> {
        SIZES
            .iter()
            .position(|s| name == format!("{}p", s.y) || name == format!("{}x{}", s.x, s.y))
            .map(Self)
    }

    pub const fn size(self) -> UVec2 {
        SIZES[self.0]
    }

    const fn pixels(self) -> usize {
        (self.size().x * self.size().y) as usize
    }

    const fn binding_bytes(self) -> u64 {
        self.pixels() as u64 * size_of::<WideRayQ12>() as u64
    }

    /// All presets fit the default texture, buffer and dispatch limits.
    /// Only 1440p needs a higher storage binding limit.
    pub fn check(self, limits: &wgpu::Limits) -> Result<()> {
        let bytes = self.binding_bytes();
        if bytes > limits.max_storage_buffer_binding_size {
            return Err(format!(
                "{}p requires a {bytes}-byte storage binding. This device allows {} bytes. Try 1080p.",
                self.size().y, limits.max_storage_buffer_binding_size
            ).into());
        }
        Ok(())
    }

    pub fn next(self, limits: &wgpu::Limits) -> Self {
        if self == Self::HD && limits.max_storage_buffer_binding_size < MAX_BINDING {
            return Self(0);
        }
        Self((self.0 + 1) % SIZES.len())
    }

    /// Fit to the physical surface without stretching or supersampling.
    pub fn internal(self, surface: UVec2) -> UVec2 {
        let ratio = (surface.as_dvec2() / self.size().as_dvec2())
            .max_element()
            .max(1.0);
        (surface.as_dvec2() / ratio)
            .round()
            .as_uvec2()
            .max(UVec2::ONE)
    }
}

/// Reserve only on growth. Round to the next preset so dragging a window
/// edge does not reallocate the CPU packet array on every redraw.
pub(super) fn reserve<T>(packets: &mut Vec<T>, size: UVec2) -> Result<()> {
    if size.min_element() == 0 || size.cmpgt(Preset::QHD.size()).any() {
        return Err("Showcase image outside 1x1 to 2560x1440".into());
    }
    let count = (size.x * size.y) as usize;
    if count > packets.capacity() {
        let capacity = SIZES
            .iter()
            .map(|s| (s.x * s.y) as usize)
            .find(|&pixels| pixels >= count)
            .ok_or("Showcase pixel budget exceeded")?;
        packets.try_reserve_exact(capacity - packets.len())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_resolution_preserves_common_aspects() {
        assert_eq!(
            Preset(4).internal(UVec2::new(3840, 2160)),
            UVec2::new(1280, 720)
        );
        assert_eq!(
            Preset::DEFAULT.internal(UVec2::new(1920, 1080)),
            UVec2::new(640, 360)
        );
        assert_eq!(
            Preset(1).internal(UVec2::new(400, 200)),
            UVec2::new(400, 200)
        );
        for size in [
            UVec2::new(1, 8192),
            UVec2::new(8192, 1),
            UVec2::new(1333, 767),
        ] {
            for i in 0..SIZES.len() {
                let actual = Preset(i).internal(size);
                assert!(actual.min_element() > 0 && (actual.x * actual.y) as usize <= MAX_PIXELS);
                assert!(actual.cmple(size).all() && actual.cmple(Preset(i).size()).all());
            }
        }
    }

    #[test]
    fn physical_hd_resolutions_fit_without_scaling_or_stretching() {
        let hd = UVec2::new(1920, 1080);
        let qhd = UVec2::new(2560, 1440);
        assert_eq!(Preset::HD.internal(hd), hd);
        assert_eq!(Preset::HD.internal(qhd), hd);
        assert_eq!(Preset::QHD.internal(qhd), qhd);
        assert_eq!(Preset::QHD.internal(hd), hd);
        assert_eq!(Preset::QHD.internal(UVec2::new(3840, 2160)), qhd);
        for (preset, size) in [(Preset::HD, hd), (Preset::QHD, qhd)] {
            assert_eq!(
                preset.internal(UVec2::new(2560, 1368)),
                UVec2::new(size.x, size.x * 342 / 640)
            );
            assert!(
                preset.pixels().div_ceil(64)
                    <= wgpu::Limits::default().max_compute_workgroups_per_dimension as usize
            );
        }
    }

    #[test]
    fn binding_limit_controls_preset_cycle_and_explicit_request() {
        let mut limits = wgpu::Limits::default();
        assert_eq!(Preset::HD.binding_bytes(), 99_532_800);
        assert_eq!(MAX_BINDING, 176_947_200);
        assert!(Preset::HD.check(&limits).is_ok());
        assert!(Preset::QHD.check(&limits).is_err());
        assert_eq!(Preset::HD.next(&limits), Preset(0));
        limits.max_storage_buffer_binding_size = MAX_BINDING - 1;
        assert_eq!(
            crate::display::wide_limits(&limits, MAX_BINDING),
            wgpu::Limits::default()
        );
        limits.max_storage_buffer_binding_size += 1;
        assert_eq!(crate::display::wide_limits(&limits, MAX_BINDING), limits);
        assert!(Preset::QHD.check(&limits).is_ok());
        let mut current = Preset::DEFAULT;
        for next in [3, 4, 5, 6, 0, 1, 2] {
            current = current.next(&limits);
            assert_eq!(current, Preset(next));
        }
    }

    #[test]
    fn packet_storage_only_grows_on_demand() {
        let mut packets = Vec::<[i32; 4]>::new();
        reserve(&mut packets, UVec2::new(320, 180)).unwrap();
        let small = packets.capacity();
        assert!(small < Preset::HD.pixels());
        reserve(&mut packets, UVec2::ONE).unwrap();
        for size in [
            UVec2::ZERO,
            UVec2::new(2561, 1),
            UVec2::new(1, 1441),
            UVec2::splat(u32::MAX),
        ] {
            assert!(reserve(&mut packets, size).is_err());
        }
        assert_eq!(packets.capacity(), small);
    }
}
