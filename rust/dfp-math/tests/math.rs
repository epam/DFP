//! Compares the decimal functions with their `f64` counterparts, like MathTest.java.

use deltix_dfp::Decimal64;
use deltix_dfp_math::{Decimal64Math, DecimalClass};

fn d(text: &str) -> Decimal64 {
    text.parse().unwrap()
}

/// Checks `decimal(x) ~ binary(x)` on a grid. The tolerance is relative, or absolute below 1.
fn check(
    name: &str,
    (from, to): (f64, f64),
    decimal: fn(Decimal64) -> Decimal64,
    binary: fn(f64) -> f64,
) {
    const N: u32 = 2000;
    for i in 0..=N {
        let x = Decimal64::from_f64(from + (to - from) * f64::from(i) / f64::from(N));
        let expected = binary(x.to_f64());
        let actual = decimal(x).to_f64();
        let error = (expected - actual).abs() / expected.abs().max(1.0);
        assert!(
            error < 2e-13,
            "{name}({x}) = {actual}, expected {expected}, error {error:e}"
        );
    }
}

#[test]
fn exponents_and_logarithms() {
    check("exp", (-100.0, 100.0), Decimal64Math::exp, f64::exp);
    check("exp2", (-100.0, 100.0), Decimal64Math::exp2, f64::exp2);
    check("exp10", (-50.0, 50.0), Decimal64Math::exp10, |x| {
        10f64.powf(x)
    });
    check("exp_m1", (-1.0, 1.0), Decimal64Math::exp_m1, f64::exp_m1);
    check("ln", (0.001, 1000.0), Decimal64Math::ln, f64::ln);
    check("log2", (0.001, 1000.0), Decimal64Math::log2, f64::log2);
    check("log10", (0.001, 1000.0), Decimal64Math::log10, f64::log10);
    check("ln_1p", (-0.9, 10.0), Decimal64Math::ln_1p, f64::ln_1p);
    check("pow", (0.01, 50.0), |x| x.pow(d("2.5")), |x| x.powf(2.5));
}

#[test]
fn roots() {
    check("sqrt", (0.0, 1e6), Decimal64Math::sqrt, f64::sqrt);
    check("cbrt", (-1e6, 1e6), Decimal64Math::cbrt, f64::cbrt);
    check(
        "hypot",
        (-10.0, 10.0),
        |x| x.hypot(d("3")),
        |x| x.hypot(3.0),
    );
    assert_eq!(d("0.0625").sqrt(), d("0.25"));
    assert!(d("-1").sqrt().is_nan());
}

#[test]
fn trigonometry() {
    check("sin", (-10.0, 10.0), Decimal64Math::sin, f64::sin);
    check("cos", (-10.0, 10.0), Decimal64Math::cos, f64::cos);
    check("tan", (-1.5, 1.5), Decimal64Math::tan, f64::tan);
    check("asin", (-0.999, 0.999), Decimal64Math::asin, f64::asin);
    check("acos", (-0.999, 0.999), Decimal64Math::acos, f64::acos);
    check("atan", (-50.0, 50.0), Decimal64Math::atan, f64::atan);
    check(
        "atan2",
        (-5.0, 5.0),
        |y| y.atan2(d("-2")),
        |y| y.atan2(-2.0),
    );
    check("sinh", (-10.0, 10.0), Decimal64Math::sinh, f64::sinh);
    check("cosh", (-10.0, 10.0), Decimal64Math::cosh, f64::cosh);
    check("tanh", (-10.0, 10.0), Decimal64Math::tanh, f64::tanh);
    check("asinh", (-50.0, 50.0), Decimal64Math::asinh, f64::asinh);
    check("acosh", (1.01, 50.0), Decimal64Math::acosh, f64::acosh);
    check("atanh", (-0.99, 0.99), Decimal64Math::atanh, f64::atanh);
}

#[test]
fn special_functions() {
    // Reference values: erf(1), 1 - erf(1), sqrt(pi), ln(4!).
    let close = |a: Decimal64, b: &str| assert!((a - d(b)).abs() < d("1e-14"), "{a} != {b}");
    close(Decimal64::ONE.erf(), "0.8427007929497149");
    close(Decimal64::ONE.erfc(), "0.1572992070502851");
    close(d("0.5").gamma(), "1.772453850905516");
    close(d("5").ln_gamma(), "3.178053830347946");
    assert_eq!(d("6").gamma(), d("120"));
}

#[test]
fn remainders_and_quantum() {
    assert_eq!(d("5.5").fmod(d("2")), d("1.5"));
    assert_eq!(d("5.5").ieee_remainder(d("2")), d("-0.5"));
    assert_eq!(d("5").positive_difference(d("3")), d("2"));
    assert_eq!(d("3").positive_difference(d("5")), d("0"));
    assert_eq!(d("2.345").quantize(d("0.01")), d("2.34"));
    assert_eq!(d("2.345").quantum_exponent(), -3);
    assert_eq!(d("2.345").quantum(), d("0.001"));
    assert!(d("2.345").is_same_quantum(d("0.001")));
    assert_eq!(d("1234").ilogb(), 3);
    assert_eq!(d("1234").logb(), d("3"));
    assert_eq!(d("1.5").copy_sign(d("-2")), d("-1.5"));
    assert_eq!(
        Decimal64::ONE.next_after(Decimal64::TWO),
        Decimal64::ONE.next_up()
    );
    assert_eq!(d("0.1").to_binary32(), 0.1f32);
}

#[test]
fn nan_handling_and_classes() {
    let nan = Decimal64::NAN;
    assert_eq!(nan.min_num(d("1")), d("1"));
    assert_eq!(nan.max_num(d("1")), d("1"));
    assert_eq!(d("-3").min_num_mag(d("1")), d("1"));
    assert_eq!(d("-3").max_num_mag(d("1")), d("-3"));
    assert!(nan.is_unordered(d("1")) && !nan.is_ordered(d("1")));
    assert!(nan.is_greater_or_unordered(d("1")) && nan.is_less_or_unordered(d("1")));
    assert!(nan.is_not_greater(d("1")) && nan.is_not_less(d("1")));
    assert!(d("-1").is_total_order(d("1")) && !d("1").is_total_order(d("-1")));
    assert!(d("1").is_total_order_mag(d("-2")));
    assert!(d("1").is_canonical() && !nan.is_signaling());

    let classes = [
        (
            Decimal64::from_bits(0x7E00_0000_0000_0000),
            DecimalClass::SignalingNan,
        ),
        (nan, DecimalClass::QuietNan),
        (Decimal64::NEG_INFINITY, DecimalClass::NegativeInfinity),
        (Decimal64::MIN, DecimalClass::NegativeNormal),
        (Decimal64::MAX_NEGATIVE, DecimalClass::NegativeSubnormal),
        (-Decimal64::ZERO, DecimalClass::NegativeZero),
        (Decimal64::ZERO, DecimalClass::PositiveZero),
        (Decimal64::MIN_POSITIVE, DecimalClass::PositiveSubnormal),
        (Decimal64::MAX, DecimalClass::PositiveNormal),
        (Decimal64::INFINITY, DecimalClass::PositiveInfinity),
    ];
    for (value, class) in classes {
        assert_eq!(value.classify(), class);
        assert_eq!(
            value.is_subnormal(),
            format!("{class:?}").ends_with("Subnormal")
        );
        assert_eq!(
            value.is_sign_negative(),
            format!("{class:?}").starts_with("Neg")
        );
    }
}
