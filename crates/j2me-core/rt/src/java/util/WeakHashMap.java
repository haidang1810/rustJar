package java.util;

import java.lang.ref.WeakReference;

/** GC clears the referent; sweep dead keys on access without a ReferenceQueue. */
public class WeakHashMap extends HashMap {
    private static final class WeakNode extends Node {
        final WeakReference ref;
        WeakNode(int hash, Object key, Object value) {
            super(hash, null, value);
            ref = new WeakReference(key);
        }
        public Object getKey() { return ref.get(); }
    }
    public WeakHashMap() {}
    public WeakHashMap(int capacity) { super(capacity); }
    Node makeNode(int hash, Object key, Object value) {
        return key == null ? super.makeNode(hash, null, value) : new WeakNode(hash, key, value);
    }
    private void sweep() {
        Node next;
        for (Node n = head; n != null; n = next) {
            next = n.after;
            if (n instanceof WeakNode && n.getKey() == null) unlink(n);
        }
    }
    Node find(Object key) { sweep(); return super.find(key); }
    public int size() { sweep(); return super.size(); }
    public boolean isEmpty() { return size() == 0; }
    public boolean containsValue(Object value) { sweep(); return super.containsValue(value); }
    public Set keySet() { sweep(); return super.keySet(); }
    public Set entrySet() { sweep(); return super.entrySet(); }
    public Collection values() { sweep(); return super.values(); }
}
