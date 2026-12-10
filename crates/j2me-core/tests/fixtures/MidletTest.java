import javax.microedition.lcdui.Canvas;
import javax.microedition.lcdui.Command;
import javax.microedition.lcdui.CommandListener;
import javax.microedition.lcdui.Display;
import javax.microedition.lcdui.Displayable;
import javax.microedition.lcdui.Font;
import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;
import javax.microedition.lcdui.TextBox;
import javax.microedition.midlet.MIDlet;
import javax.microedition.rms.RecordStore;

/** Exercised by tests/fixtures.rs (midlet_draws_and_handles_events). */
public class MidletTest extends MIDlet implements CommandListener {
    static int paints;
    Canvas canvas;
    TextBox box;
    Command ok = new Command("OK", Command.OK, 1);

    protected void startApp() {
        System.out.println("startApp " + getAppProperty("Test-Prop"));
        canvas = new Canvas() {
            protected void paint(Graphics g) {
                g.setColor(0xFF0000);
                g.fillRect(0, 0, getWidth(), getHeight());
                g.setColor(0x00FF00);
                g.fillRect(10, 10, 5, 5);
                Image img = Image.createImage(4, 4);
                Graphics ig = img.getGraphics();
                ig.setColor(0x0000FF);
                ig.fillRect(0, 0, 2, 4);
                // A 2x4 blue region rotated 90 degrees: 4x2 at (20, 20).
                g.drawRegion(img, 0, 0, 2, 4, 5, 20, 20, Graphics.TOP | Graphics.LEFT);
                // Clipped: nothing may appear outside (30..34, 30..34).
                g.setClip(30, 30, 4, 4);
                g.setColor(0xFFFFFF);
                g.fillRect(28, 28, 10, 10);
                g.setClip(0, 0, getWidth(), getHeight());
                Font f = Font.getDefaultFont();
                if (f.stringWidth("ab") != f.charWidth('a') + f.charWidth('b')) {
                    System.out.println("bad font widths");
                }
                if (paints++ == 0) {
                    System.out.println("paint " + getWidth() + "x" + getHeight());
                }
            }

            protected void keyPressed(int k) {
                System.out.println("key " + k + " action " + getGameAction(k));
            }

            protected void pointerPressed(int x, int y) {
                System.out.println("pointer " + x + "," + y);
                try {
                    RecordStore rs = RecordStore.openRecordStore("t", true);
                    int id = rs.addRecord(new byte[] { 1, 2, 3 }, 0, 3);
                    byte[] r = rs.getRecord(id);
                    System.out.println("rms " + id + " " + r.length + " " + rs.getNumRecords());
                    rs.closeRecordStore();
                } catch (Exception e) {
                    System.out.println(e);
                }
                box = new TextBox("Name", "", 10, 0);
                box.addCommand(ok);
                box.setCommandListener(MidletTest.this);
                Display.getDisplay(MidletTest.this).setCurrent(box);
            }
        };
        Display.getDisplay(this).setCurrent(canvas);
    }

    public void commandAction(Command c, Displayable d) {
        System.out.println("command " + c.getLabel() + " text " + box.getString());
        notifyDestroyed();
    }

    protected void pauseApp() {
    }

    protected void destroyApp(boolean unconditional) {
    }
}
