package javax.microedition.lcdui;

public class ImageItem extends Item {
    private Image image;
    private String altText;
    private final int appearance;

    public ImageItem(String label, Image img, int layout, String altText) {
        this(label, img, layout, altText, PLAIN);
    }

    public ImageItem(String label, Image img, int layout, String altText, int appearanceMode) {
        super(label);
        this.image = img;
        this.layout = layout;
        this.altText = altText;
        this.appearance = appearanceMode;
    }

    public Image getImage() {
        return image;
    }

    public void setImage(Image img) {
        image = img;
        repaint();
    }

    public String getAltText() {
        return altText;
    }

    public void setAltText(String text) {
        altText = text;
    }

    public int getAppearanceMode() {
        return appearance;
    }

    int contentHeight(int w) {
        return image == null ? 0 : image.getHeight();
    }

    void paintContent(Graphics g, int x, int y, int w, boolean focused) {
        if (image == null) {
            return;
        }
        int align = layout & 3;
        if (align == LAYOUT_CENTER) {
            g.drawImage(image, x + w / 2, y, Graphics.HCENTER | Graphics.TOP);
        } else if (align == LAYOUT_RIGHT) {
            g.drawImage(image, x + w, y, Graphics.RIGHT | Graphics.TOP);
        } else {
            g.drawImage(image, x, y, Graphics.LEFT | Graphics.TOP);
        }
    }
}
