import com.epam.deltix.dfp.Decimal64Status;
import com.epam.deltix.dfp.Decimal64Utils;

import java.io.BufferedOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.math.BigDecimal;
import java.math.BigInteger;
import java.math.RoundingMode;
import java.nio.charset.StandardCharsets;
import java.util.Random;

/**
 * Prints test vectors computed by the Java implementation: {@code <operation> <arguments...> <result>}.
 * Numbers are hexadecimal bit patterns, {@code !} means that Java throws an exception.
 * The vectors are checked by rust/dfp/tests/java_parity.rs.
 * <p>
 * Arguments: the seed and the number of rounds (about 74 vectors each).
 */
public class Oracle {
    interface Call {
        Object get() throws Exception;
    }

    static final OutputStream out = new BufferedOutputStream(System.out, 1 << 20);
    static Random random;

    static final long[] SPECIAL = {
        Decimal64Utils.ZERO, Decimal64Utils.negate(Decimal64Utils.ZERO), 0L, Long.MIN_VALUE, // zeros
        0x5FE0000000000000L, 0x6C7386F26FC10000L, 0x7FFFFFFFFFFFFFFFL, 0x6FFFFFFFFFFFFFFFL, // non-canonical
        Decimal64Utils.NaN, Decimal64Utils.NULL, 0x7E00000000000000L, 0xFC00000000000001L, 0x7C03FFFFFFFFFFFFL,
        Decimal64Utils.POSITIVE_INFINITY, Decimal64Utils.NEGATIVE_INFINITY, 0x7800000000000001L, 0xF9FFFFFFFFFFFFFFL,
        Decimal64Utils.MAX_VALUE, Decimal64Utils.MIN_VALUE, Decimal64Utils.MIN_POSITIVE_VALUE,
        Decimal64Utils.MAX_NEGATIVE_VALUE, Decimal64Utils.ONE, Decimal64Utils.negate(Decimal64Utils.ONE),
        Decimal64Utils.TEN, Decimal64Utils.ONE_TENTH, Decimal64Utils.fromLong(Long.MAX_VALUE),
        Decimal64Utils.fromLong(Long.MIN_VALUE), Decimal64Utils.fromInt(Integer.MIN_VALUE),
        Decimal64Utils.parse("9999999999999999"), Decimal64Utils.parse("9007199254740992"),
        Decimal64Utils.parse("0.5"), Decimal64Utils.parse("1.5"), Decimal64Utils.parse("2.5"),
        Decimal64Utils.parse("-0.5"), Decimal64Utils.parse("9.999999999999999"), Decimal64Utils.parse("1E-383"),
        Decimal64Utils.parse("9.99999999999999E-384"), Decimal64Utils.parse("9223372036854775E3"),
    };

    static final double[] SPECIAL_DOUBLES = {
        0.0, -0.0, 1.0, -1.0, Double.NaN, Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY, Double.MAX_VALUE,
        Double.MIN_VALUE, -Double.MIN_VALUE, Double.MIN_NORMAL, 0.1, 0.3, 1e16, 1e17, 9007199254740993.0, 0.5, 1e-300,
    };

    static final String[] SPECIAL_TEXTS = {
        "", " ", ".", "-", "+", "+-1", "-+1", "--1", "0", "-0", "00", "0.", ".0", "-.0", "0.0.0", "1.", ".1", "1.2.3",
        "e5", "1e", "1e+", "1e-", "1e5", "1E+05", "1e5x", "1e99999999999", "1e-99999999999", "0e5", "0.000e-400",
        "NaN", "-nan", "+NAN", "sNaN", "inf", "-Inf", "+INFINITY", "Infinit", "infinityx", "null", "abc", "1a",
        "\u00a01", "\u20031\u2003", "\t12.5\n", "1 2", "1,5", "1,000.5", "1.000,5", "\u0661", "1\u066b5",
        "9999999999999999", "99999999999999995", "99999999999999994999", "9999999999999999.5", "1e384", "1e385",
        "9.999999999999999e384", "1e-398", "5e-399", "4e-399", "15e-399", "1e-399", "1234567890123456785",
        "12345678901234565", "123456789012345650", "1234567890123456500001", "12345678901234567e10",
        "12345678901234567e-420", "0.00000000000000000000000000012345678901234567890",
    };

