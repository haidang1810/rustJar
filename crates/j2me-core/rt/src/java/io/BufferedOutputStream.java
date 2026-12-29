package java.io;

public class BufferedOutputStream extends FilterOutputStream {
    private final byte[] buf;
    private int used;
    public BufferedOutputStream(OutputStream out) { this(out, 8192); }
    public BufferedOutputStream(OutputStream out, int n) {
        super(out);
        if (n <= 0) throw new IllegalArgumentException();
        buf = new byte[n];
    }
    private void drain() throws IOException {
        if (used > 0) out.write(buf, 0, used);
        used = 0;
    }
    public synchronized void write(int b) throws IOException {
        if (used == buf.length) drain();
        buf[used++] = (byte)b;
    }
    public synchronized void write(byte[] a, int off, int n) throws IOException {
        if (n > buf.length - used) drain();
        if (n >= buf.length) out.write(a, off, n);
        else {
            System.arraycopy(a, off, buf, used, n);
            used += n;
        }
    }
    public synchronized void flush() throws IOException { drain(); out.flush(); }
    public void close() throws IOException {
        try { flush(); } finally { out.close(); }
    }
}
