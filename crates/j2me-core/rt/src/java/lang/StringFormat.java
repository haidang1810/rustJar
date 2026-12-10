package java.lang;

/**
 * String.format for games built against Java SE (not a public class). Supports
 * %[flags][width][.precision] with the conversions s S d x X o c b f e % n.
 */
final class StringFormat {
    private StringFormat() {
    }

    static String format(String fmt, Object[] args) {
        StringBuffer out = new StringBuffer();
        int argi = 0;
        int n = fmt.length();
        for (int i = 0; i < n; i++) {
            char c = fmt.charAt(i);
            if (c != '%') {
                out.append(c);
                continue;
            }
            i++;
            if (i >= n) {
                throw new IllegalArgumentException("Format ends with %");
            }
            // explicit argument index: %2$s
            int start = i;
            int explicit = -1;
            while (i < n && fmt.charAt(i) >= '0' && fmt.charAt(i) <= '9') {
                i++;
            }
            if (i < n && fmt.charAt(i) == '$' && i > start) {
                explicit = Integer.parseInt(fmt.substring(start, i)) - 1;
                i++;
            } else {
                i = start;
            }
            boolean left = false, zero = false, plus = false, comma = false, space = false;
            for (; i < n; i++) {
                char f = fmt.charAt(i);
                if (f == '-') {
                    left = true;
                } else if (f == '0') {
                    zero = true;
                } else if (f == '+') {
                    plus = true;
                } else if (f == ',') {
                    comma = true;
                } else if (f == ' ') {
                    space = true;
                } else if (f != '#') {
                    break;
                }
            }
            int width = 0;
            while (i < n && fmt.charAt(i) >= '0' && fmt.charAt(i) <= '9') {
                width = width * 10 + (fmt.charAt(i++) - '0');
            }
            int prec = -1;
            if (i < n && fmt.charAt(i) == '.') {
                i++;
                prec = 0;
                while (i < n && fmt.charAt(i) >= '0' && fmt.charAt(i) <= '9') {
                    prec = prec * 10 + (fmt.charAt(i++) - '0');
                }
            }
            if (i >= n) {
                throw new IllegalArgumentException("Bad format: " + fmt);
            }
            char conv = fmt.charAt(i);
            if (conv == '%') {
                out.append('%');
                continue;
            }
            if (conv == 'n') {
                out.append('\n');
                continue;
            }
            int k = explicit >= 0 ? explicit : argi++;
            if (args == null || k >= args.length) {
                throw new IllegalArgumentException("Missing format argument for %" + conv);
            }
            Object a = args[k];
            String s;
            switch (conv) {
                case 'd':
                    s = sign(group(String.valueOf(toLong(a)), comma), plus, space);
                    break;
                case 'x':
                case 'X': {
                    long v = toLong(a);
                    s = a instanceof Long ? Long.toString(v, 16) : Integer.toHexString((int) v);
                    if (a instanceof Long && v < 0) {
                        s = toUnsigned(v, 4);
                    }
                    if (conv == 'X') {
                        s = s.toUpperCase();
                    }
                    break;
                }
                case 'o': {
                    long v = toLong(a);
                    s = a instanceof Long ? toUnsigned(v, 3) : Integer.toOctalString((int) v);
                    break;
                }
                case 'f':
                    s = sign(fixed(toDouble(a), prec < 0 ? 6 : prec, comma), plus, space);
                    break;
                case 'e':
                case 'E': {
                    s = sci(toDouble(a), prec < 0 ? 6 : prec);
                    if (conv == 'E') {
                        s = s.toUpperCase();
                    }
                    break;
                }
                case 'c':
                    s = a instanceof Character ? a.toString() : String.valueOf((char) toLong(a));
                    break;
                case 'b':
                case 'B':
                    s = a == null ? "false" : (a instanceof Boolean ? a.toString() : "true");
                    break;
                case 's':
                case 'S':
                    s = String.valueOf(a);
                    if (prec >= 0 && s.length() > prec) {
                        s = s.substring(0, prec);
                    }
                    if (conv == 'S') {
                        s = s.toUpperCase();
                    }
                    break;
                default:
                    throw new IllegalArgumentException("Unknown format conversion: " + conv);
            }
            pad(out, s, width, left, zero && !left && conv != 's' && conv != 'S');
        }
        return out.toString();
    }

