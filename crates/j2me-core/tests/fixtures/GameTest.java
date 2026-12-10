import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;
import javax.microedition.lcdui.game.LayerManager;
import javax.microedition.lcdui.game.Sprite;
import javax.microedition.lcdui.game.TiledLayer;
import javax.microedition.midlet.MIDlet;

/**
 * javax.microedition.lcdui.game behavior, printed line by line. GameTest.expected was produced
 * by MicroEmulator 2.0.4 running this MIDlet.
 */
public class GameTest extends MIDlet {
    static void p(String s) {
        System.out.println(s);
    }

    /** A w x h image: pixel (x, y) is opaque with a color made from x and y, except where
     * (x + y) % 3 == 0, which is transparent. */
    static Image pattern(int w, int h) {
        int[] rgb = new int[w * h];
        for (int y = 0; y < h; y++) {
            for (int x = 0; x < w; x++) {
                rgb[y * w + x] = (x + y) % 3 == 0 ? 0 : 0xFF000000 | (x * 16) << 16 | (y * 16) << 8 | 0x40;
            }
        }
        return Image.createRGBImage(rgb, w, h, true);
    }

    static String pos(Sprite s) {
        return s.getX() + "," + s.getY() + " " + s.getWidth() + "x" + s.getHeight() + " ref " + s.getRefPixelX() + ","
                + s.getRefPixelY();
    }

    static int checksum(Image img) {
        int w = img.getWidth(), h = img.getHeight();
        int[] px = new int[w * h];
        img.getRGB(px, 0, w, 0, 0, w, h);
        int c = 0;
        for (int i = 0; i < px.length; i++) {
            c = c * 31 + px[i];
        }
        return c;
    }

    protected void startApp() {
        try {
            run();
        } catch (Throwable e) {
            p("error " + e);
        }
        notifyDestroyed();
    }

