use std::fmt::{self, Write};

use crate::{Decimal64, RoundingMode};

/// Text layout of a decimal number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatStyle {
    /// The shortest plain notation, `5` or `0.25`. Java's `toString`.
    Plain,
    /// Plain notation with at least one digit after the decimal mark, `5.0`. Java's `toFloatString`.
    Float,
    /// All 16 digits and an exponent, `5.000000000000000e+000`. Java's `toScientificString`.
    Scientific,
}

/// Displays a decimal with a given style and decimal mark, see [`Decimal64::formatted`].
#[derive(Clone, Copy, Debug)]
pub struct FormattedDecimal64 {
    value: Decimal64,
    style: FormatStyle,
    decimal_mark: char,
}

const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Writes `count` zeros.
fn write_zeros(out: &mut dyn Write, mut count: usize) -> fmt::Result {
    while count > ZEROS.len() {
        out.write_str(ZEROS)?;
        count -= ZEROS.len();
    }
    out.write_str(&ZEROS[..count])
}

/// Decimal digits of a positive coefficient, without leading zeros.
struct Digits {
    buffer: [u8; 16],
    start: usize,
}

impl Digits {
    fn new(mut coefficient: i64) -> Digits {
        let mut buffer = [0; 16];
        let mut start = buffer.len();
        while coefficient > 0 {
            start -= 1;
            buffer[start] = b'0' + (coefficient % 10) as u8;
            coefficient /= 10;
        }
        Digits { buffer, start }
    }

    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.buffer[self.start..]).expect("digits are ASCII")
    }
}

fn special_name(value: Decimal64) -> Option<&'static str> {
    if value.is_null() {
        Some("null")
    } else if value.is_nan() {
        Some("NaN")
    } else if value.is_infinite() {
        Some("Infinity")
    } else {
        None
    }
}

/// Writes the absolute value of a finite number.
fn write_plain(
    out: &mut dyn Write,
    value: Decimal64,
    decimal_mark: char,
    min_fraction: usize,
) -> fmt::Result {
    let (coefficient, exponent) = value.parts().expect("finite value");
    let digits = Digits::new(coefficient);
    let digits = digits.as_str();
    let mut fraction_length = 0;
    if coefficient == 0 {
        out.write_char('0')?;
    } else if exponent >= 0 {
        out.write_str(digits)?;
        write_zeros(out, exponent as usize)?;
    } else {
        let scale = exponent.unsigned_abs() as usize;
        let (integer, fraction) = digits.split_at(digits.len().saturating_sub(scale));
        out.write_str(if integer.is_empty() { "0" } else { integer })?;
        let leading_zeros = scale - fraction.len();
        let fraction = fraction.trim_end_matches('0');
        if !fraction.is_empty() {
            out.write_char(decimal_mark)?;
            write_zeros(out, leading_zeros)?;
            out.write_str(fraction)?;
            fraction_length = leading_zeros + fraction.len();
        }
    }
    if fraction_length < min_fraction {
        if fraction_length == 0 {
            out.write_char(decimal_mark)?;
        }
        write_zeros(out, min_fraction - fraction_length)?;
    }
    Ok(())
}

/// Writes the absolute value of a finite number.
fn write_scientific(out: &mut dyn Write, value: Decimal64, decimal_mark: char) -> fmt::Result {
    let (coefficient, exponent) = value.parts().expect("finite value");
    let digits = Digits::new(coefficient);
    let digits = if coefficient == 0 {
        "0"
    } else {
        digits.as_str()
    };
    let exponent = if coefficient == 0 {
        0
    } else {
        exponent + digits.len() as i32 - 1
    };
    let (first, rest) = digits.split_at(1);
    out.write_str(first)?;
    out.write_char(decimal_mark)?;
    out.write_str(rest)?;
    write_zeros(out, 16 - digits.len())?;
    let sign = if exponent < 0 { '-' } else { '+' };
    write!(out, "e{sign}{:03}", exponent.abs())
}

fn is_signed(value: Decimal64) -> bool {
    // Java prints negative zero without the sign.
    value.is_negative()
}

/// Counts characters instead of writing them.
struct Counter(usize);

impl Write for Counter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0 += s.chars().count();
        Ok(())
    }
}

