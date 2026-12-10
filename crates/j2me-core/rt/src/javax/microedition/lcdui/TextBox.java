package javax.microedition.lcdui;

public class TextBox extends Screen {
    // TextField constraint values.
    private static final int NUMERIC = 2;
    private static final int PHONENUMBER = 3;
    private static final int DECIMAL = 5;
    private static final int CONSTRAINT_MASK = 0xFFFF;
    private static final int PASSWORD = 0x10000;

    private final StringBuffer text = new StringBuffer();
    private int maxSize;
    private int constraints;
    private int caret;

    public TextBox(String title, String text, int maxSize, int constraints) {
        if (maxSize <= 0) {
            throw new IllegalArgumentException();
        }
        this.title = title;
        this.maxSize = maxSize;
        this.constraints = constraints;
        setString(text);
    }

    public String getString() {
        String s = text.toString();
        if (TextField.DEBUG) {
            boolean secret = (constraints & PASSWORD) != 0;
            StringBuffer codes = new StringBuffer();
            for (int i = 0; i < s.length() && !secret; i++) {
                codes.append(' ').append(Integer.toHexString(s.charAt(i)));
            }
            System.err.println("[TextBox] " + title + " = " + (secret ? "***" : "\"" + s + "\" [" + codes + " ]"));
        }
        return s;
    }

    public void setString(String s) {
        text.setLength(0);
        if (s != null) {
            if (s.length() > maxSize) {
                throw new IllegalArgumentException();
            }
            text.append(s);
        }
        caret = text.length();
        repaint0();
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
        if (position < 0) {
            position = 0;
        }
        if (position > text.length()) {
            position = text.length();
        }
        text.insert(position, src);
        caret = position + src.length();
        repaint0();
    }

    public void insert(char[] data, int offset, int length, int position) {
        insert(new String(data, offset, length), position);
    }

    public void delete(int offset, int length) {
        if (offset < 0 || length < 0 || offset + length > text.length()) {
            throw new StringIndexOutOfBoundsException();
        }
        String s = text.toString();
        text.setLength(0);
        text.append(s.substring(0, offset)).append(s.substring(offset + length));
        caret = offset;
        repaint0();
    }

    public int getMaxSize() {
        return maxSize;
    }

    public int setMaxSize(int maxSize) {
        if (maxSize <= 0) {
            throw new IllegalArgumentException();
        }
        this.maxSize = maxSize;
        if (text.length() > maxSize) {
            text.setLength(maxSize);
            caret = Math.min(caret, maxSize);
        }
        return maxSize;
    }

    public int size() {
        return text.length();
    }

    public int getCaretPosition() {
        return caret;
    }

    public void setConstraints(int c) {
        constraints = c;
    }

    public int getConstraints() {
        return constraints;
    }

    public void setInitialInputMode(String characterSubset) {
    }

    // ---- display and input ----

    void paint0(Graphics g) {
        int y = paintFrame(g) + 4;
        Font f = Font.getDefaultFont();
        int boxH = Display.H - Displayable.SOFT_BAR - y - 4;
        g.setColor(0x808080);
        g.drawRect(2, y, Display.W - 5, boxH);
        g.setClip(4, y + 1, Display.W - 8, boxH - 1);
        g.setColor(0);
        String shown = visibleText();
        String before = shown.substring(0, caret);
        int endY = drawWrapped(g, shown, 6, y + 2, Display.W - 12);
        // Caret after the text before it (on the last wrapped line).
        int lineStart = y + 2;
        int caretX = 6;
        int lh = f.getHeight();
        if (before.length() > 0) {
            int lines = (drawWrappedHeight(g, before, Display.W - 12) / lh) - 1;
            lineStart += lines * lh;
            String last = lastLine(g, before, Display.W - 12);
            caretX += f.stringWidth(last);
        }
        if (endY < lineStart) {
            endY = lineStart;
        }
        g.setColor(0x2050A0);
        g.fillRect(caretX, lineStart, 1, lh);
        g.setClip(0, 0, Display.W, Display.H);
    }

    private String visibleText() {
        if ((constraints & PASSWORD) == 0) {
            return text.toString();
        }
        char[] stars = new char[text.length()];
        for (int i = 0; i < stars.length; i++) {
            stars[i] = '*';
        }
        return new String(stars);
    }

    /** Height of `s` when wrapped, without drawing it. */
    private static int drawWrappedHeight(Graphics g, String s, int width) {
        Font f = g.getFont();
        int lines = 1;
        int start = 0;
        for (int i = 0; i < s.length(); i++) {
            if (s.charAt(i) == '\n' || (i > start && f.substringWidth(s, start, i - start + 1) > width)) {
                lines++;
                start = s.charAt(i) == '\n' ? i + 1 : i;
            }
        }
        return lines * f.getHeight();
    }

    private static String lastLine(Graphics g, String s, int width) {
        Font f = g.getFont();
        int start = 0;
        for (int i = 0; i < s.length(); i++) {
            if (s.charAt(i) == '\n' || (i > start && f.substringWidth(s, start, i - start + 1) > width)) {
                start = s.charAt(i) == '\n' ? i + 1 : i;
            }
        }
        return s.substring(start);
    }

    private boolean allowed(char c) {
        switch (constraints & CONSTRAINT_MASK) {
            case NUMERIC:
                return (c >= '0' && c <= '9') || (c == '-' && caret == 0);
            case DECIMAL:
                return (c >= '0' && c <= '9') || c == '.' || (c == '-' && caret == 0);
            case PHONENUMBER:
                return (c >= '0' && c <= '9') || c == '+' || c == '*' || c == '#';
            default:
                return c >= ' ';
        }
    }

    void char0(char c) {
        if (c == 8) {
            if (caret > 0) {
                delete(caret - 1, 1);
            }
            return;
        }
        if (c == '\r' || c == '\n' || c == 27 || c == '\t') {
            return;
        }
        if (text.length() < maxSize && allowed(c)) {
            text.insert(caret, c);
            caret++;
            repaint0();
        }
    }

    void key0(int type, int code) {
        if (type == EventLoop.KEY_RELEASED) {
            return;
        }
        switch (code) {
            case Canvas.KEY_LEFT:
                if (caret > 0) {
                    caret--;
                    repaint0();
                }
                break;
            case Canvas.KEY_RIGHT:
                if (caret < text.length()) {
                    caret++;
                    repaint0();
                }
                break;
            case Canvas.KEY_CLEAR:
                char0((char) 8);
                break;
            case Canvas.KEY_FIRE:
                // Enter: the positive command.
                if (type == EventLoop.KEY_PRESSED) {
                    softKey(true);
                }
                break;
            default:
                super.key0(type, code);
                break;
        }
    }
}
