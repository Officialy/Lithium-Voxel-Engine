// Only the material fragment entries require the R32Uint status texture.
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var statuses: texture_2d<u32>;
// Indexed presentation replaces the color image with CmMaterialTable RGBA bytes.
@group(0) @binding(2) var<storage, read> colors: array<u32, 256>;

// Rust twin: DIAGNOSTIC_MALFORMED.
const MALFORMED: u32 = 1u << 16u;

// Shader-only vertex/fragment interface. No Rust buffer twin.
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    // Fullscreen triangle as in composite.wgsl. Row zero is at the top.
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return VsOut(vec4<f32>(p, 0.0, 1.0), vec2<f32>(p.x, -p.y) * 0.5 + 0.5);
}

fn nearest_pixel(uv: vec2<f32>, size: vec2<u32>) -> vec2<u32> {
    return min(vec2<u32>(uv * vec2<f32>(size)), size - vec2<u32>(1u));
}

fn valid_hit(flags: u32) -> bool {
    return (flags & (255u | MALFORMED)) == 1u;
}

// Match cm_gpu::diagnostic_pixel at the source resolution. Each checker
// alternates when the selected bit differs between the two coordinates.
fn overlay(pixel: vec2<u32>, flags: u32) -> vec4<f32> {
    // Rust twins: DIAGNOSTIC_STATUS_MASK, DIAGNOSTIC_MALFORMED and CmStatus.
    let status = flags & 255u;
    let checker = pixel.x ^ pixel.y;
    var rgb: vec3<f32>;
    if (flags & MALFORMED) != 0u || status > 5u {
        rgb = select(vec3<f32>(48, 0, 48), vec3<f32>(255, 0, 255), (checker & 1u) != 0u);
    } else if status == 0u {
        rgb = vec3<f32>(16, 24, 32);
    } else if status == 2u {
        rgb = select(vec3<f32>(64, 48, 0), vec3<f32>(255, 192, 0), (checker & 8u) != 0u);
    } else if status == 3u {
        rgb = select(vec3<f32>(64, 24, 0), vec3<f32>(255, 96, 0), (pixel.x & 4u) != 0u);
    } else if status == 4u {
        rgb = select(vec3<f32>(64, 0, 12), vec3<f32>(255, 0, 48), (checker & 4u) != 0u);
    } else {
        rgb = select(vec3<f32>(8, 24, 64), vec3<f32>(32, 96, 255), (checker & 2u) != 0u);
    }
    return vec4<f32>(rgb / 255.0, 1.0);
}

fn material_color(pixel: vec2<u32>, flags: u32) -> vec4<f32> {
    if valid_hit(flags) {
        return textureLoad(image, pixel, 0);
    }
    return overlay(pixel, flags);
}

// sRGB attachments apply the forward transfer on store. Float surfaces
// take linear values directly. Neither transfer applies to alpha.
fn linear_color(c: vec4<f32>) -> vec4<f32> {
    let lo = c.rgb / 12.92;
    let hi = pow((c.rgb + 0.055) / 1.055, vec3<f32>(2.4));
    return vec4<f32>(select(hi, lo, c.rgb <= vec3<f32>(0.04045)), c.a);
}

// Pipeline constants from cm_viewer::present::face_gains in outward
// face order. A neutral default lets standalone translation use this module.
override CM_NEG_X: f32 = 1.0;
override CM_POS_X: f32 = 1.0;
override CM_NEG_Y: f32 = 1.0;
override CM_POS_Y: f32 = 1.0;
override CM_NEG_Z: f32 = 1.0;
override CM_POS_Z: f32 = 1.0;

fn face_gain(flags: u32) -> f32 {
    // CmStatus::Hit, DIAGNOSTIC_STATUS_MASK and DIAGNOSTIC_FACE_SHIFT.
    // Keep all upper bits in the switch. Initial, tied and malformed
    // records cannot match any one signed face, even with a hit status.
    if (flags & 255u) != 1u {
        return 1.0;
    }
    switch (flags >> 8u) {
        case 1u:  { return CM_NEG_X; }
        case 2u:  { return CM_POS_X; }
        case 4u:  { return CM_NEG_Y; }
        case 8u:  { return CM_POS_Y; }
        case 16u: { return CM_NEG_Z; }
        case 32u: { return CM_POS_Z; }
        default:  { return 1.0; }
    }
}

fn shade(source: vec4<f32>, gain: f32, linear_target: bool) -> vec4<f32> {
    // Bypass both transfer functions on untouched display bytes.
    if !linear_target && gain == 1.0 {
        return source;
    }
    let rgb = linear_color(source).rgb * gain;
    if linear_target {
        return vec4<f32>(rgb, source.a);
    }
    let lo = rgb * 12.92;
    let hi = 1.055 * pow(rgb, vec3<f32>(1.0 / 2.4)) - 0.055;
    return vec4<f32>(select(hi, lo, rgb <= vec3<f32>(0.0031308)), source.a);
}

fn shaded_color(uv: vec2<f32>, linear_target: bool) -> vec4<f32> {
    let pixel = nearest_pixel(uv, textureDimensions(image));
    let flags = textureLoad(statuses, pixel, 0).x;
    return shade(material_color(pixel, flags), face_gain(flags), linear_target);
}

fn indexed_color(uv: vec2<f32>, linear_target: bool) -> vec4<f32> {
    let pixel = nearest_pixel(uv, textureDimensions(statuses));
    let word = textureLoad(statuses, pixel, 0).x;
    // cm_material.wgsl puts the material ID above all 17 status and face
    // bits. Only the flags may participate in the single-face switch.
    var flags = word & 0x1ffffu;
    if valid_hit(flags) {
        let id = word >> 17u;
        if id > 0u && id <= 255u {
            return shade(unpack4x8unorm(colors[id]), face_gain(flags), linear_target);
        }
        flags |= MALFORMED;
    }
    return shade(overlay(pixel, flags), 1.0, linear_target);
}

@fragment
fn fs_indexed_display(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return indexed_color(uv, false);
}

@fragment
fn fs_indexed_linear(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return indexed_color(uv, true);
}

@fragment
fn fs_shaded_display(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return shaded_color(uv, false);
}

@fragment
fn fs_shaded_linear(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return shaded_color(uv, true);
}

@fragment
fn fs_display(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return textureLoad(image, nearest_pixel(uv, textureDimensions(image)), 0);
}

@fragment
fn fs_linear(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return linear_color(textureLoad(image, nearest_pixel(uv, textureDimensions(image)), 0));
}

@fragment
fn fs_material_display(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let pixel = nearest_pixel(uv, textureDimensions(image));
    return material_color(pixel, textureLoad(statuses, pixel, 0).x);
}

@fragment
fn fs_material_linear(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let pixel = nearest_pixel(uv, textureDimensions(image));
    return linear_color(material_color(pixel, textureLoad(statuses, pixel, 0).x));
}
