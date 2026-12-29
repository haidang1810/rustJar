package java.util;

public final class Collections {
    private Collections() {}
    public static List emptyList() { return new FixedList(null, false); }
    public static List singletonList(Object item) { return new FixedList(item, true); }

    private static final class FixedList extends ArrayList {
        FixedList(Object item, boolean present) { if (present) super.add(item); }
        public Object set(int i, Object x) { throw new UnsupportedOperationException(); }
        public boolean add(Object x) { throw new UnsupportedOperationException(); }
        public void add(int i, Object x) { throw new UnsupportedOperationException(); }
        public boolean addAll(Collection c) { throw new UnsupportedOperationException(); }
        public Object remove(int i) { throw new UnsupportedOperationException(); }
        public void clear() { if (!isEmpty()) throw new UnsupportedOperationException(); }
    }

    public static void shuffle(List list) {
        Random rng = new Random();
        for (int i = list.size()-1; i > 0; i--) {
            int j = rng.nextInt(i+1);
            list.set(i, list.set(j, list.get(i)));
        }
    }

    public static void sort(List list) { sort(list, null); }
    public static void sort(List list, Comparator comparator) {
        Object[] a = list.toArray();
        Object[] b = new Object[a.length];
        for (int width = 1; width < a.length; width *= 2) {
            for (int left = 0; left < a.length; left += 2*width) {
                int mid = Math.min(left + width, a.length);
                int end = Math.min(left + 2*width, a.length);
                int i = left, j = mid;
                for (int k = left; k < end; k++) {
                    if (j >= end || (i < mid && compare(a[i], a[j], comparator) <= 0)) b[k] = a[i++];
                    else b[k] = a[j++];
                }
            }
            Object[] tmp = b; b = a; a = tmp;
        }
        for (int i = 0; i < a.length; i++) list.set(i, a[i]);
    }

    private static int compare(Object a, Object b, Comparator comparator) {
        if (comparator != null) return comparator.compare(a, b);
        if (a instanceof String) return ((String)a).compareTo((String)b);
        if (a instanceof Integer || a instanceof Long || a instanceof Short || a instanceof Byte) {
            long x = ((Number)a).longValue(), y = ((Number)b).longValue();
            return x == y ? 0 : x < y ? -1 : 1;
        }
        return ((Comparable)a).compareTo(b);
    }

    public static Map synchronizedMap(Map map) { return new SyncMap(map); }
    private static final class SyncMap implements Map {
        private final Map m;
        SyncMap(Map m) {
            if (m == null) throw new NullPointerException();
            this.m = m;
        }
        public synchronized int size() { return m.size(); }
        public synchronized boolean isEmpty() { return m.isEmpty(); }
        public synchronized boolean containsKey(Object key) { return m.containsKey(key); }
        public synchronized boolean containsValue(Object value) { return m.containsValue(value); }
        public synchronized Object get(Object key) { return m.get(key); }
        public synchronized Object getOrDefault(Object key, Object value) { return m.getOrDefault(key, value); }
        public synchronized Object put(Object key, Object value) { return m.put(key, value); }
        public synchronized Object replace(Object key, Object value) { return m.replace(key, value); }
        public synchronized boolean replace(Object key, Object old, Object value) { return m.replace(key, old, value); }
        public synchronized Object remove(Object key) { return m.remove(key); }
        public synchronized void putAll(Map map) { m.putAll(map); }
        public synchronized void clear() { m.clear(); }
        public synchronized Set keySet() { return m.keySet(); }
        public synchronized Collection values() { return m.values(); }
        public synchronized Set entrySet() { return m.entrySet(); }
    }
}
