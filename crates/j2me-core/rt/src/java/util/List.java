package java.util;

/** Java SE API (not CLDC). */
public interface List extends Collection {
    Object[] toArray(Object[] target);

    void sort(Comparator comparator);

    boolean removeAll(Collection c);

    Object get(int index);

    Object set(int index, Object o);

    void add(int index, Object o);

    Object remove(int index);

    int indexOf(Object o);

    int lastIndexOf(Object o);
}
