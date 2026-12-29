package java.util.concurrent;

import java.util.Iterator;
import java.util.NoSuchElementException;
import java.util.Vector;

/** Serialized writes, with an independent snapshot per iterator. */
public class CopyOnWriteArrayList extends Vector {
    public Iterator iterator() {
        final Object[] snapshot = toArray();
        return new Iterator() {
            private int index;
            public boolean hasNext() { return index < snapshot.length; }
            public Object next() {
                if (!hasNext()) throw new NoSuchElementException();
                return snapshot[index++];
            }
            public void remove() { throw new UnsupportedOperationException(); }
        };
    }
}
