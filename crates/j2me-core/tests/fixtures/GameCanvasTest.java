import javax.microedition.lcdui.Display;
import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.game.GameCanvas;
import javax.microedition.midlet.MIDlet;

/** GameCanvas: off-screen drawing, flushGraphics, key states, suppressed game-key events. */
public class GameCanvasTest extends MIDlet {
    static class C extends GameCanvas {
        C() {
            super(true);
        }

        void draw() {
            Graphics g = getGraphics();
            g.setColor(0xFF0000);
            g.fillRect(0, 0, getWidth(), getHeight());
            g.setColor(0x00FF00);
            g.fillRect(2, 3, 4, 5);
            // Not flushed yet: nothing on screen. Then only the left half.
            flushGraphics(0, 0, getWidth() / 2, getHeight());
        }

        protected void keyPressed(int k) {
            System.out.println("pressed " + k + " states " + getKeyStates());
        }

        protected void keyReleased(int k) {
            System.out.println("released " + k);
        }
    }

    protected void startApp() {
        C c = new C();
        Display.getDisplay(this).setCurrent(c);
        Display.getDisplay(this).callSerially(new Runnable() {
            public void run() {
                ((C) Display.getDisplay(GameCanvasTest.this).getCurrent()).draw();
                System.out.println("drawn");
            }
        });
    }

    protected void pauseApp() {
    }

    protected void destroyApp(boolean unconditional) {
    }
}
