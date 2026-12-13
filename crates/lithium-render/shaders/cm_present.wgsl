// cm_viewer::present::Presenter binds CmDiagnostic::color_view() alone.
@group(0) @binding(0) var image: texture_2d<f32>;

// Shader-only vertex/fragment interface. No Rust buffer twin.
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VsOut {
    // Fullscreen triangle as in composite.wgsl. Row zero is at the top.
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return VsOut(vec4<f32>(p, 0.0, 1.0), vec2<f32>(p.x, -p.y) * 0.5 + 0.5);
}

fn nearest_color(uv: vec2<f32>) -> vec4<f32> {
    let size = textureDimensions(image);
    let pixel = min(vec2<u32>(uv * vec2<f32>(size)), size - vec2<u32>(1u));
    return textureLoad(image, pixel, 0);
}

// The viewer treats the diagnostic RGB bytes as display-encoded values.
@fragment
fn fs_display(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return nearest_color(uv);
}

// sRGB attachments apply the forward transfer on store. Float surfaces
// take linear values directly. Neither transfer applies to alpha.
@fragment
fn fs_linear(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let c = nearest_color(uv);
    let lo = c.rgb / 12.92;
    let hi = pow((c.rgb + 0.055) / 1.055, vec3<f32>(2.4));
    return vec4<f32>(select(hi, lo, c.rgb <= vec3<f32>(0.04045)), c.a);
}
