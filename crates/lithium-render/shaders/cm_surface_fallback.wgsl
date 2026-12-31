// Round |d| * n / den without a 44-bit intermediate. After each base-512
// digit, prefix * n == quotient * den + remainder, with remainder < den.
// The next dividend is at most (512 + 511) * (2^22 - 1) < 2^32.
// The partial quotient may exceed 511, so its carry must be added.
fn cm_surface_travel(d: vec3<i32>, n: u32, den: u32) -> vec3<i32> {
    let magnitude = vec3<u32>(abs(d));
    var quotient = vec3<u32>(0);
    var remainder = vec3<u32>(0);
    for (var shift = 18; shift >= 0; shift -= 9) {
        let digit = (magnitude >> vec3<u32>(u32(shift))) & vec3<u32>(511u);
        let dividend = remainder * 512u + digit * n;
        let carry = dividend / vec3<u32>(den);
        quotient = quotient * 512u + carry;
        remainder = dividend - carry * den;
    }
    let round_up = remainder * 2u >= vec3<u32>(den);
    let travel = vec3<i32>(quotient) + select(vec3<i32>(0), vec3<i32>(1), round_up);
    return select(travel, -travel, d < vec3<i32>(0));
}