/// Applies the sign, width, fill and alignment options of the formatter.
fn write_number(
    f: &mut fmt::Formatter<'_>,
    value: Decimal64,
    write: &dyn Fn(&mut dyn Write) -> fmt::Result,
) -> fmt::Result {
    let sign = if is_signed(value) {
        "-"
    } else if f.sign_plus() {
        "+"
    } else {
        ""
    };
    let Some(width) = f.width() else {
        f.write_str(sign)?;
        return write(f);
    };
    let mut counter = Counter(sign.len());
    write(&mut counter)?;
    let padding = width.saturating_sub(counter.0);
    if f.sign_aware_zero_pad() {
        f.write_str(sign)?;
        write_zeros(f, padding)?;
        return write(f);
    }
    let left = match f.align() {
        Some(fmt::Alignment::Left) => 0,
        Some(fmt::Alignment::Center) => padding / 2,
        Some(fmt::Alignment::Right) | None => padding,
    };
    let fill = f.fill();
    for _ in 0..left {
        f.write_char(fill)?;
    }
    f.write_str(sign)?;
    write(f)?;
    for _ in left..padding {
        f.write_char(fill)?;
    }
    Ok(())
}

fn write_special(f: &mut fmt::Formatter<'_>, value: Decimal64, name: &str) -> fmt::Result {
    if value.is_negative_infinity() {
        f.pad("-Infinity")
    } else {
        f.pad(name)
    }
}

impl fmt::Display for FormattedDecimal64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = special_name(self.value) {
            return write_special(f, self.value, name);
        }
        if self.style == FormatStyle::Scientific {
            return write_number(f, self.value, &|out| {
                write_scientific(out, self.value, self.decimal_mark)
            });
        }
        let (value, min_fraction) = match f.precision() {
            Some(p) => {
                let digits = i32::try_from(p).unwrap_or(i32::MAX);
                (self.value.round_to(digits, RoundingMode::HalfUp), p)
            }
            None => (self.value, usize::from(self.style == FormatStyle::Float)),
        };
        write_number(f, value, &|out| {
            write_plain(out, value, self.decimal_mark, min_fraction)
        })
    }
}

/// Formats like Java's `toString`: plain notation without trailing zeros.
///
/// The usual width, fill, alignment and sign options are supported. A precision, as in `{:.2}`, rounds
/// half away from zero and keeps trailing zeros.
///
/// ```
/// # use deltix_dfp::Decimal64;
/// let x: Decimal64 = "2.50".parse()?;
/// assert_eq!(format!("{x}"), "2.5");
/// assert_eq!(format!("{x:.2}"), "2.50");
/// assert_eq!(format!("{x:>8}"), "     2.5");
/// # Ok::<(), deltix_dfp::ParseDecimal64Error>(())
/// ```
impl fmt::Display for Decimal64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.formatted(FormatStyle::Plain, '.').fmt(f)
    }
}

/// Same as [`Display`](fmt::Display).
impl fmt::Debug for Decimal64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// Formats like Java's `toScientificString`, see [`FormatStyle::Scientific`].
impl fmt::LowerExp for Decimal64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.formatted(FormatStyle::Scientific, '.'), f)
    }
}

impl Decimal64 {
    /// Returns an object that displays the number with the given style and decimal mark.
    ///
    /// Together with `write!` it covers Java's `appendTo` family without allocating.
    ///
    /// ```
    /// # use deltix_dfp::{Decimal64, FormatStyle};
    /// let x: Decimal64 = "1234.5".parse()?;
    /// assert_eq!(x.formatted(FormatStyle::Plain, ',').to_string(), "1234,5");
    /// # Ok::<(), deltix_dfp::ParseDecimal64Error>(())
    /// ```
    #[must_use]
    pub fn formatted(self, style: FormatStyle, decimal_mark: char) -> FormattedDecimal64 {
        FormattedDecimal64 {
            value: self,
            style,
            decimal_mark,
        }
    }

    /// Plain notation with at least one digit after the decimal point: `5.0`.
    #[must_use]
    pub fn to_float_string(self) -> String {
        self.formatted(FormatStyle::Float, '.').to_string()
    }

    /// Scientific notation with all 16 digits: `5.000000000000000e+000`.
    #[must_use]
    pub fn to_scientific_string(self) -> String {
        self.formatted(FormatStyle::Scientific, '.').to_string()
    }
}
