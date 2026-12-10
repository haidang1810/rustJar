package java.util;

/** Java SE API (not CLDC): insertion or access order, with removeEldestEntry for LRU caches. */
public class LinkedHashMap extends HashMap {
    private final boolean accessOrder;

    public LinkedHashMap() {
        this(16, 0.75f, false);
    }

    public LinkedHashMap(int initialCapacity) {
        this(initialCapacity, 0.75f, false);
    }

    public LinkedHashMap(int initialCapacity, float loadFactor) {
        this(initialCapacity, loadFactor, false);
    }

    public LinkedHashMap(int initialCapacity, float loadFactor, boolean accessOrder) {
        super(initialCapacity);
        this.accessOrder = accessOrder;
    }

    public LinkedHashMap(Map m) {
        this(Math.max(16, m.size() * 2), 0.75f, false);
        putAll(m);
    }

    protected boolean removeEldestEntry(Map.Entry eldest) {
        return false;
    }

    void accessed(Node n) {
        if (!accessOrder || n == tail) {
            return;
        }
        // Move to the end of the iteration order.
        if (n.before == null) {
            head = n.after;
        } else {
            n.before.after = n.after;
        }
        n.after.before = n.before;
        n.before = tail;
        n.after = null;
        tail.after = n;
        tail = n;
        modCount++;
    }

    void inserted() {
        Node eldest = head;
        if (eldest != null && removeEldestEntry(eldest)) {
            unlink(eldest);
        }
    }
}
