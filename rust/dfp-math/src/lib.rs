//! Mathematical functions for [`Decimal64`], the counterpart of DFP-Math for Java and .NET.
//!
//! Like those, it calls the Intel Decimal Floating-Point Math Library, which is compiled from the C
//! sources in this repository, so a C compiler is required.
//!
//! ```
//! use deltix_dfp::Decimal64;
//! use deltix_dfp_math::Decimal64Math;
//!
//! assert_eq!(Decimal64::TWO.sqrt().to_string(), "1.414213562373095");
//! assert_eq!(Decimal64::ONE.exp().to_string(), "2.718281828459045");
//! ```
#![warn(missing_docs)]

use deltix_dfp::Decimal64;

mod ffi {
    use std::os::raw::c_int;

    macro_rules! declare {
        ($($name:ident($($arg:ident),*) -> $result:ty;)*) => {
            extern "C" {
                $(pub fn $name($($arg: u64),*) -> $result;)*
            }
        };
    }

    declare! {
        __bid64_exp(x) -> u64;
        __bid64_exp2(x) -> u64;
        __bid64_exp10(x) -> u64;
        __bid64_expm1(x) -> u64;
        __bid64_log(x) -> u64;
        __bid64_log2(x) -> u64;
        __bid64_log10(x) -> u64;
        __bid64_log1p(x) -> u64;
        __bid64_pow(x, y) -> u64;
        __bid64_sqrt(x) -> u64;
        __bid64_cbrt(x) -> u64;
        __bid64_hypot(x, y) -> u64;
        __bid64_sin(x) -> u64;
        __bid64_cos(x) -> u64;
        __bid64_tan(x) -> u64;
        __bid64_asin(x) -> u64;
        __bid64_acos(x) -> u64;
        __bid64_atan(x) -> u64;
        __bid64_atan2(y, x) -> u64;
        __bid64_sinh(x) -> u64;
        __bid64_cosh(x) -> u64;
        __bid64_tanh(x) -> u64;
        __bid64_asinh(x) -> u64;
        __bid64_acosh(x) -> u64;
        __bid64_atanh(x) -> u64;
        __bid64_erf(x) -> u64;
        __bid64_erfc(x) -> u64;
        __bid64_tgamma(x) -> u64;
        __bid64_lgamma(x) -> u64;
        __bid64_fmod(x, y) -> u64;
        __bid64_rem(x, y) -> u64;
        __bid64_fdim(x, y) -> u64;
        __bid64_nextafter(x, y) -> u64;
        __bid64_minnum(x, y) -> u64;
        __bid64_minnum_mag(x, y) -> u64;
        __bid64_maxnum(x, y) -> u64;
        __bid64_maxnum_mag(x, y) -> u64;
        __bid64_copySign(x, y) -> u64;
        __bid64_quantize(x, y) -> u64;
        __bid64_quantum(x) -> u64;
        __bid64_quantexp(x) -> c_int;
        __bid64_logb(x) -> u64;
        __bid64_ilogb(x) -> c_int;
        __bid64_to_binary32(x) -> f32;
        __bid64_class(x) -> c_int;
        __bid64_isSigned(x) -> c_int;
        __bid64_isSubnormal(x) -> c_int;
        __bid64_isSignaling(x) -> c_int;
        __bid64_isCanonical(x) -> c_int;
        __bid64_sameQuantum(x, y) -> c_int;
        __bid64_totalOrder(x, y) -> c_int;
        __bid64_totalOrderMag(x, y) -> c_int;
        __bid64_quiet_ordered(x, y) -> c_int;
        __bid64_quiet_unordered(x, y) -> c_int;
        __bid64_quiet_greater_unordered(x, y) -> c_int;
        __bid64_quiet_less_unordered(x, y) -> c_int;
        __bid64_quiet_not_greater(x, y) -> c_int;
        __bid64_quiet_not_less(x, y) -> c_int;
    }
}

/// IEEE 754 class of a number, see [`Decimal64Math::classify`].
#[allow(missing_docs)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DecimalClass {
    SignalingNan,
    QuietNan,
    NegativeInfinity,
    NegativeNormal,
    NegativeSubnormal,
    NegativeZero,
    PositiveZero,
    PositiveSubnormal,
    PositiveNormal,
    PositiveInfinity,
}

