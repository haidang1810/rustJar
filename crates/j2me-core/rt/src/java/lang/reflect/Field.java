package java.lang.reflect;

/** Java SE API (not CLDC): enough reflection to read public fields by name. */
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

    private static native Object get0(int cls, int slot, boolean isStatic, String desc, Object obj);
}
