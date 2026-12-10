package javax.microedition.lcdui;

import java.util.Vector;
import javax.microedition.midlet.MIDlet;

public class Display {
    public static final int LIST_ELEMENT = 1;
    public static final int CHOICE_GROUP_ELEMENT = 2;
    public static final int ALERT = 3;
    public static final int COLOR_BACKGROUND = 0;
    public static final int COLOR_FOREGROUND = 1;
    public static final int COLOR_HIGHLIGHTED_BACKGROUND = 2;
    public static final int COLOR_HIGHLIGHTED_FOREGROUND = 3;
    public static final int COLOR_BORDER = 4;
    public static final int COLOR_HIGHLIGHTED_BORDER = 5;

    /** Serializes painting with event callbacks, like a real MIDP event thread. */
    static final Object LOCK = new Object();
    static final int W = width0();
    static final int H = height0();
    static final int[] screen = new int[W * H];
    static final Graphics screenG = new Graphics(screen, W, H);

    static Display instance;
    /** The displayable set by the MIDlet, and the one that last received showNotify. */
    static Displayable current, shown;
    /** What an Alert without an explicit next displayable returns to. */
    static Displayable previous;
    static boolean repaintPending;
    static final Vector serial = new Vector();

    private Display() {
    }

    public static Display getDisplay(MIDlet m) {
        if (instance == null) {
            instance = new Display();
        }
        return instance;
    }

    public Displayable getCurrent() {
        return current;
    }

    public void setCurrent(Displayable d) {
        if (d == null) {
            return;
        }
        if (d != current && !(current instanceof Alert)) {
            previous = current;
        }
        current = d;
        post0(EventLoop.SHOW, 0, 0);
    }

    public void setCurrent(Alert alert, Displayable next) {
        alert.next = next;
        setCurrent(alert);
    }

    public void setCurrentItem(Item item) {
        if (item.owner != null) {
            item.owner.focusItem(item);
            setCurrent(item.owner);
        }
    }

    public void callSerially(Runnable r) {
        serial.addElement(r);
        post0(EventLoop.SERIAL, 0, 0);
    }

    public boolean flashBacklight(int duration) {
        return false;
    }

    public boolean vibrate(int duration) {
        return false;
    }

    public boolean isColor() {
        return true;
    }

    public int numColors() {
        return 1 << 24;
    }

    public int numAlphaLevels() {
        return 256;
    }

    public int getColor(int specifier) {
        switch (specifier) {
            case COLOR_BACKGROUND:
            case COLOR_HIGHLIGHTED_FOREGROUND:
                return 0xFFFFFF;
            case COLOR_HIGHLIGHTED_BACKGROUND:
                return 0x3366CC;
            default:
                return 0;
        }
    }

    public int getBorderStyle(boolean highlighted) {
        return highlighted ? Graphics.DOTTED : Graphics.SOLID;
    }

    public int getBestImageWidth(int imageType) {
        return W;
    }

    public int getBestImageHeight(int imageType) {
        return H;
    }

    // ---- used by Canvas and EventLoop ----

    static void requestRepaint(Displayable d) {
        if (d == current && !repaintPending) {
            repaintPending = true;
            post0(EventLoop.REPAINT, 0, 0);
        }
    }

    static void serviceRepaints(Displayable d) {
        if (repaintPending && d == current) {
            synchronized (LOCK) {
                if (repaintPending) {
                    paintNow();
                }
            }
        }
    }

    /** Paint the current displayable into the screen buffer and show it. Hold LOCK. */
    static void paintNow() {
        repaintPending = false;
        Displayable d = current;
        if (d == null || d != shown || !paintAllowed0()) {
            return;
        }
        Graphics g = screenG;
        g.reset();
        try {
            d.paint0(g);
        } catch (Throwable e) {
            System.err.println("paint: " + e);
        }
        flush0(screen);
    }

    static native int width0();

    static native int height0();

    static native void post0(int type, int a, int b);

    static native boolean nextEvent0(int[] ev);

    static native void waitEvent0();

    static native void flush0(int[] screen);

    /** False when the host limits paints (nobody watches a headless run). */
    static native boolean paintAllowed0();
}
