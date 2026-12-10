package javax.microedition.lcdui;

public class Spacer extends Item {
    private int minW, minH;

    public Spacer(int minWidth, int minHeight) {
        super(null);
        setMinimumSize(minWidth, minHeight);
    }

    public void setMinimumSize(int minWidth, int minHeight) {
        if (minWidth < 0 || minHeight < 0) {
            throw new IllegalArgumentException();
        }
        minW = minWidth;
        minH = minHeight;
        repaint();
    }

    public void setLabel(String label) {
        throw new IllegalStateException();
    }

    public void addCommand(Command cmd) {
        throw new IllegalStateException();
    }

    public void setDefaultCommand(Command cmd) {
        throw new IllegalStateException();
    }

    int contentHeight(int w) {
        return minH;
    }
}
