package java.io;

public class DataOutputStream extends FilterOutputStream implements DataOutput {
    protected int written;

    public DataOutputStream(OutputStream out) { super(out); }

    public synchronized void write(int b) throws IOException {
        out.write(b);
        written++;
    }
    public synchronized void write(byte[] b, int off, int len) throws IOException {
        out.write(b, off, len);
        written += len;
    }
    public void flush() throws IOException { out.flush(); }
    public void close() throws IOException { out.close(); }
    public final void writeBoolean(boolean v) throws IOException { write(v ? 1 : 0); }
    public final void writeByte(int v) throws IOException { write(v); }
    public final void writeShort(int v) throws IOException {
        write((v >>> 8) & 0xFF);
        write(v & 0xFF);
    }
    public final void writeChar(int v) throws IOException {
        write((v >>> 8) & 0xFF);
        write(v & 0xFF);
    }
    public final void writeInt(int v) throws IOException {
        write((v >>> 24) & 0xFF);
        write((v >>> 16) & 0xFF);
        write((v >>> 8) & 0xFF);
        write(v & 0xFF);
    }
    public final void writeLong(long v) throws IOException {
        writeInt((int) (v >>> 32));
        writeInt((int) v);
    }
    public final void writeFloat(float v) throws IOException { writeInt(Float.floatToIntBits(v)); }
    public final void writeDouble(double v) throws IOException { writeLong(Double.doubleToLongBits(v)); }
    public final void writeChars(String s) throws IOException {
        int len = s.length();
        for (int i = 0; i < len; i++) writeChar(s.charAt(i));
    }
    public final void writeUTF(String str) throws IOException {
        byte[] b = encodeUTF0(str);
        if (b == null) {
            throw new UTFDataFormatException();
        }
        write(b, 0, b.length);
    }

    /** Two length bytes and the modified UTF-8 of `s`; null if longer than 65535 bytes. */
    static native byte[] encodeUTF0(String s);

    public final int size() { return written; }
}
