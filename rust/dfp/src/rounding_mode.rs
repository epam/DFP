/// Rounding direction, with the same meaning as `java.math.RoundingMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoundingMode {
    /// Away from zero.
    Up,
    /// Towards zero.
    Down,
    /// Towards positive infinity.
    Ceiling,
    /// Towards negative infinity.
    Floor,
    /// To the nearest neighbour, ties away from zero.
    HalfUp,
    /// To the nearest neighbour, ties towards zero.
    HalfDown,
    /// To the nearest neighbour, ties to the even neighbour.
    HalfEven,
    /// Asserts that no rounding is needed: the operation panics if the result would be inexact.
    Unnecessary,
}
