package java.util;

public final class Arrays {
    private Arrays() {}
    private static native Object[] newLike(Object[] src, int length);

    public static Object[] copyOf(Object[] src, int length) {
        Object[] out = newLike(src, length);
        System.arraycopy(src, 0, out, 0, Math.min(src.length, length));
        return out;
    }
    public static List asList(Object[] a) {
        ArrayList list = new ArrayList(a.length);
        for (int i = 0; i < a.length; i++) list.add(a[i]);
        return list;
    }
    public static byte[] copyOf(byte[] src, int length) {
        byte[] out = new byte[length];
        System.arraycopy(src, 0, out, 0, Math.min(src.length, length));
        return out;
    }
    public static void fill(byte[] a, byte v) {
        for (int i = 0; i < a.length; i++) a[i] = v;
    }
    public static int[] copyOf(int[] src, int length) {
        int[] out = new int[length];
        System.arraycopy(src, 0, out, 0, Math.min(src.length, length));
        return out;
    }
    public static void fill(int[] a, int v) {
        for (int i = 0; i < a.length; i++) a[i] = v;
    }
    public static short[] copyOf(short[] src, int length) {
        short[] out = new short[length];
        System.arraycopy(src, 0, out, 0, Math.min(src.length, length));
        return out;
    }
    public static void fill(short[] a, short v) {
        for (int i = 0; i < a.length; i++) a[i] = v;
    }
    public static long[] copyOf(long[] src, int length) {
        long[] out = new long[length];
        System.arraycopy(src, 0, out, 0, Math.min(src.length, length));
        return out;
    }
    public static void fill(long[] a, long v) {
        for (int i = 0; i < a.length; i++) a[i] = v;
    }
}
