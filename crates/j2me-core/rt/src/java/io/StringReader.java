package java.io;

public class StringReader extends Reader {
    private String text;
    private int pos;
    private int mark;

    public StringReader(String s) {
        if (s == null) throw new NullPointerException();
        text = s;
    }
    private void checkOpen() throws IOException {
        if (text == null) throw new IOException("Stream closed");
    }
    public int read() throws IOException {
        checkOpen();
        return pos < text.length() ? text.charAt(pos++) : -1;
    }
    public int read(char[] dst, int off, int len) throws IOException {
        checkOpen();
        if (off < 0 || len < 0 || off > dst.length - len) throw new IndexOutOfBoundsException();
        if (len == 0) return 0;
        if (pos >= text.length()) return -1;
        int count = Math.min(text.length() - pos, len);
        text.getChars(pos, pos + count, dst, off);
        pos += count;
        return count;
    }
    public boolean ready() throws IOException { checkOpen(); return true; }
    public boolean markSupported() { return true; }
    public void mark(int limit) throws IOException {
        checkOpen();
        if (limit < 0) throw new IllegalArgumentException();
        mark = pos;
    }
    public void reset() throws IOException { checkOpen(); pos = mark; }
    public void close() { text = null; }
}
