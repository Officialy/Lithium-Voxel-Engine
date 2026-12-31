var<storage, read> cm_q12_rays: CmCameraRays;

// Rust layout: first 32 bytes of cm_gpu::WideRayQ12 followed by
// one [i32; 4] per active camera sample.
struct CmCameraRays {
    cell: vec3<i32>,
    work: u32,
    fraction_q12: vec3<u32>,
    pad: u32,
    deltas: array<vec4<i32>>,
}

fn cm_ray_count() -> u32 {
    return arrayLength(&cm_q12_rays.deltas);
}

fn cm_ray_at(index: u32) -> CmRayQ12 {
    // The camera's fourth lane is not part of the displacement.
    return CmRayQ12(cm_q12_rays.cell, cm_q12_rays.work, cm_q12_rays.fraction_q12,
                    0u, cm_q12_rays.deltas[index].xyz, 0u);
}
