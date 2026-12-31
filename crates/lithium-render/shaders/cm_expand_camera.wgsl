// Rust twins: cm_gpu::WideRayQ12 and its transparent payload CmRayQ12.
struct CmRayQ12 {
    cell: vec3<i32>,
    work: u32,
    fraction_q12: vec3<u32>,
    pad0: u32,
    displacement_q12: vec3<i32>,
    pad1: u32,
}

@group(0) @binding(0) var<uniform> eye: CmRayQ12;
// The Rust input is [i32; 4] per pixel. Its fourth lane is ignored.
@group(0) @binding(1) var<storage, read> deltas: array<vec4<i32>>;
@group(0) @binding(2) var<storage, read_write> rays: array<CmRayQ12>;

@compute @workgroup_size(64)
fn cm_expand_camera(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&rays)) {
        return;
    }
    rays[id.x] = CmRayQ12(eye.cell, eye.work, eye.fraction_q12, 0u, deltas[id.x].xyz, 0u);
}
