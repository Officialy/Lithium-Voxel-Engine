// Composed after cm_snapshot.wgsl and the unchanged exact cm_trace_q12.wgsl.
// Shadow queries call that same bounded Q12 traversal on the same immutable
// snapshot storage. No float-stepped occupancy or guessed miss is introduced.
struct CmSurfacePoint {
    position_q12: vec3<i32>, status: u32,
    normal: vec3<i32>, material: u32,
}
// Rust twins in cm_lightning/storm/config.rs.
struct StormEmitter {
    position_q12: vec3<i32>, first_edge: u32,
    edge_count: u32, reserved0: u32, reserved1: u32, reserved2: u32,
}
// Rust twin cm_lightning::LightningEnergy, 16 bytes.
struct StormEnergy { value_reserved: vec4<f32> }
struct StormCell { value: f32, status: u32, reserved: vec2<u32> }
struct StormUniform {
    image: vec4<u32>, grid: vec4<u32>, counts: vec4<u32>,
    center_extinction: vec4<f32>, radii_albedo: vec4<f32>,
    tint_surface: vec4<f32>, optics: vec4<f32>,
}
@group(0) @binding(3) var<storage, read> storm_points: array<CmSurfacePoint>;
@group(0) @binding(4) var<storage, read> storm_energy: array<StormEnergy>;
@group(0) @binding(5) var<storage, read> storm_emitters: array<StormEmitter>;
@group(0) @binding(6) var<storage, read_write> storm_cache: array<StormCell>;
@group(0) @binding(7) var<storage, read_write> storm_status: array<u32>;
@group(0) @binding(8) var<uniform> storm: StormUniform;
@group(0) @binding(9) var storm_base: texture_2d<f32>;
@group(0) @binding(10) var storm_primary_status: texture_2d<u32>;
@group(0) @binding(11) var storm_output: texture_storage_2d<rgba8unorm, write>;

fn storm_density(p: vec3<f32>) -> f32 {
    let q = (p - storm.center_extinction.xyz) / storm.radii_albedo.xyz;
    let shape = max(0.0, 1.0 - dot(q, q));
    return shape * shape;
}

fn storm_grid_position(index: u32) -> vec3<i32> {
    let xyz = vec3<u32>(index % storm.grid.x, (index / storm.grid.x) % storm.grid.y,
        index / (storm.grid.x * storm.grid.y));
    let p = storm.center_extinction.xyz - storm.radii_albedo.xyz
        + (vec3<f32>(xyz) + vec3(0.5)) * (2.0 * storm.radii_albedo.xyz / vec3<f32>(storm.grid.xyz));
    return vec3<i32>(floor(p * 4096.0 + vec3(0.5)));
}

fn storm_error(status: u32) -> u32 {
    if status == CM_PENDING { return 1u; }
    if status == CM_BUDGET { return 2u; }
    if status > CM_BUDGET { return 4u; }
    return 0u;
}

fn storm_shadow(start: vec3<i32>, end: vec3<i32>) -> CmHit {
    let ray = CmRayQ12(start / 4096, storm.counts.z, vec3<u32>(start % 4096), 0u, end - start, 0u);
    if !cm_snapshot_valid() { return cm_q12_result(CM_INVALID_SNAPSHOT, ray.cell, 0u); }
    if !cm_q12_valid_ray(ray) { return cm_q12_result(CM_INVALID_RAY, ray.cell, 0u); }
    return cm_q12_trace_segment(ray);
}

fn storm_incoming_transmittance(a: vec3<f32>, b: vec3<f32>) -> f32 {
    let step = (b - a) / f32(storm.counts.y);
    var density = 0.0;
    for (var n = 0u; n < storm.counts.y; n += 1u) {
        density += storm_density(a + (f32(n) + 0.5) * step);
    }
    return exp(-storm.center_extinction.w * length(step) * density);
}

@compute @workgroup_size(32)
fn storm_exposure(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let bin = invocation.x;
    if bin >= storm.image.z { return; }
    let emitter = storm_emitters[bin];
    var power = 0.0;
    for (var edge = emitter.first_edge; edge < emitter.first_edge + emitter.edge_count; edge += 1u) {
        power += storm_energy[edge].value_reserved.x;
    }
    storm_cache[arrayLength(&storm_cache) - storm.image.z + bin] = StormCell(power, 0u, vec2<u32>(0u));
}

