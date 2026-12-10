package javax.microedition.lcdui;

public class Graphics {
    public static final int HCENTER = 1;
    public static final int VCENTER = 2;
    public static final int LEFT = 4;
    public static final int RIGHT = 8;
    public static final int TOP = 16;
    public static final int BOTTOM = 32;
    public static final int BASELINE = 64;
    public static final int SOLID = 0;
    public static final int DOTTED = 1;

    /** Target pixels (ARGB) and their size. */
    final int[] buf;
    final int bw, bh;
    int tx, ty;
    /** Clip in buffer coordinates, end exclusive, always inside the buffer. */
    int cx, cy, cx2, cy2;
    int color;
    Font font;
    int stroke;

    Graphics(int[] buf, int w, int h) {
        this.buf = buf;
        this.bw = w;
        this.bh = h;
        reset();
    }

    void reset() {
        tx = 0;
        ty = 0;
        cx = 0;
        cy = 0;
        cx2 = bw;
        cy2 = bh;
        color = 0;
        font = Font.getDefaultFont();
        stroke = SOLID;
    }

    public void translate(int x, int y) {
        tx += x;
        ty += y;
    }

    public int getTranslateX() {
        return tx;
    }

    public int getTranslateY() {
        return ty;
    }

    public int getColor() {
        return color;
    }

    public int getRedComponent() {
        return (color >> 16) & 0xFF;
    }

    public int getGreenComponent() {
        return (color >> 8) & 0xFF;
    }

    public int getBlueComponent() {
        return color & 0xFF;
    }

    public int getGrayScale() {
        return (getRedComponent() * 30 + getGreenComponent() * 59 + getBlueComponent() * 11) / 100;
    }

    public void setColor(int red, int green, int blue) {
        if ((red | green | blue) < 0 || red > 255 || green > 255 || blue > 255) {
            throw new IllegalArgumentException();
        }
        color = (red << 16) | (green << 8) | blue;
    }

    public void setColor(int rgb) {
        color = rgb & 0xFFFFFF;
    }

    public void setGrayScale(int v) {
        setColor(v, v, v);
    }

    public Font getFont() {
        return font;
    }

    public void setStrokeStyle(int style) {
        if (style != SOLID && style != DOTTED) {
            throw new IllegalArgumentException();
        }
        stroke = style;
    }

    public int getStrokeStyle() {
        return stroke;
    }

    public void setFont(Font f) {
        font = f == null ? Font.getDefaultFont() : f;
    }

    public int getClipX() {
        return cx - tx;
    }

    public int getClipY() {
        return cy - ty;
    }

    public int getClipWidth() {
        return cx2 - cx;
    }

    public int getClipHeight() {
        return cy2 - cy;
    }

    public void clipRect(int x, int y, int width, int height) {
        x += tx;
        y += ty;
        int x2 = x + width;
        int y2 = y + height;
        if (x > cx) {
            cx = x;
        }
        if (y > cy) {
            cy = y;
        }
        if (x2 < cx2) {
            cx2 = x2;
        }
        if (y2 < cy2) {
            cy2 = y2;
        }
        normalizeClip();
    }

    public void setClip(int x, int y, int width, int height) {
        x += tx;
        y += ty;
        cx = x < 0 ? 0 : x;
        cy = y < 0 ? 0 : y;
        cx2 = x + width > bw ? bw : x + width;
        cy2 = y + height > bh ? bh : y + height;
        normalizeClip();
    }

    private void normalizeClip() {
        if (cx2 < cx) {
            cx2 = cx;
        }
        if (cy2 < cy) {
            cy2 = cy;
        }
    }

    // ---- primitives ----

    public void drawLine(int x1, int y1, int x2, int y2) {
        line0(buf, bw, cx, cy, cx2, cy2, x1 + tx, y1 + ty, x2 + tx, y2 + ty, color, stroke);
    }

    public void fillRect(int x, int y, int width, int height) {
        fill0(buf, bw, cx, cy, cx2, cy2, x + tx, y + ty, width, height, color);
    }