    static void hex(StringBuilder sb, long v) {
        sb.append(Long.toHexString(v));
    }

    static void emit(String op, Object[] args, Call call) throws IOException {
        StringBuilder sb = new StringBuilder(96).append(op);
        for (Object a : args)
            append(sb.append(' '), a);
        Object result;
        try {
            result = call.get();
        } catch (Exception e) {
            result = null;
        }
        sb.append(' ');
        if (result == null)
            sb.append('!');
        else
            append(sb, result);
        sb.append('\n');
        out.write(sb.toString().getBytes(StandardCharsets.UTF_8));
    }

    static void append(StringBuilder sb, Object v) {
        if (v instanceof Long)
            hex(sb, (Long) v);
        else if (v instanceof Integer)
            hex(sb, (Integer) v);
        else if (v instanceof Boolean)
            sb.append((Boolean) v ? '1' : '0');
        else if (v instanceof Double)
            hex(sb, Double.doubleToRawLongBits((Double) v));
        else
            sb.append(v);
    }

    static Object[] args(Object... args) {
        return args;
    }

    static final long[] TENS = new long[19];

    static {
        TENS[0] = 1;
        for (int i = 1; i < TENS.length; i++)
            TENS[i] = TENS[i - 1] * 10;
    }

    /** Packs a coefficient below 10^16 and a biased exponent without normalizing them. */
    static long pack(boolean negative, long coefficient, int biasedExponent) {
        long sign = negative ? Long.MIN_VALUE : 0;
        if (coefficient < (1L << 53))
            return sign | ((long) biasedExponent << 53) | coefficient;
        return sign | 0x6000000000000000L | ((long) biasedExponent << 51) | (coefficient & 0x0007FFFFFFFFFFFFL);
    }

    static long coefficient() {
        long c = Math.floorMod(random.nextLong(), TENS[1 + random.nextInt(16)]);
        switch (random.nextInt(9)) {
            case 3: { // Powers of 2 and 5: their products are often exact ties.
                long base = random.nextBoolean() ? 2 : 5, p = 1 + random.nextInt(9);
                for (int n = random.nextInt(52); n > 0 && p * base < TENS[16]; n--)
                    p *= base;
                return p;
            }
            case 0: { // Trailing zeros.
                long p = TENS[random.nextInt(16)];
                return c / p * p;
            }
            case 1: { // Ties.
                long p = TENS[1 + random.nextInt(15)];
                return Math.min(c / p * p + p / 2, TENS[16] - 1);
            }
            case 2: // Just below or above a power of ten.
                return Math.max(0, Math.min(TENS[random.nextInt(17)] + random.nextInt(5) - 2, TENS[16] - 1));
            default:
                return c;
        }
    }

    static long decimal() {
        switch (random.nextInt(17)) {
            case 0:
                return SPECIAL[random.nextInt(SPECIAL.length)];
            case 7: // Next to a power of two: conversion to double may carry into the exponent.
                return Decimal64Utils.fromDouble(Math.scalb(1.0, random.nextInt(2000) - 1000));
            case 1:
                return random.nextLong();
            case 2: // Small exponents, including the subnormal range.
                return pack(random.nextBoolean(), coefficient(), random.nextInt(36));
            case 3: // Large exponents.
                return pack(random.nextBoolean(), coefficient(), 767 - random.nextInt(36));
            case 4:
                return pack(random.nextBoolean(), coefficient(), random.nextInt(768));
            case 5:
            case 6: // Prices.
                return pack(random.nextInt(4) == 0, random.nextInt(10_000_000), 398 - random.nextInt(9));
            default:
                return pack(random.nextBoolean(), coefficient(), 398 - 24 + random.nextInt(32));
        }
    }

    static int exponentOf(long v) {
        return Decimal64Utils.isFinite(v) ? -Decimal64Utils.getScale(v) + 398 : 398;
    }

    /** A second operand that is often related to the first one. */
    static long related(long a) {
        switch (random.nextInt(8)) {
            case 0:
                return a;
            case 1:
                return Decimal64Utils.negate(a);
            case 2:
                return Decimal64Utils.nextUp(Decimal64Utils.negate(a));
            case 3:
                return Decimal64Utils.canonize(a);
            case 4: { // Comparable magnitude: the interesting cases of addition.
                int e = exponentOf(a) + random.nextInt(41) - 20;
                return pack(random.nextBoolean(), coefficient(), Math.max(0, Math.min(767, e)));
            }
            default:
                return decimal();
        }
    }

