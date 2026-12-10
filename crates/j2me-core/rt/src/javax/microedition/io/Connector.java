package javax.microedition.io;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/** Supports socket:// and http:// (through the host's TCP sockets). https:// is not available. */
public class Connector {
    public static final int READ = 1;
    public static final int WRITE = 2;
    public static final int READ_WRITE = 3;

    private Connector() {
    }

    public static Connection open(String name) throws IOException {
        return open(name, READ_WRITE, false);
    }

    public static Connection open(String name, int mode) throws IOException {
        return open(name, mode, false);
    }

    public static Connection open(String name, int mode, boolean timeouts) throws IOException {
        if (name == null) {
            throw new IllegalArgumentException("null URL");
        }
        int colon = name.indexOf(':');
        if (colon < 0) {
            throw new IllegalArgumentException(name);
        }
        String scheme = name.substring(0, colon).toLowerCase();
        if (scheme.equals("socket")) {
            // socket://host:port
            String rest = name.substring(colon + 1);
            if (!rest.startsWith("//")) {
                throw new IllegalArgumentException(name);
            }
            rest = rest.substring(2);
            int semi = rest.indexOf(';');
            if (semi >= 0) {
                rest = rest.substring(0, semi);
            }
            int c = rest.lastIndexOf(':');
            if (c <= 0) {
                throw new IllegalArgumentException(name);
            }
            int port;
            try {
                port = Integer.parseInt(rest.substring(c + 1));
            } catch (NumberFormatException e) {
                throw new IllegalArgumentException(name);
            }
            return new SocketImpl(rest.substring(0, c), port);
        }
        if (scheme.equals("http")) {
            return new HttpImpl("http" + name.substring(colon));
        }
        throw new ConnectionNotFoundException("unsupported: " + name);
    }

    public static DataInputStream openDataInputStream(String name) throws IOException {
        return ((InputConnection) open(name, READ)).openDataInputStream();
    }

    public static DataOutputStream openDataOutputStream(String name) throws IOException {
        return ((OutputConnection) open(name, WRITE)).openDataOutputStream();
    }

    public static InputStream openInputStream(String name) throws IOException {
        return ((InputConnection) open(name, READ)).openInputStream();
    }

    public static OutputStream openOutputStream(String name) throws IOException {
        return ((OutputConnection) open(name, WRITE)).openOutputStream();
    }
}
