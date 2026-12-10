package javax.microedition.rms;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.util.Hashtable;
import java.util.Vector;

/**
 * Records are kept in memory and the whole store is written to the host (save0) after every
 * change. Format: int version, int nextId, long modified, int count, then (int id, int len, bytes).
 */
public class RecordStore {
    public static final int AUTHMODE_PRIVATE = 0;
    public static final int AUTHMODE_ANY = 1;

    private static final Hashtable open = new Hashtable();

    private final String name;
    private int openCount;
    private int version;
    private int nextId = 1;
    private long modified;
    /** Record ids (Integer) and data (byte[]) in id order. */
    private final Vector ids = new Vector();
    private final Vector data = new Vector();
    private final Vector listeners = new Vector();

    private RecordStore(String name) {
        this.name = name;
    }

    public static RecordStore openRecordStore(String recordStoreName, boolean createIfNecessary)
            throws RecordStoreException, RecordStoreFullException, RecordStoreNotFoundException {
        if (recordStoreName == null || recordStoreName.length() == 0 || recordStoreName.length() > 32) {
            throw new IllegalArgumentException();
        }
        synchronized (open) {
            RecordStore rs = (RecordStore) open.get(recordStoreName);
            if (rs == null) {
                byte[] blob = load0(recordStoreName);
                if (blob == null && !createIfNecessary) {
                    throw new RecordStoreNotFoundException(recordStoreName);
                }
                rs = new RecordStore(recordStoreName);
                if (blob != null) {
                    rs.read(blob);
                } else {
                    rs.modified = System.currentTimeMillis();
                    rs.save();
                }
                open.put(recordStoreName, rs);
            }
            rs.openCount++;
            return rs;
        }
    }

    public static RecordStore openRecordStore(String recordStoreName, boolean createIfNecessary, int authmode,
            boolean writable) throws RecordStoreException, RecordStoreFullException, RecordStoreNotFoundException {
        return openRecordStore(recordStoreName, createIfNecessary);
    }

    public static RecordStore openRecordStore(String recordStoreName, String vendorName, String suiteName)
            throws RecordStoreException, RecordStoreNotFoundException {
        return openRecordStore(recordStoreName, false);
    }

    public static void deleteRecordStore(String recordStoreName)
            throws RecordStoreException, RecordStoreNotFoundException {
        synchronized (open) {
            RecordStore rs = (RecordStore) open.get(recordStoreName);
            if (rs != null && rs.openCount > 0) {
                throw new RecordStoreException("record store is open");
            }
            if (load0(recordStoreName) == null) {
                throw new RecordStoreNotFoundException(recordStoreName);
            }
            open.remove(recordStoreName);
            save0(recordStoreName, null);
        }
    }

    public static String[] listRecordStores() {
        String[] names = list0();
        return names == null || names.length == 0 ? null : names;
    }

    public void closeRecordStore() throws RecordStoreNotOpenException, RecordStoreException {
        synchronized (open) {
            checkOpen();
            openCount--;
            if (openCount == 0) {
                open.remove(name);
                listeners.removeAllElements();
            }
        }
    }

    public void setMode(int authmode, boolean writable) throws RecordStoreException {
    }

    public String getName() throws RecordStoreNotOpenException {
        checkOpen();
        return name;
    }

    public int getVersion() throws RecordStoreNotOpenException {
        checkOpen();
        return version;
    }

    public long getLastModified() throws RecordStoreNotOpenException {
        checkOpen();
        return modified;
    }

    public synchronized int getNumRecords() throws RecordStoreNotOpenException {
        checkOpen();
        return ids.size();
    }

    public synchronized int getSize() throws RecordStoreNotOpenException {
        checkOpen();
        int n = 20;
        for (int i = 0; i < data.size(); i++) {
            n += 8 + ((byte[]) data.elementAt(i)).length;
        }
        return n;
    }

    public int getSizeAvailable() throws RecordStoreNotOpenException {
        checkOpen();
        return 4 << 20;
    }

    public synchronized int getNextRecordID() throws RecordStoreNotOpenException, RecordStoreException {
        checkOpen();
        return nextId;
    }

