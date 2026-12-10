package javax.microedition.lcdui.game;

import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;

/**
 * Follows the MIDP reference implementation for transforms: the reference pixel keeps its
 * screen position when the transform changes, and the collision rectangle turns with the frame.
 */
public class Sprite extends Layer {
    public static final int TRANS_NONE = 0;
    public static final int TRANS_ROT90 = 5;
    public static final int TRANS_ROT180 = 3;
    public static final int TRANS_ROT270 = 6;
    public static final int TRANS_MIRROR = 2;
    public static final int TRANS_MIRROR_ROT90 = 7;
    public static final int TRANS_MIRROR_ROT180 = 1;
    public static final int TRANS_MIRROR_ROT270 = 4;

    private Image image;
    private int frameW, frameH;
    private int frameCount;
    private int[] frameX, frameY;
    private int[] sequence;
    private boolean customSequence;
    private int seqIndex;
    /** Reference pixel, in untransformed frame coordinates. */
    private int refX, refY;
    /** Collision rectangle, untransformed and transformed (relative to the sprite's x, y). */
    private int colX, colY, colW, colH;
    private int tColX, tColY, tColW, tColH;
    private int transform;
    /** Scratch pixel for pixel-level collision tests. */
    private final int[] probe = new int[1];

    public Sprite(Image image) {
        super(image.getWidth(), image.getHeight());
        initFrames(image, image.getWidth(), image.getHeight(), false);
        resetCollision();
        applyTransform(TRANS_NONE);
    }

    public Sprite(Image image, int frameWidth, int frameHeight) {
        super(frameWidth, frameHeight);
        if (image == null) {
            throw new NullPointerException();
        }
        checkFrameSize(image, frameWidth, frameHeight);
        initFrames(image, frameWidth, frameHeight, false);
        resetCollision();
        applyTransform(TRANS_NONE);
    }

    public Sprite(Sprite s) {
        super(s.width, s.height);
        image = s.image;
        frameW = s.frameW;
        frameH = s.frameH;
        frameCount = s.frameCount;
        frameX = s.frameX;
        frameY = s.frameY;
        sequence = new int[s.sequence.length];
        System.arraycopy(s.sequence, 0, sequence, 0, sequence.length);
        customSequence = s.customSequence;
        seqIndex = s.seqIndex;
        refX = s.refX;
        refY = s.refY;
        colX = s.colX;
        colY = s.colY;
        colW = s.colW;
        colH = s.colH;
        x = s.x;
        y = s.y;
        visible = s.visible;
        transform = s.transform;
        transformBounds(transform);
    }

    private static void checkFrameSize(Image img, int fw, int fh) {
        if (fw < 1 || fh < 1 || img.getWidth() % fw != 0 || img.getHeight() % fh != 0) {
            throw new IllegalArgumentException();
        }
    }

    private void initFrames(Image img, int fw, int fh, boolean keepFrame) {
        int iw = img.getWidth(), ih = img.getHeight();
        int across = iw / fw, down = ih / fh;
        image = img;
        frameW = fw;
        frameH = fh;
        frameCount = across * down;
        frameX = new int[frameCount];
        frameY = new int[frameCount];
        if (!keepFrame) {
            seqIndex = 0;
        }
        if (!customSequence) {
            sequence = new int[frameCount];
        }
        int f = 0;
        for (int yy = 0; yy + fh <= ih; yy += fh) {
            for (int xx = 0; xx + fw <= iw; xx += fw) {
                frameX[f] = xx;
                frameY[f] = yy;
                if (!customSequence) {
                    sequence[f] = f;
                }
                f++;
            }
        }
    }

    private void resetCollision() {
        colX = 0;
        colY = 0;
        colW = frameW;
        colH = frameH;
    }

    public void defineReferencePixel(int x, int y) {
        refX = x;
        refY = y;
    }

    public void setRefPixelPosition(int x, int y) {
        this.x = x - tx(refX, refY, transform);
        this.y = y - ty(refX, refY, transform);
    }

    public int getRefPixelX() {
        return x + tx(refX, refY, transform);
    }

    public int getRefPixelY() {
        return y + ty(refX, refY, transform);
    }

    public void setFrame(int sequenceIndex) {
        if (sequenceIndex < 0 || sequenceIndex >= sequence.length) {
            throw new IndexOutOfBoundsException();
        }
        seqIndex = sequenceIndex;
    }

    public final int getFrame() {
        return seqIndex;
    }

    public int getRawFrameCount() {
        return frameCount;
    }

    public int getFrameSequenceLength() {
        return sequence.length;
    }

    public void nextFrame() {
        seqIndex = (seqIndex + 1) % sequence.length;
    }

    public void prevFrame() {
        seqIndex = seqIndex == 0 ? sequence.length - 1 : seqIndex - 1;
    }

