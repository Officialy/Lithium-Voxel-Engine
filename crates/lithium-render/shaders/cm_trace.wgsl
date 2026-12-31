// Strict bounded integer-ray traversal and material lookup entry points.
// Rust twins: cm_gpu::{CmRay, CmHit}. All sections of cm_snapshot.wgsl and
// the generated cm_scale constants are composed before this source.

struct CmRay {
    cell: vec3<i32>,
    work: u32,
    fraction_q: vec3<u32>,
    pad0: u32,
    displacement: vec3<i32>,
    pad1: u32,
}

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

@group(0) @binding(1) var<storage, read> cm_rays: array<CmRay>;
@group(0) @binding(2) var<storage, read_write> cm_hits: array<CmHit>;

fn cm_result(status: u32, cell: vec3<i32>, probes: u32) -> CmHit {
    return CmHit(status, 0u, 0u, 1u, cell, probes, vec3<i32>(0), 0u);
}

// Rust twin: cm_gpu's bounded quarter-cell segment validation.
fn cm_valid_ray(ray: CmRay, tracing: bool) -> bool {
    if ray.pad0 != 0u || ray.pad1 != 0u || any(ray.fraction_q > vec3<u32>(3u)) {
        return false;
    }
    if !cm_inside(ray.cell) {
        return false;
    }
    let displacement = ray.displacement;
    if any(displacement < vec3<i32>(-1024)) || any(displacement > vec3<i32>(1024)) {
        return false;
    }
    if tracing && all(displacement == vec3<i32>(0)) {
        return false;
    }
    let start_q = ray.cell * 4 + vec3<i32>(ray.fraction_q);
    let end_q = start_q + displacement * 4;
    return all(end_q >= vec3<i32>(0)) && all(end_q <= cm_snapshot_extent() * 4);
}

// Shader-local exact event ratio; not a Rust-visible storage-buffer ABI.
struct CmTime {
    numerator: u32,
    denominator: u32,
}

// Times are measured in the segment's u parameter. Both terms are <=4096:
// all tested planes are within a region-aligned, at most1024cm window.
// Their products are <=2^24, so u32 arithmetic orders them exactly.
fn cm_plane_time(ray: CmRay, axis: u32, plane: i32) -> CmTime {
    let displacement = ray.displacement[axis];
    if displacement == 0 {
        return CmTime(0u, 0u);
    }
    var numerator = 4 * (plane - ray.cell[axis]) - i32(ray.fraction_q[axis]);
    if displacement < 0 {
        numerator = 4 * (ray.cell[axis] - plane) + i32(ray.fraction_q[axis]);
    }
    if numerator < 0 || numerator > 4096 {
        return CmTime(0u, 0u);
    }
    return CmTime(u32(numerator), u32(abs(displacement)) * 4u);
}

fn cm_time_less(a: CmTime, b: CmTime) -> bool {
    return a.numerator * b.denominator < b.numerator * a.denominator;
}

fn cm_time_equal(a: CmTime, b: CmTime) -> bool {
    return a.numerator * b.denominator == b.numerator * a.denominator;
}