    public void addRecordListener(RecordListener listener) {
        if (!listeners.contains(listener)) {
            listeners.addElement(listener);
        }
    }

    public void removeRecordListener(RecordListener listener) {
        listeners.removeElement(listener);
    }

    public int addRecord(byte[] d, int offset, int numBytes)
            throws RecordStoreNotOpenException, RecordStoreException, RecordStoreFullException {
        int id;
        synchronized (this) {
            checkOpen();
            byte[] copy = new byte[numBytes];
            if (numBytes > 0) {
                System.arraycopy(d, offset, copy, 0, numBytes);
            }
            id = nextId++;
            ids.addElement(new Integer(id));
            data.addElement(copy);
            changed();
        }
        for (int i = 0; i < listeners.size(); i++) {
            ((RecordListener) listeners.elementAt(i)).recordAdded(this, id);
        }
        return id;
    }

    public void deleteRecord(int recordId)
            throws RecordStoreNotOpenException, InvalidRecordIDException, RecordStoreException {
        synchronized (this) {
            checkOpen();
            int i = indexOf(recordId);
            ids.removeElementAt(i);
            data.removeElementAt(i);
            changed();
        }
        for (int i = 0; i < listeners.size(); i++) {
            ((RecordListener) listeners.elementAt(i)).recordDeleted(this, recordId);
        }
    }

    public synchronized int getRecordSize(int recordId)
            throws RecordStoreNotOpenException, InvalidRecordIDException, RecordStoreException {
        checkOpen();
        return ((byte[]) data.elementAt(indexOf(recordId))).length;
    }

    public synchronized int getRecord(int recordId, byte[] buffer, int offset)
            throws RecordStoreNotOpenException, InvalidRecordIDException, RecordStoreException {
        checkOpen();
        byte[] r = (byte[]) data.elementAt(indexOf(recordId));
        System.arraycopy(r, 0, buffer, offset, r.length);
        return r.length;
    }

    public synchronized byte[] getRecord(int recordId)
            throws RecordStoreNotOpenException, InvalidRecordIDException, RecordStoreException {
        checkOpen();
        byte[] r = (byte[]) data.elementAt(indexOf(recordId));
        if (r.length == 0) {
            return null;
        }
        byte[] copy = new byte[r.length];
        System.arraycopy(r, 0, copy, 0, r.length);
        return copy;
    }

    public void setRecord(int recordId, byte[] newData, int offset, int numBytes)
            throws RecordStoreNotOpenException, InvalidRecordIDException, RecordStoreException,
            RecordStoreFullException {
        synchronized (this) {
            checkOpen();
            int i = indexOf(recordId);
            byte[] copy = new byte[numBytes];
            if (numBytes > 0) {
                System.arraycopy(newData, offset, copy, 0, numBytes);
            }
            data.setElementAt(copy, i);
            changed();
        }
        for (int i = 0; i < listeners.size(); i++) {
            ((RecordListener) listeners.elementAt(i)).recordChanged(this, recordId);
        }
    }

    public RecordEnumeration enumerateRecords(RecordFilter filter, RecordComparator comparator, boolean keepUpdated)
            throws RecordStoreNotOpenException {
        checkOpen();
        return new Enum(this, filter, comparator);
    }

    // ---- internals ----

    synchronized int[] idsSnapshot() {
        int[] r = new int[ids.size()];
        for (int i = 0; i < r.length; i++) {
            r[i] = ((Integer) ids.elementAt(i)).intValue();
        }
        return r;
    }

    private int indexOf(int id) throws InvalidRecordIDException {
        for (int i = 0; i < ids.size(); i++) {
            if (((Integer) ids.elementAt(i)).intValue() == id) {
                return i;
            }
        }
        throw new InvalidRecordIDException(String.valueOf(id));
    }

    private void checkOpen() throws RecordStoreNotOpenException {
        if (openCount <= 0) {
            throw new RecordStoreNotOpenException(name);
        }
    }

    private void changed() throws RecordStoreException {
        version++;
        modified = System.currentTimeMillis();
        save();
    }

