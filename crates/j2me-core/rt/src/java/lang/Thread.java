package java.lang;

/** Green thread. Scheduling lives in the VM; see natives/thread.rs. */
public class Thread implements Runnable {
    public static final int MIN_PRIORITY = 1;
    public static final int NORM_PRIORITY = 5;
    public static final int MAX_PRIORITY = 10;

    private Runnable target;
    private String name;
    private int priority = NORM_PRIORITY;
    private boolean started;
    private static int counter;
    java.util.WeakHashMap locals;

    public Thread() { this(null, null); }
    public Thread(Runnable target) { this(target, null); }
    public Thread(String name) { this(null, name); }
    public Thread(Runnable target, String name) {
        this.target = target;
        this.name = name != null ? name : "Thread-" + nextNum();
    }
    private static synchronized int nextNum() { return counter++; }

    public void run() {
        if (target != null) target.run();
    }

    /** Lifecycle states exposed by the green-thread scheduler. */
    public static final class State {
        public static final State NEW = new State("NEW");
        public static final State RUNNABLE = new State("RUNNABLE");
        public static final State TERMINATED = new State("TERMINATED");
        private final String name;
        private State(String name) { this.name = name; }
        public String toString() { return name; }
    }

    public State getState() {
        if (!started) return State.NEW;
        return isAlive() ? State.RUNNABLE : State.TERMINATED;
    }

    public synchronized void start() {
        if (started) throw new IllegalThreadStateException();
        started = true;
        start0();
    }
    private native void start0();

    public static native Thread currentThread();
    public static native void sleep(long millis) throws InterruptedException;

    public static void sleep(long millis, int nanos) throws InterruptedException {
        sleep(nanos > 0 && millis < Long.MAX_VALUE ? millis + 1 : millis);
    }
    public static native void yield();
    public static native int activeCount();
    public final native boolean isAlive();
    public native void interrupt();
    public boolean isInterrupted() { return isInterrupted0(); }
    private native boolean isInterrupted0();
    public static boolean interrupted() { return interrupted0(); }
    private static native boolean interrupted0();

    public final void join() throws InterruptedException { join0(0); }
    public final void join(long millis) throws InterruptedException {
        if (millis < 0) throw new IllegalArgumentException("timeout value is negative");
        join0(millis);
    }
    private native void join0(long millis) throws InterruptedException;

    public final void setPriority(int newPriority) {
        if (newPriority > MAX_PRIORITY || newPriority < MIN_PRIORITY) throw new IllegalArgumentException();
        priority = newPriority;
    }
    public final int getPriority() { return priority; }
    public final String getName() { return name; }
    public final void setName(String name) { this.name = name; }
    public boolean isDaemon() { return false; }
    public void setDaemon(boolean on) { }

    public String toString() { return "Thread[" + name + "," + priority + "]"; }
}
