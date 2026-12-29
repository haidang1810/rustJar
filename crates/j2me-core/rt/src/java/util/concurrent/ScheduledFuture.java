package java.util.concurrent;

public interface ScheduledFuture {
    boolean cancel(boolean mayInterruptIfRunning);
    boolean isCancelled();
    boolean isDone();
}
