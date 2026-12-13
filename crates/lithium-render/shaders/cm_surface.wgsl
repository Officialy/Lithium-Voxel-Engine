// Window-local point reconstruction from a matched Q12 trace.
// Rust twins in cm_gpu. This standalone module has no legacy camera inputs.
const CM_SURFACE_TICKS: u32 = 4096u; // Q12_TICKS_PER_CM
const CM_SURFACE_MAX: u32 = 1024u * CM_SURFACE_TICKS;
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

@group(0) @binding(0) var<storage, read> rays: array<CmRayQ12>;
@group(0) @binding(1) var<storage, read> hits: array<CmHit>;
@group(0) @binding(2) var<storage, read_write> points: array<CmSurfacePoint>;

// Round |d| * n / den without a 44-bit intermediate. After each base-512
// digit, prefix * n == quotient * den + remainder, with remainder < den.
// The next dividend is at most (512 + 511) * (2^22 - 1) < 2^32.
// The partial quotient may exceed 511, so its carry must be added.
fn cm_surface_travel(d: vec3<i32>, n: u32, den: u32) -> vec3<i32> {
    let magnitude = vec3<u32>(abs(d));
    var quotient = vec3<u32>(0);
    var remainder = vec3<u32>(0);
    for (var shift = 18; shift >= 0; shift -= 9) {
        let digit = (magnitude >> vec3<u32>(u32(shift))) & vec3<u32>(511u);
        let dividend = remainder * 512u + digit * n;
        let carry = dividend / vec3<u32>(den);
        quotient = quotient * 512u + carry;
        remainder = dividend - carry * den;
    }
    let round_up = remainder * 2u >= vec3<u32>(den);
    let travel = vec3<i32>(quotient) + select(vec3<i32>(0), vec3<i32>(1), round_up);
    return select(travel, -travel, d < vec3<i32>(0));
}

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
       any(ray.cell < zero) || any(ray.cell >= vec3<i32>(1024)) ||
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
    if i < arrayLength(&points) {
        points[i] = cm_surface_point(rays[i], hits[i]);
    }
}
