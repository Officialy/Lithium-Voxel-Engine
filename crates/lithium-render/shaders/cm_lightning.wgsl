// Rust twins: cm_gpu::{CmRayQ12, CmHit, CmSurfacePoint}.
struct CmRayQ12 {
    cell: vec3<i32>, work: u32,
    fraction_q12: vec3<u32>, pad0: u32,
    displacement_q12: vec3<i32>, pad1: u32,
}
struct CmHit {
    status: u32, material: u32, t_num: u32, t_den: u32,
    cell: vec3<i32>, probes: u32,
    normal: vec3<i32>, pad: u32,
}
struct CmSurfacePoint {
    position_q12: vec3<i32>, status: u32,
    normal: vec3<i32>, material: u32,
}
// Rust twin cm_lightning::LightningSegment, 48 bytes.
struct LightningSegment {
    start_radius_cm: vec4<f32>,
    end_fraction_cm: vec4<f32>,
    edge_reserved: vec4<u32>,
}
// Rust twin cm_lightning::LightningEnergy, 16 bytes; reserved words are zero.
struct LightningEnergy { value_reserved: vec4<f32> }
// Rust twin cm_lightning::gpu::LightningUniform, 32 bytes.
struct LightningUniform { counts: vec4<u32>, tint_surface: vec4<f32> }
// Rust twin cm_lightning::LightningEdgeBounds, 48 bytes.
struct LightningEdgeBounds { minimum_cm: vec4<f32>, maximum_cm: vec4<f32>, range: vec4<u32> }

@group(0) @binding(0) var<storage, read> rays: array<CmRayQ12>;
@group(0) @binding(1) var<storage, read> hits: array<CmHit>;
@group(0) @binding(2) var<storage, read> points: array<CmSurfacePoint>;
@group(0) @binding(3) var<storage, read> segments: array<LightningSegment>;
@group(0) @binding(4) var<storage, read> energies: array<LightningEnergy>;
@group(0) @binding(5) var<uniform> settings: LightningUniform;
@group(0) @binding(6) var material_color: texture_2d<f32>;
@group(0) @binding(7) var material_status: texture_2d<u32>;
@group(0) @binding(8) var output_color: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(9) var<storage, read> edge_bounds: array<LightningEdgeBounds>;

fn plasma_visible(bound: LightningEdgeBounds, origin: vec3<f32>, delta: vec3<f32>, limit: f32) -> bool {
    var enter = 0.0;
    var exit = limit;
    for (var axis = 0u; axis < 3u; axis += 1u) {
        if delta[axis] == 0.0 {
            if origin[axis] < bound.minimum_cm[axis] || origin[axis] > bound.maximum_cm[axis] { return false; }
        } else {
            let a = (bound.minimum_cm[axis] - origin[axis]) / delta[axis];
            let b = (bound.maximum_cm[axis] - origin[axis]) / delta[axis];
            enter = max(enter, min(a, b));
            exit = min(exit, max(a, b));
            if enter > exit { return false; }
        }
    }
    return true;
}

fn closest(origin: vec3<f32>, delta: vec3<f32>, a: vec3<f32>, b: vec3<f32>, limit: f32) -> vec2<f32> {
    let v = b - a;
    let w = origin - a;
    let aa = dot(delta, delta);
    let bb = dot(delta, v);
    let cc = dot(v, v);
    let dd = dot(delta, w);
    let ee = dot(v, w);
    if aa <= 0.0 { return vec2(limit, 1e30); }
    let denominator = aa * cc - bb * bb;
    var s = 0.0;
    if denominator > 1e-6 * aa * cc { s = clamp((bb * ee - cc * dd) / denominator, 0.0, limit); }
    var t = 0.0;
    if cc > 1e-12 { t = (bb * s + ee) / cc; }
    if t < 0.0 { t = 0.0; s = clamp(-dd / aa, 0.0, limit); }
    if t > 1.0 { t = 1.0; s = clamp((bb - dd) / aa, 0.0, limit); }
    if cc <= 1e-12 { s = clamp(-dd / aa, 0.0, limit); }
    let difference = origin + s * delta - (a + t * v);
    return vec2(s, dot(difference, difference));
}

