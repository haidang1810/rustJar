package java.io;

/** Encodes UTF-8 (default) or ISO-8859-1 / US-ASCII. */
public class OutputStreamWriter extends Writer {
    private final OutputStream out;
    private final boolean utf8;

    public OutputStreamWriter(OutputStream os) {
        super(os);
        out = os;
        utf8 = true;
    }
    public OutputStreamWriter(OutputStream os, String enc) throws UnsupportedEncodingException {
        super(os);
        out = os;
        String e = enc.toUpperCase();
        if (e.equals("UTF-8") || e.equals("UTF8")) utf8 = true;
        else if (e.equals("ISO-8859-1") || e.equals("ISO8859_1") || e.equals("US-ASCII") || e.equals("ASCII")
                || e.equals("LATIN1")) utf8 = false;
        else throw new UnsupportedEncodingException(enc);
    }
    public void write(char[] cbuf, int off, int len) throws IOException {
        for (int i = 0; i < len; i++) {
            int c = cbuf[off + i];
            if (!utf8) {
                out.write(c < 256 ? c : '?');
            } else if (c < 0x80) {
                out.write(c);
            } else if (c < 0x800) {
                out.write(0xC0 | (c >> 6));
                out.write(0x80 | (c & 0x3F));
            } else {
                out.write(0xE0 | (c >> 12));
                out.write(0x80 | ((c >> 6) & 0x3F));
                out.write(0x80 | (c & 0x3F));
            }
        }
    }
    public void flush() throws IOException { out.flush(); }
    public void close() throws IOException { out.close(); }
}
