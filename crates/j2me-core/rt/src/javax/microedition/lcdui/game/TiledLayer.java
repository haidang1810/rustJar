package javax.microedition.lcdui.game;

import javax.microedition.lcdui.Graphics;
import javax.microedition.lcdui.Image;

public class TiledLayer extends Layer {
    private final int cols, rows;
    /** Cell contents, row by row: 0 empty, > 0 static tile, < 0 animated tile. */
    private final int[] cells;
    Image image;
    int tileW, tileH;
    private int tilesPerRow, tileCount;
    /** Static tile shown by each animated tile (index -1 is element 0). */
    private int[] anim = new int[4];
    private int animCount;

    public TiledLayer(int columns, int rows, Image image, int tileWidth, int tileHeight) {
        super(columns < 1 || tileWidth < 1 ? -1 : columns * tileWidth, rows < 1 || tileHeight < 1 ? -1 : rows * tileHeight);
        if (image == null) {
            throw new NullPointerException();
        }
        this.cols = columns;
        this.rows = rows;
        cells = new int[columns * rows];
        setTiles(image, tileWidth, tileHeight);
    }

    private void setTiles(Image img, int tw, int th) {
        if (tw < 1 || th < 1 || img.getWidth() % tw != 0 || img.getHeight() % th != 0) {
            throw new IllegalArgumentException();
        }
        image = img;
        tileW = tw;
        tileH = th;
        tilesPerRow = img.getWidth() / tw;
        tileCount = tilesPerRow * (img.getHeight() / th);
    }

    public int createAnimatedTile(int staticTileIndex) {
        if (staticTileIndex < 0 || staticTileIndex > tileCount) {
            throw new IndexOutOfBoundsException();
        }
        if (animCount == anim.length) {
            int[] n = new int[anim.length * 2];
            System.arraycopy(anim, 0, n, 0, animCount);
            anim = n;
        }
        anim[animCount++] = staticTileIndex;
        return -animCount;
    }

    public void setAnimatedTile(int animatedTileIndex, int staticTileIndex) {
        if (staticTileIndex < 0 || staticTileIndex > tileCount) {
            throw new IndexOutOfBoundsException();
        }
        int i = -animatedTileIndex - 1;
        if (i < 0 || i >= animCount) {
            throw new IndexOutOfBoundsException();
        }
        anim[i] = staticTileIndex;
    }

    public int getAnimatedTile(int animatedTileIndex) {
        int i = -animatedTileIndex - 1;
        if (i < 0 || i >= animCount) {
            throw new IndexOutOfBoundsException();
        }
        return anim[i];
    }

    public void setCell(int col, int row, int tileIndex) {
        if (col < 0 || col >= cols || row < 0 || row >= rows) {
            throw new IndexOutOfBoundsException();
        }
        checkTile(tileIndex);
        cells[row * cols + col] = tileIndex;
    }

    public int getCell(int col, int row) {
        if (col < 0 || col >= cols || row < 0 || row >= rows) {
            throw new IndexOutOfBoundsException();
        }
        return cells[row * cols + col];
    }

    public void fillCells(int col, int row, int numCols, int numRows, int tileIndex) {
        if (numCols < 0 || numRows < 0) {
            throw new IllegalArgumentException();
        }
        if (col < 0 || row < 0 || col + numCols > cols || row + numRows > rows) {
            throw new IndexOutOfBoundsException();
        }
        checkTile(tileIndex);
        for (int r = row; r < row + numRows; r++) {
            for (int c = col; c < col + numCols; c++) {
                cells[r * cols + c] = tileIndex;
            }
        }
    }

    private void checkTile(int t) {
        if (t > tileCount || (t < 0 && -t > animCount)) {
            throw new IndexOutOfBoundsException();
        }
    }

    public final int getCellWidth() {
        return tileW;
    }

    public final int getCellHeight() {
        return tileH;
    }

    public final int getColumns() {
        return cols;
    }

    public final int getRows() {
        return rows;
    }

    public void setStaticTileSet(Image image, int tileWidth, int tileHeight) {
        if (image == null) {
            throw new NullPointerException();
        }
        int old = tileCount;
        setTiles(image, tileWidth, tileHeight);
        setSize(cols * tileWidth, rows * tileHeight);
        if (tileCount < old) {
            for (int i = 0; i < cells.length; i++) {
                cells[i] = 0;
            }
            animCount = 0;
        }
    }

    /** Static tile index shown by a cell (0 for empty). */
    int tileAt(int col, int row) {
        int t = cells[row * cols + col];
        return t < 0 ? anim[-t - 1] : t;
    }

    public final void paint(Graphics g) {
        if (g == null) {
            throw new NullPointerException();
        }
        if (!visible) {
            return;
        }
        // Only the cells inside the clip.
        int cx = g.getClipX() - x, cy = g.getClipY() - y;
        int c0 = Math.max(0, cx / tileW), r0 = Math.max(0, cy / tileH);
        int c1 = Math.min(cols - 1, (cx + g.getClipWidth() - 1) / tileW);
        int r1 = Math.min(rows - 1, (cy + g.getClipHeight() - 1) / tileH);
        if (cx + g.getClipWidth() <= 0 || cy + g.getClipHeight() <= 0) {
            return;
        }
        for (int r = r0; r <= r1; r++) {
            for (int c = c0; c <= c1; c++) {
                int t = tileAt(c, r);
                if (t > 0) {
                    t--;
                    g.drawRegion(image, (t % tilesPerRow) * tileW, (t / tilesPerRow) * tileH, tileW, tileH, Sprite.TRANS_NONE,
                            x + c * tileW, y + r * tileH, Graphics.TOP | Graphics.LEFT);
                }
            }
        }
    }

    /** Source position of static tile `t` (1-based) in the tile image. */
    int tileSrcX(int t) {
        return ((t - 1) % tilesPerRow) * tileW;
    }

    int tileSrcY(int t) {
        return ((t - 1) / tilesPerRow) * tileH;
    }
}
