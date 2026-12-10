package javax.microedition.lcdui;

public class TextField extends Item {
    public static final int ANY = 0;
    public static final int EMAILADDR = 1;
    public static final int NUMERIC = 2;
    public static final int PHONENUMBER = 3;
    public static final int URL = 4;
    public static final int DECIMAL = 5;
    public static final int PASSWORD = 0x10000;
    public static final int UNEDITABLE = 0x20000;
    public static final int SENSITIVE = 0x40000;
    public static final int NON_PREDICTIVE = 0x80000;
    public static final int INITIAL_CAPS_WORD = 0x100000;
    public static final int INITIAL_CAPS_SENTENCE = 0x200000;
    public static final int CONSTRAINT_MASK = 0xFFFF;

    private final StringBuffer text = new StringBuffer();
    private int maxSize;
    private int constraints;

    public TextField(String label, String text, int maxSize, int constraints) {
        super(label);
        if (maxSize <= 0) {
            throw new IllegalArgumentException();
        }
        this.maxSize = maxSize;
        this.constraints = constraints;
        setString(text);
    }

    public String getString() {
        String s = text.toString();
        if (DEBUG) {
            // Debugging aid (J2ME_DEBUG_TEXT): show what the game reads; passwords stay hidden.
            boolean secret = (constraints & PASSWORD) != 0;
            StringBuffer codes = new StringBuffer();
            for (int i = 0; i < s.length() && !secret; i++) {
                codes.append(' ').append(Integer.toHexString(s.charAt(i)));
            }
            System.err.println("[TextField] " + label + " = " + (secret ? "***" : "\"" + s + "\" [" + codes + " ]"));
        }
        return s;
    }

    static final boolean DEBUG = System.getProperty("j2me.debug.text") != null;

    public void setString(String s) {
        text.setLength(0);
        if (s != null) {
            if (s.length() > maxSize) {
                throw new IllegalArgumentException();
            }
            text.append(s);
        }
        repaint();
    }

    public int getChars(char[] data) {
        String s = text.toString();
        s.getChars(0, s.length(), data, 0);
        return s.length();
    }

    public void setChars(char[] data, int offset, int length) {
        setString(data == null ? null : new String(data, offset, length));
    }

    public void insert(String src, int position) {
        if (text.length() + src.length() > maxSize) {
            throw new IllegalArgumentException();
        }
        text.insert(Math.max(0, Math.min(position, text.length())), src);
        repaint();
    }

    public void insert(char[] data, int offset, int length, int position) {
        insert(new String(data, offset, length), position);
    }

    public void delete(int offset, int length) {
        String s = text.toString();
        text.setLength(0);
        text.append(s.substring(0, offset)).append(s.substring(offset + length));
        repaint();
    }

    public int getMaxSize() {
        return maxSize;
    }

    public int setMaxSize(int maxSize) {
        this.maxSize = maxSize;
        if (text.length() > maxSize) {
            text.setLength(maxSize);
        }
        return maxSize;
    }

    public int size() {
        return text.length();
    }

    public int getCaretPosition() {
        return text.length();
    }

    public void setConstraints(int c) {
        constraints = c;
        repaint();
    }

    public int getConstraints() {
        return constraints;
    }

    public void setInitialInputMode(String characterSubset) {
    }

    // ---- Form interface ----

    boolean focusable() {
        return true;
    }

    int contentHeight(int w) {
        return Font.getDefaultFont().getHeight() + 6;
    }

    void paintContent(Graphics g, int x, int y, int w, boolean focused) {
        Font f = Font.getDefaultFont();
        int h = f.getHeight() + 6;
        g.setColor(0xFFFFFF);
        g.fillRect(x, y, w, h);
        g.setColor(focused ? 0x2050A0 : 0x909090);
        g.drawRect(x, y, w - 1, h - 1);
        if (focused) {
            g.drawRect(x + 1, y + 1, w - 3, h - 3);
        }
        String s = shown();
        // Show the end of long text.
        int avail = w - 8;
        int start = 0;
        while (start < s.length() && f.substringWidth(s, start, s.length() - start) > avail) {
            start++;
        }
        g.setColor((constraints & UNEDITABLE) != 0 ? 0x808080 : 0);
        g.setFont(f);
        g.drawSubstring(s, start, s.length() - start, x + 4, y + 3, Graphics.LEFT | Graphics.TOP);
        if (focused) {
            int cx = x + 4 + f.substringWidth(s, start, s.length() - start);
            g.setColor(0x2050A0);
            g.fillRect(cx, y + 3, 1, f.getHeight());
        }
    }

    private String shown() {
        if ((constraints & PASSWORD) == 0) {
            return text.toString();
        }
        char[] c = new char[text.length()];
        for (int i = 0; i < c.length; i++) {
            c[i] = '*';
        }
        return new String(c);
    }

    private boolean allowed(char c) {
        switch (constraints & CONSTRAINT_MASK) {
            case NUMERIC:
                return (c >= '0' && c <= '9') || (c == '-' && text.length() == 0);
            case DECIMAL:
                return (c >= '0' && c <= '9') || c == '.' || (c == '-' && text.length() == 0);
            case PHONENUMBER:
                return (c >= '0' && c <= '9') || c == '+' || c == '*' || c == '#';
            default:
                return c >= ' ';
        }
    }

    void typed(char c) {
        if ((constraints & UNEDITABLE) != 0) {
            return;
        }
        if (c == 8) {
            if (text.length() > 0) {
                text.setLength(text.length() - 1);
                notifyStateChanged();
            }
            return;
        }
        if (text.length() < maxSize && allowed(c)) {
            text.append(c);
            notifyStateChanged();
        }
    }

    boolean key(int code) {
        if (code == Canvas.KEY_CLEAR) {
            typed((char) 8);
            return true;
        }
        return super.key(code);
    }

    void tap(int x, int y, int w) {
    }
}
