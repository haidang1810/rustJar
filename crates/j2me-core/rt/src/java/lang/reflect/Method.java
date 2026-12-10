package java.lang.reflect;

/** Java SE API (not CLDC): enough reflection to call public methods by name. */
public final class Method {
    private final int cls;
    private final int idx;
    private final String name;

    Method(int cls, int idx, String name) {
        this.cls = cls;
        this.idx = idx;
        this.name = name;
    }

    public String getName() {
        return name;
    }

    public Object invoke(Object obj, Object[] args) throws IllegalAccessException, InvocationTargetException {
        return invoke0(cls, idx, obj, args);
    }

    private static native Object invoke0(int cls, int idx, Object obj, Object[] args);
}
