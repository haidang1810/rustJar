package java.text;

import java.util.Calendar;
import java.util.Date;
import java.util.Locale;

/** Numeric date fields, English abbreviations and the runtime's fixed-offset time zone. */
public class SimpleDateFormat {
    private static final String[] MONTHS = {"Jan","Feb","Mar","Apr","May","Jun","Jul","Aug","Sep","Oct","Nov","Dec"};
    private static final String[] DAYS = {"Sun","Mon","Tue","Wed","Thu","Fri","Sat"};
    private final String pattern;
    public SimpleDateFormat(String pattern) { this(pattern, Locale.ENGLISH); }
    public SimpleDateFormat(String pattern, Locale locale) { this.pattern = pattern; }

    private static int field(char ch) {
        switch (ch) {
            case 'y': return Calendar.YEAR;
            case 'M': return Calendar.MONTH;
            case 'd': return Calendar.DATE;
            case 'H': case 'h': return Calendar.HOUR_OF_DAY;
            case 'm': return Calendar.MINUTE;
            case 's': return Calendar.SECOND;
            case 'S': return Calendar.MILLISECOND;
            default: return -1;
        }
    }
    public String format(Date date) {
        Calendar c = Calendar.getInstance();
        c.setTime(date);
        StringBuffer b = new StringBuffer();
        for (int i = 0; i < pattern.length();) {
            char ch = pattern.charAt(i++);
            int n = 1;
            while (i < pattern.length() && pattern.charAt(i) == ch) { i++; n++; }
            int f = field(ch);
            if (ch == 'E') b.append(DAYS[c.get(Calendar.DAY_OF_WEEK)-1]);
            else if (ch == 'M' && n >= 3) b.append(MONTHS[c.get(Calendar.MONTH)]);
            else if (ch == 'a') b.append(c.get(Calendar.HOUR_OF_DAY) < 12 ? "AM" : "PM");
            else if (ch == 'z') b.append(c.getTimeZone().getID());
            else if (f < 0) { while (n-- > 0) b.append(ch); }
            else {
                int v = c.get(f);
                if (ch == 'M') v++;
                if (ch == 'y' && n == 2) v %= 100;
                if (ch == 'h') v = (v + 11) % 12 + 1;
                String s = Integer.toString(v);
                for (int j = s.length(); j < n; j++) b.append('0');
                b.append(s);
            }
        }
        return b.toString();
    }

    public Date parse(String s) throws ParseException {
        Calendar c = Calendar.getInstance();
        c.setTime(new Date(0));
        int p = 0;
        try {
            for (int i = 0; i < pattern.length();) {
                char ch = pattern.charAt(i++);
                int n = 1;
                while (i < pattern.length() && pattern.charAt(i) == ch) { i++; n++; }
                int f = field(ch);
                if (ch == 'E' || ch == 'z') {
                    while (p < s.length() && s.charAt(p) != ' ') p++;
                } else if (ch == 'M' && n >= 3) {
                    int m = 0;
                    while (m < 12 && !s.startsWith(MONTHS[m], p)) m++;
                    if (m == 12) throw new ParseException(s, p);
                    c.set(f, m);
                    p += 3;
                } else if (ch == 'a') {
                    if (s.startsWith("PM", p)) c.set(Calendar.HOUR_OF_DAY, c.get(Calendar.HOUR_OF_DAY) + 12);
                    else if (!s.startsWith("AM", p)) throw new ParseException(s, p);
                    p += 2;
                } else if (f >= 0) {
                    int v = Integer.parseInt(s.substring(p, p+n));
                    c.set(f, ch == 'M' ? v-1 : ch == 'h' ? v%12 : v);
                    p += n;
                } else if (s.charAt(p++) != ch) throw new ParseException(s, p-1);
            }
        } catch (RuntimeException ex) { throw new ParseException(s, p); }
        return c.getTime();
    }
}
