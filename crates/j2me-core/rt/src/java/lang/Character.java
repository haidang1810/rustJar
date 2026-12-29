package java.lang;

public final class Character {
    public static final Class TYPE = Primitive.type("char");
    public static final int MIN_RADIX = 2;
    public static final int MAX_RADIX = 36;
    public static final char MIN_VALUE = (char) 0;
    public static final char MAX_VALUE = (char) 0xFFFF;
    private final char value;

    public Character(char value) { this.value = value; }
    public char charValue() { return value; }
    public int hashCode() { return (int) value; }
    public boolean equals(Object obj) {
        return (obj instanceof Character) && (value == ((Character) obj).charValue());
    }
    public String toString() { return String.valueOf(value); }

    public static native boolean isLowerCase(char ch);
    public static native boolean isUpperCase(char ch);
    public static boolean isDigit(char ch) { return ch >= '0' && ch <= '9'; }
    public static native char toLowerCase(char ch);
    public static native char toUpperCase(char ch);
    public static int digit(char ch, int radix) {
        int v;
        if (ch >= '0' && ch <= '9') v = ch - '0';
        else if (ch >= 'a' && ch <= 'z') v = ch - 'a' + 10;
        else if (ch >= 'A' && ch <= 'Z') v = ch - 'A' + 10;
        else return -1;
        return (radix >= MIN_RADIX && radix <= MAX_RADIX && v < radix) ? v : -1;
    }
    public static boolean isSpace(char ch) {
        return ch == ' ' || ch == '\t' || ch == '\n' || ch == '\r' || ch == '\f';
    }
    public static boolean isWhitespace(char ch) { return isSpace(ch); }
    public static boolean isLetter(char ch) { return isLowerCase(ch) || isUpperCase(ch); }
    public static boolean isLetterOrDigit(char ch) { return isLetter(ch) || isDigit(ch); }
    public static char forDigit(int digit, int radix) {
        if (digit >= radix || digit < 0 || radix < MIN_RADIX || radix > MAX_RADIX) return '\0';
        return digit < 10 ? (char) ('0' + digit) : (char) ('a' - 10 + digit);
    }
}
