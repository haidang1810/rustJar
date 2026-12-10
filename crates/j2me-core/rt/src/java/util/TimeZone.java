package java.util;

public class TimeZone {
    private static TimeZone defaultZone;
    private final String id;
    private final int rawOffset;

    TimeZone(String id, int rawOffset) {
        this.id = id;
        this.rawOffset = rawOffset;
    }

    public static synchronized TimeZone getDefault() {
        if (defaultZone == null) {
            int off = 7 * 3600000;
            String s = System.getProperty("j2me.timezone.offset");
            if (s != null) {
                try { off = Integer.parseInt(s); } catch (NumberFormatException e) { }
            }
            defaultZone = new TimeZone(offsetId(off), off);
        }
        return defaultZone;
    }

    private static String offsetId(int off) {
        if (off == 0) return "GMT";
        int m = Math.abs(off) / 60000;
        StringBuffer sb = new StringBuffer("GMT");
        sb.append(off < 0 ? '-' : '+');
        int h = m / 60, mm = m % 60;
        if (h < 10) sb.append('0');
        sb.append(h).append(':');
        if (mm < 10) sb.append('0');
        sb.append(mm);
        return sb.toString();
    }

    public static TimeZone getTimeZone(String id) {
        if (id == null) throw new NullPointerException();
        if (id.equals("GMT") || id.equals("UTC")) return new TimeZone(id, 0);
        if (id.startsWith("GMT") && id.length() > 4) {
            try {
                int sign = id.charAt(3) == '-' ? -1 : 1;
                String rest = id.substring(4);
                int colon = rest.indexOf(':');
                int h = Integer.parseInt(colon >= 0 ? rest.substring(0, colon) : rest);
                int m = colon >= 0 ? Integer.parseInt(rest.substring(colon + 1)) : 0;
                return new TimeZone(id, sign * (h * 3600000 + m * 60000));
            } catch (RuntimeException e) { }
        }
        TimeZone d = getDefault();
        if (id.equals(d.id)) return d;
        return new TimeZone("GMT", 0);
    }

    public static String[] getAvailableIDs() {
        return new String[] { "GMT", getDefault().getID() };
    }

    public int getOffset(int era, int year, int month, int day, int dayOfWeek, int millis) { return rawOffset; }
    public int getRawOffset() { return rawOffset; }
    public boolean useDaylightTime() { return false; }
    public String getID() { return id; }
}
