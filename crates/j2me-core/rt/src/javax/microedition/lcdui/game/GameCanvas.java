package javax.microedition.lcdui.game;

import javax.microedition.lcdui.Canvas;
import javax.microedition.lcdui.GameSupport;
import javax.microedition.lcdui.Graphics;

public abstract class GameCanvas extends Canvas {
    public static final int UP_PRESSED = 1 << Canvas.UP;
    public static final int DOWN_PRESSED = 1 << Canvas.DOWN;
    public static final int LEFT_PRESSED = 1 << Canvas.LEFT;
    public static final int RIGHT_PRESSED = 1 << Canvas.RIGHT;
    public static final int FIRE_PRESSED = 1 << Canvas.FIRE;
    public static final int GAME_A_PRESSED = 1 << Canvas.GAME_A;
    public static final int GAME_B_PRESSED = 1 << Canvas.GAME_B;
    public static final int GAME_C_PRESSED = 1 << Canvas.GAME_C;
    public static final int GAME_D_PRESSED = 1 << Canvas.GAME_D;

    /** The off-screen buffer, screen-sized; starts white like a new mutable image. */
    private final int[] buf;
    private final int bw, bh;

    protected GameCanvas(boolean suppressKeyEvents) {
        bw = getWidth();
        bh = getHeight();
        buf = new int[bw * bh];
        for (int i = 0; i < buf.length; i++) {
            buf[i] = 0xFFFFFFFF;
        }
        GameSupport.suppressKeys(this, suppressKeyEvents);
    }

    protected Graphics getGraphics() {
        return GameSupport.graphics(buf, bw, bh);
    }

    public int getKeyStates() {
        return GameSupport.keyStates(this);
    }

    public void paint(Graphics g) {
        g.drawRGB(buf, 0, bw, 0, 0, bw, bh, false);
    }

    public void flushGraphics(int x, int y, int width, int height) {
        GameSupport.flush(this, buf, x, y, width, height);
    }

    public void flushGraphics() {
        GameSupport.flush(this, buf, 0, 0, bw, bh);
    }
}
