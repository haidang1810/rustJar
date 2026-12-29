package java.lang;

public final class Boolean {
    public static final Class TYPE = Primitive.type("boolean");
    public static final Boolean TRUE = new Boolean(true);
    public static final Boolean FALSE = new Boolean(false);
    private final boolean value;

    public static boolean parseBoolean(String s) { return "true".equalsIgnoreCase(s); }
    public static Boolean valueOf(boolean v) { return v ? TRUE : FALSE; }
    public static Boolean valueOf(String s) { return valueOf(parseBoolean(s)); }
    public Boolean(boolean value) { this.value = value; }
    public boolean booleanValue() { return value; }
    public String toString() { return value ? "true" : "false"; }
    public int hashCode() { return value ? 1231 : 1237; }
    public boolean equals(Object obj) {
        return (obj instanceof Boolean) && (value == ((Boolean) obj).booleanValue());
    }
}
