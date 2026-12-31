// SHADER_INT64. Widen both factors before multiplication. The largest
// allowed product is (24 * 512 * 4096)^2, below 2^52.
fn cm_q12_product(a: u32, b: u32) -> u64 {
    return u64(a) * u64(b);
}

fn cm_q12_product_less(left: u64, right: u64) -> bool {
    return left < right;
}

fn cm_q12_product_equal(left: u64, right: u64) -> bool {
    return left == right;
}
