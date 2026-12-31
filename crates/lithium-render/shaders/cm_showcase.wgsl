// Share the fullscreen triangle, material flags, status overlays and RGB transfer.
#include "cm_present.wgsl"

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

// Rust uniform twin: cm_showcase::present::Showcase.
struct Showcase {
    eye: vec3<i32>,
    split_x: u32,
    sky: vec3<f32>,
    mode: u32,
    surface: vec2<u32>,
    crosshair: u32,
    display_target: u32,
    finish: vec4<u32>,
}

@group(0) @binding(3) var<storage, read> hits: array<CmHit>;
@group(0) @binding(4) var<storage, read> points: array<CmSurfacePoint>;
@group(0) @binding(5) var<uniform> view: Showcase;

// Rust twin: cm_gpu::Q12_TICKS_PER_CM.
const TICKS: i32 = 4096;

// Project the vertical component of the camera basis onto the sky. Keep
// the horizon level through pitch changes and give the finite ground an
// under-sky when seen from above the edge of the scene.
fn sky_color(uv: vec2<f32>) -> vec3<f32> {
    let ndc = (uv - 0.5) * vec2<f32>(2.0, -2.0);
    let height = dot(view.sky, vec3<f32>(ndc, 1.0));
    let horizon = vec3<f32>(0.96, 0.94, 0.88);
    let sky = mix(vec3<f32>(0.62, 0.82, 0.94), vec3<f32>(0.25, 0.54, 0.83),
                  smoothstep(0.08, 1.0, height));
    let below = mix(horizon, vec3<f32>(0.41, 0.54, 0.65), smoothstep(0.0, 0.85, -height));
    return mix(below, sky, smoothstep(0.0, 0.28, height));
}

// Count only nearby points that rise out of the current face. Coplanar
// surfaces, missing neighbours and distant silhouettes contribute zero.
fn contacts(pixel: vec2<u32>, size: vec2<u32>, p: vec3<i32>, normal: vec3<f32>) -> f32 {
    let offsets = array<vec2<i32>, 4>(
        vec2<i32>(-2, 0), vec2<i32>(2, 0), vec2<i32>(0, -2), vec2<i32>(0, 2)
    );
    var sum = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let other = vec2<u32>(vec2<i32>(pixel) + offsets[i]);
        if any(other >= size) {
            continue;
        }
        let neighbour = points[other.y * size.x + other.x];
        if neighbour.status != 1u {
            continue;
        }
        let delta = vec3<f32>(neighbour.position_q12 - p) / f32(TICKS);
        let d2 = dot(delta, delta);
        let cosine = max(0.0, dot(delta, normal)) * inverseSqrt(max(d2, 0.01));
        sum += cosine * max(0.0, 1.0 - d2 / (45.0 * 45.0));
    }
    return 1.0 - 0.17 * sum;
}

// Show cell boundaries only where a centimetre spans many pixels.
// Integer remainders keep them on the same lattice at either world anchor.
fn cell_grid(p: vec3<i32>, n: vec3<f32>, to_eye: vec3<f32>, width: u32) -> f32 {
    let spacing = f32(width) * max(0.0, dot(to_eye, n)) / max(1.0, dot(to_eye, to_eye));
    let local = vec3<f32>(p % vec3<i32>(TICKS)) / f32(TICKS);
    let dist = min(local, vec3<f32>(1.0) - local) + abs(n);
    let edge = min(dist.x, min(dist.y, dist.z));
    return 1.0 - 0.20 * smoothstep(12.0, 32.0, spacing) * (1.0 - smoothstep(0.0, 0.06, edge));
}

// View-only scale cues. Fade fine joints when the pixel footprint is
// larger than a course. Use window-local ticks to preserve B09 parity.
fn finish_scale(point: CmSurfacePoint, n: vec3<f32>, distance: f32, width: u32) -> f32 {
    let p = vec3<f32>(point.position_q12) / f32(TICKS);
    let footprint = max(0.2, distance * 1.5 / f32(width));
    if view.finish.x != 0u && n.y > 0.99 {
        let m = abs(fract((p.xz - 160.0) / 100.0 + 0.5) - 0.5) * 100.0;
        let line = 1.0 - smoothstep(0.0, max(1.5, footprint), min(m.x, m.y));
        return 1.0 - 0.24 * line * (1.0 - smoothstep(18.0, 38.0, footprint));
    }
    if view.finish.y != 0u && point.material == view.finish.y && n.y == 0.0 {
        let course = floor(p.y / 8.0);
        let u = select(p.x, p.z, abs(n.x) > 0.5) + 24.0 * fract(course * 0.5);
        let uv = vec2<f32>(u / 24.0, p.y / 8.0);
        let tile = floor(uv);
        let seed = u32(tile.x) * 73856093u ^ u32(tile.y) * 19349663u;
        let variation = f32((seed ^ (seed >> 9u)) & 255u) / 255.0;
        let edge = abs(fract(uv + 0.5) - 0.5) * vec2<f32>(24.0, 8.0);
        let mortar = 1.0 - smoothstep(0.0, max(0.8, footprint), min(edge.x, edge.y));
        let contribution = 0.35 * mortar / max(1.0, footprint);
        return mix(0.89 + 0.22 * variation + contribution, 1.0, smoothstep(3.5, 8.0, footprint));
    }
    return 1.0;
}

