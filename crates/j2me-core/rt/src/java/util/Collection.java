package java.util;

/** Java SE API (not CLDC). */
public interface Collection {
    int size();

    boolean isEmpty();

    boolean contains(Object o);

    boolean add(Object o);

    boolean remove(Object o);

    void clear();

    Iterator iterator();

    Object[] toArray();

    boolean addAll(Collection c);
}