    void run() {
        Image img = pattern(12, 8); // 3 x 2 frames of 4 x 4
        Sprite s = new Sprite(img, 4, 4);
        p("frames " + s.getRawFrameCount() + " seq " + s.getFrameSequenceLength() + " " + pos(s));
        s.defineReferencePixel(1, 2);
        s.setRefPixelPosition(50, 60);
        p("ref placed " + pos(s));
        int[] ts = {Sprite.TRANS_NONE, Sprite.TRANS_ROT90, Sprite.TRANS_ROT180, Sprite.TRANS_ROT270, Sprite.TRANS_MIRROR,
                Sprite.TRANS_MIRROR_ROT90, Sprite.TRANS_MIRROR_ROT180, Sprite.TRANS_MIRROR_ROT270};
        for (int i = 0; i < ts.length; i++) {
            s.setTransform(ts[i]);
            p("transform " + ts[i] + " " + pos(s));
        }
        s.setTransform(Sprite.TRANS_NONE);

        // A non-square frame and a collision rectangle under transforms.
        Sprite r = new Sprite(pattern(6, 3), 6, 3);
        r.defineCollisionRectangle(1, 0, 3, 2);
        r.defineReferencePixel(2, 1);
        r.setPosition(10, 10);
        Sprite probe = new Sprite(pattern(1, 1));
        for (int i = 0; i < ts.length; i++) {
            r.setTransform(ts[i]);
            StringBuffer hits = new StringBuffer();
            for (int yy = r.getY() - 1; yy <= r.getY() + 6; yy++) {
                for (int xx = r.getX() - 1; xx <= r.getX() + 6; xx++) {
                    probe.setPosition(xx, yy);
                    hits.append(probe.collidesWith(r, false) ? '#' : '.');
                }
                hits.append('|');
            }
            p("col " + ts[i] + " " + pos(r) + " " + hits);
        }

        // Frame sequences.
        s.setFrameSequence(new int[] {5, 0, 3});
        s.nextFrame();
        s.nextFrame();
        s.nextFrame();
        s.prevFrame();
        p("seq frame " + s.getFrame() + " len " + s.getFrameSequenceLength());
        s.setFrameSequence(null);
        p("seq reset " + s.getFrame() + " len " + s.getFrameSequenceLength());

        // Pixel-level collisions between two sprites at several offsets.
        Sprite a = new Sprite(pattern(5, 5));
        Sprite b = new Sprite(pattern(5, 5));
        StringBuffer pc = new StringBuffer();
        for (int dy = -5; dy <= 5; dy++) {
            for (int dx = -5; dx <= 5; dx++) {
                b.setPosition(dx, dy);
                b.setTransform((dx + 5) % 8);
                pc.append(a.collidesWith(b, true) ? '#' : (a.collidesWith(b, false) ? '+' : '.'));
            }
            pc.append('|');
        }
        p("pixel " + pc);

        // Tiled layer: static and animated tiles, collisions, painting.
        TiledLayer t = new TiledLayer(5, 4, pattern(8, 8), 4, 4);
        t.fillCells(1, 1, 3, 2, 2);
        int anim = t.createAnimatedTile(3);
        t.setCell(0, 0, anim);
        t.setCell(4, 3, 4);
        p("tiled " + t.getColumns() + "x" + t.getRows() + " " + t.getWidth() + "x" + t.getHeight() + " anim " + anim + " -> "
                + t.getAnimatedTile(anim) + " cell " + t.getCell(0, 0) + " " + t.getCell(2, 2));
        t.setAnimatedTile(anim, 1);
        t.setPosition(3, 2);
        Sprite c = new Sprite(pattern(3, 3));
        StringBuffer tc = new StringBuffer();
        for (int yy = 0; yy < 22; yy += 2) {
            for (int xx = 0; xx < 26; xx += 2) {
                c.setPosition(xx, yy);
                tc.append(c.collidesWith(t, true) ? '#' : (c.collidesWith(t, false) ? '+' : '.'));
            }
            tc.append('|');
        }
        p("tilecol " + tc);

        // Layer manager: order, view window, painting into a mutable image.
        LayerManager lm = new LayerManager();
        Sprite top = new Sprite(pattern(6, 6));
        top.setPosition(8, 6);
        top.setTransform(Sprite.TRANS_ROT90);
        lm.append(top);
        lm.append(t);
        lm.insert(s, 1);
        p("layers " + lm.getSize() + " " + (lm.getLayerAt(0) == top) + (lm.getLayerAt(1) == s) + (lm.getLayerAt(2) == t));
        s.setPosition(5, 5);
        s.setFrame(4);
        Image canvas = Image.createImage(30, 24);
        Graphics g = canvas.getGraphics();
        lm.paint(g, 0, 0);
        p("paint full " + checksum(canvas));
        lm.setViewWindow(2, 3, 16, 12);
        g.setColor(0x123456);
        g.fillRect(0, 0, 30, 24);
        lm.paint(g, 4, 5);
        p("paint view " + checksum(canvas) + " clip " + g.getClipX() + "," + g.getClipY() + " " + g.getClipWidth() + "x"
                + g.getClipHeight() + " tr " + g.getTranslateX() + "," + g.getTranslateY());
        top.setVisible(false);
        lm.remove(t);
        g.setColor(0xFFFFFF);
        g.fillRect(0, 0, 30, 24);
        lm.paint(g, 0, 0);
        p("paint hidden " + checksum(canvas) + " size " + lm.getSize());

        // Copy constructor keeps the state.
        s.setTransform(Sprite.TRANS_MIRROR_ROT90);
        Sprite copy = new Sprite(s);
        p("copy " + pos(copy) + " frame " + copy.getFrame());

        // setImage with another frame size keeps the reference pixel on screen.
        s.setImage(pattern(10, 6), 5, 3);
        p("setImage " + pos(s) + " frames " + s.getRawFrameCount() + " frame " + s.getFrame());
        p("done");
    }

    protected void pauseApp() {
    }

    protected void destroyApp(boolean unconditional) {
    }
}
