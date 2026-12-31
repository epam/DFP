package com.epam.deltix.dfp;

import org.junit.Assert;
import org.junit.Test;

import java.math.BigDecimal;
import java.math.BigInteger;
import java.security.SecureRandom;
import java.util.Random;

public class BigDecimalTest {
    @Test
    public void conversionToBigDecimalAndBack() {
        final int seed = new SecureRandom().nextInt();
        final Random random = new Random(seed);
        @Decimal final long d64Pi = Decimal64Utils.fromDouble(Math.PI);

        final double testLogRange = Math.log(Double.MAX_VALUE / Math.PI);

        for (@Decimal final long testValue : new long[]{
            Decimal64Utils.ZERO,
            Decimal64Utils.MIN_VALUE,
            Decimal64Utils.MAX_VALUE,
            Decimal64Utils.MIN_POSITIVE_VALUE,
            Decimal64Utils.MAX_NEGATIVE_VALUE
        }) {
            toBigDecimalAndBack(testValue);
            toBigDecimalAndBack(Decimal64Utils.negate(testValue));
        }

        final long tic = System.nanoTime();
        while (System.nanoTime() - tic < 5 * 1000_000_000L) {
            for (int i = 0; i < 1000_000; ++i) {
                double testDouble = Math.exp((random.nextDouble() * 2 - 1) * testLogRange);
                if (random.nextInt(1000) < 500)
                    testDouble = -testDouble;
                final long aD64 = Decimal64Utils.multiply(Decimal64Utils.fromDouble(testDouble), d64Pi); // Expand mantissa

                toBigDecimalAndBack(aD64);
            }
        }
    }

    private static void toBigDecimalAndBack(@Decimal final long aD64) {
        final String aStr = Decimal64Utils.toString(aD64);

        final BigDecimal big = Decimal64Utils.toBigDecimal(aD64);

        String bigStr = big.toPlainString();
        if (bigStr.contains("."))
            bigStr = trimBackZerosAndDot(bigStr);

        if (!aStr.equals(bigStr))
            throw new RuntimeException("Conversion of " + aD64 + " error: " + aStr + " != " + bigStr);

        final long bD64 = Decimal64Utils.fromBigDecimalExact(big);

        if (!Decimal64Utils.equals(aD64, bD64))
            throw new RuntimeException("Restoration fail on " + aD64 + ": !equals(" + aStr + ", " + Decimal64Utils.toString(bD64) + ")");
    }

    private static String trimBackZerosAndDot(String str) {
        int trimIndex = str.length();
        while (trimIndex > 0 && str.charAt(trimIndex - 1) == '0')
            trimIndex--;
        if (trimIndex != str.length()) {
            if (trimIndex > 0 && str.charAt(trimIndex - 1) == '.')
                trimIndex--;
            str = str.substring(0, trimIndex);
        }
        return str;
    }

    @Test
    public void bigDecimalToDecimal64CornerCases() {
        final BigDecimal dbPi = BigDecimal.valueOf(Math.PI);

        for (final BigDecimal testBigDecimal : new BigDecimal[]{
            BigDecimal.valueOf(Long.MAX_VALUE, 0).add(BigDecimal.valueOf(123L, 0)),
            BigDecimal.valueOf(Long.MIN_VALUE, 0),
            BigDecimal.valueOf(Long.MAX_VALUE, 0),
            BigDecimal.ZERO,
            BigDecimal.valueOf(Integer.MAX_VALUE / 2, 200),
            BigDecimal.valueOf(Integer.MAX_VALUE / 2, -200),
            BigDecimal.valueOf(Long.MAX_VALUE / 2, 100),
            BigDecimal.valueOf(Long.MAX_VALUE / 2, -100),
            BigDecimal.valueOf(Long.MAX_VALUE / 2, 100).multiply(dbPi).multiply(dbPi),
        }) {
            toDecimal64(testBigDecimal);
            toDecimal64(testBigDecimal.negate());
        }
    }

    private static void toDecimal64(final BigDecimal a) {
        @Decimal final long b = Decimal64Utils.fromBigDecimal(a);

        final String aStr = a.toPlainString();
        String bStr = Decimal64Utils.toString(b);
        if (!aStr.contains(".") && aStr.length() != bStr.length())
            throw new RuntimeException("BigDecimal(=" + a + ") conversion to Decimal64 order mismatch.");

        bStr = trimBackZerosAndDot(Decimal64Utils.toString(b));
        if (!bStr.isEmpty())
            bStr = bStr.substring(0, bStr.length() - 1); // Remove rounded symbol

        if (!aStr.startsWith(bStr))
            throw new RuntimeException("BigDecimal(=" + a + ") conversion to Decimal64 precision loss.");
    }

