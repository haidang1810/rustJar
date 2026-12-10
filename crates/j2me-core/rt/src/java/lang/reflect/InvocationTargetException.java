package java.lang.reflect;

/** Java SE API (not CLDC). */
public class InvocationTargetException extends Exception {
    private Throwable target;

    public InvocationTargetException() {
    }

    public InvocationTargetException(Throwable target) {
        this.target = target;
    }

    public Throwable getTargetException() {
        return target;
    }

    public Throwable getCause() {
        return target;
    }
}
