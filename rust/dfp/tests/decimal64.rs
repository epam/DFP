//! Behaviour of the public API with fixed expectations, mostly taken from the Java unit tests.

use std::collections::{BTreeSet, HashSet};

use deltix_dfp::{Decimal64, FormatStyle, RoundingMode};

fn d(text: &str) -> Decimal64 {
    text.parse().unwrap()
}

#[test]
fn constants() {
    let expected = [
        (Decimal64::ZERO, "0"),
        (Decimal64::ONE, "1"),
        (Decimal64::TWO, "2"),
        (Decimal64::TEN, "10"),
        (Decimal64::HUNDRED, "100"),
        (Decimal64::THOUSAND, "1000"),
        (Decimal64::MILLION, "1000000"),
        (Decimal64::ONE_TENTH, "0.1"),
        (Decimal64::ONE_HUNDREDTH, "0.01"),
        (Decimal64::MAX, "9999999999999999E+369"),
        (Decimal64::MIN, "-9999999999999999E+369"),
        (Decimal64::MIN_POSITIVE, "1E-398"),
        (Decimal64::MAX_NEGATIVE, "-1E-398"),
        (Decimal64::NAN, "NaN"),
        (Decimal64::INFINITY, "Inf"),
        (Decimal64::NEG_INFINITY, "-Infinity"),
    ];
    for (constant, text) in expected {
        assert_eq!(constant, d(text), "{text}");
    }
    assert_eq!(Decimal64::default(), Decimal64::ZERO);
}

#[test]
fn sign_and_class() {
    let x = [
        Decimal64::NEG_INFINITY,
        d("-1"),
        d("0"),
        d("1"),
        Decimal64::INFINITY,
        Decimal64::NAN,
    ];
    let check = |f: fn(Decimal64) -> bool, expected: [u8; 6]| {
        assert_eq!(x.map(f).map(u8::from), expected);
    };
    check(Decimal64::is_positive, [0, 0, 0, 1, 1, 0]);
    check(Decimal64::is_non_negative, [0, 0, 1, 1, 1, 0]);
    check(Decimal64::is_negative, [1, 1, 0, 0, 0, 0]);
    check(Decimal64::is_non_positive, [1, 1, 1, 0, 0, 0]);
    check(Decimal64::is_infinite, [1, 0, 0, 0, 1, 0]);
    check(Decimal64::is_positive_infinity, [0, 0, 0, 0, 1, 0]);
    check(Decimal64::is_negative_infinity, [1, 0, 0, 0, 0, 0]);
    check(Decimal64::is_nan, [0, 0, 0, 0, 0, 1]);
    check(Decimal64::is_finite, [0, 1, 1, 1, 0, 0]);
    check(Decimal64::is_normal, [0, 1, 0, 1, 0, 0]);
    check(Decimal64::is_zero, [0, 0, 1, 0, 0, 0]);
}

#[test]
fn null_is_a_distinct_nan() {
    assert!(Decimal64::NULL.is_nan() && Decimal64::NULL.is_null());
    assert!(!Decimal64::NAN.is_null());
    assert_eq!(Decimal64::NULL.non_null(), None);
    assert_eq!(Decimal64::ONE.non_null(), Some(Decimal64::ONE));
    assert_eq!(Decimal64::NULL.to_string(), "null");
}

#[test]
fn equality_order_and_hash_ignore_encoding() {
    let one = [(1, 0), (10, 1), (1000, 3)].map(|(m, n)| Decimal64::from_fixed_point(m, n));
    assert_eq!(one.iter().collect::<HashSet<_>>().len(), 1);
    assert_eq!(one.iter().collect::<BTreeSet<_>>().len(), 1);
    assert_eq!(
        one.map(|x| x.canonize().to_bits()),
        [Decimal64::ONE.to_bits(); 3]
    );
    assert_eq!(d("0"), d("-0"));

    // NaN is equal to itself and is the greatest value, but it is unordered for IEEE 754.
    assert_eq!(Decimal64::NAN, Decimal64::NAN);
    assert!(Decimal64::NAN > Decimal64::INFINITY);
    assert!(!Decimal64::NAN.is_equal(Decimal64::NAN));
    assert!(!Decimal64::NAN.is_greater(Decimal64::INFINITY));

    let mut values = ["NaN", "3", "-Inf", "0.5", "Inf", "-2"].map(d);
    values.sort();
    assert_eq!(
        format!("{values:?}"),
        "[-Infinity, -2, 0.5, 3, Infinity, NaN]"
    );
}

