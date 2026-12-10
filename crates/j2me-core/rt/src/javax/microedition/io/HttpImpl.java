package javax.microedition.io;

import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.Vector;

/**
 * http:// connections, spoken over the host's TCP sockets (SocketImpl). The request is sent when
 * the MIDlet first asks for the response (status, headers or the input stream); a body written
 * to the output stream before that is sent with it. HTTP/1.1 with "Connection: close", so the
 * response ends with the connection; chunked bodies are decoded.
 */
final class HttpImpl implements HttpConnection {
    private static final int SETUP = 0, CONNECTED = 1, CLOSED = 2;

    private final String url, host, file, query, ref;
    private final int port;
    private int state = SETUP;
    private String method = GET;
    /** Request headers as name, value pairs, in the order set. */
    private final Vector reqKeys = new Vector(), reqValues = new Vector();
    private ByteArrayOutputStream body;
    private SocketImpl socket;
    private InputStream raw;
    private int code = -1;
    private String message;
    private final Vector keys = new Vector(), values = new Vector();
    private InputStream in;
    private boolean inOpened, outOpened;

    HttpImpl(String url) throws IOException {
        this.url = url;
        // http://host[:port][/path][?query][#ref]
        String rest = url.substring(7);
        int hash = rest.indexOf('#');
        ref = hash >= 0 ? rest.substring(hash + 1) : null;
        if (hash >= 0) {
            rest = rest.substring(0, hash);
        }
        int q = rest.indexOf('?');
        String hostPath = q >= 0 ? rest.substring(0, q) : rest;
        query = q >= 0 ? rest.substring(q + 1) : null;
        int slash = hostPath.indexOf('/');
        String hp = slash >= 0 ? hostPath.substring(0, slash) : hostPath;
        file = slash >= 0 ? hostPath.substring(slash) : "/";
        int colon = hp.lastIndexOf(':');
        if (colon >= 0) {
            host = hp.substring(0, colon);
            try {
                port = Integer.parseInt(hp.substring(colon + 1));
            } catch (NumberFormatException e) {
                throw new IllegalArgumentException("bad port in " + url);
            }
        } else {
            host = hp;
            port = 80;
        }
        if (host.length() == 0) {
            throw new IllegalArgumentException("no host in " + url);
        }
    }

    // ---- request ----

    public String getURL() {
        return url;
    }

    public String getProtocol() {
        return "http";
    }

    public String getHost() {
        return host;
    }

    public String getFile() {
        return file;
    }

    public String getRef() {
        return ref;
    }

    public String getQuery() {
        return query;
    }

    public int getPort() {
        return port;
    }

    public String getRequestMethod() {
        return method;
    }

    public void setRequestMethod(String m) throws IOException {
        checkSetup();
        if (!m.equals(GET) && !m.equals(POST) && !m.equals(HEAD)) {
            throw new IOException("unsupported method " + m);
        }
        method = m;
    }

    public String getRequestProperty(String key) {
        int i = indexOf(reqKeys, key);
        return i < 0 ? null : (String) reqValues.elementAt(i);
    }

    public void setRequestProperty(String key, String value) throws IOException {
        checkSetup();
        int i = indexOf(reqKeys, key);
        if (i >= 0) {
            reqValues.setElementAt(value, i);
        } else {
            reqKeys.addElement(key);
            reqValues.addElement(value);
        }
    }

    private void checkSetup() throws IOException {
        if (state != SETUP) {
            throw new IOException(state == CLOSED ? "connection closed" : "request already sent");
        }
    }

    public OutputStream openOutputStream() throws IOException {
        checkSetup();
        if (outOpened) {
            throw new IOException("output stream already open");
        }
        outOpened = true;
        body = new ByteArrayOutputStream();
        return new OutputStream() {
            public void write(int b) throws IOException {
                checkSetup();
                body.write(b);
            }

            public void write(byte[] b, int off, int len) throws IOException {
                checkSetup();
                body.write(b, off, len);
            }

            public void flush() throws IOException {
                // Sending is deferred to the first response query, as on most phones.
            }

            public void close() {
            }
        };
    }

    public DataOutputStream openDataOutputStream() throws IOException {
        return new DataOutputStream(openOutputStream());
    }

    // ---- sending and the response ----

