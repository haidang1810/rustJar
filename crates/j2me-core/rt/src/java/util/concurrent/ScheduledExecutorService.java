package java.util.concurrent;

public interface ScheduledExecutorService {
    ScheduledFuture schedule(Runnable command, long delay, TimeUnit unit);
}
