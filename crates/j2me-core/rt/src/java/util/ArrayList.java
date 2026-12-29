package java.util;

/** Java SE API (not CLDC). */
public class ArrayList implements List {
    private Object[] data;
    private int size;

    public ArrayList() {
        this(10);
    }

    public ArrayList(int initialCapacity) {
        if (initialCapacity < 0) {
            throw new IllegalArgumentException();
        }
        data = new Object[initialCapacity];
    }

    public ArrayList(Collection c) {
        this(Math.max(10, c.size()));
        addAll(c);
    }

    private void grow(int min) {
        if (min > data.length) {
            Object[] n = new Object[Math.max(min, data.length * 2 + 1)];
            System.arraycopy(data, 0, n, 0, size);
            data = n;
        }
    }

    private void check(int i) {
        if (i < 0 || i >= size) {
            throw new IndexOutOfBoundsException("Index: " + i + ", Size: " + size);
        }
    }

    public void ensureCapacity(int n) {
        grow(n);
    }

    public void trimToSize() {
        if (data.length > size) {
            Object[] n = new Object[size];
            System.arraycopy(data, 0, n, 0, size);
            data = n;
        }
    }

    public int size() {
        return size;
    }

    public boolean isEmpty() {
        return size == 0;
    }

    public boolean contains(Object o) {
        return indexOf(o) >= 0;
    }

    public int indexOf(Object o) {
        for (int i = 0; i < size; i++) {
            if (o == null ? data[i] == null : o.equals(data[i])) {
                return i;
            }
        }
        return -1;
    }

    public int lastIndexOf(Object o) {
        for (int i = size - 1; i >= 0; i--) {
            if (o == null ? data[i] == null : o.equals(data[i])) {
                return i;
            }
        }
        return -1;
    }

    public Object get(int i) {
        check(i);
        return data[i];
    }

    public Object set(int i, Object o) {
        check(i);
        Object old = data[i];
        data[i] = o;
        return old;
    }

    public boolean add(Object o) {
        grow(size + 1);
        data[size++] = o;
        return true;
    }

    public void add(int i, Object o) {
        if (i < 0 || i > size) {
            throw new IndexOutOfBoundsException("Index: " + i + ", Size: " + size);
        }
        grow(size + 1);
        System.arraycopy(data, i, data, i + 1, size - i);
        data[i] = o;
        size++;
    }

    public Object remove(int i) {
        check(i);
        Object old = data[i];
        System.arraycopy(data, i + 1, data, i, size - i - 1);
        data[--size] = null;
        return old;
    }

    public boolean remove(Object o) {
        int i = indexOf(o);
        if (i < 0) {
            return false;
        }
        remove(i);
        return true;
    }

    public void clear() {
        for (int i = 0; i < size; i++) {
            data[i] = null;
        }
        size = 0;
    }

    public boolean addAll(Collection c) {
        Iterator it = c.iterator();
        boolean changed = false;
        while (it.hasNext()) {
            add(it.next());
            changed = true;
        }
        return changed;
    }

    public Object[] toArray() {
        Object[] r = new Object[size];
        System.arraycopy(data, 0, r, 0, size);
        return r;
    }

    public Object[] toArray(Object[] a) {
        if (a.length < size) {
            a = Arrays.copyOf(a, size);
        }
        System.arraycopy(data, 0, a, 0, size);
        if (a.length > size) {
            a[size] = null;
        }
        return a;
    }

    public void sort(Comparator comparator) { Collections.sort(this, comparator); }
    public boolean removeAll(Collection c) {
        int before = size();
        for (int i = before - 1; i >= 0; i--) if (c.contains(get(i))) remove(i);
        return before != size();
    }

    public Iterator iterator() {
        return new Iterator() {
            private int next;
            private int last = -1;

            public boolean hasNext() {
                return next < size;
            }

            public Object next() {
                if (next >= size) {
                    throw new NoSuchElementException();
                }
                last = next;
                return data[next++];
            }

            public void remove() {
                if (last < 0) {
                    throw new IllegalStateException();
                }
                ArrayList.this.remove(last);
                next = last;
                last = -1;
            }
        };
    }

    public boolean equals(Object o) {
        if (!(o instanceof List)) {
            return false;
        }
        List l = (List) o;
        if (l.size() != size) {
            return false;
        }
        for (int i = 0; i < size; i++) {
            Object a = data[i];
            Object b = l.get(i);
            if (a == null ? b != null : !a.equals(b)) {
                return false;
            }
        }
        return true;
    }

    public int hashCode() {
        int h = 1;
        for (int i = 0; i < size; i++) {
            h = 31 * h + (data[i] == null ? 0 : data[i].hashCode());
        }
        return h;
    }

    public String toString() {
        StringBuffer b = new StringBuffer("[");
        for (int i = 0; i < size; i++) {
            if (i > 0) {
                b.append(", ");
            }
            b.append(data[i]);
        }
        return b.append(']').toString();
    }
}
