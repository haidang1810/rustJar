package javax.microedition.lcdui;

public class Alert extends Screen {
    public static final int FOREVER = -2;
    public static final Command DISMISS_COMMAND = new Command("Done", Command.OK, 0);

    private String text;
    private Image image;
    private AlertType type;
    private int timeout = 2000;
    Displayable next;
    private Thread timer;

    public Alert(String title) {
        this(title, null, null, null);
    }

    public Alert(String title, String alertText, Image alertImage, AlertType alertType) {
        this.title = title;
        this.text = alertText;
        this.image = alertImage;
        this.type = alertType;
    }

    public int getDefaultTimeout() {
        return 2000;
    }

    public int getTimeout() {
        return timeout;
    }

    public void setTimeout(int time) {
        timeout = time;
    }

    public AlertType getType() {
        return type;
    }

    public void setType(AlertType type) {
        this.type = type;
    }

    public String getString() {
        return text;
    }

    public void setString(String str) {
        text = str;
        repaint0();
    }

    public Image getImage() {
        return image;
    }

    public void setImage(Image img) {
        image = img;
        repaint0();
    }

    public void setIndicator(Gauge indicator) {
    }

    void paint0(Graphics g) {
        int y = paintFrame(g) + 4;
        if (image != null) {
            g.drawImage(image, Display.W / 2, y, Graphics.HCENTER | Graphics.TOP);
            y += image.getHeight() + 4;
        }
        g.setColor(0);
        if (text != null) {
            drawWrapped(g, text, 4, y, Display.W - 8);
        }
    }

    Command softCommand(boolean left) {
        if (commands.size() == 0) {
            return left ? DISMISS_COMMAND : null;
        }
        return super.softCommand(left);
    }

    boolean softKey(boolean left) {
        if (commands.size() == 0) {
            dismiss();
            return true;
        }
        return super.softKey(left);
    }

    void showNotify0() {
        if (timeout != FOREVER && commands.size() == 0) {
            final Alert self = this;
            final int ms = timeout;
            timer = new Thread() {
                public void run() {
                    try {
                        Thread.sleep(ms);
                    } catch (InterruptedException e) {
                        return;
                    }
                    if (Display.current == self) {
                        Display.post0(EventLoop.TIMER, 0, 0);
                    }
                }
            };
            timer.start();
        }
    }

    void hideNotify0() {
        if (timer != null) {
            timer.interrupt();
            timer = null;
        }
    }

    void timer0() {
        dismiss();
    }

    void key0(int type, int code) {
        if (type == EventLoop.KEY_PRESSED && commands.size() == 0) {
            dismiss();
            return;
        }
        super.key0(type, code);
    }

    private void dismiss() {
        if (Display.current == this && Display.instance != null) {
            Displayable n = next != null ? next : Display.previous;
            if (n != null) {
                Display.instance.setCurrent(n);
            }
        }
    }
}
