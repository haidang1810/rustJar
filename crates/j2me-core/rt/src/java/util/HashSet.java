package java.util;

/** Java SE API (not CLDC). */
public class HashSet implements Set {
    private static final Object PRESENT = new Object();
    private final HashMap map;

    public HashSet() {
        map = new HashMap();
    }

    public HashSet(int initialCapacity) {
        map = new HashMap(initialCapacity);
    }

    public HashSet(Collection c) {
        map = new HashMap(Math.max(16, c.size() * 2));
        addAll(c);
    }

    public int size() {
        return map.size();
    }

    public boolean isEmpty() {
        return map.isEmpty();
    }

    public boolean contains(Object o) {
        return map.containsKey(o);
    }

    public boolean add(Object o) {
        return map.put(o, PRESENT) == null;
    }

    public boolean remove(Object o) {
        return map.remove(o) == PRESENT;
    }

    public void clear() {
        map.clear();
    }

    public Iterator iterator() {
        return map.keySet().iterator();
    }

    public Object[] toArray() {
        return map.keySet().toArray();
    }

    public boolean addAll(Collection c) {
        boolean changed = false;
        Iterator it = c.iterator();
        while (it.hasNext()) {
            changed |= add(it.next());
        }
        return changed;
    }

    public String toString() {
        return map.keySet().toString();
    }
}
