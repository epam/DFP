use crate::bid::{add, base, binary64, cast, cmp, div, fma, min_max, misc, mul, round, utils};
use crate::RoundingMode;

const SIGN_BIT: u64 = 1 << 63;
const EXPONENT_BIAS: i32 = 398;
const NEAREST: i32 = base::BID_ROUNDING_TO_NEAREST;

/// A 64-bit decimal floating-point number (IEEE 754-2008 Decimal64, BID encoding).
///
/// The representation is the same 64-bit pattern that the Java, .NET and C versions of DFP use, see
/// [`from_bits`](Self::from_bits) and [`to_bits`](Self::to_bits).
///
/// # Equality and ordering
///
/// `==`, `<`, [`Ord`] and [`Hash`](std::hash::Hash) follow Java's `Decimal64.equals`, `compareTo` and
/// `hashCode`: they compare arithmetic values regardless of encoding (`1.0 == 1.00`, `-0 == 0`), and
/// all NaNs are equal to each other and greater than everything else. That makes the type usable as a
/// map key and sortable. The IEEE 754 comparisons, where NaN is unordered, are available as
/// [`is_equal`](Self::is_equal), [`is_less`](Self::is_less) and so on.
///
/// # Panics
///
/// Arithmetic never panics: it overflows to infinity and yields NaN for invalid operations. The few
/// methods that reject their arguments say so in their documentation.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Decimal64(u64);

impl Decimal64 {
    /// Not-a-Number (quiet).
    pub const NAN: Self = Self(0x7C00_0000_0000_0000);
    /// Positive infinity.
    pub const INFINITY: Self = Self(0x7800_0000_0000_0000);
    /// Negative infinity.
    pub const NEG_INFINITY: Self = Self(0xF800_0000_0000_0000);
    /// The largest finite value, `9999999999999999E+369`.
    pub const MAX: Self = Self(0x77FB_86F2_6FC0_FFFF);
    /// The smallest finite value, `-9999999999999999E+369`.
    pub const MIN: Self = Self(0xF7FB_86F2_6FC0_FFFF);
    /// The smallest positive value, `1E-398`.
    pub const MIN_POSITIVE: Self = Self(0x0000_0000_0000_0001);
    /// The largest negative value, `-1E-398`.
    pub const MAX_NEGATIVE: Self = Self(0x8000_0000_0000_0001);

    /// `0`
    pub const ZERO: Self = Self::from_i32(0);
    /// `1`
    pub const ONE: Self = Self::from_i32(1);
    /// `2`
    pub const TWO: Self = Self::from_i32(2);
    /// `10`
    pub const TEN: Self = Self::from_i32(10);
    /// `100`
    pub const HUNDRED: Self = Self::from_i32(100);
    /// `1_000`
    pub const THOUSAND: Self = Self::from_i32(1_000);
    /// `1_000_000`
    pub const MILLION: Self = Self::from_i32(1_000_000);
    /// `0.1`
    pub const ONE_TENTH: Self = Self(((EXPONENT_BIAS - 1) as u64) << 53 | 1);
    /// `0.01`
    pub const ONE_HUNDREDTH: Self = Self(((EXPONENT_BIAS - 2) as u64) << 53 | 1);

    /// The NaN payload that DFP for Java and .NET use to encode a `null` reference.
    ///
    /// It only matters when exchanging raw bits with those platforms; in Rust prefer
    /// `Option<Decimal64>`, see [`non_null`](Self::non_null).
    pub const NULL: Self = Self(0xFFFF_FFFF_FFFF_FF80);

    /// Number of significant decimal digits that the format can store.
    pub const MAX_SIGNIFICAND_DIGITS: u32 = 16;
    /// The largest exponent of a normalized value.
    pub const MAX_EXPONENT: i32 = base::MAX_EXPONENT;
    /// The smallest exponent of a normalized value.
    pub const MIN_EXPONENT: i32 = base::MIN_EXPONENT;

    // ---- Raw representation

