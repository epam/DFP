use std::cmp::Ordering;
use std::hash::{Hash, Hasher};
use std::iter::{Product, Sum};
use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

use crate::Decimal64;

macro_rules! binary_operator {
    ($op:ident, $method:ident, $assign:ident, $assign_method:ident, $implementation:ident) => {
        impl $op for Decimal64 {
            type Output = Decimal64;

            #[inline]
            fn $method(self, other: Decimal64) -> Decimal64 {
                self.$implementation(other)
            }
        }

        impl $op<&Decimal64> for Decimal64 {
            type Output = Decimal64;

            #[inline]
            fn $method(self, other: &Decimal64) -> Decimal64 {
                self.$implementation(*other)
            }
        }

        impl $op<Decimal64> for &Decimal64 {
            type Output = Decimal64;

            #[inline]
            fn $method(self, other: Decimal64) -> Decimal64 {
                self.$implementation(other)
            }
        }

        impl $op<&Decimal64> for &Decimal64 {
            type Output = Decimal64;

            #[inline]
            fn $method(self, other: &Decimal64) -> Decimal64 {
                self.$implementation(*other)
            }
        }

        impl $assign for Decimal64 {
            #[inline]
            fn $assign_method(&mut self, other: Decimal64) {
                *self = self.$implementation(other);
            }
        }

        impl $assign<&Decimal64> for Decimal64 {
            #[inline]
            fn $assign_method(&mut self, other: &Decimal64) {
                *self = self.$implementation(*other);
            }
        }
    };
}

binary_operator!(Add, add, AddAssign, add_assign, add_impl);
binary_operator!(Sub, sub, SubAssign, sub_assign, sub_impl);
binary_operator!(Mul, mul, MulAssign, mul_assign, mul_impl);
binary_operator!(Div, div, DivAssign, div_assign, div_impl);

impl Neg for Decimal64 {
    type Output = Decimal64;

    #[inline]
    fn neg(self) -> Decimal64 {
        self.negate()
    }
}

impl Neg for &Decimal64 {
    type Output = Decimal64;

    #[inline]
    fn neg(self) -> Decimal64 {
        self.negate()
    }
}

impl Sum for Decimal64 {
    fn sum<I: Iterator<Item = Decimal64>>(iter: I) -> Decimal64 {
        iter.fold(Decimal64::ZERO, Add::add)
    }
}

impl<'a> Sum<&'a Decimal64> for Decimal64 {
    fn sum<I: Iterator<Item = &'a Decimal64>>(iter: I) -> Decimal64 {
        iter.copied().sum()
    }
}

impl Product for Decimal64 {
    fn product<I: Iterator<Item = Decimal64>>(iter: I) -> Decimal64 {
        iter.fold(Decimal64::ONE, Mul::mul)
    }
}

impl<'a> Product<&'a Decimal64> for Decimal64 {
    fn product<I: Iterator<Item = &'a Decimal64>>(iter: I) -> Decimal64 {
        iter.copied().product()
    }
}

impl PartialEq for Decimal64 {
    fn eq(&self, other: &Decimal64) -> bool {
        self.to_bits() == other.to_bits() || self.canonize().to_bits() == other.canonize().to_bits()
    }
}

impl Eq for Decimal64 {}

impl PartialOrd for Decimal64 {
    fn partial_cmp(&self, other: &Decimal64) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal64 {
    fn cmp(&self, other: &Decimal64) -> Ordering {
        self.compare(*other)
    }
}

impl Hash for Decimal64 {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.canonize().to_bits().hash(state);
    }
}

/// Zero.
impl Default for Decimal64 {
    fn default() -> Decimal64 {
        Decimal64::ZERO
    }
}

// Only lossless conversions: see `Decimal64::from_i64` and `Decimal64::from_f64` for the others.
macro_rules! from_small_integer {
    ($($t:ty),*) => {$(
        impl From<$t> for Decimal64 {
            #[inline]
            fn from(value: $t) -> Decimal64 {
                Decimal64::from_i32(i32::from(value))
            }
        }
    )*};
}

from_small_integer!(i8, u8, i16, u16, i32);

impl From<u32> for Decimal64 {
    #[inline]
    fn from(value: u32) -> Decimal64 {
        Decimal64::from_bits(Decimal64::ZERO.to_bits() | u64::from(value))
    }
}
