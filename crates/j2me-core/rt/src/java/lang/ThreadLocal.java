package java.lang;

/** Store values on the Java thread so terminated threads can be collected. */
public class ThreadLocal {
    protected Object initialValue() { return null; }
    public Object get() {
        Thread t = Thread.currentThread();
        if (t.locals != null && t.locals.containsKey(this)) return t.locals.get(this);
        Object first = initialValue();
        set(first);
        return first;
    }
    public void set(Object value) {
        Thread t = Thread.currentThread();
        if (t.locals == null) t.locals = new java.util.WeakHashMap();
        t.locals.put(this, value);
    }
    public void remove() {
        Thread t = Thread.currentThread();
        if (t.locals != null) t.locals.remove(this);
    }
}
