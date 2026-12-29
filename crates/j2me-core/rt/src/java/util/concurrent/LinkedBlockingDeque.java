package java.util.concurrent;

public class LinkedBlockingDeque implements BlockingQueue {
    private final java.util.Vector queue = new java.util.Vector();

    public synchronized boolean add(Object o) {
        if (o == null) throw new NullPointerException();
        queue.addElement(o);
        notifyAll();
        return true;
    }

    public synchronized Object take() throws InterruptedException {
        while (queue.isEmpty()) wait();
        return queue.remove(0);
    }

    public synchronized Object poll(long timeout, TimeUnit unit) throws InterruptedException {
        long start = System.currentTimeMillis();
        long ms = unit.toMillis(timeout);
        while (queue.isEmpty()) {
            long elapsed = System.currentTimeMillis() - start;
            if (ms <= elapsed) return null;
            wait(ms - elapsed);
        }
        return queue.remove(0);
    }
}
