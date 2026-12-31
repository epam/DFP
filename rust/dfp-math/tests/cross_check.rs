//! Checks the pure Rust arithmetic of `deltix-dfp` against the original C implementation.

use deltix_dfp::Decimal64;
use deltix_dfp_math as _; // Links the C library.

extern "C" {
    fn __bid64_add(x: u64, y: u64) -> u64;
    fn __bid64_sub(x: u64, y: u64) -> u64;
    fn __bid64_mul(x: u64, y: u64) -> u64;
    fn __bid64_div(x: u64, y: u64) -> u64;
    fn __bid64_fma(x: u64, y: u64, z: u64) -> u64;
    fn __bid64_scalbn(x: u64, n: i32) -> u64;
    fn __bid64_nextup(x: u64) -> u64;
    fn __bid64_nextdown(x: u64) -> u64;
    fn __bid64_round_integral_positive(x: u64) -> u64;
    fn __bid64_round_integral_negative(x: u64) -> u64;
    fn __bid64_round_integral_zero(x: u64) -> u64;
    fn __bid64_round_integral_nearest_away(x: u64) -> u64;
    fn __bid64_round_integral_nearest_even(x: u64) -> u64;
    fn __bid64_quiet_less(x: u64, y: u64) -> i32;
    fn __bid64_quiet_equal(x: u64, y: u64) -> i32;
    fn __bid64_to_int64_xint(x: u64) -> i64;
    fn __bid64_from_int64(x: i64) -> u64;
    fn __bid64_to_binary64(x: u64) -> f64;
    fn __binary64_to_bid64(x: f64) -> u64;
}

/// SplitMix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn decimal(&mut self) -> Decimal64 {
        if self.below(16) == 0 {
            return Decimal64::from_bits(self.next());
        }
        let digits = self.below(16) as u32 + 1;
        let coefficient = self.below(10u64.pow(digits)) as i64;
        let scale = match self.below(8) {
            0 => self.below(780) as i32 - 380,
            _ => self.below(32) as i32 - 8,
        };
        let value = Decimal64::from_fixed_point(coefficient, scale);
        if self.below(2) == 0 {
            value
        } else {
            -value
        }
    }
}

fn run(seed: u64) {
    let mut random = Random(seed);
    for _ in 0..500_000 {
        let (a, b, c) = (random.decimal(), random.decimal(), random.decimal());
        let (x, y, z) = (a.to_bits(), b.to_bits(), c.to_bits());
        let n = random.below(60) as i32 - 30;
        let i = (random.next() as i64) >> random.below(64);
        let f = f64::from_bits(random.next());
        // SAFETY: pure functions of plain integers, all mutable state is thread-local.
        unsafe {
            let checks = [
                ("add", a + b, __bid64_add(x, y)),
                ("sub", a - b, __bid64_sub(x, y)),
                ("mul", a * b, __bid64_mul(x, y)),
                ("div", a / b, __bid64_div(x, y)),
                ("fma", a.mul_add(b, c), __bid64_fma(x, y, z)),
                ("scalbn", a.scale_by_power_of_ten(n), __bid64_scalbn(x, n)),
                ("next_up", a.next_up(), __bid64_nextup(x)),
                ("next_down", a.next_down(), __bid64_nextdown(x)),
                ("ceil", a.ceil(), __bid64_round_integral_positive(x)),
                ("floor", a.floor(), __bid64_round_integral_negative(x)),
                ("trunc", a.trunc(), __bid64_round_integral_zero(x)),
                ("round", a.round(), __bid64_round_integral_nearest_away(x)),
                (
                    "round_ties_even",
                    a.round_ties_even(),
                    __bid64_round_integral_nearest_even(x),
                ),
                ("from_i64", Decimal64::from_i64(i), __bid64_from_int64(i)),
                ("from_f64", Decimal64::from_f64(f), __binary64_to_bid64(f)),
            ];
            for (name, actual, expected) in checks {
                assert_eq!(
                    actual.to_bits(),
                    expected,
                    "{name}: a={x:#x} b={y:#x} c={z:#x} n={n} i={i} f={f:e}"
                );
            }
            assert_eq!(
                a.is_less(b),
                __bid64_quiet_less(x, y) != 0,
                "{x:#x} < {y:#x}"
            );
            assert_eq!(
                a.is_equal(b),
                __bid64_quiet_equal(x, y) != 0,
                "{x:#x} == {y:#x}"
            );
            assert_eq!(a.to_i64(), __bid64_to_int64_xint(x), "to_i64({x:#x})");
            assert_eq!(
                a.to_f64().to_bits(),
                __bid64_to_binary64(x).to_bits(),
                "to_f64({x:#x})"
            );
        }
    }
}

#[test]
fn matches_intel_library() {
    std::thread::scope(|scope| {
        for seed in 1..=4 {
            scope.spawn(move || run(seed));
        }
    });
}
