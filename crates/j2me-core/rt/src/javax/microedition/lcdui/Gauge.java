package javax.microedition.lcdui;

public class Gauge extends Item {
    public static final int INDEFINITE = -1;
    public static final int CONTINUOUS_IDLE = 0;
    public static final int INCREMENTAL_IDLE = 1;
    public static final int CONTINUOUS_RUNNING = 2;
    public static final int INCREMENTAL_UPDATING = 3;

    private int max, value;
    private final boolean interactive;

    public Gauge(String label, boolean interactive, int maxValue, int initialValue) {
        super(label);
        this.interactive = interactive;
        max = maxValue;
        value = initialValue;
    }

    public void setValue(int v) {
        value = v;
        repaint();
    }

    boolean focusable() {
        return interactive;
    }

    int contentHeight(int w) {
        return 10;
    }

    void paintContent(Graphics g, int x, int y, int w, boolean focused) {
        g.setColor(focused ? 0x2050A0 : 0x909090);
        g.drawRect(x, y, w - 1, 9);
        if (max > 0 && value > 0) {
            g.setColor(0x3070D0);
            g.fillRect(x + 2, y + 2, (w - 4) * Math.min(value, max) / max, 6);
        }
    }

    boolean key(int code) {
        if (interactive && (code == Canvas.KEY_LEFT || code == Canvas.KEY_RIGHT)) {
            value = Math.max(0, Math.min(max, value + (code == Canvas.KEY_LEFT ? -1 : 1)));
            notifyStateChanged();
            return true;
        }
        return super.key(code);
    }

    public int getValue() {
        return value;
    }

    public void setMaxValue(int m) {
        max = m;
    }

    public int getMaxValue() {
        return max;
    }

    public boolean isInteractive() {
        return interactive;
    }
}
