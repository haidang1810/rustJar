package java.text;

import java.util.Locale;

public class NumberFormat {
    private char separator;
    private NumberFormat(Locale locale) {
        separator = locale.getLanguage().equals("vi") ? '.' : ',';
    }
    public static NumberFormat getInstance(Locale locale) { return new NumberFormat(locale); }
    public String format(long n) {
        String s = Long.toString(n);
        StringBuffer b = new StringBuffer();
        for (int i = 0; i < s.length(); i++) {
            if (i > (n < 0 ? 1 : 0) && (s.length() - i) % 3 == 0) b.append(separator);
            b.append(s.charAt(i));
        }
        return b.toString();
    }
}
