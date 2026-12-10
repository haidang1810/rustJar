package javax.microedition.lcdui;

/**
 * The MIDP event thread (not a public MIDP class). Events come from the host (keys, pointer,
 * typed characters) or from Java (repaint, setCurrent, callSerially) through a queue in the VM.
 */
public final class EventLoop {
    // Must match the codes in natives/midp.rs.
    static final int KEY_PRESSED = 1;
    static final int KEY_RELEASED = 2;
    static final int KEY_REPEATED = 3;
    static final int POINTER_PRESSED = 4;
    static final int POINTER_RELEASED = 5;
    static final int POINTER_DRAGGED = 6;
    static final int CHAR = 7;
    static final int REPAINT = 8;
    static final int SHOW = 9;
    static final int SERIAL = 10;
    static final int PAUSE = 11;
    static final int RESUME = 12;
    static final int DESTROY = 13;
    static final int TIMER = 14;
    static final int MEDIA = 15;

    private EventLoop() {
    }

    public static void run() {
        int[] ev = new int[3];
        while (true) {
            if (!Display.nextEvent0(ev)) {
                Display.waitEvent0();
                continue;
            }
            int type = ev[0];
            if (type == SERIAL) {
                runSerial();
                continue;
            }
            if (type == PAUSE) {
                javax.microedition.midlet.Launcher.pause();
                continue;
            }
            if (type == RESUME) {
                javax.microedition.midlet.Launcher.resume();
                continue;
            }
            if (type == MEDIA) {
                // Player listeners run outside the display lock, like on a phone.
                try {
                    javax.microedition.media.PlayerImpl.event(ev[1], ev[2]);
                } catch (Throwable e) {
                    System.err.println("media event: " + e);
                }
                continue;
            }
            if (type == DESTROY) {
                javax.microedition.midlet.Launcher.destroy();
                return;
            }
            synchronized (Display.LOCK) {
                try {
                    dispatch(type, ev[1], ev[2]);
                } catch (Throwable e) {
                    System.err.println("event " + type + ": " + e);
                }
            }
        }
    }

    private static void runSerial() {
        while (Display.serial.size() > 0) {
            Runnable r = (Runnable) Display.serial.elementAt(0);
            Display.serial.removeElementAt(0);
            synchronized (Display.LOCK) {
                try {
                    r.run();
                } catch (Throwable e) {
                    System.err.println("callSerially: " + e);
                }
            }
        }
    }

    private static void dispatch(int type, int a, int b) {
        Displayable d = Display.current;
        if (type == SHOW) {
            if (d != Display.shown) {
                Displayable old = Display.shown;
                Display.shown = d;
                if (old != null) {
                    old.hideNotify0();
                }
                if (d != null) {
                    d.showNotify0();
                }
            }
            Display.repaintPending = true;
            Display.paintNow();
            return;
        }
        if (type == REPAINT) {
            if (Display.repaintPending) {
                Display.paintNow();
            }
            return;
        }
        if (d == null || d != Display.shown) {
            return;
        }
        switch (type) {
            case KEY_PRESSED:
            case KEY_RELEASED:
            case KEY_REPEATED:
                d.key0(type, a);
                break;
            case POINTER_PRESSED:
            case POINTER_RELEASED:
            case POINTER_DRAGGED:
                d.pointer0(type, a, b);
                break;
            case CHAR:
                d.char0((char) a);
                break;
            case TIMER:
                d.timer0();
                break;
            default:
                break;
        }
    }
}
