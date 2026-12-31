//! Reusable tracing, diagnostic output, and command ownership on software Vulkan.

use super::*;
use glam::UVec2;
use wgpu::util::DeviceExt;

#[path = "frame/capture.rs"]
pub(super) mod capture;
#[path = "frame/diagnostic.rs"]
mod diagnostic;
#[path = "frame/ownership.rs"]
mod ownership;
#[path = "frame/reuse.rs"]
mod reuse;

use capture::{HitReadback, ImageReadback};

fn palette() -> DiagnosticPalette {
    std::array::from_fn(|index| {
        let value = index as u8;
        [
            value,
            255 - value,
            value.wrapping_mul(73),
            [0, 1, 127, 255][index % 4],
        ]
    })
}

fn packet(cell: [i32; 3], delta: [i32; 3], work: u32) -> CmRayQ12 {
    CmRayQ12 {
        cell,
        work,
        fraction_q12: [2048; 3],
        pad0: 0,
        displacement_q12: delta,
        pad1: 0,
    }
}

fn initial_hit(material: u32, cell: [i32; 3]) -> CmHit {
    CmHit {
        status: CmStatus::Hit as u32,
        material,
        t_num: 0,
        t_den: 1,
        cell,
        probes: 1,
        normal: [0; 3],
        pad: 0,
    }
}

fn uniform_upload(software: &Software, window: ExportWindow, material: u8) -> SnapshotGpu {
    let mut world = world();
    for z in 0..window.regions()[2] {
        for y in 0..window.regions()[1] {
            for x in 0..window.regions()[0] {
                region(
                    &mut world,
                    window,
                    [i64::from(x), i64::from(y), i64::from(z)],
                    material,
                );
            }
        }
    }
    SnapshotGpu::new(&software.device, &packed(&world.snapshot(), window)).unwrap()
}

fn assert_pixels(
    image: &capture::Pixels,
    hits: &[CmHit],
    size: UVec2,
    palette: &DiagnosticPalette,
) {
    assert_eq!(image.rgba.len(), (size.x * size.y) as usize);
    assert_eq!(image.flags.len(), image.rgba.len());
    for (index, (&rgba, &flags)) in image.rgba.iter().zip(&image.flags).enumerate() {
        let xy = UVec2::new(index as u32 % size.x, index as u32 / size.x);
        let expected = diagnostic_pixel(hits[index], xy, palette);
        assert_eq!(
            (rgba, flags),
            (expected.rgba, expected.status_flags),
            "pixel {xy:?}, hit {:?}",
            hits[index]
        );
    }
}