    private void connect() throws IOException {
        if (state == CLOSED) {
            throw new IOException("connection closed");
        }
        if (state == CONNECTED) {
            return;
        }
        state = CONNECTED;
        socket = new SocketImpl(host, port);
        StringBuffer r = new StringBuffer();
        r.append(method).append(' ').append(file);
        if (query != null) {
            r.append('?').append(query);
        }
        r.append(" HTTP/1.1\r\nHost: ").append(host);
        if (port != 80) {
            r.append(':').append(port);
        }
        r.append("\r\n");
        boolean hasLength = false;
        for (int i = 0; i < reqKeys.size(); i++) {
            String k = (String) reqKeys.elementAt(i);
            if (k.equalsIgnoreCase("Host") || k.equalsIgnoreCase("Connection")) {
                continue;
            }
            hasLength |= k.equalsIgnoreCase("Content-Length");
            r.append(k).append(": ").append((String) reqValues.elementAt(i)).append("\r\n");
        }
        byte[] payload = body == null ? null : body.toByteArray();
        if (!hasLength && (payload != null || method.equals(POST))) {
            r.append("Content-Length: ").append(payload == null ? 0 : payload.length).append("\r\n");
        }
        r.append("Connection: close\r\n\r\n");
        OutputStream out = socket.openOutputStream();
        out.write(latin1(r.toString()));
        if (payload != null) {
            out.write(payload);
        }
        out.flush();
        body = null;
        raw = socket.openInputStream();
        readHead();
    }

    private static byte[] latin1(String s) {
        byte[] b = new byte[s.length()];
        for (int i = 0; i < b.length; i++) {
            b[i] = (byte) s.charAt(i);
        }
        return b;
    }

    private String readLine() throws IOException {
        StringBuffer sb = new StringBuffer();
        int c;
        while ((c = raw.read()) >= 0 && c != '\n') {
            if (c != '\r') {
                sb.append((char) c);
            }
        }
        if (c < 0 && sb.length() == 0) {
            return null;
        }
        return sb.toString();
    }

    private void readHead() throws IOException {
        String status;
        do {
            status = readLine();
            if (status == null) {
                throw new IOException("no response from " + host);
            }
            // Skip "100 Continue" interim responses.
            if (status.startsWith("HTTP/") && status.indexOf(" 100") > 0) {
                while (true) {
                    String l = readLine();
                    if (l == null || l.length() == 0) {
                        break;
                    }
                }
                status = "";
            }
        } while (status.length() == 0);
        int sp = status.indexOf(' ');
        if (!status.startsWith("HTTP/") || sp < 0) {
            throw new IOException("bad status line: " + status);
        }
        int sp2 = status.indexOf(' ', sp + 1);
        try {
            code = Integer.parseInt(status.substring(sp + 1, sp2 < 0 ? status.length() : sp2).trim());
        } catch (NumberFormatException e) {
            throw new IOException("bad status line: " + status);
        }
        message = sp2 < 0 ? "" : status.substring(sp2 + 1);
        while (true) {
            String l = readLine();
            if (l == null || l.length() == 0) {
                break;
            }
            int c = l.indexOf(':');
            if (c > 0) {
                keys.addElement(l.substring(0, c).trim());
                values.addElement(l.substring(c + 1).trim());
            }
        }
        if (method.equals(HEAD) || code == 204 || code == 304 || (code >= 100 && code < 200)) {
            in = new Limited(raw, 0);
            return;
        }
        String te = getHeaderField("Transfer-Encoding");
        if (te != null && te.toLowerCase().indexOf("chunked") >= 0) {
            in = new Chunked(raw);
            return;
        }
        long len = getHeaderFieldInt("Content-Length", -1);
        in = len >= 0 ? (InputStream) new Limited(raw, len) : raw;
    }

    public int getResponseCode() throws IOException {
        connect();
        return code;
    }

    public String getResponseMessage() throws IOException {
        connect();
        return message;
    }

    private static int indexOf(Vector v, String key) {
        if (key == null) {
            return -1;
        }
        for (int i = 0; i < v.size(); i++) {
            if (key.equalsIgnoreCase((String) v.elementAt(i))) {
                return i;
            }
        }
        return -1;
    }

    public String getHeaderField(String name) throws IOException {
        connect();
        int i = indexOf(keys, name);
        return i < 0 ? null : (String) values.elementAt(i);
    }

    public String getHeaderField(int n) throws IOException {
        connect();
        return n >= 0 && n < values.size() ? (String) values.elementAt(n) : null;
    }

    public String getHeaderFieldKey(int n) throws IOException {
        connect();
        return n >= 0 && n < keys.size() ? (String) keys.elementAt(n) : null;
    }

    public int getHeaderFieldInt(String name, int def) throws IOException {
        String v = getHeaderField(name);
        if (v == null) {
            return def;
        }
        try {
            return Integer.parseInt(v.trim());
        } catch (NumberFormatException e) {
            return def;
        }
    }

    public long getHeaderFieldDate(String name, long def) throws IOException {
        String v = getHeaderField(name);
        long t = v == null ? -1 : parseDate(v);
        return t < 0 ? def : t;
    }

    public long getExpiration() throws IOException {
        return getHeaderFieldDate("Expires", 0);
    }

    public long getDate() throws IOException {
        return getHeaderFieldDate("Date", 0);
    }

