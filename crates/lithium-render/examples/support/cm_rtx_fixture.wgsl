enable wgpu_ray_query;

// Rust twin fixture::RtAabb (24 bytes). Scalar arrays intentionally match the
// packed six-float Vulkan AABB input; vec3 fields would have different padding.
struct RtAabb { minimum: array<f32, 3>, maximum: array<f32, 3> }
// Rust twin fixture::RtRay (32 bytes).
struct RtRay { origin_tmin: vec4<f32>, direction_tmax: vec4<f32> }
// Rust twin fixture::RtResult (16 bytes): kind 0 miss, 1 hit, 2 budget.
struct RtResult { kind: u32, primitive: u32, distance: f32, candidates: u32 }

@group(0) @binding(0) var scene: acceleration_structure;
@group(0) @binding(1) var<storage, read> boxes: array<RtAabb>;
@group(0) @binding(2) var<storage, read> rays: array<RtRay>;
@group(0) @binding(3) var<storage, read_write> results: array<RtResult>;

fn intersect(ray: RtRay, bounds: RtAabb, closest: f32) -> f32 {
    var enter = ray.origin_tmin.w;
    var exit = closest;
    for (var axis = 0u; axis < 3u; axis += 1u) {
        let origin = ray.origin_tmin[axis];
        let direction = ray.direction_tmax[axis];
        if direction == 0.0 {
            if origin < bounds.minimum[axis] || origin > bounds.maximum[axis] { return -1.0; }
        } else {
            let a = (bounds.minimum[axis] - origin) / direction;
            let b = (bounds.maximum[axis] - origin) / direction;
            enter = max(enter, min(a, b));
            exit = min(exit, max(a, b));
            if enter > exit { return -1.0; }
        }
    }
    if enter >= closest { return -1.0; }
    return enter;
}

@compute @workgroup_size(8)
fn check(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let i = invocation.x;
    if i >= arrayLength(&rays) || i >= arrayLength(&results) { return; }
    let ray = rays[i];
    var query: ray_query;
    rayQueryInitialize(&query, scene,
        RayDesc(RAY_FLAG_NONE, 255u, ray.origin_tmin.w, ray.direction_tmax.w,
            ray.origin_tmin.xyz, ray.direction_tmax.xyz));
    var candidates = 0u;
    var closest = ray.direction_tmax.w;
    var complete = false;
    for (var step = 0u; step < 64u; step += 1u) {
        if !rayQueryProceed(&query) { complete = true; break; }
        candidates += 1u;
        let candidate = rayQueryGetCandidateIntersection(&query);
        if candidate.kind == RAY_QUERY_INTERSECTION_AABB && candidate.primitive_index < arrayLength(&boxes) {
            let distance = intersect(ray, boxes[candidate.primitive_index], closest);
            if distance >= 0.0 {
                rayQueryGenerateIntersection(&query, distance);
                closest = distance;
            }
        }
    }
    if !complete {
        rayQueryTerminate(&query);
        results[i] = RtResult(2u, 0xffffffffu, 0.0, candidates);
        return;
    }
    let committed = rayQueryGetCommittedIntersection(&query);
    if committed.kind == RAY_QUERY_INTERSECTION_GENERATED {
        results[i] = RtResult(1u, committed.primitive_index, committed.t, candidates);
    } else {
        results[i] = RtResult(0u, 0xffffffffu, 0.0, candidates);
    }
}
