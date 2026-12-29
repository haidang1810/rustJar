package java.util.concurrent;

public interface BlockingQueue {
    boolean add(Object o);
    Object take() throws InterruptedException;
    Object poll(long timeout, TimeUnit unit) throws InterruptedException;
}