fn storm_power(bin: u32) -> f32 {
    return storm_cache[arrayLength(&storm_cache) - storm.image.z + bin].value;
}

@compute @workgroup_size(64)
fn storm_cloud_visibility(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    if index >= storm.grid.w * storm.image.z { return; }
    let cell = index / storm.image.z;
    let emitter = storm_emitters[index % storm.image.z];
    let start = storm_grid_position(cell);
    let p = vec3<f32>(start) / 4096.0;
    var value = 0.0;
    var status = 0u;
    if storm_density(p) > 0.0 {
        let hit = storm_shadow(start, emitter.position_q12);
        status = storm_error(hit.status);
        if hit.status == CM_MISS {
            let source = vec3<f32>(emitter.position_q12) / 4096.0;
            let to_light = source - p;
            value = storm_incoming_transmittance(p, source) / max(dot(to_light, to_light), storm.optics.y);
        }
    }
    storm_cache[storm.grid.w + index] = StormCell(value, status, vec2<u32>(0u));
}

@compute @workgroup_size(64)
fn storm_surface_visibility(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    if index >= storm.image.w * storm.image.z { return; }
    let pixel = index / storm.image.z;
    let xy = vec2<u32>(pixel % storm.image.x, pixel / storm.image.x);
    let point = storm_points[pixel];
    let hit = cm_q12_hits[pixel];
    let flags = textureLoad(storm_primary_status, xy, 0).x;
    var value = 0.0;
    var status = 0u;
    if hit.status == CM_HIT && point.status == hit.status && (flags & 65536u) == 0u
        && dot(abs(point.normal), vec3<i32>(1)) == 1 && storm.tint_surface.w > 0.0 {
        let emitter = storm_emitters[index % storm.image.z];
        let p = vec3<f32>(point.position_q12) / 4096.0;
        let source = vec3<f32>(emitter.position_q12) / 4096.0;
        let to_light = source - p;
        let d2 = max(dot(to_light, to_light), storm.optics.y);
        let lambert = max(dot(vec3<f32>(point.normal), to_light / sqrt(d2)), 0.0);
        if lambert > 0.0 {
            // One outward Q12 tick avoids the authoritative hit surface.
            // It does not license stepping across other occupied voxels.
            let shadow = storm_shadow(point.position_q12 + point.normal, emitter.position_q12);
            status = storm_error(shadow.status);
            if shadow.status == CM_MISS {
                value = lambert * storm_incoming_transmittance(p, source) / d2;
            }
        }
    }
    storm_cache[storm.counts.w + index] = StormCell(value, status, vec2<u32>(0u));
}

@compute @workgroup_size(64)
fn storm_irradiance(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    if index >= storm.grid.w { return; }
    var value = 0.0;
    var status = 0u;
    for (var bin = 0u; bin < storm.image.z; bin += 1u) {
        let power = storm_power(bin);
        if power > 0.0 {
            let cached = storm_cache[storm.grid.w + index * storm.image.z + bin];
            value += power * cached.value;
            status |= cached.status;
        }
    }
    storm_cache[index] = StormCell(value, status, vec2<u32>(0u));
}

