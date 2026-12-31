//! Host fixture shading retained for the original reference captures.

use image::Rgb;
use lithium_render::cm_gpu::CmHit;

/// Color a previously validated fixture hit from its material and faces.
pub(super) fn shade(hit: CmHit) -> Rgb<u8> {
    let palette = [
        [0, 0, 0],
        [46, 156, 201],
        [255, 191, 59],
        [245, 105, 95],
        [123, 220, 141],
        [113, 130, 154],
    ];
    let light = 0.48
        + 0.34 * f64::from(hit.normal[1].max(0))
        + 0.14 * f64::from((-hit.normal[0]).max(0))
        + 0.22 * f64::from((-hit.normal[2]).max(0));
    let checker = if hit.material == 5 && (hit.cell[0] / 20 + hit.cell[2] / 20) % 2 == 0 {
        0.86
    } else {
        1.0
    };
    Rgb(palette[hit.material as usize]
        .map(|channel| (f64::from(channel) * light.min(1.0) * checker).round() as u8))
}
