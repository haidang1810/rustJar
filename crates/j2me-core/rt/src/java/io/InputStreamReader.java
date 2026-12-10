package java.io;

/** Decodes UTF-8 (default) or ISO-8859-1 / US-ASCII. */
public class InputStreamReader extends Reader {
    private final InputStream in;
    private final boolean utf8;
    private int pending = -1;

    public InputStreamReader(InputStream is) {
        super(is);
        in = is;
        utf8 = true;
    }
    public InputStreamReader(InputStream is, String enc) throws UnsupportedEncodingException {
        super(is);
        in = is;
        String e = enc.toUpperCase();
        if (e.equals("UTF-8") || e.equals("UTF8")) utf8 = true;
        else if (e.equals("ISO-8859-1") || e.equals("ISO8859_1") || e.equals("US-ASCII") || e.equals("ASCII")
                || e.equals("LATIN1")) utf8 = false;
        else throw new UnsupportedEncodingException(enc);
    }

    private int readChar() throws IOException {
        if (pending >= 0) {
            int c = pending;
            pending = -1;
            return c;
        }
        int a = in.read();
        if (a < 0 || !utf8 || a < 0x80) return a;
        if ((a & 0xE0) == 0xC0) {
            int b = in.read();
            if (b < 0) return 0xFFFD;
            return ((a & 0x1F) << 6) | (b & 0x3F);
        }
        if ((a & 0xF0) == 0xE0) {
            int b = in.read();
            int c = in.read();
            if (c < 0) return 0xFFFD;
            return ((a & 0x0F) << 12) | ((b & 0x3F) << 6) | (c & 0x3F);
        }
        if ((a & 0xF8) == 0xF0) {
            int b = in.read(), c = in.read(), d = in.read();
            if (d < 0) return 0xFFFD;
            int cp = ((a & 0x07) << 18) | ((b & 0x3F) << 12) | ((c & 0x3F) << 6) | (d & 0x3F);
            cp -= 0x10000;
            pending = 0xDC00 | (cp & 0x3FF);
            return 0xD800 | (cp >> 10);
        }
        return 0xFFFD;
    }

    public int read() throws IOException { return readChar(); }
    public int read(char[] cbuf, int off, int len) throws IOException {
        if (off < 0 || len < 0 || off + len > cbuf.length) throw new IndexOutOfBoundsException();
        if (len == 0) return 0;
        int n = 0;
        while (n < len) {
            int c = readChar();
            if (c < 0) break;
            cbuf[off + n++] = (char) c;
            if (in.available() <= 0 && pending < 0) break;
        }
        return n == 0 ? -1 : n;
    }
    public long skip(long n) throws IOException {
        long r = 0;
        while (r < n && readChar() >= 0) r++;
        return r;
    }
    public boolean ready() throws IOException { return pending >= 0 || in.available() > 0; }
    public void close() throws IOException { in.close(); }
}