#[test]
fn arithmetic() {
    assert_eq!(d("0.1") + d("0.2"), d("0.3"));
    assert_eq!(d("1") - d("0.9"), d("0.1"));
    assert_eq!(d("1.1") * d("1.1"), d("1.21"));
    assert_eq!(d("1") / d("3"), d("0.3333333333333333"));
    assert_eq!(d("2") / d("3"), d("0.6666666666666667"));
    assert_eq!(-d("5"), d("-5"));
    assert_eq!(d("-5").abs(), d("5"));
    assert_eq!(d("7").mul_i64(-3), d("-21"));
    assert_eq!(d("123.45").div_i64(2), d("61.725"));
    assert_eq!(d("1").average(d("2")), d("1.5"));
    assert_eq!(d("1.5").scale_by_power_of_ten(3), d("1500"));

    // The exact product is 1.0000000000000002000000000000001.
    let x = d("1.000000000000001");
    assert_eq!(x.mul_add(x, -d("1.000000000000002")), d("1e-30"));

    let mut total = d("1");
    total += d("2");
    total -= d("0.5");
    total *= d("4");
    total /= d("5");
    assert_eq!(total, d("2"));

    let prices = ["0.1", "0.2", "0.3"].map(d);
    assert_eq!(prices.iter().sum::<Decimal64>(), d("0.6"));
    assert_eq!(prices.into_iter().product::<Decimal64>(), d("0.006"));
}

#[test]
fn arithmetic_does_not_panic() {
    assert!((d("0") / d("0")).is_nan());
    assert!((Decimal64::INFINITY - Decimal64::INFINITY).is_nan());
    assert_eq!(d("1") / d("0"), Decimal64::INFINITY);
    assert_eq!(d("-1") / d("0"), Decimal64::NEG_INFINITY);
    assert_eq!(Decimal64::MAX * d("10"), Decimal64::INFINITY);
    assert_eq!(Decimal64::MIN_POSITIVE / d("10"), Decimal64::ZERO);
}

#[test]
fn min_max_propagate_nan() {
    assert_eq!(d("1").min(d("2")), d("1"));
    assert_eq!(d("1").max(d("2")), d("2"));
    assert!(d("1").min(Decimal64::NAN).is_nan());
    assert!(Decimal64::NAN.max(d("1")).is_nan());
}

#[test]
fn rounding_modes() {
    let inputs = [
        "5.5", "2.5", "1.6", "1.1", "1.0", "-1.0", "-1.1", "-1.6", "-2.5", "-5.5",
    ];
    let table = [
        (RoundingMode::Up, [6, 3, 2, 2, 1, -1, -2, -2, -3, -6]),
        (RoundingMode::Down, [5, 2, 1, 1, 1, -1, -1, -1, -2, -5]),
        (RoundingMode::Ceiling, [6, 3, 2, 2, 1, -1, -1, -1, -2, -5]),
        (RoundingMode::Floor, [5, 2, 1, 1, 1, -1, -2, -2, -3, -6]),
        (RoundingMode::HalfUp, [6, 3, 2, 1, 1, -1, -1, -2, -3, -6]),
        (RoundingMode::HalfDown, [5, 2, 2, 1, 1, -1, -1, -2, -2, -5]),
        (RoundingMode::HalfEven, [6, 2, 2, 1, 1, -1, -1, -2, -2, -6]),
    ];
    for (mode, expected) in table {
        for (input, expected) in inputs.into_iter().zip(expected) {
            let expected = Decimal64::from(expected);
            assert_eq!(d(input).round_to(0, mode), expected, "{input} {mode:?}");
            assert_eq!(
                d(input).round_to_reciprocal(1, mode),
                expected,
                "{input} {mode:?}"
            );
        }
    }
    assert_eq!(d("1.0").round_to(0, RoundingMode::Unnecessary), d("1"));
}