/// In the order of `class_types` in bid_functions.h.
const CLASSES: [DecimalClass; 10] = [
    DecimalClass::SignalingNan,
    DecimalClass::QuietNan,
    DecimalClass::NegativeInfinity,
    DecimalClass::NegativeNormal,
    DecimalClass::NegativeSubnormal,
    DecimalClass::NegativeZero,
    DecimalClass::PositiveZero,
    DecimalClass::PositiveSubnormal,
    DecimalClass::PositiveNormal,
    DecimalClass::PositiveInfinity,
];

trait FromNative<T> {
    fn from_native(value: T) -> Self;
}

impl FromNative<u64> for Decimal64 {
    fn from_native(value: u64) -> Self {
        Decimal64::from_bits(value)
    }
}

impl FromNative<i32> for bool {
    fn from_native(value: i32) -> Self {
        value != 0
    }
}

impl FromNative<i32> for i32 {
    fn from_native(value: i32) -> Self {
        value
    }
}

impl FromNative<f32> for f32 {
    fn from_native(value: f32) -> Self {
        value
    }
}

impl FromNative<i32> for DecimalClass {
    fn from_native(value: i32) -> Self {
        CLASSES[value as usize]
    }
}

macro_rules! functions {
    ($($(#[$doc:meta])* $method:ident($($arg:ident),*) -> $result:ty = $native:ident;)*) => {
        /// Adds mathematical functions to [`Decimal64`].
        ///
        /// Results are rounded to nearest. Invalid arguments yield NaN.
        #[allow(clippy::wrong_self_convention)] // `Decimal64` is `Copy`.
        pub trait Decimal64Math: Sized {
            $($(#[$doc])* #[must_use] fn $method(self $(, $arg: Self)*) -> $result;)*
        }

        impl Decimal64Math for Decimal64 {
            $(
                fn $method(self $(, $arg: Self)*) -> $result {
                    // SAFETY: pure functions of plain integers, all mutable state is thread-local.
                    FromNative::from_native(unsafe { ffi::$native(self.to_bits() $(, $arg.to_bits())*) })
                }
            )*
        }
    };
}

functions! {
    /// `e^self`
    exp() -> Decimal64 = __bid64_exp;
    /// `2^self`
    exp2() -> Decimal64 = __bid64_exp2;
    /// `10^self`
    exp10() -> Decimal64 = __bid64_exp10;
    /// `e^self - 1`, accurate for small values.
    exp_m1() -> Decimal64 = __bid64_expm1;
    /// Natural logarithm.
    ln() -> Decimal64 = __bid64_log;
    /// Base 2 logarithm.
    log2() -> Decimal64 = __bid64_log2;
    /// Base 10 logarithm.
    log10() -> Decimal64 = __bid64_log10;
    /// `ln(1 + self)`, accurate for small values.
    ln_1p() -> Decimal64 = __bid64_log1p;
    /// `self^exponent`
    pow(exponent) -> Decimal64 = __bid64_pow;
    /// Square root.
    sqrt() -> Decimal64 = __bid64_sqrt;
    /// Cube root.
    cbrt() -> Decimal64 = __bid64_cbrt;
    /// `sqrt(self^2 + other^2)`
    hypot(other) -> Decimal64 = __bid64_hypot;

    /// Sine of an angle in radians.
    sin() -> Decimal64 = __bid64_sin;
    /// Cosine of an angle in radians.
    cos() -> Decimal64 = __bid64_cos;
    /// Tangent of an angle in radians.
    tan() -> Decimal64 = __bid64_tan;
    /// Arcsine, in `[-pi/2, pi/2]`.
    asin() -> Decimal64 = __bid64_asin;
    /// Arccosine, in `[0, pi]`.
    acos() -> Decimal64 = __bid64_acos;
    /// Arctangent, in `[-pi/2, pi/2]`.
    atan() -> Decimal64 = __bid64_atan;
    /// Angle of the point `(x, self)`, in `[-pi, pi]`.
    atan2(x) -> Decimal64 = __bid64_atan2;
    /// Hyperbolic sine.
    sinh() -> Decimal64 = __bid64_sinh;
    /// Hyperbolic cosine.
    cosh() -> Decimal64 = __bid64_cosh;
    /// Hyperbolic tangent.
    tanh() -> Decimal64 = __bid64_tanh;
    /// Inverse hyperbolic sine.
    asinh() -> Decimal64 = __bid64_asinh;
    /// Inverse hyperbolic cosine.
    acosh() -> Decimal64 = __bid64_acosh;
    /// Inverse hyperbolic tangent.
    atanh() -> Decimal64 = __bid64_atanh;

    /// Error function.
    erf() -> Decimal64 = __bid64_erf;
    /// Complementary error function.
    erfc() -> Decimal64 = __bid64_erfc;
    /// Gamma function.
    gamma() -> Decimal64 = __bid64_tgamma;
    /// Natural logarithm of the absolute value of the gamma function.
    ln_gamma() -> Decimal64 = __bid64_lgamma;

    /// Remainder of the division truncated towards zero, like `%` for `f64`.
    fmod(divisor) -> Decimal64 = __bid64_fmod;
    /// IEEE 754 remainder: the quotient is rounded to the nearest integer.
    ieee_remainder(divisor) -> Decimal64 = __bid64_rem;
    /// `max(self - other, 0)`
    positive_difference(other) -> Decimal64 = __bid64_fdim;
    /// The next representable value in the direction of `other`.
    next_after(other) -> Decimal64 = __bid64_nextafter;
    /// The smaller value. A quiet NaN operand is ignored, unlike in `Decimal64::min`.
    min_num(other) -> Decimal64 = __bid64_minnum;
    /// The value with the smaller magnitude. A quiet NaN operand is ignored.
    min_num_mag(other) -> Decimal64 = __bid64_minnum_mag;
    /// The larger value. A quiet NaN operand is ignored, unlike in `Decimal64::max`.
    max_num(other) -> Decimal64 = __bid64_maxnum;
    /// The value with the larger magnitude. A quiet NaN operand is ignored.
    max_num_mag(other) -> Decimal64 = __bid64_maxnum_mag;
    /// The magnitude of `self` with the sign of `other`.
    copy_sign(other) -> Decimal64 = __bid64_copySign;

    /// Rounds to the same exponent as `other`, ties to even. NaN if the result does not fit.
    quantize(other) -> Decimal64 = __bid64_quantize;
    /// One unit in the last place of the representation: `10^exponent`.
    quantum() -> Decimal64 = __bid64_quantum;
    /// The exponent of the representation. `i32::MIN` for NaN and infinities.
    quantum_exponent() -> i32 = __bid64_quantexp;
    /// Returns `true` if both representations have the same exponent.
    is_same_quantum(other) -> bool = __bid64_sameQuantum;
    /// The exponent of the leading digit, as a decimal.
    logb() -> Decimal64 = __bid64_logb;
    /// The exponent of the leading digit.
    ilogb() -> i32 = __bid64_ilogb;
    /// Converts to the nearest `f32` with a single rounding, unlike `Decimal64::to_f32`.
    to_binary32() -> f32 = __bid64_to_binary32;

    /// The IEEE 754 class of the value.
    classify() -> DecimalClass = __bid64_class;
    /// Returns `true` if the sign bit is set, including negative zero and NaN.
    is_sign_negative() -> bool = __bid64_isSigned;
    /// Returns `true` for nonzero values below the normal range.
    is_subnormal() -> bool = __bid64_isSubnormal;
    /// Returns `true` for signaling NaN.
    is_signaling() -> bool = __bid64_isSignaling;
    /// Returns `true` if the encoding is canonical in terms of IEEE 754, which is unrelated to
    /// `Decimal64::canonize`.
    is_canonical() -> bool = __bid64_isCanonical;
    /// IEEE 754 `totalOrder(self, other)`, which also orders different encodings of equal values.
    is_total_order(other) -> bool = __bid64_totalOrder;
    /// IEEE 754 `totalOrderMag(self, other)`, the same for absolute values.
    is_total_order_mag(other) -> bool = __bid64_totalOrderMag;

    /// Returns `true` if neither value is NaN.
    is_ordered(other) -> bool = __bid64_quiet_ordered;
    /// Returns `true` if either value is NaN.
    is_unordered(other) -> bool = __bid64_quiet_unordered;
    /// `self > other`, or either value is NaN.
    is_greater_or_unordered(other) -> bool = __bid64_quiet_greater_unordered;
    /// `self < other`, or either value is NaN.
    is_less_or_unordered(other) -> bool = __bid64_quiet_less_unordered;
    /// Negation of `self > other`: `true` if either value is NaN.
    is_not_greater(other) -> bool = __bid64_quiet_not_greater;
    /// Negation of `self < other`: `true` if either value is NaN.
    is_not_less(other) -> bool = __bid64_quiet_not_less;
}
