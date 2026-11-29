//! Fixed-point scalar (I20F12 -> stored in i32) and 2D vector. Integer-only, so
//! results are bit-identical on every target.
use fixed::types::I20F12;
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

/// Deterministic fixed-point scalar, 20 integer bits, 12 fractional bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fx(pub I20F12);

impl Fx {
    pub const ZERO: Fx = Fx(I20F12::ZERO);
    pub const ONE: Fx = Fx(I20F12::ONE);

    pub fn from_int(v: i32) -> Fx {
        Fx(I20F12::from_num(v))
    }
    /// Construct from raw bits (value * 4096).
    pub const fn from_bits(b: i32) -> Fx {
        Fx(I20F12::from_bits(b))
    }
    pub const fn to_bits(self) -> i32 {
        self.0.to_bits()
    }
    pub fn abs(self) -> Fx {
        Fx(self.0.saturating_abs())
    }
    pub fn min(self, o: Fx) -> Fx {
        if self <= o {
            self
        } else {
            o
        }
    }
    pub fn max(self, o: Fx) -> Fx {
        if self >= o {
            self
        } else {
            o
        }
    }
    /// Saturating division; divide by zero yields saturated max/min instead of panicking.
    pub fn sat_div(self, o: Fx) -> Fx {
        if o.0 == I20F12::ZERO {
            return if self.0 < I20F12::ZERO {
                Fx(I20F12::MIN)
            } else {
                Fx(I20F12::MAX)
            };
        }
        Fx(self.0.saturating_div(o.0))
    }
    /// Integer square root of a non-negative value (bitwise, deterministic).
    pub fn sqrt(self) -> Fx {
        if self.0 <= I20F12::ZERO {
            return Fx::ZERO;
        }
        // sqrt(bits / 2^12) * 2^12 = sqrt(bits * 2^12)
        let n = (self.0.to_bits() as u64) << 12;
        let mut x = 0u64;
        let mut bit = 1u64 << 62;
        while bit > n {
            bit >>= 2;
        }
        let mut rem = n;
        while bit != 0 {
            if rem >= x + bit {
                rem -= x + bit;
                x = (x >> 1) + bit;
            } else {
                x >>= 1;
            }
            bit >>= 2;
        }
        Fx::from_bits(x as i32)
    }
}

impl Add for Fx {
    type Output = Fx;
    fn add(self, o: Fx) -> Fx {
        Fx(self.0.saturating_add(o.0))
    }
}
impl Sub for Fx {
    type Output = Fx;
    fn sub(self, o: Fx) -> Fx {
        Fx(self.0.saturating_sub(o.0))
    }
}
impl Mul for Fx {
    type Output = Fx;
    fn mul(self, o: Fx) -> Fx {
        Fx(self.0.saturating_mul(o.0))
    }
}
impl Neg for Fx {
    type Output = Fx;
    fn neg(self) -> Fx {
        Fx(self.0.saturating_neg())
    }
}
impl AddAssign for Fx {
    fn add_assign(&mut self, o: Fx) {
        *self = *self + o;
    }
}
impl SubAssign for Fx {
    fn sub_assign(&mut self, o: Fx) {
        *self = *self - o;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Vec2Fx {
    pub x: Fx,
    pub y: Fx,
}

impl Vec2Fx {
    pub const ZERO: Vec2Fx = Vec2Fx {
        x: Fx::ZERO,
        y: Fx::ZERO,
    };
    pub fn new(x: Fx, y: Fx) -> Self {
        Self { x, y }
    }
    pub fn dot(self, o: Self) -> Fx {
        self.x * o.x + self.y * o.y
    }
    pub fn len_sq(self) -> Fx {
        self.dot(self)
    }
    pub fn len(self) -> Fx {
        self.len_sq().sqrt()
    }
    pub fn scale(self, s: Fx) -> Self {
        Self::new(self.x * s, self.y * s)
    }
    /// Unit vector, or zero if length is zero.
    pub fn normalized(self) -> Self {
        let l = self.len();
        if l == Fx::ZERO {
            Self::ZERO
        } else {
            Self::new(self.x.sat_div(l), self.y.sat_div(l))
        }
    }
}
impl Add for Vec2Fx {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Vec2Fx {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_ops() {
        let a = Fx::from_int(3);
        let b = Fx::from_int(4);
        assert_eq!((a * b).to_bits(), 12 << 12);
        assert_eq!(b.sat_div(Fx::from_int(2)), Fx::from_int(2));
        assert_eq!(Fx::from_int(9).sqrt(), Fx::from_int(3));
        assert_eq!(Vec2Fx::new(a, b).len(), Fx::from_int(5));
    }

    #[test]
    fn div_zero_saturates() {
        assert!(Fx::ONE.sat_div(Fx::ZERO) > Fx::ZERO);
        assert!(Fx::ONE.neg().sat_div(Fx::ZERO) < Fx::ZERO);
    }

    #[test]
    fn add_saturates() {
        let m = Fx(I20F12::MAX);
        assert_eq!(m + Fx::ONE, m);
    }

    #[test]
    fn normalize_zero() {
        assert_eq!(Vec2Fx::ZERO.normalized(), Vec2Fx::ZERO);
    }
}
