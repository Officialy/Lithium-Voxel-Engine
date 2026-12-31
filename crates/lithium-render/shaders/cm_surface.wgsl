// Window-local point reconstruction from a matched Q12 trace.
// Rust twins in cm_gpu. Compose with one cm_surface_travel implementation
// and one cm_rays implementation at binding 0.
const CM_SURFACE_TICKS: u32 = 4096u; // Q12_TICKS_PER_CM
// Window extent per axis in centimetres. V1 keeps 1,024. Only
// cm_gpu::WideSurfacePass overrides 12,288, with native Int64 travel.
override CM_SURFACE_EXTENT: u32 = 1024u;
override CM_SURFACE_MAX: u32 = CM_SURFACE_EXTENT * CM_SURFACE_TICKS;
const CM_SURFACE_HIT: u32 = 1u; // CmStatus::Hit

// Rust storage twin: cm_gpu::CmRayQ12 (48 bytes).
struct CmRayQ12 {
    cell: vec3<i32>,
    work: u32,
    fraction_q12: vec3<u32>,
    pad0: u32,
    displacement_q12: vec3<i32>,
    pad1: u32,
}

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

@group(0) @binding(1) var<storage, read> hits: array<CmHit>;
@group(0) @binding(2) var<storage, read_write> points: array<CmSurfacePoint>;

fn cm_surface_point(ray: CmRayQ12, hit: CmHit) -> CmSurfacePoint {
    let zero = vec3<i32>(0);
    if hit.status != CM_SURFACE_HIT {
        return CmSurfacePoint(zero, hit.status, zero, 0u);
    }
    // Validate before abs, signed products or division. The tracer already
    // checked containment against the actual window of this submission.
    let malformed = CmSurfacePoint(zero, 0xffffffffu, zero, 0u);
    let d = ray.displacement_q12;
    let limit = vec3<i32>(i32(CM_SURFACE_MAX));
    if hit.t_den == 0u || hit.t_den > CM_SURFACE_MAX || hit.t_num >= hit.t_den ||
       hit.material == 0u || hit.material > 255u || hit.pad != 0u ||
       any(hit.normal < vec3<i32>(-1)) || any(hit.normal > vec3<i32>(1)) ||
       (all(hit.normal == zero) != (hit.t_num == 0u)) ||
       ray.pad0 != 0u || ray.pad1 != 0u || all(d == zero) ||
       any(ray.cell < zero) || any(ray.cell >= vec3<i32>(i32(CM_SURFACE_EXTENT))) ||
       any(ray.fraction_q12 >= vec3<u32>(CM_SURFACE_TICKS)) ||
       any(d < -limit) || any(d > limit) {
        return malformed;
    }
    let start = ray.cell * i32(CM_SURFACE_TICKS) + vec3<i32>(ray.fraction_q12);
    if any(start + d < zero) || any(start + d > limit) {
        return malformed;
    }
    let position = start + cm_surface_travel(d, hit.t_num, hit.t_den);
    return CmSurfacePoint(position, hit.status, hit.normal, hit.material);
}

@compute @workgroup_size(64)
fn cm_surface_main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let i = invocation.x;
    if i < arrayLength(&points) && i < cm_ray_count() && i < arrayLength(&hits) {
        points[i] = cm_surface_point(cm_ray_at(i), hits[i]);
    }
}
