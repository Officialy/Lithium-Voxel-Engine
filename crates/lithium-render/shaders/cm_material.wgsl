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
// Window extent in cm per axis. The default is the V1 window. Only the
// native wide pass overrides it, with 12,288; twin of material_pixel's bound.
override CM_MATERIAL_EXTENT: u32 = 1024u;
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
       hit.t_num >= hit.t_den || hit.t_den > CM_MATERIAL_EXTENT * u32(TICKS) ||
       (all(n == zero) != (hit.t_num == 0u)) ||
       any(n < vec3<i32>(-1)) || any(n > vec3<i32>(1)) ||
       any(hit.cell < zero) || any(hit.cell >= vec3<i32>(i32(CM_MATERIAL_EXTENT))) {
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

fn material_flags(hit: CmHit, index: u32) -> u32 {
    if hit.status == HIT {
        return surface_flags(hit, points[index]);
    }
    return select(UNKNOWN, hit.status, hit.status <= INVALID_RAY);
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
    let flags = material_flags(hit, i);
    var rgba = vec4<f32>(0.0);
    if hit.status == HIT && (flags & MALFORMED) == 0u {
        rgba = unpack4x8unorm(colors[hit.material]);
    }
    textureStore(unlit, vec2<i32>(id.xy), rgba);
    textureStore(statuses, vec2<i32>(id.xy), vec4<u32>(flags, 0u, 0u, 0u));
}

// Rust twins: diagnostic::WORKGROUP and MATERIAL_ID_SHIFT. The checked
// material ID shares the status word only for indexed presentation.
@compute @workgroup_size(8, 8)
fn cm_indexed_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(statuses);
    if any(id.xy >= size) {
        return;
    }
    let i = id.y * size.x + id.x;
    let hit = hits[i];
    let flags = material_flags(hit, i);
    let valid = hit.status == HIT && (flags & MALFORMED) == 0u;
    let word = flags | select(0u, hit.material << 17u, valid);
    textureStore(statuses, vec2<i32>(id.xy), vec4<u32>(word, 0u, 0u, 0u));
}
