//! Checks the port against results computed by the Java implementation.
//!
//! By default it reads a committed sample. `rust/tools/parity/run.sh` streams any number of freshly
//! generated vectors instead. The format is described in `rust/tools/parity/Oracle.java`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::panic::{self, AssertUnwindSafe};

use deltix_dfp::{Decimal64, FormatStyle, ParseStatus, RoundingMode};

/// In the order of `java.math.RoundingMode` ordinals.
const MODES: [RoundingMode; 8] = [
    RoundingMode::Up,
    RoundingMode::Down,
    RoundingMode::Ceiling,
    RoundingMode::Floor,
    RoundingMode::HalfUp,
    RoundingMode::HalfDown,
    RoundingMode::HalfEven,
    RoundingMode::Unnecessary,
];

fn flags(values: &[bool]) -> String {
    let bits = values
        .iter()
        .enumerate()
        .fold(0u32, |acc, (i, &v)| acc | u32::from(v) << i);
    format!("{bits:x}")
}

fn text(encoded: &str) -> String {
    let bytes = encoded.as_bytes()[1..]
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    String::from_utf8(bytes).unwrap()
}

fn status_code(status: ParseStatus) -> u32 {
    [
        (status.is_overflow(), 0x08),
        (status.is_underflow(), 0x10),
        (status.is_inexact(), 0x20),
        (status.is_invalid_format(), 0x10000),
    ]
    .iter()
    .map(|&(set, code)| if set { code } else { 0 })
    .sum()
}