    private static void pad(StringBuffer out, String s, int width, boolean left, boolean zero) {
        int fill = width - s.length();
        if (fill <= 0) {
            out.append(s);
            return;
        }
        if (left) {
            out.append(s);
            for (int i = 0; i < fill; i++) {
                out.append(' ');
            }
            return;
        }
        if (zero) {
            int signLen = s.length() > 0 && (s.charAt(0) == '-' || s.charAt(0) == '+') ? 1 : 0;
            out.append(s.substring(0, signLen));
            for (int i = 0; i < fill; i++) {
                out.append('0');
            }
            out.append(s.substring(signLen));
            return;
        }
        for (int i = 0; i < fill; i++) {
            out.append(' ');
        }
        out.append(s);
    }

    private static long toLong(Object a) {
        if (a instanceof Integer) {
            return ((Integer) a).intValue();
        }
        if (a instanceof Long) {
            return ((Long) a).longValue();
        }
        if (a instanceof Short) {
            return ((Short) a).shortValue();
        }
        if (a instanceof Byte) {
            return ((Byte) a).byteValue();
        }
        if (a instanceof Character) {
            return ((Character) a).charValue();
        }
        throw new IllegalArgumentException("not an integer: " + a);
    }

    private static double toDouble(Object a) {
        if (a instanceof Double) {
            return ((Double) a).doubleValue();
        }
        if (a instanceof Float) {
            return ((Float) a).floatValue();
        }
        return toLong(a);
    }

    private static String toUnsigned(long v, int shift) {
        char[] buf = new char[64];
        int p = 64;
        long mask = (1 << shift) - 1;
        do {
            buf[--p] = Character.forDigit((int) (v & mask), 16);
            v >>>= shift;
        } while (v != 0);
        return new String(buf, p, 64 - p);
    }

    private static String sign(String s, boolean plus, boolean space) {
        if (s.startsWith("-")) {
            return s;
        }
        return plus ? "+" + s : space ? " " + s : s;
    }

    private static String group(String digits, boolean comma) {
        if (!comma) {
            return digits;
        }
        boolean neg = digits.startsWith("-");
        String d = neg ? digits.substring(1) : digits;
        StringBuffer b = new StringBuffer();
        for (int i = 0; i < d.length(); i++) {
            if (i > 0 && (d.length() - i) % 3 == 0) {
                b.append(',');
            }
            b.append(d.charAt(i));
        }
        return neg ? "-" + b : b.toString();
    }

    /** `v` with `prec` decimals, rounded half up. */
    static String fixed(double v, int prec, boolean comma) {
        if (Double.isNaN(v)) {
            return "NaN";
        }
        if (Double.isInfinite(v)) {
            return v > 0 ? "Infinity" : "-Infinity";
        }
        boolean neg = v < 0 || (v == 0 && 1 / v < 0);
        double a = Math.abs(v);
        double scale = 1;
        for (int i = 0; i < prec; i++) {
            scale *= 10;
        }
        long whole = (long) a;
        long frac = (long) Math.floor((a - whole) * scale + 0.5);
        if (frac >= (long) scale) {
            whole++;
            frac -= (long) scale;
        }
        String w = group(String.valueOf(whole), comma);
        String s;
        if (prec == 0) {
            s = w;
        } else {
            String f = String.valueOf(frac);
            while (f.length() < prec) {
                f = "0" + f;
            }
            s = w + "." + f;
        }
        return neg && (whole != 0 || frac != 0) ? "-" + s : s;
    }

    private static String sci(double v, int prec) {
        if (v == 0) {
            return fixed(0, prec, false) + "e+00";
        }
        int exp = 0;
        double a = Math.abs(v);
        while (a >= 10) {
            a /= 10;
            exp++;
        }
        while (a < 1) {
            a *= 10;
            exp--;
        }
        String m = fixed(v < 0 ? -a : a, prec, false);
        String e = String.valueOf(Math.abs(exp));
        if (e.length() < 2) {
            e = "0" + e;
        }
        return m + "e" + (exp < 0 ? "-" : "+") + e;
    }
}
