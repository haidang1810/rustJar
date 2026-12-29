package java.lang.reflect;

/** Java SE API (not CLDC): enough reflection to access public fields by name. */
public final class Field {
    private final int cls;
    private final int slot;
    private final boolean isStatic;
    private final String name;
    private final String desc;

    Field(int cls, int slot, boolean isStatic, String name, String desc) {
        this.cls = cls;
        this.slot = slot;
        this.isStatic = isStatic;
        this.name = name;
        this.desc = desc;
    }

    public String getName() {
        return name;
    }

    public Object get(Object obj) throws IllegalAccessException {
        return get0(cls, slot, isStatic, desc, obj);
    }

    public void set(Object obj, Object value) throws IllegalAccessException {
        set0(cls, slot, isStatic, obj, value);
    }

    public int getInt(Object obj) throws IllegalAccessException {
        Object value = get(obj);
        if (value instanceof Character) return ((Character)value).charValue();
        if (value instanceof Integer || value instanceof Short || value instanceof Byte)
            return ((Number)value).intValue();
        throw new IllegalArgumentException();
    }

    public void setInt(Object obj, int value) throws IllegalAccessException {
        set(obj, Integer.valueOf(value));
    }

    private static native void set0(int cls, int slot, boolean isStatic, Object obj, Object value);
    private static native Object get0(int cls, int slot, boolean isStatic, String desc, Object obj);
}