#[test]
#[should_panic(expected = "Rounding necessary")]
fn unnecessary_rounding_panics() {
    let _ = d("1.1").round_to(0, RoundingMode::Unnecessary);
}

#[test]
#[should_panic(expected = "Multiple must be a positive finite number.")]
fn rounding_to_an_invalid_multiple_panics() {
    let _ = d("1.1").round_to_multiple(d("0"));
}

#[test]
fn rounding_to_integers_and_multiples() {
    let x = d("-2.5");
    assert_eq!(
        [
            x.ceil(),
            x.floor(),
            x.trunc(),
            x.round(),
            x.round_ties_even()
        ],
        ["-2", "-3", "-2", "-3", "-2"].map(d)
    );
    assert_eq!(d("1.234").round_to_multiple(d("0.05")), d("1.25"));
    assert_eq!(d("3.14").ceil_to_multiple(d("0.5")), d("3.5"));
    assert_eq!(d("1.234").floor_to_multiple(d("0.05")), d("1.20"));
    assert_eq!(d("1.25").round_ties_even_to_multiple(d("0.5")), d("1"));
}

#[test]
fn is_rounded() {
    let cases = [
        ("1", -1, false),
        ("1", 0, true),
        ("1.23", 1, false),
        ("1.23", 2, true),
        ("1.23456789", 7, false),
        ("1.23456789", 8, true),
        ("123E10", -10, true),
        ("123E10", -11, false),
        ("-10E-10", 8, false),
        ("-10E-10", 9, true),
        ("0", -11, true),
        ("Inf", 0, false),
        ("NaN", -11, false),
    ];
    for (text, digits, expected) in cases {
        assert_eq!(d(text).is_rounded_to(digits), expected, "{text} {digits}");
    }
    assert!(d("0.25").is_rounded_to_reciprocal(4) && !d("0.2").is_rounded_to_reciprocal(4));
}

#[test]
fn shorten_mantissa() {
    let x = Decimal64::from_f64(0.005999999999998265);
    assert_eq!(x.shorten_mantissa(1735, 1).to_string(), "0.006");
    assert_eq!(d("0").shorten_mantissa(100, 1), d("0"));
}

#[test]
fn integer_conversion() {
    for x in [0, 1, -1, 42, i32::MAX, i32::MIN] {
        assert_eq!(Decimal64::from(x), Decimal64::from_i64(i64::from(x)));
        assert_eq!(Decimal64::from(x).to_i32(), x);
        assert_eq!(Decimal64::from(x).to_f64(), f64::from(x));
        assert_eq!(Decimal64::from(x).to_string(), x.to_string());
    }
    assert_eq!(Decimal64::from(u32::MAX).to_i64(), i64::from(u32::MAX));
    assert_eq!(d("-1.9").to_i64(), -1);
    assert_eq!(Decimal64::NAN.to_i64(), i64::MIN);
    assert_eq!(d("1e30").to_i64(), i64::MIN);
    assert_eq!(d("1.239").to_fixed_point(2), 123);
}

#[test]
fn scaled_conversion() {
    let x = Decimal64::from_scaled(-12345, 3);
    assert_eq!(x, d("-12.345"));
    assert_eq!((x.unscaled_value(), x.scale()), (Some(-12345), Some(3)));
    assert_eq!(
        (Decimal64::NAN.unscaled_value(), Decimal64::NAN.scale()),
        (None, None)
    );

    assert_eq!(
        Decimal64::from_scaled(12345678901234565, 0),
        d("12345678901234570")
    );
    assert_eq!(Decimal64::from_scaled_exact(12345678901234565, 0), None);
    assert_eq!(
        Decimal64::from_scaled_exact(12345678901234560, 1),
        Some(d("1234567890123456"))
    );
    // Java rejects these although they are representable.
    assert_eq!(
        Decimal64::from_scaled_exact(10i128.pow(30), 0),
        Some(d("1e30"))
    );
    assert_eq!(Decimal64::from_scaled_exact(0, 1000), Some(Decimal64::ZERO));

    assert_eq!(Decimal64::from_scaled(1, i32::MIN), Decimal64::INFINITY);
    assert_eq!(Decimal64::from_scaled(i128::MIN, i32::MAX), Decimal64::ZERO);
    assert_eq!(Decimal64::from_scaled_exact(1, i32::MAX), None);
}

