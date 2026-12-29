package java.io;

public class BufferedInputStream extends FilterInputStream {
    private byte[] buf;
    private int pos, end, limit;
    private int mark = -1;

    public BufferedInputStream(InputStream in) { this(in, 8192); }
    public BufferedInputStream(InputStream in, int n) {
        super(in);
        if (n <= 0) throw new IllegalArgumentException();
        buf = new byte[n];
    }
    private boolean fill() throws IOException {
        if (pos < end) return true;
        if (mark < 0 || pos - mark >= limit) {
            mark = -1;
            pos = 0;
        } else if (mark > 0) {
            System.arraycopy(buf, mark, buf, 0, pos - mark);
            pos -= mark;
            mark = 0;
        } else if (pos == buf.length) {
            buf = java.util.Arrays.copyOf(buf, Math.min(limit, 2 * pos));
        }
        end = pos;
        int n = in.read(buf, pos, buf.length - pos);
        if (n <= 0) return false;
        end += n;
        return true;
    }
    public synchronized int read() throws IOException { return fill() ? buf[pos++] & 255 : -1; }
    public synchronized int read(byte[] a, int off, int n) throws IOException {
        if (off < 0 || n < 0 || off > a.length - n) throw new IndexOutOfBoundsException();
        if (n == 0) return 0;
        if (pos == end && mark < 0 && n >= buf.length) return in.read(a, off, n);
        if (!fill()) return -1;
        int count = Math.min(n, end - pos);
        System.arraycopy(buf, pos, a, off, count);
        pos += count;
        return count;
    }
    public synchronized int available() throws IOException { return end - pos + in.available(); }
    public synchronized long skip(long n) throws IOException {
        if (n <= 0) return 0;
        if (pos == end && mark < 0) return in.skip(n);
        if (!fill()) return 0;
        int k = n > end - pos ? end - pos : (int)n;
        pos += k;
        return k;
    }
    public boolean markSupported() { return true; }
    public synchronized void mark(int n) { mark = pos; limit = n; }
    public synchronized void reset() throws IOException {
        if (mark < 0) throw new IOException("Invalid mark");
        pos = mark;
    }
}
