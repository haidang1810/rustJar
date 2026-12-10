package java.io;

/** Java SE API (not CLDC). */
public class BufferedReader extends Reader {
    private final Reader in;
    private final char[] buf = new char[512];
    private int pos, end;

    public BufferedReader(Reader in) {
        this.in = in;
    }

    public BufferedReader(Reader in, int size) {
        this.in = in;
    }

    private boolean fill() throws IOException {
        if (pos < end) {
            return true;
        }
        int n = in.read(buf, 0, buf.length);
        if (n <= 0) {
            return false;
        }
        pos = 0;
        end = n;
        return true;
    }

    public int read() throws IOException {
        return fill() ? buf[pos++] : -1;
    }

    public int read(char[] cbuf, int off, int len) throws IOException {
        if (len == 0) {
            return 0;
        }
        if (!fill()) {
            return -1;
        }
        int n = Math.min(len, end - pos);
        System.arraycopy(buf, pos, cbuf, off, n);
        pos += n;
        return n;
    }

    public String readLine() throws IOException {
        if (!fill()) {
            return null;
        }
        StringBuffer b = new StringBuffer();
        while (fill()) {
            char c = buf[pos++];
            if (c == '\n') {
                return b.toString();
            }
            if (c == '\r') {
                if (fill() && buf[pos] == '\n') {
                    pos++;
                }
                return b.toString();
            }
            b.append(c);
        }
        return b.toString();
    }

    public boolean ready() throws IOException {
        return pos < end;
    }

    public void close() throws IOException {
        in.close();
    }
}