    public void drawRect(int x, int y, int width, int height) {
        if (width < 0 || height < 0) {
            return;
        }
        if (stroke == DOTTED) {
            drawLine(x, y, x + width, y);
            drawLine(x, y + height, x + width, y + height);
            drawLine(x, y, x, y + height);
            drawLine(x + width, y, x + width, y + height);
            return;
        }
        x += tx;
        y += ty;
        fill0(buf, bw, cx, cy, cx2, cy2, x, y, width + 1, 1, color);
        if (height > 0) {
            fill0(buf, bw, cx, cy, cx2, cy2, x, y + height, width + 1, 1, color);
        }
        if (height > 1) {
            fill0(buf, bw, cx, cy, cx2, cy2, x, y + 1, 1, height - 1, color);
            if (width > 0) {
                fill0(buf, bw, cx, cy, cx2, cy2, x + width, y + 1, 1, height - 1, color);
            }
        }
    }

    public void drawRoundRect(int x, int y, int width, int height, int arcWidth, int arcHeight) {
        if (width < 0 || height < 0) {
            return;
        }
        int aw = Math.min(Math.abs(arcWidth), width);
        int ah = Math.min(Math.abs(arcHeight), height);
        int rx = aw / 2;
        int ry = ah / 2;
        drawLine(x + rx, y, x + width - rx, y);
        drawLine(x + rx, y + height, x + width - rx, y + height);
        drawLine(x, y + ry, x, y + height - ry);
        drawLine(x + width, y + ry, x + width, y + height - ry);
        if (aw > 0 && ah > 0) {
            drawArc(x, y, aw, ah, 90, 90);
            drawArc(x + width - aw, y, aw, ah, 0, 90);
            drawArc(x, y + height - ah, aw, ah, 180, 90);
            drawArc(x + width - aw, y + height - ah, aw, ah, 270, 90);
        }
    }

    public void fillRoundRect(int x, int y, int width, int height, int arcWidth, int arcHeight) {
        rrect0(buf, bw, cx, cy, cx2, cy2, x + tx, y + ty, width, height, Math.abs(arcWidth), Math.abs(arcHeight), color);
    }

    public void fillArc(int x, int y, int width, int height, int startAngle, int arcAngle) {
        arc0(buf, bw, cx, cy, cx2, cy2, x + tx, y + ty, width, height, startAngle, arcAngle, color, true);
    }

    public void drawArc(int x, int y, int width, int height, int startAngle, int arcAngle) {
        arc0(buf, bw, cx, cy, cx2, cy2, x + tx, y + ty, width, height, startAngle, arcAngle, color, false);
    }

    public void fillTriangle(int x1, int y1, int x2, int y2, int x3, int y3) {
        tri0(buf, bw, cx, cy, cx2, cy2, x1 + tx, y1 + ty, x2 + tx, y2 + ty, x3 + tx, y3 + ty, color);
    }

    // ---- text ----

    public void drawString(String str, int x, int y, int anchor) {
        if (str == null) {
            throw new NullPointerException();
        }
        Font f = font;
        int w = f.stringWidth(str);
        x = textX(x, w, anchor);
        y = textY(y, f, anchor);
        text0(buf, bw, cx, cy, cx2, cy2, str, x + tx, y + ty, color, f.handle);
        if ((f.style & Font.STYLE_UNDERLINED) != 0) {
            int uy = y + f.baseline + 1;
            fill0(buf, bw, cx, cy, cx2, cy2, x + tx, uy + ty, w, 1, color);
        }
    }

    public void drawSubstring(String str, int offset, int len, int x, int y, int anchor) {
        if (offset < 0 || len < 0 || offset + len > str.length()) {
            throw new StringIndexOutOfBoundsException();
        }
        drawString(str.substring(offset, offset + len), x, y, anchor);
    }

    public void drawChar(char character, int x, int y, int anchor) {
        drawString(String.valueOf(character), x, y, anchor);
    }

    public void drawChars(char[] data, int offset, int length, int x, int y, int anchor) {
        drawString(new String(data, offset, length), x, y, anchor);
    }

    private static int textX(int x, int w, int anchor) {
        if ((anchor & HCENTER) != 0) {
            return x - w / 2;
        }
        if ((anchor & RIGHT) != 0) {
            return x - w;
        }
        return x;
    }

    private static int textY(int y, Font f, int anchor) {
        if ((anchor & BASELINE) != 0) {
            return y - f.baseline;
        }
        if ((anchor & BOTTOM) != 0) {
            return y - f.height;
        }
        if ((anchor & VCENTER) != 0) {
            return y - f.height / 2;
        }
        return y;
    }

