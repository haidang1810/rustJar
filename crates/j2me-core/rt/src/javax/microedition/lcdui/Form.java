package javax.microedition.lcdui;

import java.util.Vector;

public class Form extends Screen {
    final Vector items = new Vector();
    ItemStateListener itemListener;
    /** Index of the focused item, -1 if none can take focus. */
    private int focus = -1;
    private int scroll;
    private int top;

    public Form(String title) {
        this.title = title;
    }

    public Form(String title, Item[] list) {
        this.title = title;
        if (list != null) {
            for (int i = 0; i < list.length; i++) {
                append(list[i]);
            }
        }
    }

    public int append(Item item) {
        if (item == null) {
            throw new NullPointerException();
        }
        if (item.owner != null) {
            throw new IllegalStateException();
        }
        item.owner = this;
        items.addElement(item);
        if (focus < 0 && item.focusable()) {
            focus = items.size() - 1;
        }
        repaint0();
        return items.size() - 1;
    }

    public int append(String str) {
        return append(new StringItem(null, str));
    }

    public int append(Image img) {
        return append(new ImageItem(null, img, ImageItem.LAYOUT_DEFAULT, null));
    }

    public void insert(int itemNum, Item item) {
        if (item.owner != null) {
            throw new IllegalStateException();
        }
        item.owner = this;
        items.insertElementAt(item, itemNum);
        if (focus >= itemNum) {
            focus++;
        }
        fixFocus();
        repaint0();
    }

    public void delete(int itemNum) {
        Item it = (Item) items.elementAt(itemNum);
        it.owner = null;
        items.removeElementAt(itemNum);
        if (focus >= items.size() || focus == itemNum) {
            focus = -1;
        } else if (focus > itemNum) {
            focus--;
        }
        fixFocus();
        repaint0();
    }

    public void deleteAll() {
        for (int i = 0; i < items.size(); i++) {
            ((Item) items.elementAt(i)).owner = null;
        }
        items.removeAllElements();
        focus = -1;
        scroll = 0;
        repaint0();
    }

    public void set(int itemNum, Item item) {
        Item old = (Item) items.elementAt(itemNum);
        old.owner = null;
        item.owner = this;
        items.setElementAt(item, itemNum);
        fixFocus();
        repaint0();
    }

    public Item get(int itemNum) {
        return (Item) items.elementAt(itemNum);
    }

    public int size() {
        return items.size();
    }

    public void setItemStateListener(ItemStateListener l) {
        itemListener = l;
    }

    public int getWidth() {
        return Display.W - 8;
    }

    public int getHeight() {
        return Display.H - Displayable.SOFT_BAR - Font.getDefaultFont().getHeight() - 4;
    }

    void focusItem(Item item) {
        int i = items.indexOf(item);
        if (i >= 0 && item.focusable()) {
            focus = i;
            repaint0();
        }
    }

    private void fixFocus() {
        if (focus >= 0 && focus < items.size() && ((Item) items.elementAt(focus)).focusable()) {
            return;
        }
        focus = -1;
        for (int i = 0; i < items.size(); i++) {
            if (((Item) items.elementAt(i)).focusable()) {
                focus = i;
                return;
            }
        }
    }

    private Item focused() {
        return focus >= 0 && focus < items.size() ? (Item) items.elementAt(focus) : null;
    }

    // ---- painting ----

    private static final int GAP = 4;

    void paint0(Graphics g) {
        top = paintFrame(g);
        int w = Display.W - 8;
        int viewH = Display.H - Displayable.SOFT_BAR - top;
        ensureVisible(w, viewH);
        g.setClip(0, top, Display.W, viewH);
        int y = top + GAP - scroll;
        for (int i = 0; i < items.size(); i++) {
            Item it = (Item) items.elementAt(i);
            int h = it.height(w);
            if (y + h >= top && y < top + viewH) {
                it.paint(g, 4, y, w, i == focus);
            }
            y += h + GAP;
        }
        g.setClip(0, 0, Display.W, Display.H);
    }

    /** Scroll so that the focused item's cursor is on screen. */
    private void ensureVisible(int w, int viewH) {
        if (focus < 0) {
            return;
        }
        int y = GAP;
        for (int i = 0; i < focus; i++) {
            y += ((Item) items.elementAt(i)).height(w) + GAP;
        }
        Item it = focused();
        int cy = y + it.cursorY(w);
        int lh = Font.getDefaultFont().getHeight() + 6;
        int h = it.height(w);
        int bottom = h < viewH ? y + h : cy + lh;
        if (bottom - scroll > viewH) {
            scroll = bottom - viewH;
        }
        if ((h < viewH ? y : cy) - scroll < 0) {
            scroll = h < viewH ? y : cy;
        }
        if (scroll < 0) {
            scroll = 0;
        }
    }

    // ---- input ----

    void key0(int type, int code) {
        if (type == EventLoop.KEY_RELEASED) {
            return;
        }
        Item it = focused();
        if (it != null && it.key(code)) {
            repaint0();
            return;
        }
        if (code == Canvas.KEY_UP || code == Canvas.KEY_DOWN) {
            int dir = code == Canvas.KEY_UP ? -1 : 1;
            for (int i = focus + dir; i >= 0 && i < items.size(); i += dir) {
                if (((Item) items.elementAt(i)).focusable()) {
                    focus = i;
                    repaint0();
                    return;
                }
            }
            // Nothing focusable that way: scroll.
            scroll += dir * Font.getDefaultFont().getHeight();
            if (scroll < 0) {
                scroll = 0;
            }
            repaint0();
            return;
        }
        if (type == EventLoop.KEY_PRESSED) {
            super.key0(type, code);
        }
    }

    void char0(char c) {
        Item it = focused();
        if (it != null) {
            it.typed(c);
            repaint0();
        }
    }

    void pointer0(int type, int x, int y) {
        if (type != EventLoop.POINTER_PRESSED) {
            return;
        }
        if (y >= Display.H - Displayable.SOFT_BAR) {
            super.pointer0(type, x, y);
            return;
        }
        int w = Display.W - 8;
        int iy = top + GAP - scroll;
        for (int i = 0; i < items.size(); i++) {
            Item it = (Item) items.elementAt(i);
            int h = it.height(w);
            if (y >= iy && y < iy + h) {
                if (it.focusable()) {
                    focus = i;
                    it.tap(x - 4, y - iy, w);
                }
                repaint0();
                return;
            }
            iy += h + GAP;
        }
    }
}