fn decode(value: vec3<f32>) -> vec3<f32> {
    return select(pow((value + vec3(0.055)) / 1.055, vec3(2.4)), value / 12.92, value <= vec3(0.04045));
}
fn encode(value: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(value, vec3(1.0 / 2.4)) - vec3(0.055), value * 12.92, value <= vec3(0.0031308));
}

@compute @workgroup_size(8, 8)
fn lightning_main(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let pixel = invocation.xy;
    if any(pixel >= settings.counts.xy) { return; }
    let i = pixel.x + pixel.y * settings.counts.x;
    let rgba = textureLoad(material_color, pixel, 0);
    let flags = textureLoad(material_status, pixel, 0).x;
    let hit = hits[i];
    let point = points[i];
    if hit.status > 1u || point.status != hit.status || (flags & 65536u) != 0u {
        textureStore(output_color, pixel, rgba); return;
    }
    let ray = rays[i];
    let origin = vec3<f32>(ray.cell) + vec3<f32>(ray.fraction_q12) / 4096.0;
    let delta = vec3<f32>(ray.displacement_q12) / 4096.0;
    var limit = 1.0;
    if hit.status == 1u {
        if hit.t_den == 0u { textureStore(output_color, pixel, rgba); return; }
        limit = f32(hit.t_num) / f32(hit.t_den);
    }
    let surface = vec3<f32>(point.position_q12) / 4096.0;
    let normal = vec3<f32>(point.normal);
    let single_face = hit.status == 1u && dot(abs(normal), vec3(1.0)) == 1.0;
    var light = 0.0;
    var physical_edge = 0xffffffffu;
    var core = 0.0;
    var core_visible = true;
    for (var n = 0u; n < settings.counts.z; n += 1u) {
        let segment = segments[n];
        let power = energies[segment.edge_reserved.x].value_reserved.x;
        if power <= 0.0 { continue; }
        if physical_edge != segment.edge_reserved.x {
            light += core;
            core = 0.0;
            physical_edge = segment.edge_reserved.x;
            core_visible = plasma_visible(edge_bounds[physical_edge], origin, delta, limit);
            if !core_visible && (!single_face || settings.tint_surface.w == 0.0) {
                // Whole contiguous edge rejection when no infinite-support
                // surface term is requested. Canonical sum order is retained.
                let range = edge_bounds[physical_edge].range;
                n = range.x + range.y - 1u;
                continue;
            }
        }
        let a = segment.start_radius_cm.xyz;
        let b = segment.end_fraction_cm.xyz;
        let radius = segment.start_radius_cm.w;
        if core_visible {
            let pair = closest(origin, delta, a, b, limit);
            if pair.x < limit && pair.y <= 16.0 * radius * radius {
            // Adjacent visual segments share one physical edge's emission.
            core = max(core, power * exp(-2.0 * pair.y / (radius * radius)));
            }
        }
        if single_face && settings.tint_surface.w > 0.0 {
            let to_light = (a + b) * 0.5 - surface;
            let d2 = max(dot(to_light, to_light), radius * radius);
            let lambert = max(dot(normal, to_light / sqrt(d2)), 0.0);
            light += power * segment.end_fraction_cm.w * settings.tint_surface.w * lambert / d2;
        }
    }
    light += core;
    if light == 0.0 { textureStore(output_color, pixel, rgba); return; }
    let lit = vec3(1.0) - (vec3(1.0) - decode(rgba.rgb)) * exp(-light * settings.tint_surface.xyz);
    var alpha = rgba.a;
    if hit.status == 0u { alpha = 1.0; }
    textureStore(output_color, pixel, vec4(clamp(encode(lit), vec3(0.0), vec3(1.0)), alpha));
}
