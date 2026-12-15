// SHADER_INT64. Validated |d| and den are at most 2^22 for V1 and
// 3 * 2^24 for the wide pass, with n < den. Widen before multiplying:
// products stay below 2^52. The rounded magnitude is at most |d|, so
// narrowing after division is exact even for a full-window displacement.
fn cm_surface_travel(d: vec3<i32>, n: u32, den: u32) -> vec3<i32> {
    let product = vec3<u64>(abs(d)) * u64(n);
    let rounded = (product + vec3<u64>(u64(den / 2u))) / vec3<u64>(u64(den));
    let travel = vec3<i32>(rounded);
    return select(travel, -travel, d < vec3<i32>(0));
}
