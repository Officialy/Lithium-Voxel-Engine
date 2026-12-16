// Full u32*u32 -> (low32, high32), with no native 64-bit requirement.
// Each 16-bit product fits u32. Both middle sums are at most 0xffff0000.
// The final high word is at most 0xfffffffe. Only the left shift discards
// bits already included in high, as required for the low word.
fn cm_q12_product(a: u32, b: u32) -> vec2<u32> {
    let a0 = a & 65535u;
    let a1 = a >> 16u;
    let b0 = b & 65535u;
    let b1 = b >> 16u;
    let w0 = a0 * b0;
    let first = a1 * b0 + (w0 >> 16u);
    let carry = first >> 16u;
    let second = (first & 65535u) + a0 * b1;
    let high = a1 * b1 + carry + (second >> 16u);
    let low = (second << 16u) | (w0 & 65535u);
    return vec2<u32>(low, high);
}

fn cm_q12_product_less(left: vec2<u32>, right: vec2<u32>) -> bool {
    return left.y < right.y || (left.y == right.y && left.x < right.x);
}

fn cm_q12_product_equal(left: vec2<u32>, right: vec2<u32>) -> bool {
    return all(left == right);
}
