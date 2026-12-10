package java.io;

public class DataInputStream extends FilterInputStream implements DataInput {
    public DataInputStream(InputStream in) { super(in); }

    public final int read(byte[] b) throws IOException { return in.read(b, 0, b.length); }
    public final int read(byte[] b, int off, int len) throws IOException { return in.read(b, off, len); }

    public final void readFully(byte[] b) throws IOException { readFully(b, 0, b.length); }
    public final void readFully(byte[] b, int off, int len) throws IOException {
        if (len < 0) throw new IndexOutOfBoundsException();
        int n = 0;
        while (n < len) {
            int count = in.read(b, off + n, len - n);
            if (count < 0) throw new EOFException();
            n += count;
        }
    }
    public final int skipBytes(int n) throws IOException {
        int total = 0;
        int cur;
        while ((total < n) && ((cur = (int) in.skip(n - total)) > 0)) total += cur;
        return total;
    }
    private int r() throws IOException {
        InputStream i = in;
        if (i instanceof ByteArrayInputStream) {
            ByteArrayInputStream b = (ByteArrayInputStream) i;
            if (b.pos < b.count) {
                return b.buf[b.pos++] & 0xff;
            }
            throw new EOFException();
        }
        int ch = i.read();
        if (ch < 0) throw new EOFException();
        return ch;
    }
    public final boolean readBoolean() throws IOException { return r() != 0; }
    public final byte readByte() throws IOException { return (byte) r(); }
    public final int readUnsignedByte() throws IOException { return r(); }
    public final short readShort() throws IOException {
        int a = r(), b = r();
        return (short) ((a << 8) + b);
    }
    public final int readUnsignedShort() throws IOException {
        int a = r(), b = r();
        return (a << 8) + b;
    }
    public final char readChar() throws IOException {
        int a = r(), b = r();
        return (char) ((a << 8) + b);
    }
    public final int readInt() throws IOException {
        int a = r(), b = r(), c = r(), d = r();
        return (a << 24) + (b << 16) + (c << 8) + d;
    }
    public final long readLong() throws IOException {
        return ((long) readInt() << 32) + (readInt() & 0xFFFFFFFFL);
    }
    public final float readFloat() throws IOException { return Float.intBitsToFloat(readInt()); }
    public final double readDouble() throws IOException { return Double.longBitsToDouble(readLong()); }
    public final String readUTF() throws IOException { return readUTF(this); }

    public static final String readUTF(DataInput in) throws IOException {
        // Fast path: a DataInputStream over a byte array (how games parse their data).
        if (in instanceof DataInputStream) {
            InputStream src = ((DataInputStream) in).in;
            if (src instanceof ByteArrayInputStream) {
                ByteArrayInputStream b = (ByteArrayInputStream) src;
                int p = b.pos;
                if (p + 2 <= b.count) {
                    int len = ((b.buf[p] & 0xff) << 8) | (b.buf[p + 1] & 0xff);
                    if (p + 2 + len <= b.count) {
                        String s = decodeUTF0(b.buf, p + 2, len);
                        if (s == null) {
                            throw new UTFDataFormatException();
                        }
                        b.pos = p + 2 + len;
                        return s;
                    }
                }
            }
        }
        int utflen = in.readUnsignedShort();
        byte[] bytes = new byte[utflen];
        in.readFully(bytes, 0, utflen);
        String s = decodeUTF0(bytes, 0, utflen);
        if (s == null) {
            throw new UTFDataFormatException();
        }
        return s;
    }

    /** Modified UTF-8 to a String; null if malformed. */
    static native String decodeUTF0(byte[] b, int off, int len);
}
