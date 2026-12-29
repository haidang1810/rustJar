package java.util;

public class Vector implements List {
    public Object get(int i) { return elementAt(i); }
    public synchronized Object set(int i, Object x) {
        Object old = elementAt(i);
        setElementAt(x, i);
        return old;
    }
    public boolean add(Object x) { addElement(x); return true; }
    public void add(int i, Object x) { insertElementAt(x, i); }
    public synchronized Object remove(int i) {
        Object old = elementAt(i);
        removeElementAt(i);
        return old;
    }
    public boolean remove(Object x) { return removeElement(x); }
    public void clear() { removeAllElements(); }
    public synchronized Object[] toArray() {
        Object[] a = new Object[elementCount];
        copyInto(a);
        return a;
    }
    public synchronized Object[] toArray(Object[] a) {
        if (a.length < elementCount) a = Arrays.copyOf(a, elementCount);
        copyInto(a);
        if (a.length > elementCount) a[elementCount] = null;
        return a;
    }
    public synchronized boolean addAll(Collection c) {
        Object[] a = c.toArray();
        for (int i=0; i<a.length; i++) addElement(a[i]);
        return a.length > 0;
    }
    public void sort(Comparator comparator) { Collections.sort(this, comparator); }
    public boolean removeAll(Collection c) {
        int before = size();
        for (int i = before - 1; i >= 0; i--) if (c.contains(get(i))) remove(i);
        return before != size();
    }

    public Iterator iterator() {
        return new Iterator() {
            int cursor;
            boolean removable;
            public boolean hasNext() { return cursor < size(); }
            public Object next() {
                if (!hasNext()) throw new NoSuchElementException();
                removable = true;
                return elementAt(cursor++);
            }
            public void remove() {
                if (!removable) throw new IllegalStateException();
                removeElementAt(--cursor);
                removable = false;
            }
        };
    }

    protected Object[] elementData;
    protected int elementCount;
    protected int capacityIncrement;

    public Vector(int initialCapacity, int capacityIncrement) {
        if (initialCapacity < 0) throw new IllegalArgumentException();
        this.elementData = new Object[initialCapacity];
        this.capacityIncrement = capacityIncrement;
    }
    public Vector(int initialCapacity) { this(initialCapacity, 0); }
    public Vector() { this(10, 0); }

    public synchronized void copyInto(Object[] anArray) {
        System.arraycopy(elementData, 0, anArray, 0, elementCount);
    }
    public synchronized void trimToSize() {
        if (elementCount < elementData.length) {
            Object[] n = new Object[elementCount];
            System.arraycopy(elementData, 0, n, 0, elementCount);
            elementData = n;
        }
    }
    public synchronized void ensureCapacity(int minCapacity) {
        if (minCapacity > elementData.length) grow(minCapacity);
    }
    private void grow(int minCapacity) {
        int old = elementData.length;
        int n = capacityIncrement > 0 ? old + capacityIncrement : old * 2;
        if (n < minCapacity) n = minCapacity;
        Object[] d = new Object[n];
        System.arraycopy(elementData, 0, d, 0, elementCount);
        elementData = d;
    }
    public synchronized void setSize(int newSize) {
        if (newSize > elementData.length) grow(newSize);
        for (int i = newSize; i < elementCount; i++) elementData[i] = null;
        elementCount = newSize;
    }
    public int capacity() { return elementData.length; }
    public int size() { return elementCount; }
    public boolean isEmpty() { return elementCount == 0; }
    public synchronized Enumeration elements() {
        return new VectorEnumeration(this);
    }
    public boolean contains(Object elem) { return indexOf(elem, 0) >= 0; }
    public int indexOf(Object elem) { return indexOf(elem, 0); }
    public synchronized int indexOf(Object elem, int index) {
        if (elem == null) {
            for (int i = index; i < elementCount; i++) if (elementData[i] == null) return i;
        } else {
            for (int i = index; i < elementCount; i++) if (elem.equals(elementData[i])) return i;
        }
        return -1;
    }
    public int lastIndexOf(Object elem) { return lastIndexOf(elem, elementCount - 1); }
    public synchronized int lastIndexOf(Object elem, int index) {
        if (index >= elementCount) throw new IndexOutOfBoundsException(index + " >= " + elementCount);
        if (elem == null) {
            for (int i = index; i >= 0; i--) if (elementData[i] == null) return i;
        } else {
            for (int i = index; i >= 0; i--) if (elem.equals(elementData[i])) return i;
        }
        return -1;
    }
    public synchronized Object elementAt(int index) {
        if (index >= elementCount) throw new ArrayIndexOutOfBoundsException(index + " >= " + elementCount);
        return elementData[index];
    }
    public synchronized Object firstElement() {
        if (elementCount == 0) throw new NoSuchElementException();
        return elementData[0];
    }
    public synchronized Object lastElement() {
        if (elementCount == 0) throw new NoSuchElementException();
        return elementData[elementCount - 1];
    }
    public synchronized void setElementAt(Object obj, int index) {
        if (index >= elementCount) throw new ArrayIndexOutOfBoundsException(index + " >= " + elementCount);
        elementData[index] = obj;
    }
    public synchronized void removeElementAt(int index) {
        if (index >= elementCount) throw new ArrayIndexOutOfBoundsException(index + " >= " + elementCount);
        if (index < 0) throw new ArrayIndexOutOfBoundsException(index);
        int j = elementCount - index - 1;
        if (j > 0) System.arraycopy(elementData, index + 1, elementData, index, j);
        elementCount--;
        elementData[elementCount] = null;
    }
    public synchronized void insertElementAt(Object obj, int index) {
        if (index > elementCount) throw new ArrayIndexOutOfBoundsException(index + " > " + elementCount);
        if (index < 0) throw new ArrayIndexOutOfBoundsException(index);
        if (elementCount + 1 > elementData.length) grow(elementCount + 1);
        System.arraycopy(elementData, index, elementData, index + 1, elementCount - index);
        elementData[index] = obj;
        elementCount++;
    }
    public synchronized void addElement(Object obj) {
        if (elementCount + 1 > elementData.length) grow(elementCount + 1);
        elementData[elementCount++] = obj;
    }
    public synchronized boolean removeElement(Object obj) {
        int i = indexOf(obj);
        if (i >= 0) {
            removeElementAt(i);
            return true;
        }
        return false;
    }
    public synchronized void removeAllElements() {
        for (int i = 0; i < elementCount; i++) elementData[i] = null;
        elementCount = 0;
    }
    public synchronized String toString() {
        StringBuffer sb = new StringBuffer();
        sb.append('[');
        for (int i = 0; i < elementCount; i++) {
            if (i > 0) sb.append(", ");
            sb.append(String.valueOf(elementData[i]));
        }
        sb.append(']');
        return sb.toString();
    }
}

final class VectorEnumeration implements Enumeration {
    private final Vector v;
    private int count;
    VectorEnumeration(Vector v) { this.v = v; }
    public boolean hasMoreElements() { return count < v.elementCount; }
    public Object nextElement() {
        synchronized (v) {
            if (count < v.elementCount) return v.elementData[count++];
        }
        throw new NoSuchElementException("VectorEnumeration");
    }
}