#[test]
fn parsing() {
    assert_eq!(d(" +001.50 "), d("1.5"));
    assert_eq!(d(".5e1"), d("5"));
    // Ties are rounded to even.
    assert_eq!(
        d("0.0000000012664996872106725").to_string(),
        "0.000000001266499687210672"
    );
    for text in ["", " ", "INVALID", "1.2.3", "1e", "--1", "1 2", "1,5", "½"] {
        assert!(text.parse::<Decimal64>().is_err(), "{text:?}");
    }
    // Any Unicode whitespace that Java trims, and any decimal mark.
    assert_eq!(d("\u{2003}7\u{3000}"), d("7"));
    assert_eq!(Decimal64::parse_with_marks("1٫5", "٫"), Ok(d("1.5")));
    assert_eq!(Decimal64::parse_with_marks("1,5", ".,"), Ok(d("1.5")));

    let (value, status) = Decimal64::parse_with_status("0.123456789123456789", ".");
    assert_eq!(value, d("0.1234567891234568"));
    assert!(status.is_inexact() && !status.is_exact());
    assert!(Decimal64::parse_with_status("0.5", ".").1.is_exact());
    assert!(Decimal64::parse_with_status("x", ".").1.is_invalid_format());
}

#[test]
fn formatting() {
    let cases = [
        ("0", "0", "0.0", "0.000000000000000e+000"),
        ("-0", "0", "0.0", "0.000000000000000e+000"),
        ("14", "14", "14.0", "1.400000000000000e+001"),
        ("140e-1", "14", "14.0", "1.400000000000000e+001"),
        ("12e3", "12000", "12000.0", "1.200000000000000e+004"),
        (
            "-1234.5670",
            "-1234.567",
            "-1234.567",
            "-1.234567000000000e+003",
        ),
        ("0.00120", "0.0012", "0.0012", "1.200000000000000e-003"),
        ("Inf", "Infinity", "Infinity", "Infinity"),
        ("-Inf", "-Infinity", "-Infinity", "-Infinity"),
        ("NaN", "NaN", "NaN", "NaN"),
    ];
    for (input, plain, float, scientific) in cases {
        let x = d(input);
        assert_eq!(x.to_string(), plain);
        assert_eq!(x.to_float_string(), float);
        assert_eq!(x.to_scientific_string(), scientific);
        assert_eq!(format!("{x:e}"), scientific);
    }
    assert_eq!(
        d("1234.5").formatted(FormatStyle::Plain, ',').to_string(),
        "1234,5"
    );
    assert_eq!(Decimal64::MAX.to_string().len(), 16 + 369);
    assert_eq!(Decimal64::MIN_POSITIVE.to_string().len(), 2 + 398);
}

#[test]
fn format_options() {
    let x = d("-2.345");
    assert_eq!(format!("{x:.2}|{x:.0}|{x:.5}"), "-2.35|-2|-2.34500");
    assert_eq!(
        format!("{x:9}|{x:<9}|{x:^9}|{x:*>9}"),
        "   -2.345|-2.345   | -2.345  |***-2.345"
    );
    assert_eq!(
        format!("{x:09}|{:+}|{:+09.1}", d("1"), d("1")),
        "-0002.345|+1|+000001.0"
    );
    assert_eq!(
        format!("{:5}|{:>10}", Decimal64::NAN, Decimal64::NEG_INFINITY),
        "NaN  | -Infinity"
    );
    // The sign disappears together with the last significant digit, like for any zero.
    assert_eq!(format!("{:.1}", d("-0.01")), "0.0");
}