    static double binary() {
        switch (random.nextInt(6)) {
            case 0:
                return SPECIAL_DOUBLES[random.nextInt(SPECIAL_DOUBLES.length)];
            case 1:
                return Double.longBitsToDouble(random.nextLong());
            case 2:
                return Decimal64Utils.toDouble(decimal());
            case 3:
                return random.nextInt(100_000_000) / (double) TENS[random.nextInt(9)];
            case 4: {
                double d = random.nextInt(100_000_000) / (double) TENS[random.nextInt(9)];
                return random.nextBoolean() ? Math.nextUp(d) : Math.nextDown(d);
            }
            default:
                return (random.nextDouble() - 0.5) * TENS[random.nextInt(19)];
        }
    }

    static String digits(int max) {
        StringBuilder sb = new StringBuilder();
        for (int n = random.nextInt(max + 1); n > 0; n--)
            sb.append((char) ('0' + (random.nextInt(3) == 0 ? 0 : random.nextInt(10))));
        return sb.toString();
    }

    /** Digits that end with a 5 at or next to the position of 1E-399: a tie between subnormal numbers. */
    static BigDecimal subnormalTie() {
        int discarded = 1 + random.nextInt(16);
        long c = coefficient() / TENS[discarded] * TENS[discarded] + 5 * TENS[discarded - 1];
        return BigDecimal.valueOf(random.nextInt(4) == 0 ? c + random.nextInt(3) - 1 : c, 398 + discarded);
    }

    static String text() {
        if (random.nextInt(8) == 0)
            return SPECIAL_TEXTS[random.nextInt(SPECIAL_TEXTS.length)];
        if (random.nextInt(8) == 0) {
            BigDecimal tie = subnormalTie();
            return tie.unscaledValue() + "e-" + tie.scale();
        }
        StringBuilder sb = new StringBuilder();
        if (random.nextInt(3) == 0)
            sb.append(random.nextBoolean() ? '-' : '+');
        sb.append(digits(random.nextBoolean() ? 8 : 24));
        if (random.nextInt(4) != 0)
            sb.append(random.nextInt(8) == 0 ? ',' : '.').append(digits(random.nextBoolean() ? 8 : 24));
        if (random.nextInt(3) == 0)
            sb.append(random.nextBoolean() ? 'e' : 'E').append(random.nextInt(random.nextBoolean() ? 40 : 850) - (random.nextBoolean() ? 20 : 425));
        if (random.nextInt(12) == 0 && sb.length() > 0) // Corrupt one character.
            sb.setCharAt(random.nextInt(sb.length()), "0159.,eE+- xN".charAt(random.nextInt(13)));
        if (random.nextInt(10) == 0)
            sb.insert(0, ' ').append('\t');
        return sb.toString();
    }

    static String encode(String s) {
        StringBuilder sb = new StringBuilder("x");
        for (byte b : s.getBytes(StandardCharsets.UTF_8))
            sb.append(String.format("%02x", b));
        return sb.toString();
    }

    static int flags(boolean... flags) {
        int result = 0;
        for (int i = 0; i < flags.length; i++)
            if (flags[i])
                result |= 1 << i;
        return result;
    }

