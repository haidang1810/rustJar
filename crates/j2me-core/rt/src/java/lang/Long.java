package java.lang;

public final class Long extends Number {
    public static final Class TYPE = Primitive.type("long");
    public static Long valueOf(long v) { return new Long(v); }
    public static Long valueOf(String s) { return new Long(parseLong(s)); }
    public static String toHexString(long v) {
        char[] digits = new char[16];
        int i = digits.length;
        do {
            digits[--i] = "0123456789abcdef".charAt((int) (v & 15));
            v >>>= 4;
        } while (v != 0);
        return new String(digits, i, digits.length - i);
    }
    public int intValue() { return (int) value; }

    public static final long MIN_VALUE = 0x8000000000000000L;
    public static final long MAX_VALUE = 0x7fffffffffffffffL;
    private final long value;

    public Long(long value) { this.value = value; }
    public static native String toString(long i, int radix);
    public static String toString(long i) { return toString(i, 10); }
    public static long parseLong(String s) throws NumberFormatException { return parseLong(s, 10); }
    public static native long parseLong(String s, int radix) throws NumberFormatException;
    public long longValue() { return value; }
    public float floatValue() { return (float) value; }
    public double doubleValue() { return (double) value; }
    public String toString() { return toString(value, 10); }
    public int hashCode() { return (int) (value ^ (value >>> 32)); }
    public boolean equals(Object obj) {
        return (obj instanceof Long) && (value == ((Long) obj).longValue());
    }
}
