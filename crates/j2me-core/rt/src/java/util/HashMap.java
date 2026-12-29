package java.util;

/**
 * Java SE API (not CLDC). Chained buckets plus a doubly linked list of entries in insertion
 * order, which LinkedHashMap reuses (it may move entries to the end on access).
 */
public class HashMap implements Map {
    static class Node implements Map.Entry {
        final int hash;
        final Object key;
        Object value;
        Node next; // bucket chain
        Node before, after; // iteration order

        Node(int hash, Object key, Object value) {
            this.hash = hash;
            this.key = key;
            this.value = value;
        }

        public Object getKey() {
            return key;
        }

        public Object getValue() {
            return value;
        }

        public Object setValue(Object v) {
            Object old = value;
            value = v;
            return old;
        }

        public boolean equals(Object o) {
            if (!(o instanceof Map.Entry)) {
                return false;
            }
            Map.Entry e = (Map.Entry) o;
            Object key = getKey();
            return (key == null ? e.getKey() == null : key.equals(e.getKey()))
                    && (value == null ? e.getValue() == null : value.equals(e.getValue()));
        }

        public int hashCode() {
            Object key = getKey();
            return (key == null ? 0 : key.hashCode()) ^ (value == null ? 0 : value.hashCode());
        }

        public String toString() {
            return getKey() + "=" + value;
        }
    }

    Node[] table;
    int size;
    /** Iteration order: head is the eldest entry. */
    Node head, tail;
    int modCount;

    public HashMap() {
        this(16);
    }

    public HashMap(int initialCapacity) {
        int n = 4;
        while (n < initialCapacity) {
            n <<= 1;
        }
        table = new Node[n];
    }

    public HashMap(int initialCapacity, float loadFactor) {
        this(initialCapacity);
    }

    public HashMap(Map m) {
        this(Math.max(16, m.size() * 2));
        putAll(m);
    }

    int hash(Object k) {
        if (k == null) {
            return 0;
        }
        int h = k.hashCode();
        return h ^ (h >>> 16);
    }

    Node makeNode(int hash, Object key, Object value) { return new Node(hash, key, value); }
    boolean sameKey(Object k, Object other) { return k == other || (k != null && k.equals(other)); }

    Node find(Object key) {
        int h = hash(key);
        for (Node n = table[h & (table.length - 1)]; n != null; n = n.next) {
            if (n.hash == h && sameKey(key, n.getKey())) {
                return n;
            }
        }
        return null;
    }

    /** Hook for LinkedHashMap (access order). */
    void accessed(Node n) {
    }

    /** Hook for LinkedHashMap (removeEldestEntry). */
    void inserted() {
    }

    public int size() {
        return size;
    }

    public boolean isEmpty() {
        return size == 0;
    }

    public boolean containsKey(Object key) {
        return find(key) != null;
    }

    public boolean containsValue(Object value) {
        for (Node n = head; n != null; n = n.after) {
            if (value == null ? n.value == null : value.equals(n.value)) {
                return true;
            }
        }
        return false;
    }

    public Object get(Object key) {
        Node n = find(key);
        if (n == null) {
            return null;
        }
        accessed(n);
        return n.value;
    }

    public Object getOrDefault(Object key, Object fallback) {
        Node n = find(key);
        if (n == null) return fallback;
        accessed(n);
        return n.value;
    }

    public Object replace(Object key, Object value) {
        return containsKey(key) ? put(key, value) : null;
    }

    public boolean replace(Object key, Object old, Object value) {
        Node n = find(key);
        if (n == null || (old == null ? n.value != null : !old.equals(n.value))) return false;
        put(key, value);
        return true;
    }

    public Object put(Object key, Object value) {
        Node n = find(key);
        if (n != null) {
            Object old = n.value;
            n.value = value;
            accessed(n);
            return old;
        }
        if (size + 1 > table.length * 3 / 4) {
            resize();
        }
        int h = hash(key);
        n = makeNode(h, key, value);
        int i = h & (table.length - 1);
        n.next = table[i];
        table[i] = n;
        if (tail == null) {
            head = n;
        } else {
            tail.after = n;
            n.before = tail;
        }
        tail = n;
        size++;
        modCount++;
        inserted();
        return null;
    }

    private void resize() {
        Node[] old = table;
        table = new Node[old.length * 2];
        for (Node n = head; n != null; n = n.after) {
            int i = n.hash & (table.length - 1);
            n.next = table[i];
            table[i] = n;
        }
    }

