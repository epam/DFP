# DFP for Rust

IEEE 754-2008 **Decimal64** arithmetic for Rust, ported from DFP for Java (1.0.11-SNAPSHOT, `c346b03`).

| Crate | Contents | Implementation |
| :--- | :--- | :--- |
| [`deltix-dfp`](dfp) | `Decimal64`: arithmetic, rounding, comparison, conversion, parsing, formatting | Pure safe Rust, no dependencies |
| [`deltix-dfp-math`](dfp-math) | `Decimal64Math`: `exp`, `ln`, `pow`, `sqrt`, `sin`, `erf`, `gamma`, ... | Intel C library from `../native`, needs a C compiler |

The split is the same as in Java, where DFP is pure Java and DFP-Math calls the native library.

```rust
use deltix_dfp::{Decimal64, RoundingMode};

let price: Decimal64 = "123.45".parse()?;
let half = price / Decimal64::TWO;
println!("{half}");                                        // 61.725
println!("{}", half.round_to(2, RoundingMode::HalfUp));    // 61.73
println!("{half:e}");                                      // 6.172500000000000e+001
```

`Decimal64` is a `Copy` wrapper around `u64` with the same bits as the Java, .NET and C types. A Java `long` is
converted with `Decimal64::from_bits(value as u64)`.

Rust 1.70 or newer is required for `deltix-dfp`. `deltix-dfp-math` cannot be published to crates.io as is, because
it compiles sources from outside of its directory.

## Java to Rust

`Decimal64` and `Decimal64Utils` are merged into one type. Names follow `f64` where it has a counterpart.

| Java | Rust |
| :--- | :--- |
| `add`, `subtract`, `multiply`, `divide`, `negate` | `+`, `-`, `*`, `/`, unary `-`; `Sum` and `Product` for iterators |
| `multiplyByInteger`, `divideByInteger` | `mul_i64`, `div_i64` |
| `multiplyAndAdd`, `average` / `mean` | `mul_add`, `average` |
| `equals`, `compareTo`, `hashCode` | `==`, `<`, `Ord`, `Hash` |
| `isEqual`, `isLess`, ... (NaN is unordered) | `is_equal`, `is_less`, ... |
| `isIdentical` | `a.to_bits() == b.to_bits()` |
| `fromUnderlying`, `toUnderlying` | `from_bits`, `to_bits` |
| `fromInt`, `fromLong`, `toInt`, `toLong` | `from_i32` or `From`, `from_i64`, `to_i32`, `to_i64` |
| `fromDouble`, `fromDecimalDouble`, `toDouble` | `from_f64`, `from_decimal_f64`, `to_f64` |
| `fromBigDecimal`, `fromBigDecimalExact` | `from_scaled(unscaled, scale)`, `from_scaled_exact` |
| `toBigDecimal`, `getUnscaledValue`, `getScale` | `unscaled_value`, `scale` (`None` for NaN and infinities) |
| `ceiling`, `floor`, `truncate`, `round` | `ceil`, `floor`, `trunc`, `round` |
| `roundToNearestTiesToEven` | `round_ties_even` |
| `round(n, mode)`, `isRounded(n)` | `round_to(n, mode)`, `is_rounded_to(n)` |
| `roundTowardsPositiveInfinity(multiple)`, ... | `ceil_to_multiple`, `floor_to_multiple`, `round_to_multiple`, `round_ties_even_to_multiple` |
| `parse`, `tryParse` | `str::parse`, `parse_with_marks`, `parse_with_status` |
| `toString`, `toScientificString`, `toFloatString` | `Display`, `LowerExp`, `to_float_string` |
| `appendTo` and other overloads | `write!` with `formatted(style, decimal_mark)`, which does not allocate |
| `NULL`, `*Checked` methods | `Option<Decimal64>`; `NULL`, `is_null` and `non_null` for raw data from Java |

DFP-Math functions that duplicate `Decimal64` methods (`sub`, `mul`, `scalbn`, `roundIntegral*`, ...) are not repeated.

Differences in behaviour:

* Invalid arguments, for which Java throws unchecked exceptions, cause panics. They are listed in the documentation
  of each method. A parsing failure is an `Err`.
* `from_scaled_exact` accepts every representable value. `fromBigDecimalExact` rejects some of them, such as `10^19`,
  and throws `ArrayIndexOutOfBoundsException` for inexact subnormal values.
* `{:.2}` and other format options are supported.

## Structure and testing

`dfp/src/bid` is generated from `JavaImpl*.java` by a translator based on the syntax tree of `javac`. Do not edit it by
hand: after a change in Java run `tools/regenerate.sh` (requires JDK 11+). Everything else is hand-written.

```sh
cargo test                            # includes a sample of vectors computed by Java
tools/parity/run.sh <seed> <rounds>   # compares with Java on new random vectors, 74 per round
```

The tests of `deltix-dfp-math` also compare the arithmetic of `deltix-dfp` with the original C library.

## License

Apache 2.0, see [LICENSE](../LICENSE). The algorithms and tables originate from the Intel Decimal Floating-Point Math
Library, see [intel-eula.txt](../intel-eula.txt).
