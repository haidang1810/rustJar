package javax.microedition.lcdui;

import java.io.IOException;
import java.io.InputStream;

public class Image {
    final int w, h;
    /**
     * Pixels, row by row: an int[] of ARGB; or for palette images a byte[] of indexes into
     * `pal` (256 ARGB entries), or a short[] of indexes into `pal` (up to 65536 entries).
     * Immutable images get the smallest form that keeps every pixel (see compact0). Mutable
     * images are always int[].
     */
    final Object px;
    final int[] pal;
    final boolean mutable;

    Image(int w, int h, int[] px, boolean mutable) {
        this.w = w;
        this.h = h;
        this.px = px;
        this.pal = null;
        this.mutable = mutable;
    }

    Image(int w, int h, byte[] index, int[] pal) {
        this.w = w;
        this.h = h;
        this.px = index;
        this.pal = pal;
        this.mutable = false;
    }

    Image(int w, int h, short[] index, int[] pal) {
        this.w = w;
        this.h = h;
        this.px = index;
        this.pal = pal;
        this.mutable = false;
    }

    /** ARGB pixels of a mutable image. */
    final int[] argb() {
        return (int[]) px;
    }

    public static Image createImage(int width, int height) {
        if (width <= 0 || height <= 0) {
            throw new IllegalArgumentException();
        }
        int[] p = new int[width * height];
        Graphics.fill0(p, width, 0, 0, width, height, 0, 0, width, height, 0xFFFFFF);
        return new Image(width, height, p, true);
    }

    public static Image createImage(Image source) {
        if (source == null) {
            throw new NullPointerException();
        }
        if (!source.mutable) {
            return source;
        }
        int[] p = new int[source.w * source.h];
        System.arraycopy(source.argb(), 0, p, 0, p.length);
        return compact0(source.w, source.h, p);
    }

    public static Image createImage(String name) throws IOException {
        if (name == null) {
            throw new NullPointerException();
        }
        Image i = load0(name);
        if (i == null) {
            throw new IOException(name);
        }
        return i;
    }

    public static Image createImage(byte[] data, int offset, int length) {
        if (data == null) {
            throw new NullPointerException();
        }
        if (offset < 0 || length < 0 || offset + length > data.length) {
            throw new ArrayIndexOutOfBoundsException();
        }
        Image i = decode0(data, offset, length);
        if (i == null) {
            throw new IllegalArgumentException("cannot decode image");
        }
        return i;
    }

    public static Image createImage(Image image, int x, int y, int width, int height, int transform) {
        if (image == null) {
            throw new NullPointerException();
        }
        if (x < 0 || y < 0 || width <= 0 || height <= 0 || x + width > image.w || y + height > image.h
                || transform < 0 || transform > 7) {
            throw new IllegalArgumentException();
        }
        if (!image.mutable && transform == 0 && x == 0 && y == 0 && width == image.w && height == image.h) {
            return image;
        }
        boolean swap = (transform & 4) != 0;
        int dw = swap ? height : width;
        int dh = swap ? width : height;
        int[] p = new int[dw * dh];
        Graphics.blit0(p, dw, 0, 0, dw, dh, image.px, image.pal, image.w, image.h, x, y, width, height, transform, 0, 0,
                1);
        return compact0(dw, dh, p);
    }

    public static Image createImage(InputStream stream) throws IOException {
        if (stream == null) {
            throw new NullPointerException();
        }
        java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
        byte[] b = new byte[4096];
        int n;
        while ((n = stream.read(b, 0, b.length)) > 0) {
            out.write(b, 0, n);
        }
        byte[] data = out.toByteArray();
        Image i = decode0(data, 0, data.length);
        if (i == null) {
            throw new IOException("cannot decode image");
        }
        return i;
    }

    public static Image createRGBImage(int[] rgb, int width, int height, boolean processAlpha) {
        if (rgb == null) {
            throw new NullPointerException();
        }
        if (width <= 0 || height <= 0) {
            throw new IllegalArgumentException();
        }
        if (width * height > rgb.length) {
            throw new ArrayIndexOutOfBoundsException();
        }
        int[] p = new int[width * height];
        System.arraycopy(rgb, 0, p, 0, p.length);
        if (!processAlpha) {
            for (int i = 0; i < p.length; i++) {
                p[i] |= 0xFF000000;
            }
        }
        return compact0(width, height, p);
    }

    public Graphics getGraphics() {
        if (!mutable) {
            throw new IllegalStateException();
        }
        return new Graphics(argb(), w, h);
    }

    public int getWidth() {
        return w;
    }

    public int getHeight() {
        return h;
    }

    public boolean isMutable() {
        return mutable;
    }

    public void getRGB(int[] rgbData, int offset, int scanlength, int x, int y, int width, int height) {
        if (rgbData == null) {
            throw new NullPointerException();
        }
        if (x < 0 || y < 0 || x + width > w || y + height > h) {
            throw new IllegalArgumentException();
        }
        if (pal == null) {
            for (int r = 0; r < height; r++) {
                System.arraycopy(px, (y + r) * w + x, rgbData, offset + r * scanlength, width);
            }
            return;
        }
        if (px instanceof short[]) {
            short[] ix = (short[]) px;
            for (int r = 0; r < height; r++) {
                int s = (y + r) * w + x;
                int d = offset + r * scanlength;
                for (int c = 0; c < width; c++) {
                    rgbData[d + c] = pal[ix[s + c] & 0xFFFF];
                }
            }
            return;
        }
        byte[] ix = (byte[]) px;
        for (int r = 0; r < height; r++) {
            int s = (y + r) * w + x;
            int d = offset + r * scanlength;
            for (int c = 0; c < width; c++) {
                rgbData[d + c] = pal[ix[s + c] & 0xFF];
            }
        }
    }

    /** Called by natives with the decoded pixels. */
    static Image make(int w, int h, int[] px) {
        return new Image(w, h, px, false);
    }

    /** An immutable image of these ARGB pixels, stored as compactly as possible without
     * changing any pixel: 1 byte per pixel up to 256 colors, 2 bytes up to 65536, else ARGB. */
    static native Image compact0(int w, int h, int[] argb);

    static native Image load0(String name);

    static native Image decode0(byte[] data, int offset, int length);
}