    final void unlink(Node n) {
        int i = n.hash & (table.length - 1);
        Node p = table[i];
        if (p == n) {
            table[i] = n.next;
        } else {
            while (p.next != n) {
                p = p.next;
            }
            p.next = n.next;
        }
        if (n.before == null) {
            head = n.after;
        } else {
            n.before.after = n.after;
        }
        if (n.after == null) {
            tail = n.before;
        } else {
            n.after.before = n.before;
        }
        n.before = null;
        n.after = null;
        size--;
        modCount++;
    }

    public Object remove(Object key) {
        Node n = find(key);
        if (n == null) {
            return null;
        }
        unlink(n);
        return n.value;
    }

    public void putAll(Map m) {
        Iterator it = m.entrySet().iterator();
        while (it.hasNext()) {
            Map.Entry e = (Map.Entry) it.next();
            put(e.getKey(), e.getValue());
        }
    }

    public void clear() {
        for (int i = 0; i < table.length; i++) {
            table[i] = null;
        }
        head = null;
        tail = null;
        size = 0;
        modCount++;
    }

    public Object clone() {
        HashMap m = new HashMap(table.length);
        m.putAll(this);
        return m;
    }

    // ---- views ----

    private static final int KEYS = 0;
    private static final int VALUES = 1;
    private static final int ENTRIES = 2;

    final class It implements Iterator {
        private final int kind;
        private Node next = head;
        private Node last;

        It(int kind) {
            this.kind = kind;
        }

        public boolean hasNext() {
            return next != null;
        }

        public Object next() {
            if (next == null) {
                throw new NoSuchElementException();
            }
            last = next;
            next = next.after;
            return kind == KEYS ? last.getKey() : kind == VALUES ? last.value : (Object) last;
        }

        public void remove() {
            if (last == null) {
                throw new IllegalStateException();
            }
            unlink(last);
            last = null;
        }
    }

    final class View implements Set {
        private final int kind;

        View(int kind) {
            this.kind = kind;
        }

        public int size() {
            return size;
        }

        public boolean isEmpty() {
            return size == 0;
        }

        public boolean contains(Object o) {
            if (kind == KEYS) {
                return containsKey(o);
            }
            if (kind == VALUES) {
                return containsValue(o);
            }
            if (!(o instanceof Map.Entry)) {
                return false;
            }
            Node n = find(((Map.Entry) o).getKey());
            return n != null && n.equals(o);
        }

        public boolean add(Object o) {
            throw new RuntimeException("unsupported");
        }

        public boolean remove(Object o) {
            if (kind == KEYS) {
                Node n = find(o);
                if (n != null) {
                    unlink(n);
                    return true;
                }
                return false;
            }
            Iterator it = iterator();
            while (it.hasNext()) {
                Object x = it.next();
                if (o == null ? x == null : o.equals(x)) {
                    it.remove();
                    return true;
                }
            }
            return false;
        }

        public void clear() {
            HashMap.this.clear();
        }

        public Iterator iterator() {
            return new It(kind);
        }

        public Object[] toArray() {
            Object[] r = new Object[size];
            Iterator it = iterator();
            for (int i = 0; i < r.length; i++) {
                r[i] = it.next();
            }
            return r;
        }

        public boolean addAll(Collection c) {
            throw new RuntimeException("unsupported");
        }
    }

    public Set keySet() {
        return new View(KEYS);
    }

    public Collection values() {
        return new View(VALUES);
    }

    public Set entrySet() {
        return new View(ENTRIES);
    }

    public boolean equals(Object o) {
        if (!(o instanceof Map)) {
            return false;
        }
        Map m = (Map) o;
        if (m.size() != size) {
            return false;
        }
        for (Node n = head; n != null; n = n.after) {
            Object v = m.get(n.getKey());
            if (n.value == null ? (v != null || !m.containsKey(n.getKey())) : !n.value.equals(v)) {
                return false;
            }
        }
        return true;
    }

    public int hashCode() {
        int h = 0;
        for (Node n = head; n != null; n = n.after) {
            h += n.hashCode();
        }
        return h;
    }

    public String toString() {
        StringBuffer b = new StringBuffer("{");
        for (Node n = head; n != null; n = n.after) {
            if (n != head) {
                b.append(", ");
            }
            b.append(n.getKey()).append('=').append(n.value);
        }
        return b.append('}').toString();
    }
}