    public final void paint(Graphics g) {
        if (g == null) {
            throw new NullPointerException();
        }
        if (visible) {
            int f = sequence[seqIndex];
            g.drawRegion(image, frameX[f], frameY[f], frameW, frameH, transform, x, y, Graphics.TOP | Graphics.LEFT);
        }
    }

    public void setFrameSequence(int[] seq) {
        if (seq == null) {
            seqIndex = 0;
            customSequence = false;
            sequence = new int[frameCount];
            for (int i = 0; i < frameCount; i++) {
                sequence[i] = i;
            }
            return;
        }
        if (seq.length < 1) {
            throw new IllegalArgumentException();
        }
        for (int i = 0; i < seq.length; i++) {
            if (seq[i] < 0 || seq[i] >= frameCount) {
                throw new ArrayIndexOutOfBoundsException();
            }
        }
        customSequence = true;
        sequence = new int[seq.length];
        System.arraycopy(seq, 0, sequence, 0, seq.length);
        seqIndex = 0;
    }

    public void setImage(Image img, int frameWidth, int frameHeight) {
        if (img == null) {
            throw new NullPointerException();
        }
        checkFrameSize(img, frameWidth, frameHeight);
        int n = (img.getWidth() / frameWidth) * (img.getHeight() / frameHeight);
        boolean keepFrame = true;
        if (n < frameCount) {
            keepFrame = false;
            customSequence = false;
        }
        if (frameW != frameWidth || frameH != frameHeight) {
            // Keep the reference pixel where it is on the screen.
            int oldX = x + tx(refX, refY, transform);
            int oldY = y + ty(refX, refY, transform);
            setSize(frameWidth, frameHeight);
            initFrames(img, frameWidth, frameHeight, keepFrame);
            resetCollision();
            x = oldX - tx(refX, refY, transform);
            y = oldY - ty(refX, refY, transform);
            transformBounds(transform);
        } else {
            initFrames(img, frameWidth, frameHeight, keepFrame);
        }
    }

    public void defineCollisionRectangle(int x, int y, int width, int height) {
        if (width < 0 || height < 0) {
            throw new IllegalArgumentException();
        }
        colX = x;
        colY = y;
        colW = width;
        colH = height;
        transformBounds(transform);
    }

    public void setTransform(int t) {
        if (t < 0 || t > 7) {
            throw new IllegalArgumentException();
        }
        applyTransform(t);
    }

    private void applyTransform(int t) {
        x = x + tx(refX, refY, transform) - tx(refX, refY, t);
        y = y + ty(refX, refY, transform) - ty(refX, refY, t);
        transformBounds(t);
        transform = t;
    }

    /** Where untransformed frame point (px, py) lands under transform t. */
    private int tx(int px, int py, int t) {
        switch (t) {
            case TRANS_MIRROR:
            case TRANS_ROT180:
                return frameW - px - 1;
            case TRANS_ROT90:
            case TRANS_MIRROR_ROT90:
                return frameH - py - 1;
            case TRANS_ROT270:
            case TRANS_MIRROR_ROT270:
                return py;
            default: // TRANS_NONE, TRANS_MIRROR_ROT180
                return px;
        }
    }

    private int ty(int px, int py, int t) {
        switch (t) {
            case TRANS_MIRROR_ROT180:
            case TRANS_ROT180:
                return frameH - py - 1;
            case TRANS_ROT90:
            case TRANS_MIRROR_ROT270:
                return px;
            case TRANS_ROT270:
            case TRANS_MIRROR_ROT90:
                return frameW - px - 1;
            default: // TRANS_NONE, TRANS_MIRROR
                return py;
        }
    }

    private void transformBounds(int t) {
        boolean swap = t == TRANS_ROT90 || t == TRANS_ROT270 || t == TRANS_MIRROR_ROT90 || t == TRANS_MIRROR_ROT270;
        switch (t) {
            case TRANS_MIRROR:
                tColX = frameW - (colX + colW);
                tColY = colY;
                break;
            case TRANS_MIRROR_ROT180:
                tColX = colX;
                tColY = frameH - (colY + colH);
                break;
            case TRANS_ROT90:
                tColX = frameH - (colH + colY);
                tColY = colX;
                break;
            case TRANS_ROT180:
                tColX = frameW - (colW + colX);
                tColY = frameH - (colH + colY);
                break;
            case TRANS_ROT270:
                tColX = colY;
                tColY = frameW - (colW + colX);
                break;
            case TRANS_MIRROR_ROT90:
                tColX = frameH - (colH + colY);
                tColY = frameW - (colW + colX);
                break;
            case TRANS_MIRROR_ROT270:
                tColX = colY;
                tColY = colX;
                break;
            default:
                tColX = colX;
                tColY = colY;
                break;
        }
        tColW = swap ? colH : colW;
        tColH = swap ? colW : colH;
        width = swap ? frameH : frameW;
        height = swap ? frameW : frameH;
    }

    // ---- collisions ----

