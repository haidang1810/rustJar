package javax.microedition.lcdui;

import java.util.Vector;

/** Elements and selection shared by ChoiceGroup and List (not a MIDP class). */
final class Choices {
    final int type;
    final Vector strings = new Vector();
    final Vector images = new Vector();
    private boolean[] selected = new boolean[4];
    /** The highlighted element. */
    int cursor;
    int fitPolicy;

    Choices(int type, String[] s, Image[] imgs) {
        this.type = type;
        if (s != null) {
            if (imgs != null && imgs.length != s.length) {
                throw new IllegalArgumentException();
            }
            for (int i = 0; i < s.length; i++) {
                append(s[i], imgs == null ? null : imgs[i]);
            }
        }
    }

    int size() {
        return strings.size();
    }

    private void check(int i) {
        if (i < 0 || i >= strings.size()) {
            throw new IndexOutOfBoundsException();
        }
    }

    String getString(int i) {
        check(i);
        return (String) strings.elementAt(i);
    }

    Image getImage(int i) {
        check(i);
        return (Image) images.elementAt(i);
    }

    int append(String s, Image img) {
        insert(strings.size(), s, img);
        return strings.size() - 1;
    }

    void insert(int i, String s, Image img) {
        if (s == null) {
            throw new NullPointerException();
        }
        if (i < 0 || i > strings.size()) {
            throw new IndexOutOfBoundsException();
        }
        int n = strings.size();
        if (n + 1 > selected.length) {
            boolean[] b = new boolean[selected.length * 2];
            System.arraycopy(selected, 0, b, 0, n);
            selected = b;
        }
        System.arraycopy(selected, i, selected, i + 1, n - i);
        selected[i] = false;
        strings.insertElementAt(s, i);
        images.insertElementAt(img, i);
        if (type != Choice.MULTIPLE && n == 0) {
            selected[0] = true;
        }
    }

    void delete(int i) {
        check(i);
        boolean was = selected[i];
        int n = strings.size();
        System.arraycopy(selected, i + 1, selected, i, n - i - 1);
        selected[n - 1] = false;
        strings.removeElementAt(i);
        images.removeElementAt(i);
        if (cursor >= strings.size()) {
            cursor = Math.max(0, strings.size() - 1);
        }
        if (was && type != Choice.MULTIPLE && strings.size() > 0) {
            selected[Math.min(i, strings.size() - 1)] = true;
        }
    }

    void deleteAll() {
        strings.removeAllElements();
        images.removeAllElements();
        selected = new boolean[4];
        cursor = 0;
    }

    void set(int i, String s, Image img) {
        check(i);
        if (s == null) {
            throw new NullPointerException();
        }
        strings.setElementAt(s, i);
        images.setElementAt(img, i);
    }

    boolean isSelected(int i) {
        check(i);
        return selected[i];
    }

    int getSelectedIndex() {
        if (type == Choice.MULTIPLE) {
            return -1;
        }
        for (int i = 0; i < strings.size(); i++) {
            if (selected[i]) {
                return i;
            }
        }
        return -1;
    }

    int getSelectedFlags(boolean[] out) {
        int n = 0;
        for (int i = 0; i < out.length; i++) {
            out[i] = i < strings.size() && selected[i];
            if (out[i]) {
                n++;
            }
        }
        return n;
    }

    void setSelectedIndex(int i, boolean sel) {
        check(i);
        if (type == Choice.MULTIPLE) {
            selected[i] = sel;
        } else if (sel) {
            for (int k = 0; k < strings.size(); k++) {
                selected[k] = k == i;
            }
            cursor = i;
        }
    }

    void setSelectedFlags(boolean[] flags) {
        if (flags.length < strings.size()) {
            throw new IllegalArgumentException();
        }
        if (type == Choice.MULTIPLE) {
            for (int i = 0; i < strings.size(); i++) {
                selected[i] = flags[i];
            }
        } else {
            int first = 0;
            for (int i = 0; i < strings.size(); i++) {
                if (flags[i]) {
                    first = i;
                    break;
                }
            }
            if (strings.size() > 0) {
                setSelectedIndex(first, true);
            }
        }
    }

    /** Select the highlighted element (toggle for MULTIPLE). */
    void choose() {
        if (strings.size() == 0) {
            return;
        }
        if (type == Choice.MULTIPLE) {
            selected[cursor] = !selected[cursor];
        } else {
            setSelectedIndex(cursor, true);
        }
    }

    int rowHeight() {
        int h = Font.getDefaultFont().getHeight() + 4;
        for (int i = 0; i < images.size(); i++) {
            Image img = (Image) images.elementAt(i);
            if (img != null && img.getHeight() + 2 > h) {
                h = img.getHeight() + 2;
            }
        }
        return h;
    }

    /** Draw rows starting at y; `focused` highlights the cursor row. */
    void paintRows(Graphics g, int x, int y, int w, boolean focused) {
        int rh = rowHeight();
        Font f = Font.getDefaultFont();
        g.setFont(f);
        for (int i = 0; i < strings.size(); i++) {
            int ry = y + i * rh;
            if (focused && i == cursor) {
                g.setColor(0xC8D8F0);
                g.fillRect(x, ry, w, rh);
            }
            int tx = x + 2;
            if (type == Choice.EXCLUSIVE || type == Choice.MULTIPLE) {
                int b = f.getHeight() - 4;
                int by = ry + (rh - b) / 2;
                g.setColor(0x606060);
                if (type == Choice.EXCLUSIVE) {
                    g.drawArc(tx, by, b, b, 0, 360);
                    if (selected[i]) {
                        g.fillArc(tx + 3, by + 3, b - 5, b - 5, 0, 360);
                    }
                } else {
                    g.drawRect(tx, by, b, b);
                    if (selected[i]) {
                        g.fillRect(tx + 3, by + 3, b - 5, b - 5);
                    }
                }
                tx += b + 5;
            }
            Image img = (Image) images.elementAt(i);
            if (img != null) {
                g.drawImage(img, tx, ry + rh / 2, Graphics.LEFT | Graphics.VCENTER);
                tx += img.getWidth() + 3;
            }
            g.setColor(0);
            g.drawString((String) strings.elementAt(i), tx, ry + (rh - f.getHeight()) / 2, Graphics.LEFT | Graphics.TOP);
        }
    }
}