    private void save() throws RecordStoreException {
        try {
            ByteArrayOutputStream bo = new ByteArrayOutputStream();
            DataOutputStream out = new DataOutputStream(bo);
            out.writeInt(version);
            out.writeInt(nextId);
            out.writeLong(modified);
            out.writeInt(ids.size());
            for (int i = 0; i < ids.size(); i++) {
                byte[] r = (byte[]) data.elementAt(i);
                out.writeInt(((Integer) ids.elementAt(i)).intValue());
                out.writeInt(r.length);
                out.write(r, 0, r.length);
            }
            out.close();
            save0(name, bo.toByteArray());
        } catch (IOException e) {
            throw new RecordStoreException(e.toString());
        }
    }

    private void read(byte[] blob) throws RecordStoreException {
        try {
            DataInputStream in = new DataInputStream(new ByteArrayInputStream(blob));
            version = in.readInt();
            nextId = in.readInt();
            modified = in.readLong();
            int n = in.readInt();
            for (int i = 0; i < n; i++) {
                int id = in.readInt();
                byte[] r = new byte[in.readInt()];
                in.readFully(r);
                ids.addElement(new Integer(id));
                data.addElement(r);
            }
        } catch (IOException e) {
            throw new RecordStoreException("corrupt record store " + name);
        }
    }

    private static native byte[] load0(String name);

    /** Write the store; null data deletes it. */
    private static native void save0(String name, byte[] data);

    private static native String[] list0();

    /** A snapshot enumeration (keepUpdated is not supported). */
    private static final class Enum implements RecordEnumeration {
        private final RecordStore rs;
        private final RecordFilter filter;
        private final RecordComparator comparator;
        private int[] ids;
        private int pos;

        Enum(RecordStore rs, RecordFilter filter, RecordComparator comparator) {
            this.rs = rs;
            this.filter = filter;
            this.comparator = comparator;
            rebuild();
        }

        public void rebuild() {
            int[] all = rs.idsSnapshot();
            int[] keep = new int[all.length];
            byte[][] recs = new byte[all.length][];
            int n = 0;
            for (int i = 0; i < all.length; i++) {
                byte[] r;
                try {
                    r = rs.getRecord(all[i]);
                } catch (RecordStoreException e) {
                    continue;
                }
                if (filter == null || filter.matches(r)) {
                    keep[n] = all[i];
                    recs[n] = r;
                    n++;
                }
            }
            if (comparator != null) {
                // Insertion sort: record stores are small.
                for (int i = 1; i < n; i++) {
                    int id = keep[i];
                    byte[] r = recs[i];
                    int j = i - 1;
                    while (j >= 0 && comparator.compare(recs[j], r) == RecordComparator.FOLLOWS) {
                        keep[j + 1] = keep[j];
                        recs[j + 1] = recs[j];
                        j--;
                    }
                    keep[j + 1] = id;
                    recs[j + 1] = r;
                }
            }
            ids = new int[n];
            System.arraycopy(keep, 0, ids, 0, n);
            pos = 0;
        }

        public int numRecords() {
            return ids.length;
        }

        public byte[] nextRecord() throws InvalidRecordIDException, RecordStoreNotOpenException, RecordStoreException {
            return rs.getRecord(nextRecordId());
        }

        public int nextRecordId() throws InvalidRecordIDException {
            if (pos >= ids.length) {
                throw new InvalidRecordIDException();
            }
            return ids[pos++];
        }

        public byte[] previousRecord()
                throws InvalidRecordIDException, RecordStoreNotOpenException, RecordStoreException {
            return rs.getRecord(previousRecordId());
        }

        public int previousRecordId() throws InvalidRecordIDException {
            if (pos <= 0) {
                throw new InvalidRecordIDException();
            }
            return ids[--pos];
        }

        public boolean hasNextElement() {
            return pos < ids.length;
        }

        public boolean hasPreviousElement() {
            return pos > 0;
        }

        public void reset() {
            pos = 0;
        }

        public void keepUpdated(boolean keepUpdated) {
        }

        public boolean isKeptUpdated() {
            return false;
        }

        public void destroy() {
            ids = new int[0];
        }
    }
}
