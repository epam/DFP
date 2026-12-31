//! Integer kernels of the BID64 format, translated from the Java implementation.
//!
//! Values are carried as `i64` to keep Java's signed comparison semantics.

// The code below mirrors the Java/C sources line by line, so style lints are not useful here.
#![allow(
    clippy::all,
    non_snake_case,
    unused_assignments,
    unused_mut,
    unused_parens,
    unused_variables
)]

pub(crate) mod add;
pub(crate) mod base;
pub(crate) mod binary64;
pub(crate) mod cast;
pub(crate) mod cmp;
pub(crate) mod div;
pub(crate) mod fma;
pub(crate) mod min_max;
pub(crate) mod misc;
pub(crate) mod mul;
pub(crate) mod parse;
pub(crate) mod round;
pub(crate) mod support;
pub(crate) mod utils;
