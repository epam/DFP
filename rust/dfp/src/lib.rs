//! Decimal floating-point arithmetic for Rust: the IEEE 754-2008 **Decimal64** format (BID encoding).
//!
//! This is a port of the pure Java implementation of [EPAM Deltix DFP](https://github.com/epam/DFP) and
//! produces bit-identical results. [`Decimal64`] is a `Copy` wrapper around `u64`, stores up to 16
//! significant decimal digits, and never allocates except when it returns a `String`.
//!
//! ```
//! use deltix_dfp::{Decimal64, RoundingMode};
//!
//! let price: Decimal64 = "123.45".parse()?;
//! let half = price / Decimal64::TWO;
//! assert_eq!(half.to_string(), "61.725");
//! assert_eq!(half.round_to(2, RoundingMode::HalfUp).to_string(), "61.73");
//!
//! // 0.1 + 0.2 is exactly 0.3.
//! let sum = Decimal64::from_f64(0.1) + Decimal64::from_f64(0.2);
//! assert_eq!(sum, "0.3".parse()?);
//! # Ok::<(), deltix_dfp::ParseDecimal64Error>(())
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod bid;
mod decimal64;
mod format;
mod ops;
mod parse;
mod rounding_mode;

pub use decimal64::Decimal64;
pub use format::{FormatStyle, FormattedDecimal64};
pub use parse::{ParseDecimal64Error, ParseStatus};
pub use rounding_mode::RoundingMode;
