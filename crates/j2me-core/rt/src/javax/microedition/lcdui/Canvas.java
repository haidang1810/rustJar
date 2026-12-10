package javax.microedition.lcdui;

public abstract class Canvas extends Displayable {
    public static final int UP = 1;
    public static final int DOWN = 6;
    public static final int LEFT = 2;
    public static final int RIGHT = 5;
    public static final int FIRE = 8;
    public static final int GAME_A = 9;
    public static final int GAME_B = 10;
    public static final int GAME_C = 11;
    public static final int GAME_D = 12;
    public static final int KEY_NUM0 = 48;
    public static final int KEY_NUM1 = 49;
    public static final int KEY_NUM2 = 50;
    public static final int KEY_NUM3 = 51;
    public static final int KEY_NUM4 = 52;
    public static final int KEY_NUM5 = 53;
    public static final int KEY_NUM6 = 54;
    public static final int KEY_NUM7 = 55;
    public static final int KEY_NUM8 = 56;
    public static final int KEY_NUM9 = 57;
    public static final int KEY_STAR = 42;
    public static final int KEY_POUND = 35;

    // Device key codes (Nokia / Sun WTK convention), sent by the host.
    static final int KEY_UP = -1;
    static final int KEY_DOWN = -2;
    static final int KEY_LEFT = -3;
    static final int KEY_RIGHT = -4;
    static final int KEY_FIRE = -5;
    static final int KEY_SOFT_LEFT = -6;
    static final int KEY_SOFT_RIGHT = -7;
    static final int KEY_CLEAR = -8;

    boolean fullScreen;
    /** Game-action bits (1 << action) of keys held down, and of keys pressed since the last
     * GameCanvas.getKeyStates(). */
    int keyStates, keyLatch;
    /** GameCanvas(true): game-action keys do not call keyPressed/keyReleased/keyRepeated. */
    boolean suppressGameKeys;

    protected Canvas() {
    }

    public boolean isDoubleBuffered() {
        return true;
    }

    public boolean hasPointerEvents() {
        return true;
    }

    public boolean hasPointerMotionEvents() {
        return true;
    }

    public boolean hasRepeatEvents() {
        return true;
    }

    public int getKeyCode(int gameAction) {
        switch (gameAction) {
            case UP:
                return KEY_UP;
            case DOWN:
                return KEY_DOWN;
            case LEFT:
                return KEY_LEFT;
            case RIGHT:
                return KEY_RIGHT;
            case FIRE:
                return KEY_FIRE;
            case GAME_A:
                return KEY_NUM1;
            case GAME_B:
                return KEY_NUM3;
            case GAME_C:
                return KEY_NUM7;
            case GAME_D:
                return KEY_NUM9;
            default:
                throw new IllegalArgumentException();
        }
    }

    public String getKeyName(int keyCode) {
        if (keyCode >= KEY_NUM0 && keyCode <= KEY_NUM9) {
            return String.valueOf((char) keyCode);
        }
        switch (keyCode) {
            case KEY_STAR:
                return "*";
            case KEY_POUND:
                return "#";
            case KEY_UP:
                return "Up";
            case KEY_DOWN:
                return "Down";
            case KEY_LEFT:
                return "Left";
            case KEY_RIGHT:
                return "Right";
            case KEY_FIRE:
                return "Select";
            case KEY_SOFT_LEFT:
                return "Soft1";
            case KEY_SOFT_RIGHT:
                return "Soft2";
            case KEY_CLEAR:
                return "Clear";
            default:
                return "Key" + keyCode;
        }
    }

    public int getGameAction(int keyCode) {
        return gameAction0(keyCode);
    }

    static int gameAction0(int keyCode) {
        switch (keyCode) {
            case KEY_UP:
            case KEY_NUM2:
                return UP;
            case KEY_DOWN:
            case KEY_NUM8:
                return DOWN;
            case KEY_LEFT:
            case KEY_NUM4:
                return LEFT;
            case KEY_RIGHT:
            case KEY_NUM6:
                return RIGHT;
            case KEY_FIRE:
            case KEY_NUM5:
                return FIRE;
            case KEY_NUM1:
                return GAME_A;
            case KEY_NUM3:
                return GAME_B;
            case KEY_NUM7:
                return GAME_C;
            case KEY_NUM9:
                return GAME_D;
            default:
                return 0;
        }
    }

    public void setFullScreenMode(boolean mode) {
        fullScreen = mode;
    }

    protected void keyPressed(int keyCode) {
    }

    protected void keyRepeated(int keyCode) {
    }

    protected void keyReleased(int keyCode) {
    }

    protected void pointerPressed(int x, int y) {
    }

    protected void pointerReleased(int x, int y) {
    }

    protected void pointerDragged(int x, int y) {
    }

    public final void repaint(int x, int y, int width, int height) {
        Display.requestRepaint(this);
    }

    public final void repaint() {
        Display.requestRepaint(this);
    }

    public final void serviceRepaints() {
        Display.serviceRepaints(this);
    }

    protected void showNotify() {
    }

    protected void hideNotify() {
    }

    protected abstract void paint(Graphics g);

    // ---- EventLoop interface ----

    void paint0(Graphics g) {
        paint(g);
    }

    void showNotify0() {
        showNotify();
    }

    void hideNotify0() {
        // Releases of keys held now will not reach this canvas: do not leave them "held".
        keyStates = 0;
        keyLatch = 0;
        hideNotify();
    }

    void key0(int type, int code) {
        if ((code == KEY_SOFT_LEFT || code == KEY_SOFT_RIGHT) && listener != null
                && softCommand(code == KEY_SOFT_LEFT) != null) {
            if (type == EventLoop.KEY_PRESSED) {
                softKey(code == KEY_SOFT_LEFT);
            }
            return;
        }
        int action = gameAction0(code);
        if (action != 0) {
            int bit = 1 << action;
            if (type == EventLoop.KEY_PRESSED) {
                keyStates |= bit;
                keyLatch |= bit;
            } else if (type == EventLoop.KEY_RELEASED) {
                keyStates &= ~bit;
            }
            if (suppressGameKeys) {
                return;
            }
        }
        switch (type) {
            case EventLoop.KEY_PRESSED:
                keyPressed(code);
                break;
            case EventLoop.KEY_RELEASED:
                keyReleased(code);
                break;
            default:
                keyRepeated(code);
                break;
        }
    }

    /** Typed characters that have no key code of their own reach the game as key presses with
     * the character as code (letters on a QWERTY keyboard, as MicroEmulator does). */
    void char0(char c) {
        if (c > ' ' && !(c >= '0' && c <= '9') && c != '*' && c != '#') {
            keyPressed(c);
            keyReleased(c);
        }
    }

    void pointer0(int type, int x, int y) {
        switch (type) {
            case EventLoop.POINTER_PRESSED:
                pointerPressed(x, y);
                break;
            case EventLoop.POINTER_RELEASED:
                pointerReleased(x, y);
                break;
            default:
                pointerDragged(x, y);
                break;
        }
    }
}
