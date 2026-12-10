package javax.microedition.lcdui;

/**
 * Package bridge for javax.microedition.lcdui.game (not a public MIDP class): GameCanvas needs
 * an off-screen Graphics, the key-state bits and a way to put its buffer on the screen.
 */
public final class GameSupport {
    private GameSupport() {
    }

    public static Graphics graphics(int[] buf, int w, int h) {
        return new Graphics(buf, w, h);
    }

    public static void suppressKeys(Canvas c, boolean suppress) {
        c.suppressGameKeys = suppress;
    }

    /** Keys held down or pressed since the last call, as GameCanvas *_PRESSED bits. */
    public static int keyStates(Canvas c) {
        int s = c.keyStates | c.keyLatch;
        c.keyLatch = 0;
        return s;
    }

    /** Copy a region of `buf` (screen-sized) to the screen, if `c` is the visible displayable. */
    public static void flush(Canvas c, int[] buf, int x, int y, int w, int h) {
        synchronized (Display.LOCK) {
            if (Display.current != c || Display.shown != c) {
                return;
            }
            int W = Display.W;
            int x2 = Math.min(W, x + w);
            int y2 = Math.min(Display.H, y + h);
            if (x < 0) {
                x = 0;
            }
            if (y < 0) {
                y = 0;
            }
            if (x >= x2 || y >= y2) {
                return;
            }
            for (int r = y; r < y2; r++) {
                System.arraycopy(buf, r * W + x, Display.screen, r * W + x, x2 - x);
            }
            Display.flush0(Display.screen);
        }
    }
}
