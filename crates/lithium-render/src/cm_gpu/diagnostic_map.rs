//! Integer reference mapping for `cm_diagnostic.wgsl`.

use super::super::{CmHit, CmStatus};
use glam::UVec2;

/// Explicit RGBA8 material colors, indexed by the complete u8 material ID.
/// Alpha is preserved for valid hits; diagnostic status colors are opaque.
pub type DiagnosticPalette = [[u8; 4]; 256];

/// Low eight bits contain the status class, matching `CM_DIAG_STATUS_MASK`.
pub const DIAGNOSTIC_STATUS_MASK: u32 = 255;
/// Unknown raw statuses map to this class; the hit buffer retains the raw word.
/// WGSL twin: `CM_DIAG_UNKNOWN`.
pub const DIAGNOSTIC_UNKNOWN_STATUS: u32 = 255;
/// Bit position of the six face bits, ordered -X, +X, -Y, +Y, -Z, +Z.
/// WGSL twin: `CM_DIAG_FACE_SHIFT`.
pub const DIAGNOSTIC_FACE_SHIFT: u32 = 8;
/// All six entry-face flags. WGSL twin: `CM_DIAG_FACE_MASK`.
pub const DIAGNOSTIC_FACE_MASK: u32 = 63 << DIAGNOSTIC_FACE_SHIFT;
/// A hit has no entry faces, as for an initial occupied interval.
/// WGSL twin: `CM_DIAG_INITIAL`.
pub const DIAGNOSTIC_INITIAL: u32 = 1 << 14;
/// A hit has two or three entry faces; no unit normal is invented.
/// WGSL twin: `CM_DIAG_MULTI`.
pub const DIAGNOSTIC_MULTI: u32 = 1 << 15;
/// A hit has an invalid material, normal, padding or rational parameter.
/// WGSL twin: `CM_DIAG_MALFORMED`.
pub const DIAGNOSTIC_MALFORMED: u32 = 1 << 16;

/// Host reference output. This is a value, not a storage-buffer ABI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiagnosticPixel {
    /// Bytes written to the `Rgba8Unorm` diagnostic color texture.
    pub rgba: [u8; 4],
    /// Word written to the `R32Uint` status/entry-face texture.
    pub status_flags: u32,
}

fn checker(pixel: UVec2, shift: u32) -> bool {
    (((pixel.x >> shift) ^ (pixel.y >> shift)) & 1) != 0
}

fn status_color(status: u32, pixel: UVec2) -> [u8; 4] {
    let (dark, bright, odd) = match status {
        0 => return [16, 24, 32, 255],
        2 => ([64, 48, 0], [255, 192, 0], checker(pixel, 3)),
        3 => ([64, 24, 0], [255, 96, 0], (pixel.x >> 2) & 1 != 0),
        4 => ([64, 0, 12], [255, 0, 48], checker(pixel, 2)),
        5 => ([8, 24, 64], [32, 96, 255], checker(pixel, 1)),
        _ => ([48, 0, 48], [255, 0, 255], checker(pixel, 0)),
    };
    let rgb = if odd { bright } else { dark };
    [rgb[0], rgb[1], rgb[2], 255]
}

/// Map one hit without changing geometry or its exact rational parameter.
///
/// The status word keeps known classes 0..=5, or 255 for an unknown status.
/// Valid hit face flags retain every signed axis. A single face uses an
/// integer RGB factor out of 256: -X 208, +X 160, -Y 128, +Y 256, -Z 224,
/// +Z 176. No-face hits use a 2x2 checker with factors 128/192; multiple
/// faces use a 1x1 checker with factors 96/256. RGB rounds with
/// `(channel * factor + 128) >> 8`; alpha is unchanged.
///
/// Miss is dark blue-grey. Pending is a yellow 8x8 checker; budget is
/// orange in four-pixel vertical bands; invalid snapshot is a red 4x4
/// checker; invalid ray is a blue 2x2 checker. Unknown statuses and
/// malformed hits are magenta in a 1x1 checker. Non-hit colors are opaque.
/// Malformed hits retain their status/face classification and add the
/// malformed flag, rather than indexing outside the supplied palette.
/// This covers material IDs above 255, normals outside -1/0/+1, nonzero
/// padding, a rational parameter outside [0, 1), and a no-face hit whose
/// parameter is not zero. Material zero remains a valid lookup result.
pub fn diagnostic_pixel(hit: CmHit, pixel: UVec2, palette: &DiagnosticPalette) -> DiagnosticPixel {
    if hit.kind() != Some(CmStatus::Hit) {
        let status = if hit.kind().is_some() {
            hit.status
        } else {
            DIAGNOSTIC_UNKNOWN_STATUS
        };
        return DiagnosticPixel {
            rgba: status_color(status, pixel),
            status_flags: status,
        };
    }
    let mut flags = hit.status;
    let mut invalid_normal = false;
    for (axis, normal) in hit.normal.into_iter().enumerate() {
        match normal {
            -1 => flags |= 1 << (DIAGNOSTIC_FACE_SHIFT + 2 * axis as u32),
            1 => flags |= 1 << (DIAGNOSTIC_FACE_SHIFT + 2 * axis as u32 + 1),
            0 => {}
            _ => invalid_normal = true,
        }
    }
    let faces = (flags & DIAGNOSTIC_FACE_MASK).count_ones();
    if faces == 0 {
        flags |= DIAGNOSTIC_INITIAL;
    } else if faces > 1 {
        flags |= DIAGNOSTIC_MULTI;
    }
    if hit.material > 255
        || invalid_normal
        || hit.pad != 0
        || hit.t_den == 0
        || hit.t_num >= hit.t_den
        || (faces == 0 && hit.t_num != 0)
    {
        return DiagnosticPixel {
            rgba: status_color(DIAGNOSTIC_UNKNOWN_STATUS, pixel),
            status_flags: flags | DIAGNOSTIC_MALFORMED,
        };
    }
    let factor = if faces == 0 {
        if checker(pixel, 1) { 192 } else { 128 }
    } else if faces > 1 {
        if checker(pixel, 0) { 256 } else { 96 }
    } else if hit.normal[0] != 0 {
        if hit.normal[0] < 0 { 208 } else { 160 }
    } else if hit.normal[1] != 0 {
        if hit.normal[1] < 0 { 128 } else { 256 }
    } else if hit.normal[2] < 0 {
        224
    } else {
        176
    };
    let mut rgba = palette[hit.material as usize];
    for channel in &mut rgba[..3] {
        *channel = ((u32::from(*channel) * factor + 128) >> 8) as u8;
    }
    DiagnosticPixel {
        rgba,
        status_flags: flags,
    }
}
