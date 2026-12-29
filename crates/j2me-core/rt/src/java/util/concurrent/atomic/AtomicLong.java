package java.util.concurrent.atomic;

public class AtomicLong {
    private long value;
    public AtomicLong() {}
    public AtomicLong(long initial) { value = initial; }
    public synchronized long get() { return value; }
    public synchronized void set(long v) { value = v; }
    public synchronized boolean compareAndSet(long expect, long update) {
        if (value != expect) return false;
        value = update;
        return true;
    }
}
