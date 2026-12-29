package java.util.concurrent;

public class ThreadLocalRandom extends java.util.Random {
    private static final ThreadLocal local = new ThreadLocal() {
        protected Object initialValue() { return new ThreadLocalRandom(); }
    };
    public static ThreadLocalRandom current() { return (ThreadLocalRandom)local.get(); }
    public int nextInt(int min, int max) {
        if (max <= min) throw new IllegalArgumentException();
        if (max-min > 0) return min + nextInt(max-min);
        int v;
        do { v = nextInt(); } while (v < min || v >= max);
        return v;
    }
}