    /// Reinterprets 64 bits as a decimal. Java's `long` maps to it as `from_bits(value as u64)`.
    #[inline]
    #[must_use]
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// The underlying 64 bits, the value of Java's `toUnderlying` as unsigned.
    ///
    /// Two decimals are identical, in terms of Java's `isIdentical`, when their bits are equal.
    #[inline]
    #[must_use]
    pub const fn to_bits(self) -> u64 {
        self.0
    }

    #[inline]
    pub(crate) const fn raw(self) -> i64 {
        self.0 as i64
    }

    #[inline]
    pub(crate) const fn from_raw(raw: i64) -> Self {
        Self(raw as u64)
    }

    /// Returns `true` for the dedicated [`NULL`](Self::NULL) bit pattern.
    #[inline]
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.0 == Self::NULL.0
    }

    /// Converts the [`NULL`](Self::NULL) bit pattern to `None`.
    #[inline]
    #[must_use]
    pub const fn non_null(self) -> Option<Self> {
        if self.is_null() {
            None
        } else {
            Some(self)
        }
    }

    // ---- Conversion from numbers

    /// Converts an integer exactly.
    #[inline]
    #[must_use]
    pub const fn from_i32(value: i32) -> Self {
        let sign = if value < 0 { SIGN_BIT } else { 0 };
        Self(sign | (EXPONENT_BIAS as u64) << 53 | value.unsigned_abs() as u64)
    }

    /// Converts an integer, rounding to 16 significant digits (ties to even) if needed.
    #[must_use]
    pub fn from_i64(value: i64) -> Self {
        Self::from_raw(cast::bid64_from_int64(value, NEAREST))
    }

    /// Computes `mantissa / 10^digits`.
    ///
    /// ```
    /// # use deltix_dfp::Decimal64;
    /// assert_eq!(Decimal64::from_fixed_point(1230, 3).to_string(), "1.23");
    /// ```
    #[must_use]
    pub fn from_fixed_point(mantissa: i64, digits: i32) -> Self {
        Self::from_raw(utils::from_fixed_point(mantissa, digits))
    }

    /// A faster [`from_fixed_point`](Self::from_fixed_point) for 32-bit mantissas.
    #[must_use]
    pub fn from_fixed_point_i32(mantissa: i32, digits: i32) -> Self {
        Self::from_raw(base::from_fixed_point32(mantissa, digits))
    }

    /// Computes `unscaled / 10^scale`, rounding to 16 significant digits (ties away from zero).
    ///
    /// This is the counterpart of `fromBigDecimal`: the arguments are the unscaled value and the scale
    /// of a Java `BigDecimal`.
    #[must_use]
    pub fn from_scaled(unscaled: i128, scale: i32) -> Self {
        let sign = if unscaled < 0 { i64::MIN } else { 0 };
        let mut coefficient = unscaled.unsigned_abs();
        let mut exponent = EXPONENT_BIAS.saturating_sub(scale);
        // `pack` rounds by the most significant discarded digit, so the lower ones can be dropped here.
        while coefficient > i64::MAX as u128 {
            coefficient /= 10;
            exponent = exponent.saturating_add(1);
        }
        // Far outside of the representable range anyway, but safe for the arithmetic inside `pack`.
        let exponent = exponent.clamp(-10_000, 10_000);
        Self::from_raw(base::pack(sign, exponent, coefficient as i64, NEAREST))
    }

    /// Like [`from_scaled`](Self::from_scaled), but returns `None` if the value is not representable
    /// exactly.
    #[must_use]
    pub fn from_scaled_exact(unscaled: i128, scale: i32) -> Option<Self> {
        fn normalize(mut coefficient: u128, mut scale: i64) -> (u128, i64) {
            if coefficient == 0 {
                return (0, 0);
            }
            while coefficient % 10 == 0 {
                coefficient /= 10;
                scale -= 1;
            }
            (coefficient, scale)
        }

        let result = Self::from_scaled(unscaled, scale);
        let actual = u128::from(result.unscaled_value()?.unsigned_abs());
        let exact = normalize(actual, i64::from(result.scale()?))
            == normalize(unscaled.unsigned_abs(), i64::from(scale));
        exact.then_some(result)
    }

    /// Converts a binary floating-point number to the nearest decimal.
    #[must_use]
    pub fn from_f64(value: f64) -> Self {
        Self::from_raw(utils::from_double(value))
    }

    /// Converts a binary floating-point number that stands for a decimal one.
    ///
    /// Unlike [`from_f64`](Self::from_f64), it prefers a shorter mantissa as long as the result still
    /// converts back to exactly the same `f64`. Use it for values such as prices that were decimal
    /// before they were stored as binary.
    ///
    /// ```
    /// # use deltix_dfp::Decimal64;
    /// let x = 0.531006278913499;
    /// assert_eq!(Decimal64::from_f64(x).to_string(), "0.5310062789134991");
    /// assert_eq!(Decimal64::from_decimal_f64(x).to_string(), "0.531006278913499");
    /// ```
    #[must_use]
    pub fn from_decimal_f64(value: f64) -> Self {
        Self::from_raw(base::from_decimal_double(value))
    }

    // ---- Conversion to numbers

    /// Converts to the nearest binary floating-point number.
    #[must_use]
    pub fn to_f64(self) -> f64 {
        binary64::bid64_to_binary64(self.raw(), NEAREST)
    }

    /// Converts to `f32` through [`to_f64`](Self::to_f64).
    #[must_use]
    pub fn to_f32(self) -> f32 {
        self.to_f64() as f32
    }

    /// Converts to an integer, discarding the fractional part.
    ///
    /// NaN, infinities and values outside of the `i64` range yield `i64::MIN`.
    #[must_use]
    pub fn to_i64(self) -> i64 {
        cast::bid64_to_int64_xint(self.raw())
    }

    /// Converts to [`i64`](Self::to_i64) and keeps the low 32 bits, like Java's `toInt`.
    #[must_use]
    pub fn to_i32(self) -> i32 {
        self.to_i64() as i32
    }

    /// Computes `self * 10^digits` as an integer, discarding the fractional part.
    ///
    /// Values that do not fit yield `i64::MIN`, as in [`to_i64`](Self::to_i64).
    #[must_use]
    pub fn to_fixed_point(self, digits: i32) -> i64 {
        self.scale_by_power_of_ten(digits).to_i64()
    }

    /// The integer coefficient, such that the value is `unscaled_value / 10^scale`. `None` for NaN and
    /// infinities.
    #[must_use]
    pub fn unscaled_value(self) -> Option<i64> {
        let (coefficient, _) = self.parts()?;
        Some(if self.0 & SIGN_BIT != 0 {
            -coefficient
        } else {
            coefficient
        })
    }

    /// The decimal scale, see [`unscaled_value`](Self::unscaled_value). `None` for NaN and infinities.
    #[must_use]
    pub fn scale(self) -> Option<i32> {
        self.parts().map(|(_, exponent)| -exponent)
    }

    /// Coefficient and unbiased exponent of a finite value.
    pub(crate) fn parts(self) -> Option<(i64, i32)> {
        if !self.is_finite() {
            return None;
        }
        let value = self.raw();
        let (coefficient, biased_exponent) = if base::is_special(value) {
            let c = (value & base::LARGE_COEFFICIENT_MASK) | base::LARGE_COEFFICIENT_HIGH_BIT;
            // Non-canonical encodings represent zero.
            let c = if c > base::MAX_COEFFICIENT { 0 } else { c };
            (c, (self.0 >> base::EXPONENT_SHIFT_LARGE) as i32)
        } else {
            (
                value & base::SMALL_COEFFICIENT_MASK,
                (self.0 >> base::EXPONENT_SHIFT_SMALL) as i32,
            )
        };
        Some((
            coefficient,
            (biased_exponent & base::EXPONENT_MASK) - EXPONENT_BIAS,
        ))
    }

    // ---- Classification

    /// Returns `true` for NaN, including [`NULL`](Self::NULL).
    #[inline]
    #[must_use]
    pub fn is_nan(self) -> bool {
        base::is_na_n(self.raw())
    }

    /// Returns `true` for positive or negative infinity.
    #[inline]
    #[must_use]
    pub fn is_infinite(self) -> bool {
        base::is_infinity(self.raw())
    }

    /// Returns `true` for positive infinity.
    #[inline]
    #[must_use]
    pub fn is_positive_infinity(self) -> bool {
        base::is_positive_infinity(self.raw())
    }

    /// Returns `true` for negative infinity.
    #[inline]
    #[must_use]
    pub fn is_negative_infinity(self) -> bool {
        base::is_negative_infinity(self.raw())
    }

    /// Returns `true` unless the value is NaN or infinite.
    #[inline]
    #[must_use]
    pub fn is_finite(self) -> bool {
        base::is_finite(self.raw())
    }

    /// Returns `true` unless the value is zero, subnormal, infinite or NaN.
    #[must_use]
    pub fn is_normal(self) -> bool {
        cmp::bid64_is_normal(self.raw())
    }

    /// Returns `true` for positive and negative zero.
    #[inline]
    #[must_use]
    pub fn is_zero(self) -> bool {
        cmp::bid64_is_zero(self.raw())
    }

    /// `self > 0`; `false` for NaN.
    #[inline]
    #[must_use]
    pub fn is_positive(self) -> bool {
        cmp::is_positive(self.raw())
    }

    /// `self < 0`; `false` for NaN.
    #[inline]
    #[must_use]
    pub fn is_negative(self) -> bool {
        cmp::is_negative(self.raw())
    }

    /// `self <= 0`; `false` for NaN.
    #[inline]
    #[must_use]
    pub fn is_non_positive(self) -> bool {
        cmp::is_non_positive(self.raw())
    }

    /// `self >= 0`; `false` for NaN.
    #[inline]
    #[must_use]
    pub fn is_non_negative(self) -> bool {
        cmp::is_non_negative(self.raw())
    }

    // ---- IEEE 754 comparison

    /// IEEE 754 equality: `false` if either operand is NaN.
    #[must_use]
    pub fn is_equal(self, other: Self) -> bool {
        cmp::bid64_quiet_equal(self.raw(), other.raw())
    }

    /// Negation of [`is_equal`](Self::is_equal): `true` if either operand is NaN.
    #[must_use]
    pub fn is_not_equal(self, other: Self) -> bool {
        cmp::bid64_quiet_not_equal(self.raw(), other.raw())
    }

    /// IEEE 754 less-than: `false` if either operand is NaN.
    #[must_use]
    pub fn is_less(self, other: Self) -> bool {
        cmp::bid64_quiet_less(self.raw(), other.raw())
    }

    /// IEEE 754 less-or-equal: `false` if either operand is NaN.
    #[must_use]
    pub fn is_less_or_equal(self, other: Self) -> bool {
        cmp::bid64_quiet_less_equal(self.raw(), other.raw())
    }

    /// IEEE 754 greater-than: `false` if either operand is NaN.
    #[must_use]
    pub fn is_greater(self, other: Self) -> bool {
        cmp::bid64_quiet_greater(self.raw(), other.raw())
    }

    /// IEEE 754 greater-or-equal: `false` if either operand is NaN.
    #[must_use]
    pub fn is_greater_or_equal(self, other: Self) -> bool {
        cmp::bid64_quiet_greater_equal(self.raw(), other.raw())
    }

    /// The smaller operand. NaN if either operand is NaN, unlike `f64::min`.
    #[must_use]
    pub fn min(self, other: Self) -> Self {
        Self::from_raw(min_max::bid64_min_fix_nan(self.raw(), other.raw()))
    }

    /// The larger operand. NaN if either operand is NaN, unlike `f64::max`.
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        Self::from_raw(min_max::bid64_max_fix_nan(self.raw(), other.raw()))
    }

    // ---- Arithmetic

    /// The absolute value.
    #[inline]
    #[must_use]
    pub fn abs(self) -> Self {
        Self(self.0 & !SIGN_BIT)
    }

    #[inline]
    pub(crate) fn negate(self) -> Self {
        Self(self.0 ^ SIGN_BIT)
    }

    pub(crate) fn add_impl(self, other: Self) -> Self {
        Self::from_raw(add::bid64_add(self.raw(), other.raw()))
    }

    pub(crate) fn sub_impl(self, other: Self) -> Self {
        Self::from_raw(add::bid64_sub(self.raw(), other.raw()))
    }

    pub(crate) fn mul_impl(self, other: Self) -> Self {
        Self::from_raw(mul::bid64_mul(self.raw(), other.raw()))
    }

    pub(crate) fn div_impl(self, other: Self) -> Self {
        Self::from_raw(div::bid64_div(self.raw(), other.raw()))
    }

    /// Multiplies by an integer.
    #[must_use]
    pub fn mul_i64(self, factor: i64) -> Self {
        self * Self::from_i64(factor)
    }

    /// Divides by an integer.
    #[must_use]
    pub fn div_i64(self, divisor: i64) -> Self {
        self / Self::from_i64(divisor)
    }

    /// Computes `self * factor + addend` with a single rounding.
    #[must_use]
    pub fn mul_add(self, factor: Self, addend: Self) -> Self {
        Self::from_raw(fma::bid64_fma(self.raw(), factor.raw(), addend.raw()))
    }

    /// Computes `self * 10^n`.
    #[must_use]
    pub fn scale_by_power_of_ten(self, n: i32) -> Self {
        Self::from_raw(misc::bid64_scalbn(self.raw(), n))
    }

    /// The arithmetic mean of two values.
    #[must_use]
    pub fn average(self, other: Self) -> Self {
        Self::from_raw(div::mean2(self.raw(), other.raw()))
    }

    // ---- Rounding

    /// Rounds up to an integer.
    #[must_use]
    pub fn ceil(self) -> Self {
        Self::from_raw(round::bid64_round_integral_positive(self.raw(), NEAREST))
    }

    /// Rounds down to an integer.
    #[must_use]
    pub fn floor(self) -> Self {
        Self::from_raw(round::bid64_round_integral_negative(self.raw(), NEAREST))
    }

    /// Discards the fractional part.
    #[must_use]
    pub fn trunc(self) -> Self {
        Self::from_raw(round::bid64_round_integral_zero(self.raw(), NEAREST))
    }

    /// Rounds to the nearest integer, ties away from zero.
    #[must_use]
    pub fn round(self) -> Self {
        Self::from_raw(round::bid64_round_integral_nearest_away(
            self.raw(),
            NEAREST,
        ))
    }

    /// Rounds to the nearest integer, ties to even.
    #[must_use]
    pub fn round_ties_even(self) -> Self {
        Self::from_raw(round::bid64_round_integral_nearest_even(
            self.raw(),
            NEAREST,
        ))
    }

    /// Rounds to `digits` digits after the decimal point; negative values round to tens, hundreds, etc.
    ///
    /// NaN and infinities are returned unchanged.
    ///
    /// # Panics
    ///
    /// With [`RoundingMode::Unnecessary`], if the value is not already rounded.
    #[must_use]
    pub fn round_to(self, digits: i32, mode: RoundingMode) -> Self {
        Self::from_raw(base::round(self.raw(), digits, mode))
    }

    /// Returns `true` if the value has no more than `digits` digits after the decimal point.
    ///
    /// Always `false` for NaN and infinities.
    #[must_use]
    pub fn is_rounded_to(self, digits: i32) -> bool {
        base::is_rounded(self.raw(), digits)
    }

    /// Rounds to a multiple of `1/r`, for example `r = 20` rounds to a multiple of `0.05`.
    ///
    /// It is faster and more precise than the `*_to_multiple` methods.
    ///
    /// ```
    /// # use deltix_dfp::{Decimal64, RoundingMode};
    /// let price: Decimal64 = "1.234".parse()?;
    /// assert_eq!(price.round_to_reciprocal(20, RoundingMode::HalfUp).to_string(), "1.25");
    /// # Ok::<(), deltix_dfp::ParseDecimal64Error>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If `r` is not positive, or if `mode` is [`RoundingMode::Unnecessary`] and the value is not
    /// already rounded.
    #[must_use]
    pub fn round_to_reciprocal(self, r: i32, mode: RoundingMode) -> Self {
        Self::from_raw(base::round_to_reciprocal(self.raw(), r, mode))
    }

    /// Returns `true` if the value is a multiple of `1/r`. Always `false` for NaN and infinities.
    ///
    /// # Panics
    ///
    /// If `r` is not positive.
    #[must_use]
    pub fn is_rounded_to_reciprocal(self, r: i32) -> bool {
        base::is_rounded_to_reciprocal(self.raw(), r)
    }

    fn to_multiple(self, multiple: Self, round: fn(Self) -> Self) -> Self {
        assert!(
            multiple.is_finite() && multiple.is_positive(),
            "Multiple must be a positive finite number."
        );
        if self.is_nan() {
            return self;
        }
        round(self / multiple) * multiple
    }

    /// Rounds up to a multiple of `multiple`.
    ///
    /// # Panics
    ///
    /// If `multiple` is not a positive finite number.
    #[must_use]
    pub fn ceil_to_multiple(self, multiple: Self) -> Self {
        self.to_multiple(multiple, Self::ceil)
    }

    /// Rounds down to a multiple of `multiple`.
    ///
    /// # Panics
    ///
    /// If `multiple` is not a positive finite number.
    #[must_use]
    pub fn floor_to_multiple(self, multiple: Self) -> Self {
        self.to_multiple(multiple, Self::floor)
    }

    /// Rounds to the nearest multiple of `multiple`, ties away from zero.
    ///
    /// ```
    /// # use deltix_dfp::Decimal64;
    /// let price: Decimal64 = "1.234".parse()?;
    /// assert_eq!(price.round_to_multiple("0.05".parse()?).to_string(), "1.25");
    /// # Ok::<(), deltix_dfp::ParseDecimal64Error>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If `multiple` is not a positive finite number.
    #[must_use]
    pub fn round_to_multiple(self, multiple: Self) -> Self {
        self.to_multiple(multiple, Self::round)
    }

    /// Rounds to the nearest multiple of `multiple`, ties to even.
    ///
    /// # Panics
    ///
    /// If `multiple` is not a positive finite number.
    #[must_use]
    pub fn round_ties_even_to_multiple(self, multiple: Self) -> Self {
        self.to_multiple(multiple, Self::round_ties_even)
    }

    /// Finds the shortest number in the neighbourhood of the value (experimental, like in Java).
    ///
    /// The mantissa, taken as a 16-digit integer, may move by at most `delta`. The candidate with the
    /// most trailing zeros is returned if it has at least `min_zeros_count` of them, otherwise the value
    /// is returned unchanged.
    ///
    /// ```
    /// # use deltix_dfp::Decimal64;
    /// let x = Decimal64::from_f64(720491.5510000001);
    /// assert_eq!(x.shorten_mantissa(4, 1).to_string(), "720491.551");
    /// ```
    ///
    /// # Panics
    ///
    /// If `delta` is outside of `0..=999_999_999_999_999` or `min_zeros_count` is negative.
    #[must_use]
    pub fn shorten_mantissa(self, delta: i64, min_zeros_count: i32) -> Self {
        Self::from_raw(base::shorten_mantissa(self.raw(), delta, min_zeros_count))
    }

    // ---- Special

    /// The smallest representable value that is greater than `self`.
    #[must_use]
    pub fn next_up(self) -> Self {
        Self::from_raw(misc::bid64_nextup(self.raw()))
    }

    /// The largest representable value that is less than `self`.
    #[must_use]
    pub fn next_down(self) -> Self {
        Self::from_raw(misc::bid64_nextdown(self.raw()))
    }

    /// The canonical encoding of the value: all equal values have the same canonical bits.
    ///
    /// Trailing zeros are removed from the mantissa, zeros become [`ZERO`](Self::ZERO), and NaNs become
    /// [`NAN`](Self::NAN).
    #[must_use]
    pub fn canonize(self) -> Self {
        if self.is_finite() {
            Self::from_raw(base::canonize_finite(self.raw()))
        } else if self.is_nan() {
            Self::NAN
        } else {
            Self(self.0 & Self::NEG_INFINITY.0)
        }
    }

    pub(crate) fn compare(self, other: Self) -> std::cmp::Ordering {
        cmp::compare(self.raw(), other.raw()).cmp(&0)
    }
}
