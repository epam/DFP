//! Hand-written equivalents of the few JDK facilities used by the translated kernels.

/// Random access to UTF-16-like code units, the counterpart of `java.lang.CharSequence`.
///
/// Every character with a meaning in the number grammar is ASCII, so UTF-8 bytes can be used directly:
/// bytes of multi-byte characters never compare equal to an ASCII character.
pub(crate) trait CharSeq {
    fn char_at(&self, index: i32) -> u16;
    fn length(&self) -> i32;

    fn index_of(&self, c: i32) -> i32 {
        (0..self.length())
            .find(|&i| i32::from(self.char_at(i)) == c)
            .unwrap_or(-1)
    }
}

impl CharSeq for [u8] {
    #[inline]
    fn char_at(&self, index: i32) -> u16 {
        u16::from(self[index as usize])
    }

    #[inline]
    fn length(&self) -> i32 {
        self.len() as i32
    }
}

impl CharSeq for [u16] {
    #[inline]
    fn char_at(&self, index: i32) -> u16 {
        self[index as usize]
    }

    #[inline]
    fn length(&self) -> i32 {
        self.len() as i32
    }
}

/// Status bits reported by the parser.
#[derive(Default)]
pub(crate) struct FloatingPointStatusFlag {
    pub(crate) status: i32,
}

/// `Character.isWhitespace(char)`.
pub(crate) fn is_whitespace(c: u16) -> bool {
    matches!(
        c,
        0x0009..=0x000D
            | 0x001C..=0x0020
            | 0x1680
            | 0x2000..=0x2006
            | 0x2008..=0x200A
            | 0x2028
            | 0x2029
            | 0x205F
            | 0x3000
    )
}

/// High 64 bits of the unsigned 128-bit product.
#[inline(always)]
pub(crate) fn unsigned_multiply_high(x: i64, y: i64) -> i64 {
    ((u128::from(x as u64) * u128::from(y as u64)) >> 64) as i64
}

#[inline(always)]
pub(crate) fn unsigned_divide(dividend: i64, divisor: i64) -> i64 {
    ((dividend as u64) / (divisor as u64)) as i64
}

const TWO_POW_63: f64 = 9_223_372_036_854_775_808.0;

/// `UnsignedLong.doubleValue`: rounds twice for values above `i64::MAX`, exactly like the original.
#[inline(always)]
pub(crate) fn unsigned_double_value(value: i64) -> f64 {
    if value >= 0 {
        value as f64
    } else {
        ((value & i64::MAX) as f64) + TWO_POW_63
    }
}

#[inline(always)]
pub(crate) fn unsigned_long_to_double_raw_bits(value: i64) -> i64 {
    unsigned_double_value(value).to_bits() as i64
}

/// `UnsignedLong.fromDouble`.
#[inline(always)]
pub(crate) fn unsigned_from_double(x: f64) -> i64 {
    if x <= TWO_POW_63 {
        x as i64
    } else {
        ((x - TWO_POW_63) as i64) | i64::MIN
    }
}

/// `Arrays.binarySearch`: index of the key, or `!insertion_point` when it is absent.
pub(crate) fn binary_search(table: &[i64], key: i64) -> i32 {
    match table.binary_search(&key) {
        Ok(index) => index as i32,
        Err(insertion_point) => !(insertion_point as i32),
    }
}

/// Decodes a little-endian table of 64-bit words at compile time.
pub(crate) const fn table_from_le_bytes<const N: usize>(bytes: &[u8]) -> [i64; N] {
    assert!(bytes.len() == N * 8);
    let mut table = [0i64; N];
    let mut i = 0;
    while i < N {
        let mut word = 0u64;
        let mut j = 8;
        while j > 0 {
            j -= 1;
            word = (word << 8) | bytes[i * 8 + j] as u64;
        }
        table[i] = word as i64;
        i += 1;
    }
    table
}