// Warm key light, cool sky fill and a gradual aerial fade beyond 15 m.
// Colour multipliers and fog blending operate on linear RGB.
fn lit(pixel: vec2<u32>, size: vec2<u32>, index: u32, albedo: vec4<f32>) -> vec4<f32> {
    let point = points[index];
    let axes = vec3<f32>(point.normal);
    let n = axes * inverseSqrt(max(1.0, dot(axes, axes)));
    let to_eye = vec3<f32>(view.eye - point.position_q12) / f32(TICKS);
    var base = linear_color(albedo).rgb;
    if view.split_x > 0u {
        let right = u32(hits[index].cell.x) >= view.split_x;
        let wing = select(vec3<f32>(1.0, 0.38, 0.065), vec3<f32>(0.025, 0.64, 0.85), right);
        base = mix(base, wing, 0.70);
    }
    var color = base;
    if any(axes != vec3<f32>(0.0)) {
        let sun = max(0.0, dot(n, normalize(vec3<f32>(0.33, 0.74, -0.59))));
        let fill = vec3<f32>(0.31, 0.36, 0.46) + 0.13 * n.y + 0.105 * abs(n.z);
        let light = fill + vec3<f32>(1.01, 0.88, 0.70) * sun;
        color *= light * contacts(pixel, size, point.position_q12, n);
        color *= cell_grid(point.position_q12, n, to_eye, size.x);
        color *= finish_scale(point, n, length(to_eye), size.x);
    }
    let haze = 1.0 - exp(-0.000054 * max(0.0, length(to_eye) - 1500.0));
    color = mix(color, vec3<f32>(0.61, 0.77, 0.89), haze);
    if view.display_target != 0u {
        let high = 1.055 * pow(color, vec3<f32>(1.0 / 2.4)) - 0.055;
        color = select(high, color * 12.92, color <= vec3<f32>(0.0031308));
    }
    return vec4<f32>(color, albedo.a);
}

// Show misses too: empty-space traversal also spends probes. The colour
// transitions from deep blue to cyan, gold and red around 1, 16, 128 and 1024 probes.
fn heat(probes: u32) -> vec3<f32> {
    let stops = log2(max(1.0, f32(probes)));
    let cool = mix(vec3<f32>(0.055, 0.11, 0.21), vec3<f32>(0.08, 0.74, 0.81),
                   smoothstep(0.0, 4.0, stops));
    let warm = mix(cool, vec3<f32>(1.0, 0.82, 0.23), smoothstep(4.0, 7.0, stops));
    return mix(warm, vec3<f32>(0.92, 0.12, 0.13), smoothstep(7.0, 10.0, stops));
}

// Keep the exact cell being picked visible through the central gap.
fn reticle(pixel: vec2<u32>) -> f32 {
    let d = abs(vec2<i32>(pixel) - vec2<i32>(view.surface / 2u));
    let r = max(d.x, d.y);
    let w = min(d.x, d.y);
    let scale = max(1, i32(min(view.surface.x, view.surface.y) / 840u));
    if w < scale && r >= 4 * scale && r <= 8 * scale {
        return 1.0;
    }
    if w <= scale && r >= 3 * scale && r <= 9 * scale {
        return 0.0;
    }
    return -1.0;
}

@fragment
fn fs_showcase(input: VsOut) -> @location(0) vec4<f32> {
    if view.crosshair != 0u {
        let value = reticle(vec2<u32>(input.pos.xy));
        if value >= 0.0 {
            return vec4<f32>(vec3<f32>(value), 1.0);
        }
    }
    let size = textureDimensions(image);
    // With an odd surface and an even source, interpolated UV can round to
    // either side of 0.5. The crosshair must always point at Pose::pick.
    let pixel = select(nearest_pixel(input.uv, size), size / 2u,
                       vec2<u32>(input.pos.xy) == view.surface / 2u);
    let index = pixel.y * size.x + pixel.x;
    let flags = textureLoad(statuses, pixel, 0).x;
    var rgba: vec4<f32>;
    if flags != 0u && !valid_hit(flags) {
        rgba = overlay(pixel, flags);
    } else if view.mode == 3u {
        rgba = vec4<f32>(heat(hits[index].probes), 1.0);
    } else if flags == 0u {
        rgba = select(overlay(pixel, flags), vec4<f32>(sky_color(input.uv), 1.0), view.mode == 0u);
    } else if view.mode == 2u {
        rgba = vec4<f32>(vec3<f32>(hits[index].normal) * 0.5 + 0.5, 1.0);
    } else {
        rgba = textureLoad(image, pixel, 0);
        if view.mode == 0u {
            return lit(pixel, size, index, rgba);
        }
    }
    return shade(rgba, 1.0, view.display_target == 0u);
}
