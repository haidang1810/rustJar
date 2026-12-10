package java.util;

public class Timer {
    private final Vector queue = new Vector();
    private boolean cancelled;
    private final TimerThread thread;

    public Timer() {
        thread = new TimerThread(this);
        thread.start();
    }

    public void schedule(TimerTask task, long delay) {
        if (delay < 0) throw new IllegalArgumentException("Negative delay.");
        sched(task, System.currentTimeMillis() + delay, 0, false);
    }
    public void schedule(TimerTask task, Date time) {
        sched(task, time.getTime(), 0, false);
    }
    public void schedule(TimerTask task, long delay, long period) {
        if (delay < 0) throw new IllegalArgumentException("Negative delay.");
        if (period <= 0) throw new IllegalArgumentException("Non-positive period.");
        sched(task, System.currentTimeMillis() + delay, period, false);
    }
    public void schedule(TimerTask task, Date firstTime, long period) {
        if (period <= 0) throw new IllegalArgumentException("Non-positive period.");
        sched(task, firstTime.getTime(), period, false);
    }
    public void scheduleAtFixedRate(TimerTask task, long delay, long period) {
        if (delay < 0) throw new IllegalArgumentException("Negative delay.");
        if (period <= 0) throw new IllegalArgumentException("Non-positive period.");
        sched(task, System.currentTimeMillis() + delay, period, true);
    }
    public void scheduleAtFixedRate(TimerTask task, Date firstTime, long period) {
        if (period <= 0) throw new IllegalArgumentException("Non-positive period.");
        sched(task, firstTime.getTime(), period, true);
    }

    private void sched(TimerTask task, long time, long period, boolean fixedRate) {
        if (time < 0) throw new IllegalArgumentException("Illegal execution time.");
        synchronized (queue) {
            if (cancelled) throw new IllegalStateException("Timer already cancelled.");
            synchronized (task.lock) {
                if (task.state != TimerTask.VIRGIN) throw new IllegalStateException("Task already scheduled or cancelled");
                task.nextExecutionTime = time;
                task.period = period;
                task.fixedRate = fixedRate;
                task.state = TimerTask.SCHEDULED;
            }
            queue.addElement(task);
            queue.notify();
        }
    }

    public void cancel() {
        synchronized (queue) {
            cancelled = true;
            queue.removeAllElements();
            queue.notify();
        }
    }

    /** Body of the timer thread. */
    void mainLoop() {
        while (true) {
            TimerTask task = null;
            synchronized (queue) {
                while (queue.isEmpty() && !cancelled) {
                    try { queue.wait(); } catch (InterruptedException e) { }
                }
                if (cancelled) return;
                // Earliest task.
                int best = -1;
                long bestTime = 0;
                for (int i = 0; i < queue.size(); i++) {
                    TimerTask t = (TimerTask) queue.elementAt(i);
                    if (t.state == TimerTask.CANCELLED) {
                        queue.removeElementAt(i--);
                        continue;
                    }
                    if (best < 0 || t.nextExecutionTime < bestTime) {
                        best = i;
                        bestTime = t.nextExecutionTime;
                    }
                }
                if (best < 0) continue;
                long now = System.currentTimeMillis();
                if (bestTime > now) {
                    try { queue.wait(bestTime - now); } catch (InterruptedException e) { }
                    continue;
                }
                task = (TimerTask) queue.elementAt(best);
                synchronized (task.lock) {
                    if (task.period == 0) {
                        queue.removeElementAt(best);
                        task.state = TimerTask.EXECUTED;
                    } else {
                        task.nextExecutionTime = task.fixedRate ? task.nextExecutionTime + task.period : now + task.period;
                    }
                }
            }
            try {
                task.run();
            } catch (RuntimeException e) {
                synchronized (queue) {
                    cancelled = true;
                    queue.removeAllElements();
                }
                throw e;
            }
        }
    }
}

final class TimerThread extends Thread {
    private final Timer timer;
    TimerThread(Timer t) { timer = t; }
    public void run() { timer.mainLoop(); }
}
