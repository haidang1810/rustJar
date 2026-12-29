package java.util.concurrent;

/** One-shot delayed tasks on a single green thread, using the VM clock. */
public final class Executors {
    private Executors() {}
    public static ScheduledExecutorService newSingleThreadScheduledExecutor(ThreadFactory factory) {
        if (factory == null) throw new NullPointerException();
        return new Scheduler(factory);
    }

    private static final class Task implements ScheduledFuture {
        final long due;
        final Runnable command;
        Task next;
        boolean cancelled, running, done;

        Task(long due, Runnable command) { this.due = due; this.command = command; }
        public synchronized boolean cancel(boolean interrupt) {
            if (done || running) return false;
            cancelled = done = true;
            return true;
        }
        public synchronized boolean isCancelled() { return cancelled; }
        public synchronized boolean isDone() { return done; }
        void execute() {
            synchronized (this) {
                if (done) return;
                running = true;
            }
            try { command.run(); }
            catch (Throwable e) { e.printStackTrace(); }
            finally { synchronized (this) { done = true; running = false; } }
        }
    }

    private static final class Scheduler implements ScheduledExecutorService, Runnable {
        final ThreadFactory factory;
        Task head;
        Thread worker;

        Scheduler(ThreadFactory factory) { this.factory = factory; }
        public synchronized ScheduledFuture schedule(Runnable command, long delay, TimeUnit unit) {
            if (command == null) throw new NullPointerException();
            long now = System.currentTimeMillis();
            long ms = unit.toMillis(delay);
            Task task = new Task(ms <= 0 ? now : ms > Long.MAX_VALUE - now ? Long.MAX_VALUE : now + ms, command);
            if (head == null || task.due < head.due) {
                task.next = head;
                head = task;
            } else {
                Task p = head;
                while (p.next != null && p.next.due <= task.due) p = p.next;
                task.next = p.next;
                p.next = task;
            }
            if (worker == null) {
                worker = factory.newThread(this);
                worker.start();
            }
            notifyAll();
            return task;
        }
        public void run() {
            while (true) {
                Task task;
                synchronized (this) {
                    if (head == null) {
                        worker = null;
                        return;
                    }
                    long delay = head.due - System.currentTimeMillis();
                    if (delay > 0 && !head.isCancelled()) {
                        try { wait(delay); } catch (InterruptedException ignored) {}
                        continue;
                    }
                    task = head;
                    head = head.next;
                    task.next = null;
                }
                task.execute();
            }
        }
    }
}