    // ---- images ----

    public void drawImage(Image img, int x, int y, int anchor) {
        if (img == null) {
            throw new NullPointerException();
        }
        blit0(buf, bw, cx, cy, cx2, cy2, img.px, img.pal, img.w, img.h, 0, 0, img.w, img.h, 0, x + tx, y + ty,
                anchor << 1);
    }

    public void drawRegion(Image src, int xSrc, int ySrc, int width, int height, int transform, int xDest, int yDest,
            int anchor) {
        if (src == null) {
            throw new NullPointerException();
        }
        blit0(buf, bw, cx, cy, cx2, cy2, src.px, src.pal, src.w, src.h, xSrc, ySrc, width, height, transform,
                xDest + tx, yDest + ty, anchor << 1);
    }

    public void drawRGB(int[] rgbData, int offset, int scanlength, int x, int y, int width, int height,
            boolean processAlpha) {
        if (rgbData == null) {
            throw new NullPointerException();
        }
        if (width <= 0 || height <= 0) {
            return;
        }
        rgb0(buf, bw, cx, cy, cx2, cy2, rgbData, offset, scanlength, x + tx, y + ty, width, height, processAlpha);
    }

    public void copyArea(int xSrc, int ySrc, int width, int height, int xDest, int yDest, int anchor) {
        int[] tmp = new int[width * height];
        int sx = xSrc + tx;
        int sy = ySrc + ty;
        if (sx < 0 || sy < 0 || sx + width > bw || sy + height > bh) {
            throw new IllegalArgumentException();
        }
        for (int r = 0; r < height; r++) {
            System.arraycopy(buf, (sy + r) * bw + sx, tmp, r * width, width);
        }
        int x = imageX(xDest, width, anchor);
        int y = imageY(yDest, height, anchor);
        blit0(buf, bw, cx, cy, cx2, cy2, tmp, null, width, height, 0, 0, width, height, 0, x + tx, y + ty, 1);
    }

    public int getDisplayColor(int color) {
        return color & 0xFFFFFF;
    }

    static int imageX(int x, int w, int anchor) {
        if ((anchor & HCENTER) != 0) {
            return x - w / 2;
        }
        if ((anchor & RIGHT) != 0) {
            return x - w;
        }
        return x;
    }

    static int imageY(int y, int h, int anchor) {
        if ((anchor & VCENTER) != 0) {
            return y - h / 2;
        }
        if ((anchor & BOTTOM) != 0) {
            return y - h;
        }
        return y;
    }

    // ---- natives: (target, target width, clip x1, y1, x2, y2, ...) ----

    static native void fill0(int[] b, int bw, int cx, int cy, int cx2, int cy2, int x, int y, int w, int h, int color);

    static native void line0(int[] b, int bw, int cx, int cy, int cx2, int cy2, int x1, int y1, int x2, int y2,
            int color, int stroke);

    static native void tri0(int[] b, int bw, int cx, int cy, int cx2, int cy2, int x1, int y1, int x2, int y2,
            int x3, int y3, int color);

    static native void arc0(int[] b, int bw, int cx, int cy, int cx2, int cy2, int x, int y, int w, int h,
            int start, int arc, int color, boolean fill);

    static native void rrect0(int[] b, int bw, int cx, int cy, int cx2, int cy2, int x, int y, int w, int h,
            int aw, int ah, int color);

    /**
     * mode bit 0: 0 alpha blend, 1 copy pixels including alpha; mode >> 1: anchor of the destination.
     * Throws IllegalArgumentException for a bad transform or a region outside the source.
     */
    static native void blit0(int[] b, int bw, int cx, int cy, int cx2, int cy2, Object src, int[] pal, int sw, int sh,
            int sx, int sy, int w, int h, int transform, int dx, int dy, int mode);

    static native void rgb0(int[] b, int bw, int cx, int cy, int cx2, int cy2, int[] rgb, int off, int scan,
            int x, int y, int w, int h, boolean alpha);

    static native void text0(int[] b, int bw, int cx, int cy, int cx2, int cy2, String s, int x, int y,
            int color, int font);
}