    static void round() throws IOException {
        long a = decimal();
        unary(a);

        long b = related(a), c = random.nextBoolean() ? related(a) : decimal();
        emit("add", args(a, b), () -> Decimal64Utils.add(a, b));
        emit("sub", args(a, b), () -> Decimal64Utils.subtract(a, b));
        emit("mul", args(a, b), () -> Decimal64Utils.multiply(a, b));
        emit("div", args(a, b), () -> Decimal64Utils.divide(a, b));
        emit("average", args(a, b), () -> Decimal64Utils.average(a, b));
        emit("min", args(a, b), () -> Decimal64Utils.min(a, b));
        emit("max", args(a, b), () -> Decimal64Utils.max(a, b));
        emit("compare", args(a, b), () -> flags(Decimal64Utils.isEqual(a, b), Decimal64Utils.isNotEqual(a, b),
            Decimal64Utils.isLess(a, b), Decimal64Utils.isLessOrEqual(a, b), Decimal64Utils.isGreater(a, b),
            Decimal64Utils.isGreaterOrEqual(a, b), Decimal64Utils.equals(a, b), Decimal64Utils.compareTo(a, b) < 0,
            Decimal64Utils.compareTo(a, b) > 0));
        emit("fma", args(a, b, c), () -> Decimal64Utils.multiplyAndAdd(a, b, c));
        long product = Decimal64Utils.negate(Decimal64Utils.multiply(a, b)); // Cancellation.
        emit("fma", args(a, b, product), () -> Decimal64Utils.multiplyAndAdd(a, b, product));

        long i = random.nextLong() >> random.nextInt(64);
        emit("mul_i64", args(a, i), () -> Decimal64Utils.multiplyByInteger(a, i));
        emit("div_i64", args(a, i), () -> Decimal64Utils.divideByInteger(a, i));
        emit("mul_i64", args(a, (long) (int) i), () -> Decimal64Utils.multiplyByInteger(a, (int) i));
        emit("div_i64", args(a, (long) (int) i), () -> Decimal64Utils.divideByInteger(a, (int) i));

        long multiple = random.nextInt(16) == 0 ? decimal() : Decimal64Utils.abs(decimal());
        emit("ceil_multiple", args(a, multiple), () -> Decimal64Utils.roundTowardsPositiveInfinity(a, multiple));
        emit("floor_multiple", args(a, multiple), () -> Decimal64Utils.roundTowardsNegativeInfinity(a, multiple));
        emit("round_multiple", args(a, multiple), () -> Decimal64Utils.round(a, multiple));
        emit("round_even_multiple", args(a, multiple), () -> Decimal64Utils.roundToNearestTiesToEven(a, multiple));

        rounding(a);
        conversion();
    }

    static void unary(long a) throws IOException {
        emit("classify", args(a), () -> flags(Decimal64Utils.isNaN(a), Decimal64Utils.isInfinity(a),
            Decimal64Utils.isPositiveInfinity(a), Decimal64Utils.isNegativeInfinity(a), Decimal64Utils.isFinite(a),
            Decimal64Utils.isNormal(a), Decimal64Utils.isZero(a), Decimal64Utils.isPositive(a),
            Decimal64Utils.isNegative(a), Decimal64Utils.isNonPositive(a), Decimal64Utils.isNonNegative(a),
            Decimal64Utils.isNull(a)));
        emit("neg", args(a), () -> Decimal64Utils.negate(a));
        emit("abs", args(a), () -> Decimal64Utils.abs(a));
        emit("canonize", args(a), () -> Decimal64Utils.canonize(a));
        emit("to_f64", args(a), () -> Decimal64Utils.toDouble(a));
        emit("to_i64", args(a), () -> Decimal64Utils.toLong(a));
        emit("to_i32", args(a), () -> Decimal64Utils.toInt(a));
        emit("ceil", args(a), () -> Decimal64Utils.ceiling(a));
        emit("floor", args(a), () -> Decimal64Utils.floor(a));
        emit("trunc", args(a), () -> Decimal64Utils.truncate(a));
        emit("round", args(a), () -> Decimal64Utils.round(a));
        emit("round_even", args(a), () -> Decimal64Utils.roundToNearestTiesToEven(a));
        emit("next_up", args(a), () -> Decimal64Utils.nextUp(a));
        emit("next_down", args(a), () -> Decimal64Utils.nextDown(a));
        emit("unscaled", args(a), () -> Decimal64Utils.getUnscaledValue(a));
        emit("scale", args(a), () -> Decimal64Utils.getScale(a));
        emit("to_string", args(a), () -> Decimal64Utils.toString(a));
        emit("to_float_string", args(a), () -> Decimal64Utils.toFloatString(a));
        emit("to_scientific_string", args(a), () -> Decimal64Utils.toScientificString(a));
        emit("to_comma_string", args(a), () -> Decimal64Utils.toFloatString(a, ','));
    }

