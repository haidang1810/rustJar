package java.util;

/** CLDC 1.1 Calendar: Gregorian only, fixed-offset time zones. */
public abstract class Calendar {
    public static final int ERA = 0, YEAR = 1, MONTH = 2, WEEK_OF_YEAR = 3, WEEK_OF_MONTH = 4, DATE = 5,
            DAY_OF_MONTH = 5, DAY_OF_YEAR = 6, DAY_OF_WEEK = 7, DAY_OF_WEEK_IN_MONTH = 8, AM_PM = 9, HOUR = 10,
            HOUR_OF_DAY = 11, MINUTE = 12, SECOND = 13, MILLISECOND = 14, ZONE_OFFSET = 15, DST_OFFSET = 16;
    public static final int SUNDAY = 1, MONDAY = 2, TUESDAY = 3, WEDNESDAY = 4, THURSDAY = 5, FRIDAY = 6,
            SATURDAY = 7;
    public static final int JANUARY = 0, FEBRUARY = 1, MARCH = 2, APRIL = 3, MAY = 4, JUNE = 5, JULY = 6,
            AUGUST = 7, SEPTEMBER = 8, OCTOBER = 9, NOVEMBER = 10, DECEMBER = 11;
    public static final int AM = 0, PM = 1;

    protected int[] fields = new int[17];
    protected boolean[] isSet = new boolean[17];
    protected long time;
    private TimeZone zone;

    protected Calendar() {
        zone = TimeZone.getDefault();
        setTimeInMillis(System.currentTimeMillis());
    }

    public static synchronized Calendar getInstance() { return new GregorianCal(); }
    public static synchronized Calendar getInstance(TimeZone zone) {
        Calendar c = new GregorianCal();
        c.setTimeZone(zone);
        return c;
    }

    public final Date getTime() { return new Date(getTimeInMillis()); }
    public final void setTime(Date date) { setTimeInMillis(date.getTime()); }
    protected long getTimeInMillis() { return time; }
    protected void setTimeInMillis(long millis) {
        time = millis;
        computeFields();
    }
    public final int get(int field) { return fields[field]; }
    public final void set(int field, int value) {
        fields[field] = value;
        isSet[field] = true;
        computeTime();
        computeFields();
    }
    public void setTimeZone(TimeZone value) {
        zone = value;
        computeFields();
    }
    public TimeZone getTimeZone() { return zone; }
    public boolean equals(Object obj) {
        return obj instanceof Calendar && ((Calendar) obj).time == time;
    }
    public boolean before(Object when) { return when instanceof Calendar && time < ((Calendar) when).time; }
    public boolean after(Object when) { return when instanceof Calendar && time > ((Calendar) when).time; }

    protected abstract void computeFields();
    protected abstract void computeTime();

    public String toString() {
        StringBuffer sb = new StringBuffer();
        sb.append(fields[YEAR]).append('-');
        pad(sb, fields[MONTH] + 1);
        sb.append('-');
        pad(sb, fields[DATE]);
        sb.append(' ');
        pad(sb, fields[HOUR_OF_DAY]);
        sb.append(':');
        pad(sb, fields[MINUTE]);
        sb.append(':');
        pad(sb, fields[SECOND]);
        return sb.toString();
    }
    private static void pad(StringBuffer sb, int v) {
        if (v < 10) sb.append('0');
        sb.append(v);
    }
}

final class GregorianCal extends Calendar {
    private static long floorDiv(long a, long b) {
        long q = a / b;
        if ((a % b != 0) && ((a < 0) != (b < 0))) q--;
        return q;
    }

    protected void computeFields() {
        long local = time + getTimeZone().getRawOffset();
        long days = floorDiv(local, 86400000L);
        int msOfDay = (int) (local - days * 86400000L);
        // civil_from_days (Howard Hinnant)
        long z = days + 719468;
        long era = floorDiv(z, 146097);
        long doe = z - era * 146097;
        long yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        long y = yoe + era * 400;
        long doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        long mp = (5 * doy + 2) / 153;
        long d = doy - (153 * mp + 2) / 5 + 1;
        long m = mp < 10 ? mp + 3 : mp - 9;
        if (m <= 2) y++;
        fields[ERA] = 1;
        fields[YEAR] = (int) y;
        fields[MONTH] = (int) m - 1;
        fields[DATE] = (int) d;
        fields[DAY_OF_WEEK] = (int) (floorDiv(days + 4, 7) * -7 + days + 4) + 1;
        fields[HOUR_OF_DAY] = msOfDay / 3600000;
        fields[AM_PM] = fields[HOUR_OF_DAY] < 12 ? AM : PM;
        fields[HOUR] = fields[HOUR_OF_DAY] % 12;
        fields[MINUTE] = (msOfDay / 60000) % 60;
        fields[SECOND] = (msOfDay / 1000) % 60;
        fields[MILLISECOND] = msOfDay % 1000;
        fields[ZONE_OFFSET] = getTimeZone().getRawOffset();
        fields[DST_OFFSET] = 0;
        int startOfYear = (int) (daysFromCivil(y, 1, 1));
        fields[DAY_OF_YEAR] = (int) (days - startOfYear) + 1;
    }

    private static long daysFromCivil(long y, long m, long d) {
        y -= m <= 2 ? 1 : 0;
        long era = floorDiv(y, 400);
        long yoe = y - era * 400;
        long doy = (153 * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1;
        long doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        return era * 146097 + doe - 719468;
    }

    protected void computeTime() {
        int hour = isSet[HOUR] && !isSet[HOUR_OF_DAY] ? fields[HOUR] + (fields[AM_PM] == PM ? 12 : 0) : fields[HOUR_OF_DAY];
        isSet[HOUR] = false;
        isSet[HOUR_OF_DAY] = false;
        long y = fields[YEAR];
        long mon = fields[MONTH];
        y += floorDiv(mon, 12);
        mon = mon - floorDiv(mon, 12) * 12;
        long days = daysFromCivil(y, mon + 1, 1) + fields[DATE] - 1;
        long local = days * 86400000L + hour * 3600000L + fields[MINUTE] * 60000L + fields[SECOND] * 1000L
                + fields[MILLISECOND];
        time = local - getTimeZone().getRawOffset();
    }
}
