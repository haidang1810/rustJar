package java.util.concurrent;

public final class TimeUnit {
    public static final TimeUnit MILLISECONDS = new TimeUnit(1);
    public static final TimeUnit SECONDS = new TimeUnit(1000);
    private final long multiplier;
    private TimeUnit(long m) { multiplier = m; }
    public long toMillis(long value) {
        if (value > Long.MAX_VALUE / multiplier) return Long.MAX_VALUE;
        if (value < Long.MIN_VALUE / multiplier) return Long.MIN_VALUE;
        return value * multiplier;
    }
}