    static void rounding(long a) throws IOException {
        int small = random.nextInt(24) - 8;
        int n = random.nextInt(16) == 0 ? random.nextInt(900) - 450 : small;
        emit("scale_by_power", args(a, n), () -> Decimal64Utils.scaleByPowerOfTen(a, n));
        int any = random.nextInt() >> random.nextInt(32);
        emit("scale_by_power", args(a, any), () -> Decimal64Utils.scaleByPowerOfTen(a, any));
        emit("to_fixed_point", args(a, n), () -> Decimal64Utils.toFixedPoint(a, n));
        emit("is_rounded", args(a, n), () -> Decimal64Utils.isRounded(a, n));
        int r = random.nextInt(8) == 0 ? random.nextInt() >> random.nextInt(32)
            : random.nextBoolean() ? 1 + random.nextInt(1000) : (int) TENS[random.nextInt(10)] << random.nextInt(2);
        emit("is_rounded_reciprocal", args(a, r), () -> Decimal64Utils.isRoundedToReciprocal(a, r));
        for (RoundingMode mode : RoundingMode.values()) {
            emit("round_to", args(a, n, mode.ordinal()), () -> Decimal64Utils.round(a, n, mode));
            emit("round_reciprocal", args(a, r, mode.ordinal()), () -> Decimal64Utils.roundToReciprocal(a, r, mode));
        }
        long delta = (random.nextLong() >>> 14) % TENS[1 + random.nextInt(15)];
        int zeros = random.nextInt(19) - 1;
        emit("shorten", args(a, delta, zeros), () -> Decimal64Utils.shortenMantissa(a, delta, zeros));
        long anyDelta = random.nextLong() >> random.nextInt(64);
        emit("shorten", args(a, anyDelta, 0), () -> Decimal64Utils.shortenMantissa(a, anyDelta, 0));
        emit("shorten", args(a, 4L, 1), () -> Decimal64Utils.shortenMantissa(a, 4, 1));
    }

    static void conversion() throws IOException {
        double d = binary();
        emit("from_f64", args(d), () -> Decimal64Utils.fromDouble(d));
        emit("from_decimal_f64", args(d), () -> Decimal64Utils.fromDecimalDouble(d));
        long i = random.nextLong() >> random.nextInt(64);
        emit("from_i64", args(i), () -> Decimal64Utils.fromLong(i));
        int j = (int) i;
        emit("from_i32", args(j), () -> Decimal64Utils.fromInt(j));
        int scale = random.nextInt(8) == 0 ? random.nextInt() >> random.nextInt(32) : random.nextInt(30) - 6;
        emit("from_fixed_point", args(i, scale), () -> Decimal64Utils.fromFixedPoint(i, scale));
        emit("from_fixed_point_i32", args(j, scale), () -> Decimal64Utils.fromFixedPoint(j, scale));

        BigInteger unscaled = new BigInteger(random.nextInt(127), random);
        if (random.nextBoolean())
            unscaled = unscaled.negate();
        if (random.nextInt(3) == 0) {
            long c = Decimal64Utils.getUnscaledValue(decimal(), 1);
            unscaled = BigInteger.valueOf(c).multiply(BigInteger.TEN.pow(random.nextInt(20)));
        }
        int bigScale = random.nextInt(4) == 0 ? random.nextInt(900) - 450 : random.nextInt(40) - 10;
        BigDecimal big = random.nextInt(8) == 0 ? subnormalTie() : new BigDecimal(unscaled, bigScale);
        Object[] args = args(encode(big.unscaledValue().toString()), big.scale());
        emit("from_scaled", args, () -> Decimal64Utils.fromBigDecimal(big));
        // fromBigDecimalExact rejects some representable values, so exactness is established by a round trip.
        emit("from_scaled_exact", args, () -> {
            long v = Decimal64Utils.fromBigDecimal(big);
            if (Decimal64Utils.toBigDecimal(v).compareTo(big) != 0)
                throw new ArithmeticException();
            return v;
        });

        String text = text();
        for (String marks : new String[]{".", ",", ".,", "\u066b."}) {
            Decimal64Status status = new Decimal64Status();
            emit("parse", args(encode(text), encode(marks)), () -> {
                Decimal64Utils.tryParse(text, 0, text.length(), marks, status);
                return status.getStatusCode() + ":" + Long.toHexString(status.getUnderlying());
            });
        }
    }

    public static void main(String[] argv) throws IOException {
        random = new Random(Long.parseLong(argv[0]));
        for (long v : SPECIAL)
            unary(v);
        for (long n = Long.parseLong(argv[1]); n > 0; n--)
            round();
        out.flush();
    }
}
