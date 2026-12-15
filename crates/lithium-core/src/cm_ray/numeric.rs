//! Exact nonnegative dyadic arithmetic for comparing plane crossing times.
//!
//! Every binary64 fraction is an integer multiple of 2^-1074. A plane
//! distance spans fewer than 36 integer bits in the bounded world, so its
//! numerator needs at most 1110 bits. Multiplication by a binary64
//! significand adds at most 53 bits. Twenty limbs leave room without a
//! heap allocation. Exponents are compared separately; division and
//! floating-point rounding never decide which cell comes next.

use std::cmp::Ordering;

const LIMBS: usize = 20;

#[derive(Clone, Copy, Debug)]
pub(super) struct Dyadic {
    pub(super) significand: u64,
    pub(super) exponent: i32,
}

impl Dyadic {
    pub(super) fn new(value: f64) -> Self {
        let bits = value.abs().to_bits();
        let mantissa = bits & ((1_u64 << 52) - 1);
        let exponent = ((bits >> 52) & 0x7ff) as i32;
        if exponent == 0 {
            Self {
                significand: mantissa,
                exponent: -1074,
            }
        } else {
            Self {
                significand: mantissa | (1_u64 << 52),
                exponent: exponent - 1075,
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Wide([u64; LIMBS]);

impl Wide {
    pub(super) fn shifted(value: u64, shift: usize) -> Self {
        let mut words = [0; LIMBS];
        let index = shift / 64;
        let bits = shift % 64;
        words[index] = value << bits;
        if bits != 0 {
            words[index + 1] = value >> (64 - bits);
        }
        Self(words)
    }

    pub(super) fn distance(integer: u64, fraction: Dyadic, subtract: bool) -> Self {
        let mut result = Self::shifted(integer, 1074);
        let fraction = Self::shifted(fraction.significand, (fraction.exponent + 1074) as usize);
        let mut carry = false;
        for (word, part) in result.0.iter_mut().zip(fraction.0) {
            let (value, a) = if subtract {
                word.overflowing_sub(part)
            } else {
                word.overflowing_add(part)
            };
            let (value, b) = if subtract {
                value.overflowing_sub(u64::from(carry))
            } else {
                value.overflowing_add(u64::from(carry))
            };
            *word = value;
            carry = a || b;
        }
        debug_assert!(!carry, "bounded nonnegative plane distance");
        result
    }

    pub(super) fn times(mut self, factor: u64) -> Self {
        let mut carry = 0_u128;
        for word in &mut self.0 {
            let product = u128::from(*word) * u128::from(factor) + carry;
            *word = product as u64;
            carry = product >> 64;
        }
        debug_assert_eq!(carry, 0, "bounded dyadic cross product");
        self
    }

    fn bits(self) -> usize {
        self.0
            .iter()
            .rposition(|&v| v != 0)
            .map_or(0, |i| i * 64 + 64 - self.0[i].leading_zeros() as usize)
    }

    fn left(self, shift: usize) -> Self {
        let mut result = [0; LIMBS];
        let words = shift / 64;
        let bits = shift % 64;
        for (i, word) in result.iter_mut().enumerate().skip(words) {
            *word = self.0[i - words] << bits;
            if bits != 0 && i > words {
                *word |= self.0[i - words - 1] >> (64 - bits);
            }
        }
        Self(result)
    }

    /// Compare a*2^ae with b*2^be, including zero and subnormal inputs.
    pub(super) fn compare(self, ae: i32, other: Self, be: i32) -> Ordering {
        let a_bits = self.bits();
        let b_bits = other.bits();
        if a_bits == 0 || b_bits == 0 {
            return a_bits.cmp(&b_bits);
        }
        let order = (a_bits as i32 + ae).cmp(&(b_bits as i32 + be));
        if order != Ordering::Equal {
            return order;
        }
        // Equal top exponents guarantee that alignment fits the same
        // bounded limb array as the larger original significand.
        let a = if ae > be {
            self.left((ae - be) as usize)
        } else {
            self
        };
        let b = if be > ae {
            other.left((be - ae) as usize)
        } else {
            other
        };
        a.0.iter().rev().cmp(b.0.iter().rev())
    }

    /// Approximate centimetres only for reporting an already selected hit.
    pub(super) fn centimetres(self) -> f64 {
        let bits = self.bits();
        let shift = bits.saturating_sub(64);
        let index = shift / 64;
        let offset = shift % 64;
        let mut top = self.0[index] >> offset;
        if offset != 0 && index + 1 < LIMBS {
            top |= self.0[index + 1] << (64 - offset);
        }
        let exponent = shift as i32 - 1074;
        let scale = if exponent < -1022 {
            f64::from_bits(1_u64 << (exponent + 1074))
        } else {
            f64::from_bits(((exponent + 1023) as u64) << 52)
        };
        top as f64 * scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subnormal_residual_survives_integer_subtraction() {
        let tiny = Dyadic::new(f64::from_bits(1));
        let below_one = Wide::distance(1, tiny, true);
        let one = Wide::distance(1, Dyadic::new(0.0), true);
        assert_eq!(below_one.compare(0, one, 0), Ordering::Less);
        assert_eq!(
            below_one.times(7).compare(0, one.times(7), 0),
            Ordering::Less
        );
        assert_eq!(
            Wide::distance(0, tiny, false).centimetres(),
            f64::from_bits(1)
        );
    }

    #[test]
    fn scaled_comparison_matches_integer_rationals() {
        for a in 0_u64..64 {
            for b in 1_u64..64 {
                let x = Wide::shifted(a, 1000).times(37);
                let y = Wide::shifted(b, 900).times(19);
                assert_eq!(x.compare(-100, y, 0), (a * 37).cmp(&(b * 19)));
                assert_eq!(x.compare(-99, y, 0), (a * 74).cmp(&(b * 19)));
            }
        }
    }
}
