package javax.microedition.lcdui;

public class ChoiceGroup extends Item implements Choice {
    private final Choices c;

    public ChoiceGroup(String label, int choiceType) {
        this(label, choiceType, new String[0], null);
    }

    public ChoiceGroup(String label, int choiceType, String[] stringElements, Image[] imageElements) {
        super(label);
        if (choiceType != EXCLUSIVE && choiceType != MULTIPLE && choiceType != POPUP) {
            throw new IllegalArgumentException();
        }
        c = new Choices(choiceType, stringElements, imageElements);
    }

    public int size() {
        return c.size();
    }

    public String getString(int i) {
        return c.getString(i);
    }

    public Image getImage(int i) {
        return c.getImage(i);
    }

    public int append(String s, Image img) {
        int r = c.append(s, img);
        repaint();
        return r;
    }

    public void insert(int i, String s, Image img) {
        c.insert(i, s, img);
        repaint();
    }

    public void delete(int i) {
        c.delete(i);
        repaint();
    }

    public void deleteAll() {
        c.deleteAll();
        repaint();
    }

    public void set(int i, String s, Image img) {
        c.set(i, s, img);
        repaint();
    }

    public boolean isSelected(int i) {
        return c.isSelected(i);
    }

    public int getSelectedIndex() {
        return c.getSelectedIndex();
    }

    public int getSelectedFlags(boolean[] a) {
        return c.getSelectedFlags(a);
    }

    public void setSelectedIndex(int i, boolean selected) {
        c.setSelectedIndex(i, selected);
        repaint();
    }

    public void setSelectedFlags(boolean[] a) {
        c.setSelectedFlags(a);
        repaint();
    }

    public void setFitPolicy(int p) {
        c.fitPolicy = p;
    }

    public int getFitPolicy() {
        return c.fitPolicy;
    }

    public void setFont(int i, Font font) {
    }

    public Font getFont(int i) {
        return Font.getDefaultFont();
    }

    // ---- Form interface ----

    boolean focusable() {
        return c.size() > 0;
    }

    int contentHeight(int w) {
        if (c.type == POPUP) {
            return Font.getDefaultFont().getHeight() + 6;
        }
        return c.size() * c.rowHeight();
    }

    int cursorY(int w) {
        return c.type == POPUP ? 0 : labelHeight() + c.cursor * c.rowHeight();
    }

    void paintContent(Graphics g, int x, int y, int w, boolean focused) {
        if (c.type != POPUP) {
            c.paintRows(g, x, y, w, focused);
            return;
        }
        Font f = Font.getDefaultFont();
        int h = f.getHeight() + 6;
        g.setColor(0xFFFFFF);
        g.fillRect(x, y, w, h);
        g.setColor(focused ? 0x2050A0 : 0x909090);
        g.drawRect(x, y, w - 1, h - 1);
        int sel = c.getSelectedIndex();
        if (sel >= 0) {
            g.setColor(0);
            g.setFont(f);
            g.drawString(c.getString(sel), x + 4, y + 3, Graphics.LEFT | Graphics.TOP);
        }
        // arrows: the popup cycles with left/right or a tap
        g.setColor(0x606060);
        int ax = x + w - 12;
        int ay = y + h / 2;
        g.fillTriangle(ax, ay - 3, ax + 8, ay - 3, ax + 4, ay + 3);
    }

    boolean key(int code) {
        int n = c.size();
        if (n == 0) {
            return super.key(code);
        }
        if (c.type == POPUP) {
            if (code == Canvas.KEY_LEFT || code == Canvas.KEY_RIGHT || code == Canvas.KEY_FIRE) {
                int sel = Math.max(0, c.getSelectedIndex());
                sel = (sel + (code == Canvas.KEY_LEFT ? n - 1 : 1)) % n;
                c.setSelectedIndex(sel, true);
                notifyStateChanged();
                return true;
            }
            return super.key(code);
        }
        if (code == Canvas.KEY_UP && c.cursor > 0) {
            c.cursor--;
            return true;
        }
        if (code == Canvas.KEY_DOWN && c.cursor < n - 1) {
            c.cursor++;
            return true;
        }
        if (code == Canvas.KEY_FIRE) {
            c.choose();
            notifyStateChanged();
            return true;
        }
        return super.key(code);
    }

    void tap(int x, int y, int w) {
        if (c.type == POPUP) {
            key(Canvas.KEY_FIRE);
            return;
        }
        int row = (y - labelHeight()) / c.rowHeight();
        if (row >= 0 && row < c.size()) {
            c.cursor = row;
            c.choose();
            notifyStateChanged();
        }
    }
}
