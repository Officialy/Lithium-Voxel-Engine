// Exact bounded Q12 segment traversal. This source is composed separately
// from cm_trace.wgsl, after cm_scale constants and cm_snapshot.wgsl.
// Rust twins: cm_gpu::{CmRayQ12, CmHit, Q12_TICKS_PER_CM}.
const CM_Q12_TICKS: u32 = 4096u;
const CM_Q12_MAX_TICKS: u32 = 1024u * CM_Q12_TICKS;

// Rust storage-buffer ABI twin: cm_gpu::CmRayQ12 (48 bytes).
struct CmRayQ12 {
    cell: vec3<i32>,
    work: u32,
    fraction_q12: vec3<u32>,
    pad0: u32,
    displacement_q12: vec3<i32>,
    pad1: u32,
}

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

@group(0) @binding(1) var<storage, read> cm_q12_rays: array<CmRayQ12>;
@group(0) @binding(2) var<storage, read_write> cm_q12_hits: array<CmHit>;

fn cm_q12_result(status: u32, cell: vec3<i32>, probes: u32) -> CmHit {
    return CmHit(status, 0u, 0u, 1u, cell, probes, vec3<i32>(0), 0u);
}

// Call after cm_snapshot_valid. Validate before signed multiplication or
// abs: malformed i32::MIN must never reach the magnitude calculation.
fn cm_q12_valid_ray(ray: CmRayQ12) -> bool {
    if ray.pad0 != 0u || ray.pad1 != 0u || any(ray.fraction_q12 >= vec3<u32>(CM_Q12_TICKS)) {
        return false;
    }
    if !cm_inside(ray.cell) {
        return false;
    }
    let displacement = ray.displacement_q12;
    let maximum = i32(CM_Q12_MAX_TICKS);
    if any(displacement < vec3<i32>(-maximum)) || any(displacement > vec3<i32>(maximum)) {
        return false;
    }
    if all(displacement == vec3<i32>(0)) {
        return false;
    }
    // Start is in [0,2^22), and the sum is in [-2^22,2^23), within i32.
    // The excluded endpoint may lie exactly on the window boundary.
    let start = ray.cell * i32(CM_Q12_TICKS) + vec3<i32>(ray.fraction_q12);
    let end = start + displacement;
    return all(end >= vec3<i32>(0)) && all(end <= cm_snapshot_extent() * i32(CM_Q12_TICKS));
}

// Full u32*u32 -> (low32, high32), with no native 64-bit requirement.
// Each 16-bit product fits u32; both middle sums are at most 0xffff0000.
// The final high word is at most 0xfffffffe. Only the left shift discards
// bits: these are already included in high, as required for the low word.
fn cm_q12_product(a: u32, b: u32) -> vec2<u32> {
    let a0 = a & 65535u;
    let a1 = a >> 16u;
    let b0 = b & 65535u;
    let b1 = b >> 16u;
    let w0 = a0 * b0;
    let first = a1 * b0 + (w0 >> 16u);
    let carry = first >> 16u;
    let second = (first & 65535u) + a0 * b1;
    let high = a1 * b1 + carry + (second >> 16u);
    let low = (second << 16u) | (w0 & 65535u);
    return vec2<u32>(low, high);
}

// Shader-local exact event ratio; not a Rust-visible storage-buffer ABI.
struct CmQ12Time {
    numerator: u32,
    denominator: u32,
}

// Both terms are <=2^22: planes stay inside the <=1024 cm window and
// displacement magnitudes were validated. Cross products are <=2^44.
// A zero denominator is an invalid event, including a parallel axis.
fn cm_q12_plane_time(ray: CmRayQ12, axis: u32, plane: i32) -> CmQ12Time {
    let displacement = ray.displacement_q12[axis];
    if displacement == 0 {
        return CmQ12Time(0u, 0u);
    }
    var numerator = i32(CM_Q12_TICKS) * (plane - ray.cell[axis]) - i32(ray.fraction_q12[axis]);
    if displacement < 0 {
        numerator = i32(CM_Q12_TICKS) * (ray.cell[axis] - plane) + i32(ray.fraction_q12[axis]);
    }
    if numerator < 0 || numerator > i32(CM_Q12_MAX_TICKS) {
        return CmQ12Time(0u, 0u);
    }
    return CmQ12Time(u32(numerator), u32(abs(displacement)));
}

fn cm_q12_time_less(a: CmQ12Time, b: CmQ12Time) -> bool {
    let left = cm_q12_product(a.numerator, b.denominator);
    let right = cm_q12_product(b.numerator, a.denominator);
    return left.y < right.y || (left.y == right.y && left.x < right.x);
}

fn cm_q12_time_equal(a: CmQ12Time, b: CmQ12Time) -> bool {
    return all(cm_q12_product(a.numerator, b.denominator) == cm_q12_product(b.numerator, a.denominator));
}

