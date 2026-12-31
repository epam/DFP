use std::error::Error;
use std::fmt;
use std::str::FromStr;

use crate::bid::base::BID_ROUNDING_TO_NEAREST;
use crate::bid::parse::{
    bid64_from_string_char, bid64_from_string_string, BID_EXACT_STATUS, BID_INEXACT_EXCEPTION,
    BID_INVALID_FORMAT, BID_OVERFLOW_EXCEPTION, BID_UNDERFLOW_EXCEPTION,
};
use crate::bid::support::{is_whitespace, FloatingPointStatusFlag};
use crate::Decimal64;

/// The text is not a valid decimal number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseDecimal64Error(());

impl fmt::Display for ParseDecimal64Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid decimal number")
    }
}

impl Error for ParseDecimal64Error {}

/// Tells how faithfully a parsed value represents the text, the counterpart of `Decimal64Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseStatus(i32);

impl ParseStatus {
    /// The value was parsed without rounding.
    #[must_use]
    pub fn is_exact(self) -> bool {
        self.0 == BID_EXACT_STATUS
    }

    /// The value was rounded.
    #[must_use]
    pub fn is_inexact(self) -> bool {
        self.0 & BID_INEXACT_EXCEPTION != 0
    }

    /// The value is too large and became infinite.
    #[must_use]
    pub fn is_overflow(self) -> bool {
        self.0 & BID_OVERFLOW_EXCEPTION != 0
    }

    /// The value is too close to zero to be represented exactly.
    #[must_use]
    pub fn is_underflow(self) -> bool {
        self.0 & BID_UNDERFLOW_EXCEPTION != 0
    }

    /// The text is not a number.
    #[must_use]
    pub fn is_invalid_format(self) -> bool {
        self.0 & BID_INVALID_FORMAT != 0
    }
}

fn parse(text: &str, decimal_marks: &str) -> (Decimal64, ParseStatus) {
    let mut flags = FloatingPointStatusFlag::default();
    // The kernels trim whitespace too, but they cannot recognize multi-byte characters in UTF-8.
    let text = text.trim_matches(|c| u16::try_from(u32::from(c)).is_ok_and(is_whitespace));
    let value = if let [mark @ 0..=0x7F] = *decimal_marks.as_bytes() {
        let text = text.as_bytes();
        bid64_from_string_char(
            text,
            0,
            text.len() as i32,
            &mut flags,
            BID_ROUNDING_TO_NEAREST,
            u16::from(mark),
        )
    } else if decimal_marks.is_ascii() {
        let text = text.as_bytes();
        bid64_from_string_string(
            text,
            0,
            text.len() as i32,
            &mut flags,
            BID_ROUNDING_TO_NEAREST,
            decimal_marks.as_bytes(),
        )
    } else {
        let text: Vec<u16> = text.encode_utf16().collect();
        let marks: Vec<u16> = decimal_marks.encode_utf16().collect();
        bid64_from_string_string(
            text.as_slice(),
            0,
            text.len() as i32,
            &mut flags,
            BID_ROUNDING_TO_NEAREST,
            marks.as_slice(),
        )
    };
    (Decimal64::from_raw(value), ParseStatus(flags.status))
}

/// Accepts the same syntax as `Decimal64.parse` in Java.
///
/// That is an optional sign, digits with an optional `.`, and an optional exponent, or one of `Inf`,
/// `Infinity`, `NaN` and `SNaN` in any case. Surrounding whitespace is ignored. Extra digits are rounded
/// to the nearest representable value, ties to even.
impl FromStr for Decimal64 {
    type Err = ParseDecimal64Error;

    fn from_str(text: &str) -> Result<Decimal64, ParseDecimal64Error> {
        Decimal64::parse_with_marks(text, ".")
    }
}

impl Decimal64 {
    /// Parses a number that uses any character of `decimal_marks` as the decimal separator.
    ///
    /// ```
    /// # use deltix_dfp::Decimal64;
    /// let x = Decimal64::parse_with_marks("3,14", ".,")?;
    /// assert_eq!(x.to_string(), "3.14");
    /// # Ok::<(), deltix_dfp::ParseDecimal64Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// If the text is not a valid number.
    pub fn parse_with_marks(
        text: &str,
        decimal_marks: &str,
    ) -> Result<Decimal64, ParseDecimal64Error> {
        let (value, status) = parse(text, decimal_marks);
        if status.is_invalid_format() {
            Err(ParseDecimal64Error(()))
        } else {
            Ok(value)
        }
    }

    /// Parses a number and reports whether it was rounded, the counterpart of Java's
    /// `tryParse(..., Decimal64Status)`. The value is NaN if the text is invalid.
    ///
    /// As in Java, digits lost to rounding are **not** reported if the text has an exponent: the status
    /// of `12345678901234567.8e0` is exact.
    #[must_use]
    pub fn parse_with_status(text: &str, decimal_marks: &str) -> (Decimal64, ParseStatus) {
        parse(text, decimal_marks)
    }
}
