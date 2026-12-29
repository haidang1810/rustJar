package java.lang;

public final class Short extends Number {
    public static final Class TYPE = Primitive.type("short");
    public static Short valueOf(short v) { return new Short(v); }
    public int intValue() { return (int) value; }
    public long longValue() { return (long) value; }
    public float floatValue() { return (float) value; }
    public double doubleValue() { return (double) value; }

    public static final short MIN_VALUE = -32768;
    public static final short MAX_VALUE = 32767;
    private final short value;

    public Short(short value) { this.value = value; }
    public static short parseShort(String s) throws NumberFormatException { return parseShort(s, 10); }
    public static short parseShort(String s, int radix) throws NumberFormatException {
        int i = Integer.parseInt(s, radix);
        if (i < MIN_VALUE || i > MAX_VALUE) throw new NumberFormatException(s);
        return (short) i;
    }
    public short shortValue() { return value; }
    public String toString() { return String.valueOf((int) value); }
    public int hashCode() { return value; }
    public boolean equals(Object obj) {
        return (obj instanceof Short) && (value == ((Short) obj).shortValue());
    }
}
