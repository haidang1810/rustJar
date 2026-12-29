package java.util.concurrent;

import java.util.HashMap;

/** Coarse-grained locking for the cooperative runtime. */
public class ConcurrentHashMap extends HashMap {
    public synchronized int size() { return super.size(); }
    public synchronized boolean isEmpty() { return super.isEmpty(); }
    public synchronized boolean containsKey(Object k) { return get(k) != null; }
    public synchronized Object get(Object k) {
        if (k == null) throw new NullPointerException();
        return super.get(k);
    }
    public synchronized Object getOrDefault(Object k, Object fallback) {
        Object v = get(k);
        return v == null ? fallback : v;
    }
    public synchronized Object put(Object k, Object v) {
        if (k == null || v == null) throw new NullPointerException();
        return super.put(k, v);
    }
    public synchronized Object putIfAbsent(Object k, Object v) {
        if (v == null) throw new NullPointerException();
        Object previous = get(k);
        if (previous == null) put(k, v);
        return previous;
    }
    public synchronized Object replace(Object k, Object v) {
        if (v == null) throw new NullPointerException();
        return containsKey(k) ? put(k, v) : null;
    }
    public synchronized Object remove(Object k) { return super.remove(k); }
    public synchronized void clear() { super.clear(); }
}
