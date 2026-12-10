package javax.microedition.lcdui;

public class List extends Screen implements Choice {
    public static final Command SELECT_COMMAND = new Command("", Command.SCREEN, 0);

    private final Choices c;
    private Command selectCommand = SELECT_COMMAND;
    private int scroll;
    private int top;

    public List(String title, int listType) {
        this(title, listType, new String[0], null);
    }

    public List(String title, int listType, String[] stringElements, Image[] imageElements) {
        if (listType != IMPLICIT && listType != EXCLUSIVE && listType != MULTIPLE) {
            throw new IllegalArgumentException();
        }
        this.title = title;
        c = new Choices(listType, stringElements, imageElements);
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
        repaint0();
        return r;
    }

    public void insert(int i, String s, Image img) {
        c.insert(i, s, img);
        repaint0();
    }

    public void delete(int i) {
        c.delete(i);
        repaint0();
    }

    public void deleteAll() {
        c.deleteAll();
        repaint0();
    }

    public void set(int i, String s, Image img) {
        c.set(i, s, img);
        repaint0();
    }

    public boolean isSelected(int i) {
        return c.isSelected(i);
    }

    public int getSelectedIndex() {
        return c.type == IMPLICIT ? (c.size() > 0 ? c.cursor : -1) : c.getSelectedIndex();
    }

    public int getSelectedFlags(boolean[] a) {
        return c.getSelectedFlags(a);
    }

    public void setSelectedIndex(int i, boolean selected) {
        c.setSelectedIndex(i, selected);
        if (c.type == IMPLICIT && selected) {
            c.cursor = i;
        }
        repaint0();
    }

    public void setSelectedFlags(boolean[] a) {
        c.setSelectedFlags(a);
        repaint0();
    }

    public void setSelectCommand(Command command) {
        if (c.type != IMPLICIT) {
            return;
        }
        if (selectCommand != null && selectCommand != SELECT_COMMAND) {
            removeCommand(selectCommand);
        }
        selectCommand = command;
        if (command != null && command != SELECT_COMMAND) {
            addCommand(command);
        }
    }

    public void removeCommand(Command cmd) {
        if (cmd == selectCommand) {
            selectCommand = null;
        }
        super.removeCommand(cmd);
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

    void paint0(Graphics g) {
        top = paintFrame(g);
        int viewH = Display.H - Displayable.SOFT_BAR - top;
        int rh = c.rowHeight();
        int cy = c.cursor * rh;
        if (cy - scroll + rh > viewH) {
            scroll = cy + rh - viewH;
        }
        if (cy < scroll) {
            scroll = cy;
        }
        g.setClip(0, top, Display.W, viewH);
        c.paintRows(g, 2, top - scroll, Display.W - 4, true);
        g.setClip(0, 0, Display.W, Display.H);
    }

    private void select() {
        if (c.type == IMPLICIT) {
            c.choose();
            if (listener != null && selectCommand != null) {
                listener.commandAction(selectCommand, this);
            }
        } else {
            c.choose();
        }
    }

    void key0(int type, int code) {
        if (type == EventLoop.KEY_RELEASED) {
            return;
        }
        if (code == Canvas.KEY_UP && c.cursor > 0) {
            c.cursor--;
            repaint0();
        } else if (code == Canvas.KEY_DOWN && c.cursor < c.size() - 1) {
            c.cursor++;
            repaint0();
        } else if (code == Canvas.KEY_FIRE && type == EventLoop.KEY_PRESSED) {
            select();
            repaint0();
        } else if (type == EventLoop.KEY_PRESSED) {
            super.key0(type, code);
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
        int row = (y - top + scroll) / c.rowHeight();
        if (y >= top && row >= 0 && row < c.size()) {
            c.cursor = row;
            select();
            repaint0();
        }
    }
}
