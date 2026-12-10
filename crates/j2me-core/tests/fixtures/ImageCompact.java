import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;
import javax.microedition.midlet.MIDlet;

/**
 * Immutable images are stored with 1 or 2 bytes per pixel when they have few enough colors:
 * that must never change a pixel. Prints one line per check.
 */
public class ImageCompact extends MIDlet {
    static int[] pattern(int w, int h, int colors) {
        int[] p = new int[w * h];
        for (int i = 0; i < p.length; i++) {
            int c = (i * 7919) % colors;
            // Some fully transparent, some translucent, the rest opaque.
            int a = c % 5 == 0 ? 0 : c % 5 == 1 ? 0x80 : 0xFF;
            p[i] = a << 24 | (c * 2654435761L > 0 ? (int) (c * 2654435761L) & 0xFFFFFF : c);
        }
        return p;
    }

    static boolean same(int[] a, int[] b) {
        if (a.length != b.length) {
            return false;
        }
        for (int i = 0; i < a.length; i++) {
            if (a[i] != b[i]) {
                return false;
            }
        }
        return true;
    }

    static void check(String name, int w, int h, int colors) {
        int[] src = pattern(w, h, colors);
        Image img = Image.createRGBImage(src, w, h, true);
        int[] back = new int[w * h];
        img.getRGB(back, 0, w, 0, 0, w, h);
        // Drawn over a background: same result as drawRGB of the original pixels.
        Image a = Image.createImage(w + 4, h + 4);
        Image b = Image.createImage(w + 4, h + 4);
        for (int k = 0; k < 2; k++) {
            Graphics g = (k == 0 ? a : b).getGraphics();
            g.setColor(0x336699);
            g.fillRect(0, 0, w + 4, h + 4);
            if (k == 0) {
                g.drawImage(img, 2, 2, Graphics.TOP | Graphics.LEFT);
            } else {
                g.drawRGB(src, 0, w, 2, 2, w, h, true);
            }
        }
        int[] pa = new int[(w + 4) * (h + 4)];
        int[] pb = new int[(w + 4) * (h + 4)];
        a.getRGB(pa, 0, w + 4, 0, 0, w + 4, h + 4);
        b.getRGB(pb, 0, w + 4, 0, 0, w + 4, h + 4);
        // A region with a transform, through createImage(Image, ...): pixel by pixel.
        Image rot = Image.createImage(img, 3, 1, w - 5, h - 2, 5); // TRANS_ROT90
        int rw = rot.getWidth(), rh = rot.getHeight();
        int[] pr = new int[rw * rh];
        rot.getRGB(pr, 0, rw, 0, 0, rw, rh);
        boolean rotOk = rw == h - 2 && rh == w - 5;
        for (int y = 0; rotOk && y < rh; y++) {
            for (int x = 0; x < rw; x++) {
                // ROT90: destination (x, y) shows source (y, height - 1 - x) of the region.
                int sx = 3 + y, sy = 1 + (h - 2) - 1 - x;
                if (pr[y * rw + x] != src[sy * w + sx]) {
                    rotOk = false;
                    break;
                }
            }
        }
        System.out.println(name + " getRGB " + same(src, back) + " draw " + same(pa, pb) + " region " + rotOk);
    }

    protected void startApp() {
        check("100 colors", 40, 30, 100);
        check("1000 colors", 64, 48, 1000);
        check("70000 colors", 300, 260, 70000);
        notifyDestroyed();
    }

    protected void pauseApp() {
    }

    protected void destroyApp(boolean unconditional) {
    }
}
