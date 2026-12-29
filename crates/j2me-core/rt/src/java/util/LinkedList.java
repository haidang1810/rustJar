package java.util;

/** Small-list implementation using the runtime's ArrayList storage. */
public class LinkedList extends ArrayList {
    public void addFirst(Object value) { add(0, value); }
    public void addLast(Object value) { add(value); }
    public Object getFirst() {
        if (isEmpty()) throw new NoSuchElementException();
        return get(0);
    }
    public Object removeFirst() {
        if (isEmpty()) throw new NoSuchElementException();
        return remove(0);
    }
}
