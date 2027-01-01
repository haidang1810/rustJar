package java.lang;

/** Erased ABI used by javac-generated enum classes, including constant-specific subclasses. */
public abstract class Enum implements Comparable, java.io.Serializable {
    private final String name;
    private final int ordinal;

    protected Enum(String name, int ordinal) {
        this.name = name;
        this.ordinal = ordinal;
    }

    public final String name() { return name; }
    public final int ordinal() { return ordinal; }
    public String toString() { return name; }
    public final boolean equals(Object other) { return this == other; }
    public final int hashCode() { return super.hashCode(); }

    public final Class getDeclaringClass() {
        Class type = getClass();
        return type.isEnum() ? type : type.getSuperclass();
    }

    public final int compareTo(Enum other) {
        if (getDeclaringClass() != other.getDeclaringClass()) throw new ClassCastException();
        return ordinal - other.ordinal;
    }

    public final int compareTo(Object other) { return compareTo((Enum)other); }

    public static Enum valueOf(Class type, String name) {
        if (name == null) throw new NullPointerException("Name is null");
        Object[] constants = type.getEnumConstants();
        if (constants == null) throw new IllegalArgumentException(type.getName() + " is not an enum class");
        for (int i = 0; i < constants.length; i++) {
            Enum e = (Enum)constants[i];
            if (e.name.equals(name)) return e;
        }
        throw new IllegalArgumentException("No enum constant " + type.getName() + "." + name);
    }
}