fn cm_q12_trace_segment(ray: CmRayQ12) -> CmHit {
    var cell = ray.cell;
    for (var axis = 0u; axis < 3u; axis += 1u) {
        if ray.displacement_q12[axis] < 0 && ray.fraction_q12[axis] == 0u {
            cell[axis] -= 1;
        }
    }
    var remaining = ray.work;
    var entry = CmQ12Time(0u, 1u);
    var normals = vec3<i32>(0);
    let displacement = ray.displacement_q12;
    // Count crossed centimetre intervals, not ticks. Zero components add
    // zero; ceil permits one-tick travel to cross a cell boundary. Each
    // component contributes at most 1,024, so the guard is at most 3,076.
    let cells = (vec3<u32>(abs(displacement)) + vec3<u32>(CM_Q12_TICKS - 1u)) / CM_Q12_TICKS;
    let visit_limit = cells.x + cells.y + cells.z + 4u;
    var visits = 0u;
    loop {
        if visits >= visit_limit {
            return cm_q12_result(CM_INVALID_SNAPSHOT, cell, ray.work - remaining);
        }
        visits += 1u;
        if !cm_inside(cell) {
            // A valid contained segment cannot leave before u=1.
            return cm_q12_result(CM_INVALID_SNAPSHOT, cell, ray.work - remaining);
        }
        let block = cm_lookup_block(cell, remaining);
        if block.probes > remaining {
            return cm_q12_result(CM_INVALID_SNAPSHOT, cell, ray.work - remaining);
        }
        remaining -= block.probes;
        let probes = ray.work - remaining;
        if block.status != CM_HIT {
            return cm_q12_result(block.status, cell, probes);
        }
        if block.material != 0u {
            return CmHit(CM_HIT, block.material, entry.numerator, entry.denominator, cell, probes, normals, 0u);
        }
        var exit = CmQ12Time(0u, 0u);
        for (var axis = 0u; axis < 3u; axis += 1u) {
            if displacement[axis] == 0 {
                continue;
            }
            var plane = block.origin[axis];
            if displacement[axis] > 0 {
                plane += block.edge;
            }
            let candidate = cm_q12_plane_time(ray, axis, plane);
            if candidate.denominator == 0u {
                return cm_q12_result(CM_INVALID_SNAPSHOT, cell, probes);
            }
            if exit.denominator == 0u || cm_q12_time_less(candidate, exit) {
                exit = candidate;
            }
        }
        if exit.denominator == 0u || !cm_q12_time_less(entry, exit) {
            return cm_q12_result(CM_INVALID_SNAPSHOT, cell, probes);
        }
        if exit.numerator >= exit.denominator {
            return cm_q12_result(CM_MISS, cell, probes);
        }
        let previous_cell = cell;
        normals = vec3<i32>(0);
        // Reconstruct all-axis interval ownership by exact plane events,
        // including ties at internal cell planes of a skipped air block.
        for (var axis = 0u; axis < 3u; axis += 1u) {
            let direction = displacement[axis];
            if direction == 0 {
                continue;
            }
            let positive = direction > 0;
            let step = select(-1, 1, positive);
            let first = cell[axis] + select(0, 1, positive);
            var low = 0;
            var high = cell[axis] - block.origin[axis] + 1;
            if positive {
                high = block.origin[axis] + block.edge - cell[axis];
            }
            loop {
                if low >= high {
                    break;
                }
                let middle = (low + high + 1) / 2;
                let plane = first + (middle - 1) * step;
                let candidate = cm_q12_plane_time(ray, axis, plane);
                if candidate.denominator == 0u {
                    return cm_q12_result(CM_INVALID_SNAPSHOT, cell, probes);
                }
                if !cm_q12_time_less(exit, candidate) {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            if low != 0 {
                let plane = first + (low - 1) * step;
                let crossed = cm_q12_plane_time(ray, axis, plane);
                if crossed.denominator == 0u {
                    return cm_q12_result(CM_INVALID_SNAPSHOT, cell, probes);
                }
                cell[axis] = plane - select(1, 0, positive);
                if cm_q12_time_equal(crossed, exit) {
                    normals[axis] = -step;
                }
            }
        }
        if all(cell == previous_cell) || all(normals == vec3<i32>(0)) {
            return cm_q12_result(CM_INVALID_SNAPSHOT, cell, probes);
        }
        entry = exit;
    }
    return cm_q12_result(CM_INVALID_SNAPSHOT, cell, ray.work - remaining);
}

@compute @workgroup_size(64)
fn cm_trace_q12_main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    if index >= arrayLength(&cm_q12_rays) || index >= arrayLength(&cm_q12_hits) {
        return;
    }
    let ray = cm_q12_rays[index];
    if !cm_snapshot_valid() {
        cm_q12_hits[index] = cm_q12_result(CM_INVALID_SNAPSHOT, ray.cell, 0u);
        return;
    }
    if !cm_q12_valid_ray(ray) {
        cm_q12_hits[index] = cm_q12_result(CM_INVALID_RAY, ray.cell, 0u);
        return;
    }
    cm_q12_hits[index] = cm_q12_trace_segment(ray);
}
