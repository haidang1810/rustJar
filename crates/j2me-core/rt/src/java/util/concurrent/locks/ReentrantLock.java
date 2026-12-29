package java.util.concurrent.locks;

public class ReentrantLock implements Lock {
    private Thread owner;
    private int depth;
    public synchronized void lock() {
        Thread current = Thread.currentThread();
        while (owner != null && owner != current) {
            try { wait(); } catch (InterruptedException ignored) {}
        }
        owner = current;
        depth++;
    }
    public synchronized void unlock() {
        if (owner != Thread.currentThread()) throw new IllegalMonitorStateException();
        if (--depth == 0) {
            owner = null;
            notifyAll();
        }
    }
}
