// Green threads: monitors, wait/notify, sleep ordering, join, interrupt, Timer.
// Output must not depend on scheduling details, so a real JVM prints the same.
import java.util.Timer;
import java.util.TimerTask;
import java.util.Vector;

class Counter {
    private int n;
    synchronized void inc() {
        int v = n;
        Thread.yield();
        n = v + 1;
    }
    synchronized int get() { return n; }
}

class Queue {
    private final Vector items = new Vector();
    private boolean closed;
    synchronized void put(Object o) {
        items.addElement(o);
        notifyAll();
    }
    synchronized void close() {
        closed = true;
        notifyAll();
    }
    synchronized Object take() throws InterruptedException {
        while (items.isEmpty() && !closed) wait();
        if (items.isEmpty()) return null;
        Object o = items.elementAt(0);
        items.removeElementAt(0);
        return o;
    }
}

class Worker extends Thread {
    private final Counter c;
    Worker(Counter c, String name) { super(name); this.c = c; }
    public void run() {
        for (int i = 0; i < 500; i++) c.inc();
    }
}

public class Threads {
    static final Object lock = new Object();
    static int shared;
    static StringBuffer order = new StringBuffer();

    static void log(String s) {
        synchronized (order) { order.append(s).append(' '); }
    }

    public static void main(String[] args) throws Exception {
        System.out.println("main=" + Thread.currentThread().getName());

        // 1. synchronized methods keep a counter exact.
        Counter c = new Counter();
        Thread[] ws = new Thread[4];
        for (int i = 0; i < ws.length; i++) {
            ws[i] = new Worker(c, "w" + i);
            ws[i].start();
        }
        for (int i = 0; i < ws.length; i++) ws[i].join();
        System.out.println("counter=" + c.get());
        System.out.println("alive=" + ws[0].isAlive());

        // 2. synchronized blocks.
        Thread[] ts = new Thread[3];
        for (int i = 0; i < ts.length; i++) {
            ts[i] = new Thread(new Runnable() {
                public void run() {
                    for (int k = 0; k < 300; k++) {
                        synchronized (lock) {
                            int v = shared;
                            Thread.yield();
                            shared = v + 1;
                        }
                    }
                }
            });
            ts[i].start();
        }
        for (int i = 0; i < ts.length; i++) ts[i].join();
        System.out.println("shared=" + shared);

        // 3. producer / consumer with wait/notifyAll.
        final Queue q = new Queue();
        final int[] sum = new int[1];
        Thread consumer = new Thread() {
            public void run() {
                try {
                    Object o;
                    while ((o = q.take()) != null) sum[0] += ((Integer) o).intValue();
                } catch (InterruptedException e) {
                    System.out.println("unexpected interrupt");
                }
            }
        };
        consumer.start();
        for (int i = 1; i <= 100; i++) {
            q.put(new Integer(i));
            if (i % 10 == 0) Thread.sleep(1);
        }
        q.close();
        consumer.join();
        System.out.println("sum=" + sum[0]);

        // 4. sleep ordering.
        Thread slow = new Thread() {
            public void run() {
                try { Thread.sleep(300); } catch (InterruptedException e) { }
                log("slow");
            }
        };
        Thread fast = new Thread() {
            public void run() {
                try { Thread.sleep(100); } catch (InterruptedException e) { }
                log("fast");
            }
        };
        slow.start();
        fast.start();
        slow.join();
        fast.join();
        System.out.println("order=" + order.toString().trim());

        // 5. interrupt a sleeping thread.
        Thread sleeper = new Thread() {
            public void run() {
                try {
                    Thread.sleep(100000);
                    System.out.println("woke normally");
                } catch (InterruptedException e) {
                    System.out.println("sleeper interrupted");
                }
            }
        };
        sleeper.start();
        Thread.sleep(50);
        sleeper.interrupt();
        sleeper.join();

        // 6. wait with timeout returns.
        long t0 = System.currentTimeMillis();
        synchronized (lock) { lock.wait(200); }
        long dt = System.currentTimeMillis() - t0;
        System.out.println("waited>=200: " + (dt >= 190));

        // 7. IllegalMonitorStateException.
        try {
            lock.notify();
        } catch (IllegalMonitorStateException e) {
            System.out.println("IMSE");
        }

        // 8. Timer.
        final Timer timer = new Timer();
        final int[] ticks = new int[1];
        timer.schedule(new TimerTask() {
            public void run() {
                ticks[0]++;
                if (ticks[0] == 3) {
                    synchronized (ticks) { ticks.notify(); }
                }
            }
        }, 10, 20);
        synchronized (ticks) {
            while (ticks[0] < 3) ticks.wait();
        }
        timer.cancel();
        System.out.println("ticks>=3");

        // 9. an uncaught exception kills only its thread.
        Thread bad = new Thread() {
            public void run() { throw new IllegalStateException("in thread"); }
        };
        bad.start();
        bad.join();
        System.out.println("still running");
        System.out.println("done");
    }
}
