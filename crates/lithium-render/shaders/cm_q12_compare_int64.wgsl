// SHADER_INT64. Both factors are bounded by 2^22. Widen each operand
// before multiplication to preserve all bits of products up to 2^44.
fn cm_q12_product(a: u32, b: u32) -> u64 {
    return u64(a) * u64(b);
}

fn cm_q12_product_less(left: u64, right: u64) -> bool {
    return left < right;
}

fn cm_q12_product_equal(left: u64, right: u64) -> bool {
    return left == right;
}
