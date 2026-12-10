package javax.microedition.midlet;

/**
 * Starts a MIDlet. Not part of MIDP: the VM builds the boot thread so that the MIDlet's
 * constructor runs first and then {@link #run} is entered with the new instance.
 */
public final class Launcher {
    static MIDlet midlet;

    private Launcher() {
    }

    static void run(MIDlet m) {
        midlet = m;
        try {
            m.startApp();
        } catch (Throwable e) {
            System.err.println("startApp failed: " + e);
            MIDlet.exit0();
            return;
        }
        javax.microedition.lcdui.EventLoop.run();
    }

    public static void pause() {
        if (midlet != null) {
            midlet.pauseApp();
        }
    }

    public static void resume() {
        if (midlet != null) {
            try {
                midlet.startApp();
            } catch (Throwable e) {
                System.err.println("startApp failed: " + e);
            }
        }
    }

    public static void destroy() {
        try {
            if (midlet != null) {
                midlet.destroyApp(true);
            }
        } catch (Throwable e) {
            System.err.println("destroyApp failed: " + e);
        }
        MIDlet.exit0();
    }
}
