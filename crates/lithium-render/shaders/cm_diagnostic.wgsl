// Deterministic integer diagnostic mapping; standalone source, with no
// world/trace includes. Rust reference: cm_gpu::diagnostic_pixel.

// Rust storage-buffer ABI twin: cm_gpu::CmHit (48 bytes).
struct CmHit {
    status: u32,
    material: u32,
    t_num: u32,
    t_den: u32,
    cell: vec3<i32>,
    probes: u32,
    normal: vec3<i32>,
    pad: u32,
}

// Rust twins: diagnostic_map.rs constants with the DIAGNOSTIC_ prefix.
const CM_DIAG_STATUS_MASK: u32 = 255u;
const CM_DIAG_UNKNOWN: u32 = 255u;
const CM_DIAG_FACE_SHIFT: u32 = 8u;
const CM_DIAG_FACE_MASK: u32 = 63u << CM_DIAG_FACE_SHIFT;
const CM_DIAG_INITIAL: u32 = 1u << 14u;
const CM_DIAG_MULTI: u32 = 1u << 15u;
const CM_DIAG_MALFORMED: u32 = 1u << 16u;

@group(0) @binding(0) var<storage, read> cm_diag_hits: array<CmHit>;
// Host packs DiagnosticPalette RGBA bytes into low-to-high u32 channels.
@group(0) @binding(1) var<storage, read> cm_diag_palette: array<u32, 256>;
@group(0) @binding(2) var cm_diag_color: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(3) var cm_diag_status: texture_storage_2d<r32uint, write>;

// Shader-local value; semantic Rust twin: DiagnosticPixel. Not a buffer ABI.
struct CmDiagnosticPixel {
    rgba: vec4<u32>,
    status_flags: u32,
}

fn cm_diag_checker(pixel: vec2<u32>, shift: u32) -> bool {
    return (((pixel.x >> shift) ^ (pixel.y >> shift)) & 1u) != 0u;
}

// Status discriminants are the Rust CmStatus values. All choices here are
// integer operations; only the final unorm texture store converts to f32.
fn cm_diag_status_color(status: u32, pixel: vec2<u32>) -> vec4<u32> {
    if status == 0u {
        return vec4<u32>(16u, 24u, 32u, 255u);
    }
    var dark = vec3<u32>(48u, 0u, 48u);
    var bright = vec3<u32>(255u, 0u, 255u);
    var odd = cm_diag_checker(pixel, 0u);
    if status == 2u {
        dark = vec3<u32>(64u, 48u, 0u);
        bright = vec3<u32>(255u, 192u, 0u);
        odd = cm_diag_checker(pixel, 3u);
    } else if status == 3u {
        dark = vec3<u32>(64u, 24u, 0u);
        bright = vec3<u32>(255u, 96u, 0u);
        odd = ((pixel.x >> 2u) & 1u) != 0u;
    } else if status == 4u {
        dark = vec3<u32>(64u, 0u, 12u);
        bright = vec3<u32>(255u, 0u, 48u);
        odd = cm_diag_checker(pixel, 2u);
    } else if status == 5u {
        dark = vec3<u32>(8u, 24u, 64u);
        bright = vec3<u32>(32u, 96u, 255u);
        odd = cm_diag_checker(pixel, 1u);
    }
    return vec4<u32>(select(dark, bright, odd), 255u);
}

fn cm_diag_pixel(hit: CmHit, pixel: vec2<u32>) -> CmDiagnosticPixel {
    if hit.status != 1u {
        let status = select(CM_DIAG_UNKNOWN, hit.status, hit.status <= 5u);
        return CmDiagnosticPixel(cm_diag_status_color(status, pixel), status);
    }
    var flags = hit.status;
    var invalid_normal = false;
    for (var axis = 0u; axis < 3u; axis += 1u) {
        let normal = hit.normal[axis];
        if normal == -1 {
            flags |= 1u << (CM_DIAG_FACE_SHIFT + 2u * axis);
        } else if normal == 1 {
            flags |= 1u << (CM_DIAG_FACE_SHIFT + 2u * axis + 1u);
        } else if normal != 0 {
            invalid_normal = true;
        }
    }
    let faces = countOneBits(flags & CM_DIAG_FACE_MASK);
    if faces == 0u {
        flags |= CM_DIAG_INITIAL;
    } else if faces > 1u {
        flags |= CM_DIAG_MULTI;
    }
    if hit.material > 255u || invalid_normal || hit.pad != 0u || hit.t_den == 0u || hit.t_num >= hit.t_den || (faces == 0u && hit.t_num != 0u) {
        return CmDiagnosticPixel(cm_diag_status_color(CM_DIAG_UNKNOWN, pixel), flags | CM_DIAG_MALFORMED);
    }
    var factor = 176u;
    if faces == 0u {
        factor = select(128u, 192u, cm_diag_checker(pixel, 1u));
    } else if faces > 1u {
        factor = select(96u, 256u, cm_diag_checker(pixel, 0u));
    } else if hit.normal.x != 0 {
        factor = select(160u, 208u, hit.normal.x < 0);
    } else if hit.normal.y != 0 {
        factor = select(256u, 128u, hit.normal.y < 0);
    } else if hit.normal.z < 0 {
        factor = 224u;
    }
    let packed = cm_diag_palette[hit.material];
    let rgb = vec3<u32>(packed & 255u, (packed >> 8u) & 255u, (packed >> 16u) & 255u);
    let shaded = (rgb * factor + vec3<u32>(128u)) >> vec3<u32>(8u);
    return CmDiagnosticPixel(vec4<u32>(shaded, packed >> 24u), flags);
}

// Rust twin: diagnostic::WORKGROUP (8x8, no workgroup memory).
@compute @workgroup_size(8, 8, 1)
fn cm_diagnostic_main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let pixel = invocation.xy;
    let size = textureDimensions(cm_diag_color);
    if any(pixel >= size) || any(pixel >= textureDimensions(cm_diag_status)) {
        return;
    }
    // Host admission proves size.x*size.y fits u32 and the bound hit array.
    let index = pixel.x + pixel.y * size.x;
    var result = CmDiagnosticPixel(cm_diag_status_color(CM_DIAG_UNKNOWN, pixel), CM_DIAG_UNKNOWN | CM_DIAG_MALFORMED);
    if index < arrayLength(&cm_diag_hits) {
        result = cm_diag_pixel(cm_diag_hits[index], pixel);
    }
    textureStore(cm_diag_color, vec2<i32>(pixel), vec4<f32>(result.rgba) / 255.0);
    textureStore(cm_diag_status, vec2<i32>(pixel), vec4<u32>(result.status_flags, 0u, 0u, 0u));
}