    public long getLastModified() throws IOException {
        return getHeaderFieldDate("Last-Modified", 0);
    }

    public String getType() {
        try {
            return getHeaderField("Content-Type");
        } catch (IOException e) {
            return null;
        }
    }

    public String getEncoding() {
        try {
            return getHeaderField("Content-Encoding");
        } catch (IOException e) {
            return null;
        }
    }

    public long getLength() {
        try {
            return getHeaderFieldInt("Content-Length", -1);
        } catch (IOException e) {
            return -1;
        }
    }

    public InputStream openInputStream() throws IOException {
        if (inOpened) {
            throw new IOException("input stream already open");
        }
        connect();
        inOpened = true;
        return in;
    }

    public DataInputStream openDataInputStream() throws IOException {
        return new DataInputStream(openInputStream());
    }

    public void close() throws IOException {
        if (state != CLOSED) {
            state = CLOSED;
            if (socket != null) {
                socket.close();
            }
        }
    }

    /** "Sun, 06 Nov 1994 08:49:37 GMT" (RFC 1123); -1 if not in that form. */
    static long parseDate(String s) {
        try {
            int comma = s.indexOf(',');
            String r = (comma >= 0 ? s.substring(comma + 1) : s).trim();
            // dd Mon yyyy hh:mm:ss
            int day = Integer.parseInt(r.substring(0, 2).trim());
            String mon = r.substring(3, 6);
            int month = "JanFebMarAprMayJunJulAugSepOctNovDec".indexOf(mon) / 3 + 1;
            int year = Integer.parseInt(r.substring(7, 11));
            int hh = Integer.parseInt(r.substring(12, 14));
            int mm = Integer.parseInt(r.substring(15, 17));
            int ss = Integer.parseInt(r.substring(18, 20));
            if (month < 1) {
                return -1;
            }
            // Days since 1970-01-01 (civil calendar).
            int y = month <= 2 ? year - 1 : year;
            int era = (y >= 0 ? y : y - 399) / 400;
            int yoe = y - era * 400;
            int doy = (153 * (month + (month > 2 ? -3 : 9)) + 2) / 5 + day - 1;
            int doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
            long days = (long) era * 146097 + doe - 719468;
            return ((days * 24 + hh) * 60 + mm) * 60000L + ss * 1000L;
        } catch (RuntimeException e) {
            return -1;
        }
    }

    /** A body of known length. */
    private static final class Limited extends InputStream {
        private final InputStream in;
        private long left;

        Limited(InputStream in, long len) {
            this.in = in;
            left = len;
        }

        public int read() throws IOException {
            if (left <= 0) {
                return -1;
            }
            int c = in.read();
            if (c >= 0) {
                left--;
            }
            return c;
        }

        public int read(byte[] b, int off, int len) throws IOException {
            if (left <= 0) {
                return -1;
            }
            int n = in.read(b, off, (int) Math.min(len, left));
            if (n > 0) {
                left -= n;
            }
            return n;
        }

        public int available() throws IOException {
            return (int) Math.min(in.available(), left);
        }

        public void close() throws IOException {
            in.close();
        }
    }

    /** Transfer-Encoding: chunked. */
    private static final class Chunked extends InputStream {
        private final InputStream in;
        private int left;
        private boolean done;

        Chunked(InputStream in) {
            this.in = in;
        }

        private boolean next() throws IOException {
            if (done) {
                return false;
            }
            if (left > 0) {
                return true;
            }
            StringBuffer sb = new StringBuffer();
            int c;
            while ((c = in.read()) >= 0 && c != '\n') {
                if (c != '\r') {
                    sb.append((char) c);
                }
            }
            String line = sb.toString().trim();
            if (line.length() == 0 && c >= 0) {
                // The CRLF after the previous chunk.
                return next();
            }
            int semi = line.indexOf(';');
            if (semi >= 0) {
                line = line.substring(0, semi);
            }
            try {
                left = Integer.parseInt(line.trim(), 16);
            } catch (NumberFormatException e) {
                throw new IOException("bad chunk size: " + line);
            }
            if (left == 0) {
                done = true;
                return false;
            }
            return true;
        }

        public int read() throws IOException {
            if (!next()) {
                return -1;
            }
            int c = in.read();
            if (c >= 0) {
                left--;
            }
            return c;
        }

        public int read(byte[] b, int off, int len) throws IOException {
            if (len == 0) {
                return 0;
            }
            if (!next()) {
                return -1;
            }
            int n = in.read(b, off, Math.min(len, left));
            if (n > 0) {
                left -= n;
            }
            return n;
        }

        public int available() throws IOException {
            return done ? 0 : Math.min(in.available(), left);
        }

        public void close() throws IOException {
            in.close();
        }
    }
}