fn cm_trace_segment(ray: CmRay) -> CmHit {
    var cell = ray.cell;
    for (var axis = 0u; axis < 3u; axis += 1u) {
        if ray.displacement[axis] < 0 && ray.fraction_q[axis] == 0u {
            cell[axis] -= 1;
        }
    }
    var remaining = ray.work;
    var entry = CmTime(0u, 1u);
    var normals = vec3<i32>(0);
    let displacement = ray.displacement;
    let absolute = abs(displacement);
    let visit_limit = u32(absolute.x + absolute.y + absolute.z) + 4u;
    var visits = 0u;
    loop {
        if visits >= visit_limit {
            return cm_result(CM_INVALID_SNAPSHOT, cell, ray.work - remaining);
        }
        visits += 1u;
        if !cm_inside(cell) {
            // Valid contained segments cannot leave the window before u=1.
            return cm_result(CM_INVALID_SNAPSHOT, cell, ray.work - remaining);
        }
        let block = cm_lookup_block(cell, remaining);
        if block.probes > remaining {
            return cm_result(CM_INVALID_SNAPSHOT, cell, ray.work - remaining);
        }
        remaining -= block.probes;
        let probes = ray.work - remaining;
        if block.status != CM_HIT {
            return cm_result(block.status, cell, probes);
        }
        if block.material != 0u {
            return CmHit(CM_HIT, block.material, entry.numerator, entry.denominator, cell, probes, normals, 0u);
        }
        var exit = CmTime(0u, 0u);
        for (var axis = 0u; axis < 3u; axis += 1u) {
            if ray.displacement[axis] == 0 {
                continue;
            }
            var plane = block.origin[axis];
            if ray.displacement[axis] > 0 {
                plane += block.edge;
            }
            let candidate = cm_plane_time(ray, axis, plane);
            if candidate.denominator == 0u {
                return cm_result(CM_INVALID_SNAPSHOT, cell, probes);
            }
            if exit.denominator == 0u || cm_time_less(candidate, exit) {
                exit = candidate;
            }
        }
        if exit.denominator == 0u || !cm_time_less(entry, exit) {
            return cm_result(CM_INVALID_SNAPSHOT, cell, probes);
        }
        if exit.numerator >= exit.denominator {
            return cm_result(CM_MISS, cell, probes);
        }
        let previous_cell = cell;
        normals = vec3<i32>(0);
        // Reconstruct interval ownership using integer plane events. No
        // floating position, epsilon or cell-sized nudge determines a hit.
        for (var axis = 0u; axis < 3u; axis += 1u) {
            let direction = ray.displacement[axis];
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
                let candidate = cm_plane_time(ray, axis, plane);
                if candidate.denominator == 0u {
                    return cm_result(CM_INVALID_SNAPSHOT, cell, probes);
                }
                if !cm_time_less(exit, candidate) {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            if low != 0 {
                let plane = first + (low - 1) * step;
                let crossed = cm_plane_time(ray, axis, plane);
                if crossed.denominator == 0u {
                    return cm_result(CM_INVALID_SNAPSHOT, cell, probes);
                }
                cell[axis] = plane - select(1, 0, positive);
                if cm_time_equal(crossed, exit) {
                    normals[axis] = -step;
                }
            }
        }
        if all(cell == previous_cell) || all(normals == vec3<i32>(0)) {
            return cm_result(CM_INVALID_SNAPSHOT, cell, probes);
        }
        entry = exit;
    }
    return cm_result(CM_INVALID_SNAPSHOT, cell, ray.work - remaining);
}

@compute @workgroup_size(64)
fn cm_lookup_main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    if index >= arrayLength(&cm_rays) || index >= arrayLength(&cm_hits) {
        return;
    }
    let ray = cm_rays[index];
    if !cm_snapshot_valid() {
        cm_hits[index] = cm_result(CM_INVALID_SNAPSHOT, ray.cell, 0u);
        return;
    }
    if !cm_valid_ray(ray, false) {
        cm_hits[index] = cm_result(CM_INVALID_RAY, ray.cell, 0u);
        return;
    }
    let block = cm_lookup_block(ray.cell, ray.work);
    var result = cm_result(block.status, ray.cell, block.probes);
    result.material = block.material;
    cm_hits[index] = result;
}

@compute @workgroup_size(64)
fn cm_trace_main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    if index >= arrayLength(&cm_rays) || index >= arrayLength(&cm_hits) {
        return;
    }
    let ray = cm_rays[index];
    if !cm_snapshot_valid() {
        cm_hits[index] = cm_result(CM_INVALID_SNAPSHOT, ray.cell, 0u);
        return;
    }
    if !cm_valid_ray(ray, true) {
        cm_hits[index] = cm_result(CM_INVALID_RAY, ray.cell, 0u);
        return;
    }
    cm_hits[index] = cm_trace_segment(ray);
}