fn evaluate(op: &str, args: &[&str]) -> String {
    let bits = |i: usize| u64::from_str_radix(args[i], 16).unwrap();
    let dec = |i: usize| Decimal64::from_bits(bits(i));
    let long = |i: usize| bits(i) as i64;
    let int = |i: usize| bits(i) as i32;
    let out = |v: Decimal64| format!("{:x}", v.to_bits());
    let flag = |v: bool| u8::from(v).to_string();

    match op {
        "classify" => {
            let a = dec(0);
            flags(&[
                a.is_nan(),
                a.is_infinite(),
                a.is_positive_infinity(),
                a.is_negative_infinity(),
                a.is_finite(),
                a.is_normal(),
                a.is_zero(),
                a.is_positive(),
                a.is_negative(),
                a.is_non_positive(),
                a.is_non_negative(),
                a.is_null(),
            ])
        }
        "compare" => {
            let (a, b) = (dec(0), dec(1));
            flags(&[
                a.is_equal(b),
                a.is_not_equal(b),
                a.is_less(b),
                a.is_less_or_equal(b),
                a.is_greater(b),
                a.is_greater_or_equal(b),
                a == b,
                a < b,
                a > b,
            ])
        }
        "neg" => out(-dec(0)),
        "abs" => out(dec(0).abs()),
        "canonize" => out(dec(0).canonize()),
        "to_f64" => format!("{:x}", dec(0).to_f64().to_bits()),
        "to_i64" => format!("{:x}", dec(0).to_i64()),
        // Java prints a sign-extended int.
        "to_i32" => format!("{:x}", i64::from(dec(0).to_i32())),
        "ceil" => out(dec(0).ceil()),
        "floor" => out(dec(0).floor()),
        "trunc" => out(dec(0).trunc()),
        "round" => out(dec(0).round()),
        "round_even" => out(dec(0).round_ties_even()),
        "next_up" => out(dec(0).next_up()),
        "next_down" => out(dec(0).next_down()),
        "unscaled" => format!("{:x}", dec(0).unscaled_value().unwrap_or(i64::MIN)),
        "scale" => format!("{:x}", i64::from(dec(0).scale().unwrap_or(i32::MIN))),
        "to_string" => dec(0).to_string(),
        "to_float_string" => dec(0).to_float_string(),
        "to_scientific_string" => dec(0).to_scientific_string(),
        "to_comma_string" => dec(0).formatted(FormatStyle::Float, ',').to_string(),

        "add" => out(dec(0) + dec(1)),
        "sub" => out(dec(0) - dec(1)),
        "mul" => out(dec(0) * dec(1)),
        "div" => out(dec(0) / dec(1)),
        "average" => out(dec(0).average(dec(1))),
        "min" => out(dec(0).min(dec(1))),
        "max" => out(dec(0).max(dec(1))),
        "fma" => out(dec(0).mul_add(dec(1), dec(2))),
        "mul_i64" => out(dec(0).mul_i64(long(1))),
        "div_i64" => out(dec(0).div_i64(long(1))),
        "ceil_multiple" => out(dec(0).ceil_to_multiple(dec(1))),
        "floor_multiple" => out(dec(0).floor_to_multiple(dec(1))),
        "round_multiple" => out(dec(0).round_to_multiple(dec(1))),
        "round_even_multiple" => out(dec(0).round_ties_even_to_multiple(dec(1))),

        "scale_by_power" => out(dec(0).scale_by_power_of_ten(int(1))),
        "to_fixed_point" => format!("{:x}", dec(0).to_fixed_point(int(1))),
        "is_rounded" => flag(dec(0).is_rounded_to(int(1))),
        "is_rounded_reciprocal" => flag(dec(0).is_rounded_to_reciprocal(int(1))),
        "round_to" => out(dec(0).round_to(int(1), MODES[int(2) as usize])),
        "round_reciprocal" => out(dec(0).round_to_reciprocal(int(1), MODES[int(2) as usize])),
        "shorten" => out(dec(0).shorten_mantissa(long(1), int(2))),

        "from_f64" => out(Decimal64::from_f64(f64::from_bits(bits(0)))),
        "from_decimal_f64" => out(Decimal64::from_decimal_f64(f64::from_bits(bits(0)))),
        "from_i64" => out(Decimal64::from_i64(long(0))),
        "from_i32" => out(Decimal64::from_i32(int(0))),
        "from_fixed_point" => out(Decimal64::from_fixed_point(long(0), int(1))),
        "from_fixed_point_i32" => out(Decimal64::from_fixed_point_i32(int(0), int(1))),
        "from_scaled" => out(Decimal64::from_scaled(
            text(args[0]).parse().unwrap(),
            int(1),
        )),
        "from_scaled_exact" => out(Decimal64::from_scaled_exact(
            text(args[0]).parse().unwrap(),
            int(1),
        )
        .expect("not representable")),
        "parse" => {
            let (value, status) = Decimal64::parse_with_status(&text(args[0]), &text(args[1]));
            format!("{}:{}", status_code(status), out(value))
        }
        _ => panic!("unknown operation {op}"),
    }
}

#[test]
fn matches_java() {
    let path = std::env::var("DFP_PARITY_VECTORS").unwrap_or_else(|_| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/java_vectors.txt").to_owned()
    });
    let hook = panic::take_hook();
    // Java exceptions are matched by panics: do not print them.
    panic::set_hook(Box::new(|_| {}));

    let mut total = 0u64;
    let mut failures: BTreeMap<String, (u64, Vec<String>)> = BTreeMap::new();
    let mut reader = BufReader::with_capacity(1 << 20, File::open(path).unwrap());
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap() != 0 {
        let fields: Vec<&str> = line.trim_end_matches(['\r', '\n']).split(' ').collect();
        let (op, args, expected) = (
            fields[0],
            &fields[1..fields.len() - 1],
            fields[fields.len() - 1],
        );
        let actual = panic::catch_unwind(AssertUnwindSafe(|| evaluate(op, args)))
            .unwrap_or_else(|_| "!".to_owned());
        if actual != expected {
            let (count, samples) = failures.entry(op.to_owned()).or_default();
            *count += 1;
            if samples.len() < 5 {
                samples.push(format!("{} => {actual}", line.trim_end()));
            }
        }
        total += 1;
        line.clear();
    }

    panic::set_hook(hook);
    println!("{total} vectors");
    assert!(total > 0, "no test vectors");
    assert!(failures.is_empty(), "{failures:#?}");
}