    public final boolean collidesWith(Sprite s, boolean pixelLevel) {
        if (!visible || !s.visible) {
            return false;
        }
        int ax = x + tColX, ay = y + tColY, ax2 = ax + tColW, ay2 = ay + tColH;
        int bx = s.x + s.tColX, by = s.y + s.tColY, bx2 = bx + s.tColW, by2 = by + s.tColH;
        int l = Math.max(ax, bx), t = Math.max(ay, by), r = Math.min(ax2, bx2), b = Math.min(ay2, by2);
        if (l >= r || t >= b) {
            return false;
        }
        if (!pixelLevel) {
            return true;
        }
        for (int py = t; py < b; py++) {
            for (int px = l; px < r; px++) {
                if (opaqueAt(px, py) && s.opaqueAt(px, py)) {
                    return true;
                }
            }
        }
        return false;
    }

    public final boolean collidesWith(TiledLayer tl, boolean pixelLevel) {
        if (!visible || !tl.visible) {
            return false;
        }
        int ax = x + tColX, ay = y + tColY, ax2 = ax + tColW, ay2 = ay + tColH;
        int l = Math.max(ax, tl.x), t = Math.max(ay, tl.y);
        int r = Math.min(ax2, tl.x + tl.width), b = Math.min(ay2, tl.y + tl.height);
        if (l >= r || t >= b) {
            return false;
        }
        int tw = tl.tileW, th = tl.tileH;
        int c0 = (l - tl.x) / tw, c1 = (r - 1 - tl.x) / tw;
        int r0 = (t - tl.y) / th, r1 = (b - 1 - tl.y) / th;
        int[] px = probe;
        for (int row = r0; row <= r1; row++) {
            for (int col = c0; col <= c1; col++) {
                int tile = tl.tileAt(col, row);
                if (tile == 0) {
                    continue;
                }
                if (!pixelLevel) {
                    return true;
                }
                int cx = tl.x + col * tw, cy = tl.y + row * th;
                int sx = tl.tileSrcX(tile), sy = tl.tileSrcY(tile);
                int yy0 = Math.max(t, cy), yy1 = Math.min(b, cy + th);
                int xx0 = Math.max(l, cx), xx1 = Math.min(r, cx + tw);
                for (int py = yy0; py < yy1; py++) {
                    for (int pxx = xx0; pxx < xx1; pxx++) {
                        tl.image.getRGB(px, 0, 1, sx + pxx - cx, sy + py - cy, 1, 1);
                        if ((px[0] >>> 24) != 0 && opaqueAt(pxx, py)) {
                            return true;
                        }
                    }
                }
            }
        }
        return false;
    }

    public final boolean collidesWith(Image img, int ix, int iy, boolean pixelLevel) {
        if (img == null) {
            throw new NullPointerException();
        }
        if (!visible) {
            return false;
        }
        int ax = x + tColX, ay = y + tColY, ax2 = ax + tColW, ay2 = ay + tColH;
        int l = Math.max(ax, ix), t = Math.max(ay, iy);
        int r = Math.min(ax2, ix + img.getWidth()), b = Math.min(ay2, iy + img.getHeight());
        if (l >= r || t >= b) {
            return false;
        }
        if (!pixelLevel) {
            return true;
        }
        int[] px = new int[1];
        for (int py = t; py < b; py++) {
            for (int pxx = l; pxx < r; pxx++) {
                img.getRGB(px, 0, 1, pxx - ix, py - iy, 1, 1);
                if ((px[0] >>> 24) != 0 && opaqueAt(pxx, py)) {
                    return true;
                }
            }
        }
        return false;
    }

    /** Whether the current frame is opaque at screen point (px, py), which must be inside the
     * transformed collision rectangle. */
    private boolean opaqueAt(int px, int py) {
        int dx = px - x, dy = py - y;
        if (dx < 0 || dy < 0 || dx >= width || dy >= height) {
            return false;
        }
        int sx, sy;
        switch (transform) {
            case TRANS_MIRROR:
                sx = frameW - 1 - dx;
                sy = dy;
                break;
            case TRANS_MIRROR_ROT180:
                sx = dx;
                sy = frameH - 1 - dy;
                break;
            case TRANS_ROT180:
                sx = frameW - 1 - dx;
                sy = frameH - 1 - dy;
                break;
            case TRANS_ROT90:
                sx = dy;
                sy = frameH - 1 - dx;
                break;
            case TRANS_ROT270:
                sx = frameW - 1 - dy;
                sy = dx;
                break;
            case TRANS_MIRROR_ROT90:
                sx = frameW - 1 - dy;
                sy = frameH - 1 - dx;
                break;
            case TRANS_MIRROR_ROT270:
                sx = dy;
                sy = dx;
                break;
            default:
                sx = dx;
                sy = dy;
                break;
        }
        int f = sequence[seqIndex];
        image.getRGB(probe, 0, 1, frameX[f] + sx, frameY[f] + sy, 1, 1);
        return (probe[0] >>> 24) != 0;
    }
}
