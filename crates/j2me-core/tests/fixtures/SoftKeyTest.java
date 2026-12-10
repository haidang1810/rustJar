import javax.microedition.lcdui.Canvas;
import javax.microedition.lcdui.Command;
import javax.microedition.lcdui.CommandListener;
import javax.microedition.lcdui.Display;
import javax.microedition.lcdui.Displayable;
import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.TextBox;
import javax.microedition.lcdui.TextField;
import javax.microedition.midlet.MIDlet;

/**
 * A text box whose OK command returns to the game canvas: the release of the tap or soft key
 * that pressed OK must not reach the canvas.
 */
public class SoftKeyTest extends MIDlet implements CommandListener {
    Canvas game;
    TextBox box;
    Command ok = new Command("OK", Command.OK, 1);

    protected void startApp() {
        game = new Canvas() {
            protected void paint(Graphics g) {
            }

            protected void pointerPressed(int x, int y) {
                System.out.println("canvas pressed " + x + "," + y);
            }

            protected void pointerReleased(int x, int y) {
                System.out.println("canvas released " + x + "," + y);
            }

            protected void keyPressed(int k) {
                System.out.println("canvas key pressed " + k);
            }

            protected void keyReleased(int k) {
                System.out.println("canvas key released " + k);
            }
        };
        box = new TextBox("Name", "", 20, TextField.ANY);
        box.addCommand(ok);
        box.setCommandListener(this);
        Display.getDisplay(this).setCurrent(box);
    }

    public void commandAction(Command c, Displayable d) {
        System.out.println("command " + c.getLabel());
        Display.getDisplay(this).setCurrent(game);
    }

    protected void pauseApp() {
    }

    protected void destroyApp(boolean unconditional) {
    }
}