fn storm_sample(p: vec3<f32>) -> StormCell {
    let coordinate = (p - storm.center_extinction.xyz + storm.radii_albedo.xyz)
        / (2.0 * storm.radii_albedo.xyz);
    if any(coordinate < vec3(0.0)) || any(coordinate >= vec3(1.0)) {
        return StormCell(0.0, 0u, vec2<u32>(0u));
    }
    // Irradiance lives at cell centers, not cell corners. Clamp the outer
    // half-cell to the nearest center; the analytic density supplies the edge.
    let grid_position = clamp(coordinate * vec3<f32>(storm.grid.xyz) - vec3(0.5),
        vec3(0.0), vec3<f32>(storm.grid.xyz - vec3<u32>(1u)));
    let lower = vec3<u32>(floor(grid_position));
    let upper = min(lower + vec3<u32>(1u), storm.grid.xyz - vec3<u32>(1u));
    let fraction = grid_position - vec3<f32>(lower);
    var value = 0.0;
    var status = 0u;
    // At most eight retained cache reads per camera integration step. Only
    // positive-weight corners contribute uncertainty; never dilute its bits.
    for (var corner = 0u; corner < 8u; corner += 1u) {
        let high = vec3<bool>((corner & 1u) != 0u, (corner & 2u) != 0u, (corner & 4u) != 0u);
        let xyz = select(lower, upper, high);
        let weights = select(vec3(1.0) - fraction, fraction, high);
        let weight = (weights.x * weights.y) * weights.z;
        if weight > 0.0 {
            let sample = storm_cache[xyz.x + storm.grid.x * (xyz.y + storm.grid.y * xyz.z)];
            value += weight * sample.value;
            status |= sample.status;
        }
    }
    return StormCell(value, status, vec2<u32>(0u));
}

fn storm_decode(value: vec3<f32>) -> vec3<f32> {
    return select(pow((value + vec3(0.055)) / 1.055, vec3(2.4)), value / 12.92, value <= vec3(0.04045));
}
fn storm_encode(value: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(value, vec3(1.0 / 2.4)) - vec3(0.055), value * 12.92, value <= vec3(0.0031308));
}

@compute @workgroup_size(8, 8)
fn storm_composite(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let xy = invocation.xy;
    if any(xy >= storm.image.xy) { return; }
    let i = xy.x + xy.y * storm.image.x;
    let rgba = textureLoad(storm_base, xy, 0);
    let hit = cm_q12_hits[i];
    let point = storm_points[i];
    let flags = textureLoad(storm_primary_status, xy, 0).x;
    storm_status[i] = 0u;
    if hit.status > CM_HIT || point.status != hit.status || (flags & 65536u) != 0u {
        // Primary invalid/unknown remains authoritative; no guessed flash.
        storm_status[i] = storm_error(hit.status) | select(0u, 4u, (flags & 65536u) != 0u);
        textureStore(storm_output, xy, rgba); return;
    }
    var light = 0.0;
    var status = 0u;
    for (var bin = 0u; bin < storm.image.z; bin += 1u) {
        let power = storm_power(bin);
        if power > 0.0 {
            let cached = storm_cache[storm.counts.w + i * storm.image.z + bin];
            light += power * cached.value * storm.tint_surface.w;
            status |= cached.status;
        }
    }
    let ray = cm_q12_rays[i];
    let origin = vec3<f32>(ray.cell) + vec3<f32>(ray.fraction_q12) / 4096.0;
    let delta = vec3<f32>(ray.displacement_q12) / 4096.0;
    var limit = 1.0;
    if hit.status == CM_HIT {
        if hit.t_den == 0u { storm_status[i] = 4u; textureStore(storm_output, xy, rgba); return; }
        limit = f32(hit.t_num) / f32(hit.t_den);
    }
    let step = delta * limit / f32(storm.counts.x);
    let step_cm = length(step);
    var transmittance = 1.0;
    for (var sample = 0u; sample < storm.counts.x; sample += 1u) {
        let p = origin + (f32(sample) + 0.5) * step;
        let density = storm_density(p);
        if density > 0.0 {
            let incident = storm_sample(p);
            let attenuation = exp(-storm.center_extinction.w * density * step_cm);
            // Isotropic phase 1/(4*pi), finite camera and incoming extinction.
            light += transmittance * (1.0 - attenuation) * storm.radii_albedo.w
                * incident.value * storm.optics.x * 0.07957747;
            transmittance *= attenuation;
            status |= incident.status;
        }
    }
    storm_status[i] = status;
    if light == 0.0 { textureStore(storm_output, xy, rgba); return; }
    let lit = vec3(1.0) - (vec3(1.0) - storm_decode(rgba.rgb)) * exp(-light * storm.tint_surface.xyz);
    var alpha = rgba.a;
    if hit.status == CM_MISS { alpha = 1.0; }
    textureStore(storm_output, xy, vec4(clamp(storm_encode(lit), vec3(0.0), vec3(1.0)), alpha));
}
