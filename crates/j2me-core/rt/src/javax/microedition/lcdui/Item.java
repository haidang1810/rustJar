package javax.microedition.lcdui;

import java.util.Vector;

public abstract class Item {
    public static final int LAYOUT_DEFAULT = 0;
    public static final int LAYOUT_LEFT = 1;
    public static final int LAYOUT_RIGHT = 2;
    public static final int LAYOUT_CENTER = 3;
    public static final int LAYOUT_TOP = 0x10;
    public static final int LAYOUT_BOTTOM = 0x20;
    public static final int LAYOUT_VCENTER = 0x30;
    public static final int LAYOUT_NEWLINE_BEFORE = 0x100;
    public static final int LAYOUT_NEWLINE_AFTER = 0x200;
    public static final int LAYOUT_SHRINK = 0x400;
    public static final int LAYOUT_EXPAND = 0x800;
    public static final int LAYOUT_VSHRINK = 0x1000;
    public static final int LAYOUT_VEXPAND = 0x2000;
    public static final int LAYOUT_2 = 0x4000;
    public static final int PLAIN = 0;
    public static final int HYPERLINK = 1;
    public static final int BUTTON = 2;

    String label;
    int layout;
    /** The Form this item is on, if any. */
    Form owner;
    final Vector commands = new Vector();
    Command defaultCommand;
    ItemCommandListener commandListener;
    int prefW = -1, prefH = -1;

    Item(String label) {
        this.label = label;
    }

    public String getLabel() {
        return label;
    }

    public void setLabel(String label) {
        this.label = label;
        repaint();
    }

    public int getLayout() {
        return layout;
    }

    public void setLayout(int layout) {
        this.layout = layout;
    }

    public void addCommand(Command c) {
        if (c == null) {
            throw new NullPointerException();
        }
        if (!commands.contains(c)) {
            commands.addElement(c);
        }
    }

    public void removeCommand(Command c) {
        commands.removeElement(c);
        if (defaultCommand == c) {
            defaultCommand = null;
        }
    }

    public void setItemCommandListener(ItemCommandListener l) {
        commandListener = l;
    }

    public void setDefaultCommand(Command c) {
        defaultCommand = c;
        if (c != null) {
            addCommand(c);
        }
    }

    public void setPreferredSize(int width, int height) {
        prefW = width;
        prefH = height;
    }

    public int getPreferredWidth() {
        return prefW >= 0 ? prefW : Display.W - 8;
    }

    public int getPreferredHeight() {
        return prefH >= 0 ? prefH : height(Display.W - 8);
    }

    public int getMinimumWidth() {
        return 16;
    }

    public int getMinimumHeight() {
        return Font.getDefaultFont().getHeight();
    }

    public void notifyStateChanged() {
        if (owner != null && owner.itemListener != null) {
            owner.itemListener.itemStateChanged(this);
        }
    }

    void repaint() {
        if (owner != null) {
            owner.repaint0();
        }
    }

    // ---- layout and input, used by Form (coordinates relative to the item) ----

    int labelHeight() {
        return label != null && label.length() > 0 ? Font.getDefaultFont().getHeight() : 0;
    }

    /** Height of the item at width `w`. */
    int height(int w) {
        return labelHeight() + contentHeight(w);
    }

    int contentHeight(int w) {
        return 0;
    }

    void paint(Graphics g, int x, int y, int w, boolean focused) {
        int lh = labelHeight();
        if (lh > 0) {
            g.setFont(Font.getDefaultFont());
            g.setColor(0x404040);
            g.drawString(label, x, y, Graphics.LEFT | Graphics.TOP);
        }
        paintContent(g, x, y + lh, w, focused);
    }

    void paintContent(Graphics g, int x, int y, int w, boolean focused) {
    }

    boolean focusable() {
        return defaultCommand != null || commands.size() > 0;
    }

    /** A key on the focused item; true if it was used. */
    boolean key(int code) {
        if (code == Canvas.KEY_FIRE && defaultCommand != null && commandListener != null) {
            commandListener.commandAction(defaultCommand, this);
            return true;
        }
        return false;
    }

    void typed(char c) {
    }

    /** A tap at (x, y) relative to the item's top-left. */
    void tap(int x, int y, int w) {
        key(Canvas.KEY_FIRE);
    }

    /** Vertical offset (within the item) of its current sub-selection, for scrolling. */
    int cursorY(int w) {
        return 0;
    }
}
