package java.util;

public class IdentityHashMap extends HashMap {
    public IdentityHashMap() {}
    public IdentityHashMap(int capacity) { super(capacity); }
    int hash(Object key) { return System.identityHashCode(key); }
    boolean sameKey(Object k, Object other) { return k == other; }
    public boolean containsValue(Object value) {
        for (Node n=head; n!=null; n=n.after) if (value==n.value) return true;
        return false;
    }
}
