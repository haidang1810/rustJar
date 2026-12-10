package javax.microedition.lcdui;

public abstract class Screen extends Displayable {
    Screen() {
    }

    /** Clear the screen and draw the title and soft-key bars; returns the y where content starts. */
    int paintFrame(Graphics g) {
        int w = Display.W;
        g.setColor(0xFFFFFF);
        g.fillRect(0, 0, w, Display.H);
        Font f = Font.getDefaultFont();
        g.setFont(f);
        int th = f.getHeight() + 4;
        g.setColor(0x2050A0);
        g.fillRect(0, 0, w, th);
        if (title != null) {
            g.setColor(0xFFFFFF);
            g.drawString(title, 4, 2, Graphics.LEFT | Graphics.TOP);
        }
        paintSoftBar(g);
        return th;
    }

    /** Draw `s` wrapped to `width`; returns the y below the last line. */
    static int drawWrapped(Graphics g, String s, int x, int y, int width) {
        Font f = g.getFont();
        int n = s.length();
        int start = 0;
        while (start < n) {
            int end = start;
            int lastSpace = -1;
            while (end < n && s.charAt(end) != '\n') {
                if (end > start && f.substringWidth(s, start, end - start + 1) > width) {
                    break;
                }
                if (s.charAt(end) == ' ') {
                    lastSpace = end;
                }
                end++;
            }
            if (end < n && s.charAt(end) != '\n' && lastSpace > start) {
                end = lastSpace + 1;
            }
            g.drawSubstring(s, start, end - start, x, y, Graphics.LEFT | Graphics.TOP);
            y += f.getHeight();
            start = end < n && s.charAt(end) == '\n' ? end + 1 : end;
        }
        return y;
    }
}
