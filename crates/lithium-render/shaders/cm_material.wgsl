// Unlit material resolve. Rust reference: cm_gpu::material_pixel.
// Rust storage twin: cm_gpu::CmHit (48 bytes).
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

// Rust storage twin: cm_gpu::CmSurfacePoint (32 bytes).
struct CmSurfacePoint {
    position_q12: vec3<i32>,
    status: u32,
    normal: vec3<i32>,
    material: u32,
}

// Rust twins: Q12_TICKS_PER_CM, CmStatus and DIAGNOSTIC_* values.
const TICKS: i32 = 4096;
const HIT: u32 = 1u;
const INVALID_RAY: u32 = 5u;
const UNKNOWN: u32 = 255u;
const FACE_SHIFT: u32 = 8u;
const INITIAL: u32 = 1u << 14u;
const MULTI: u32 = 1u << 15u;
const MALFORMED: u32 = 1u << 16u;

@group(0) @binding(0) var<storage, read> hits: array<CmHit>;
@group(0) @binding(1) var<storage, read> points: array<CmSurfacePoint>;
// Rust CmMaterialTable colors, packed low-to-high RGBA in palette_buffer.
@group(0) @binding(2) var<storage, read> colors: array<u32, 256>;
@group(0) @binding(3) var unlit: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(4) var statuses: texture_storage_2d<r32uint, write>;

fn surface_flags(hit: CmHit, point: CmSurfacePoint) -> u32 {
    let zero = vec3<i32>(0);
    let n = point.normal;
    if point.status != HIT || point.material != hit.material || any(n != hit.normal) ||
       point.material == 0u || point.material > 255u || hit.pad != 0u ||
       hit.t_num >= hit.t_den || hit.t_den > 1024u * u32(TICKS) ||
       (all(n == zero) != (hit.t_num == 0u)) ||
       any(n < vec3<i32>(-1)) || any(n > vec3<i32>(1)) ||
       any(hit.cell < zero) || any(hit.cell >= vec3<i32>(1024)) {
        return HIT | MALFORMED;
    }
    let lo = hit.cell * TICKS;
    let hi = lo + vec3<i32>(TICKS);
    let p = point.position_q12;
    if any(p < lo) || any(p > hi) ||
       any((n < zero) & (p != lo)) || any((n > zero) & (p != hi)) {
        return HIT | MALFORMED;
    }
    var faces = 0u;
    for (var axis = 0u; axis < 3u; axis += 1u) {
        if n[axis] != 0 {
            faces |= select(1u, 2u, n[axis] > 0) << (2u * axis);
        }
    }
    let count = countOneBits(faces);
    let face_kind = select(select(0u, MULTI, count > 1u), INITIAL, count == 0u);
    return HIT | (faces << FACE_SHIFT) | face_kind;
}

// Rust twin: diagnostic::WORKGROUP.
@compute @workgroup_size(8, 8)
fn cm_material_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(unlit);
    if any(id.xy >= size) {
        return;
    }
    let i = id.y * size.x + id.x;
    let hit = hits[i];
    var flags = select(UNKNOWN, hit.status, hit.status <= INVALID_RAY);
    var rgba = vec4<f32>(0.0);
    if hit.status == HIT {
        let point = points[i];
        flags = surface_flags(hit, point);
        if (flags & MALFORMED) == 0u {
            rgba = unpack4x8unorm(colors[point.material]);
        }
    }
    textureStore(unlit, vec2<i32>(id.xy), rgba);
    textureStore(statuses, vec2<i32>(id.xy), vec4<u32>(flags, 0u, 0u, 0u));
}
