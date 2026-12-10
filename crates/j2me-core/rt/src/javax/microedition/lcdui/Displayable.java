package javax.microedition.lcdui;

import java.util.Vector;

public abstract class Displayable {
    String title;
    Ticker ticker;
    final Vector commands = new Vector();
    CommandListener listener;

    Displayable() {
    }

    public String getTitle() {
        return title;
    }

    public void setTitle(String s) {
        title = s;
        repaint0();
    }

    public Ticker getTicker() {
        return ticker;
    }

    public void setTicker(Ticker t) {
        ticker = t;
    }

    public boolean isShown() {
        return Display.shown == this;
    }

    public void addCommand(Command c) {
        if (c == null) {
            throw new NullPointerException();
        }
        if (!commands.contains(c)) {
            commands.addElement(c);
            repaint0();
        }
    }

    public void removeCommand(Command c) {
        commands.removeElement(c);
        repaint0();
    }

    public void setCommandListener(CommandListener l) {
        listener = l;
    }

    public int getWidth() {
        return Display.W;
    }

    public int getHeight() {
        return Display.H;
    }

    protected void sizeChanged(int w, int h) {
    }

    // ---- package interface used by EventLoop ----

    abstract void paint0(Graphics g);

    void showNotify0() {
    }

    void hideNotify0() {
    }

    void key0(int type, int code) {
        if (type == EventLoop.KEY_PRESSED && (code == Canvas.KEY_SOFT_LEFT || code == Canvas.KEY_SOFT_RIGHT)) {
            softKey(code == Canvas.KEY_SOFT_LEFT);
        }
    }

    void pointer0(int type, int x, int y) {
        if (type == EventLoop.POINTER_PRESSED && y >= Display.H - SOFT_BAR) {
            softKey(x < Display.W / 2);
        }
    }

    void char0(char c) {
    }

    void timer0() {
    }

    void repaint0() {
        Display.requestRepaint(this);
    }

    // ---- soft keys: the first "positive" command goes left, the first "negative" one right ----

    static final int SOFT_BAR = 20;

    Command softCommand(boolean left) {
        Command pos = pick(false, null);
        Command neg = pick(true, null);
        if (left) {
            return pos != null ? pos : (neg != null ? pick(true, neg) : null);
        }
        return neg != null ? neg : (pos != null ? pick(false, pos) : null);
    }

    /** The command of the given kind with the best priority, other than `skip`. */
    private Command pick(boolean negative, Command skip) {
        Command best = null;
        for (int i = 0; i < commands.size(); i++) {
            Command c = (Command) commands.elementAt(i);
            if (c != skip && c.isNegative() == negative && (best == null || c.getPriority() < best.getPriority())) {
                best = c;
            }
        }
        return best;
    }

    boolean softKey(boolean left) {
        Command c = softCommand(left);
        if (c != null && listener != null) {
            listener.commandAction(c, this);
            return true;
        }
        return false;
    }

    /** Draw the soft-key bar of a screen. */
    void paintSoftBar(Graphics g) {
        int y = Display.H - SOFT_BAR;
        g.setColor(0x202020);
        g.fillRect(0, y, Display.W, SOFT_BAR);
        g.setColor(0xFFFFFF);
        Font f = Font.getDefaultFont();
        g.setFont(f);
        Command l = softCommand(true);
        Command r = softCommand(false);
        int ty = y + (SOFT_BAR - f.getHeight()) / 2;
        if (l != null) {
            g.drawString(l.getLabel(), 4, ty, Graphics.LEFT | Graphics.TOP);
        }
        if (r != null) {
            g.drawString(r.getLabel(), Display.W - 4, ty, Graphics.RIGHT | Graphics.TOP);
        }
    }
}
