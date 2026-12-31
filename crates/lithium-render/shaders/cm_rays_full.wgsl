var<storage, read> cm_q12_rays: array<CmRayQ12>;

fn cm_ray_count() -> u32 {
    return arrayLength(&cm_q12_rays);
}

fn cm_ray_at(index: u32) -> CmRayQ12 {
    return cm_q12_rays[index];
}
