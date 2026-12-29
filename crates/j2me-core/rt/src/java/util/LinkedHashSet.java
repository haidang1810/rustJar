package java.util;

/** HashSet already uses the runtime's insertion-ordered HashMap. */
public class LinkedHashSet extends HashSet {
    public LinkedHashSet() {}
    public LinkedHashSet(int capacity) { super(capacity); }
    public LinkedHashSet(Collection c) { super(c); }
}