    @Test
    public void fromBigDecimalExactRepresentable() {
        for (final String testValue : new String[]{
            // Trailing zeros beyond 62 bits
            "1.000000000000000000", "10.000000000000000000", "9999999999999999.000000000000000000",
            "1E19", "10000000000000000000", "9999999999999999000", "99999999999999990000",
            // Around the 62-bit boundary
            "4611686018427387000", "4611686018427388000", "9223372036854775000", "9223372036854776000",
            // Lower end of the exponent range
            "1E-398", "5E-398", "50E-399", "1000000000000000E-413", "9999999999999999E-398", "99999999999999990E-399",
            "5000000000000000000000000000000E-428",
            // Upper end of the exponent range
            "1E384", "1E369", "9999999999999999E369", "99999999999999990000E365",
            // Zeros
            "0", "0.000000000000000000", "0E-398", "0E-399", "0E-420", "0E+400", "0E-2147483647", "0E+2147483647",
        }) {
            checkExact(new BigDecimal(testValue), true);
            checkExact(new BigDecimal(testValue).negate(), true);
        }

        checkExact(BigDecimal.ONE.setScale(5000), true);
        Assert.assertEquals(Decimal64Utils.NULL, Decimal64Utils.fromBigDecimalExact(null));
    }

    @Test
    public void fromBigDecimalExactUnrepresentable() {
        for (final String testValue : new String[]{
            "10.000000000000000001", "10000000000000000001", "12345678901234567", "99999999999999999000",
            "4611686018427387904", "9223372036854775808",
            "1E-399", "5E-399", "15E-399", "1E-414", "1E-415", "1000000000000000E-414", "9999999999999999E-399",
            "1E385", "9999999999999999E370", "1E-2147483647", "1E+2147483647",
        }) {
            checkExact(new BigDecimal(testValue), false);
            checkExact(new BigDecimal(testValue).negate(), false);
        }

        checkExact(BigDecimal.ONE.setScale(5000).add(BigDecimal.ONE.movePointLeft(5000)), false);
    }

    @Test
    public void fromBigDecimalExactRandom() {
        final int seed = new SecureRandom().nextInt();
        final Random random = new Random(seed);

        try {
            for (int i = 0; i < 1000_000; ++i) {
                // Up to 19 significant digits followed by up to 30 zeros
                final BigInteger unscaled = new BigInteger(1 + random.nextInt(60), random)
                    .multiply(BigInteger.TEN.pow(random.nextInt(31)));
                final int scale;
                switch (random.nextInt(3)) {
                    case 0:
                        scale = 380 + random.nextInt(60);
                        break;
                    case 1:
                        scale = -390 + random.nextInt(60);
                        break;
                    default:
                        scale = random.nextInt(40);
                }

                final BigDecimal value = new BigDecimal(random.nextBoolean() ? unscaled : unscaled.negate(), scale);
                checkExact(value, isRepresentable(value));
            }
        } catch (final Throwable e) {
            throw new RuntimeException("Failed with seed " + seed, e);
        }
    }

    private static boolean isRepresentable(final BigDecimal value) {
        if (value.signum() == 0)
            return true;
        // value = coefficient * 10^exponent, where the coefficient has no trailing zeros
        final BigDecimal stripped = value.stripTrailingZeros();
        final int exponent = -stripped.scale();
        return stripped.precision() <= 16 && exponent >= -398 && exponent + stripped.precision() <= 385;
    }

    private static void checkExact(final BigDecimal value, final boolean representable) {
        @Decimal final long result;
        try {
            result = Decimal64Utils.fromBigDecimalExact(value);
        } catch (final IllegalArgumentException e) {
            if (representable)
                throw new AssertionError("Representable value " + value + " is rejected.", e);
            return;
        }
        if (!representable)
            throw new AssertionError("Unrepresentable value " + value + " is converted to " + Decimal64Utils.toString(result));
        if (!Decimal64Utils.isFinite(result) || Decimal64Utils.toBigDecimal(result).compareTo(value) != 0)
            throw new AssertionError("Value " + value + " is converted to " + Decimal64Utils.toString(result));
    }
}
