package javax.microedition.lcdui;

public class StringItem extends Item {
    private String text;
    private final int appearance;
    private Font font;

    public StringItem(String label, String text) {
        this(label, text, PLAIN);
    }

    public StringItem(String label, String text, int appearanceMode) {
        super(label);
        this.text = text;
        this.appearance = appearanceMode;
    }

    public String getText() {
        return text;
    }

    public void setText(String text) {
        this.text = text;
        repaint();
    }

    public int getAppearanceMode() {
        return appearance;
    }

    public void setFont(Font font) {
        this.font = font;
        repaint();
    }

    public Font getFont() {
        return font == null ? Font.getDefaultFont() : font;
    }

    private int lines(int w) {
        if (text == null || text.length() == 0) {
            return 0;
        }
        Font f = getFont();
        int n = 1;
        int start = 0;
        for (int i = 0; i < text.length(); i++) {
            char ch = text.charAt(i);
            if (ch == '\n' || (i > start && f.substringWidth(text, start, i - start + 1) > w)) {
                n++;
                start = ch == '\n' ? i + 1 : i;
            }
        }
        return n;
    }

    int contentHeight(int w) {
        int h = lines(w - (appearance == BUTTON ? 8 : 0)) * getFont().getHeight();
        return appearance == BUTTON ? h + 6 : h;
    }

    void paintContent(Graphics g, int x, int y, int w, boolean focused) {
        if (text == null) {
            return;
        }
        g.setFont(getFont());
        if (appearance == BUTTON) {
            int h = contentHeight(w);
            g.setColor(focused ? 0xC8D8F0 : 0xE8E8E8);
            g.fillRect(x, y, w, h);
            g.setColor(0x808080);
            g.drawRect(x, y, w - 1, h - 1);
            g.setColor(0);
            drawWrapped(g, text, x + 4, y + 3, w - 8);
            return;
        }
        g.setColor(appearance == HYPERLINK ? 0x2050C0 : 0);
        drawWrapped(g, text, x, y, w);
        if (focused && focusable()) {
            g.setColor(0x2050A0);
            g.drawRect(x - 2, y - 1, w + 3, contentHeight(w) + 1);
        }
    }

    private static void drawWrapped(Graphics g, String s, int x, int y, int w) {
        Screen.drawWrapped(g, s, x, y, w);
    }
}
