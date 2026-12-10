package javax.microedition.lcdui;

public final class Font {
    public static final int FACE_SYSTEM = 0;
    public static final int FACE_MONOSPACE = 32;
    public static final int FACE_PROPORTIONAL = 64;
    public static final int STYLE_PLAIN = 0;
    public static final int STYLE_BOLD = 1;
    public static final int STYLE_ITALIC = 2;
    public static final int STYLE_UNDERLINED = 4;
    public static final int SIZE_SMALL = 8;
    public static final int SIZE_MEDIUM = 0;
    public static final int SIZE_LARGE = 16;
    public static final int FONT_STATIC_TEXT = 0;
    public static final int FONT_INPUT_TEXT = 1;

    final int face, style, size;
    /** face | style | size: identifies the font to the VM. */
    final int handle;
    final int height, baseline;

    private static Font[] cache = new Font[128];
    private static Font defaultFont;

    private Font(int face, int style, int size) {
        this.face = face;
        this.style = style;
        this.size = size;
        this.handle = face | style | size;
        this.height = height0(handle);
        this.baseline = ascent0(handle);
    }

    public static Font getDefaultFont() {
        if (defaultFont == null) {
            defaultFont = getFont(FACE_SYSTEM, STYLE_PLAIN, SIZE_MEDIUM);
        }
        return defaultFont;
    }

    public static Font getFont(int specifier) {
        if (specifier != FONT_STATIC_TEXT && specifier != FONT_INPUT_TEXT) {
            throw new IllegalArgumentException();
        }
        return getDefaultFont();
    }

    public static Font getFont(int face, int style, int size) {
        if ((face != FACE_SYSTEM && face != FACE_MONOSPACE && face != FACE_PROPORTIONAL) || (style & ~7) != 0
                || (size != SIZE_SMALL && size != SIZE_MEDIUM && size != SIZE_LARGE)) {
            throw new IllegalArgumentException();
        }
        int h = face | style | size;
        Font f = cache[h];
        if (f == null) {
            f = new Font(face, style, size);
            cache[h] = f;
        }
        return f;
    }

    public int getStyle() {
        return style;
    }

    public int getSize() {
        return size;
    }

    public int getFace() {
        return face;
    }

    public boolean isPlain() {
        return style == STYLE_PLAIN;
    }

    public boolean isBold() {
        return (style & STYLE_BOLD) != 0;
    }

    public boolean isItalic() {
        return (style & STYLE_ITALIC) != 0;
    }

    public boolean isUnderlined() {
        return (style & STYLE_UNDERLINED) != 0;
    }

    public int getHeight() {
        return height;
    }

    public int getBaselinePosition() {
        return baseline;
    }

    public int charWidth(char ch) {
        return width0(handle, String.valueOf(ch));
    }

    public int charsWidth(char[] ch, int offset, int length) {
        return width0(handle, new String(ch, offset, length));
    }

    public int stringWidth(String str) {
        if (str == null) {
            throw new NullPointerException();
        }
        return width0(handle, str);
    }

    public int substringWidth(String str, int offset, int len) {
        return width0(handle, str.substring(offset, offset + len));
    }

    static native int width0(int font, String s);

    static native int height0(int font);

    static native int ascent0(int font);
}
