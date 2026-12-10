package javax.microedition.io;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * A TCP connection provided by the host. Blocking calls park the thread in the VM
 * (waitConnect0 / waitData0) until the host reports progress; other threads keep running.
 * Writes are buffered by the host and sent after every VM time slice.
 */
final class SocketImpl implements SocketConnection {
    // Must match natives/midp.rs.
    static final int CONNECTING = 0;
    static final int OPEN = 1;
    static final int CLOSED = 2;

    private final String host;
    private final int port;
    private int h;
    private boolean closed;
    private InputStream in;
    private OutputStream out;

    SocketImpl(String host, int port) throws IOException {
        this.host = host;
        this.port = port;
        h = open0(host, port);
        if (h < 0) {
            throw new ConnectionNotFoundException("cannot connect to " + host + ":" + port);
        }
        while (true) {
            int st = status0(h);
            if (st == OPEN) {
                break;
            }
            if (st != CONNECTING) {
                close0(h);
                throw new IOException("cannot connect to " + host + ":" + port);
            }
            waitConnect0(h);
        }
    }

    public InputStream openInputStream() throws IOException {
        if (in == null) {
            in = new In();
        }
        return in;
    }

    public DataInputStream openDataInputStream() throws IOException {
        return new DataInputStream(openInputStream());
    }

    public OutputStream openOutputStream() throws IOException {
        if (out == null) {
            out = new Out();
        }
        return out;
    }

    public DataOutputStream openDataOutputStream() throws IOException {
        return new DataOutputStream(openOutputStream());
    }

    public void close() throws IOException {
        if (!closed) {
            closed = true;
            close0(h);
        }
    }

    public void setSocketOption(byte option, int value) throws IOException {
    }

    public int getSocketOption(byte option) throws IOException {
        return 0;
    }

    public String getLocalAddress() throws IOException {
        return "127.0.0.1";
    }

    public int getLocalPort() throws IOException {
        return 0;
    }

    public String getAddress() throws IOException {
        return host;
    }

    public int getPort() throws IOException {
        return port;
    }

    private void check() throws IOException {
        if (closed) {
            throw new IOException("connection closed");
        }
    }

    private final class In extends InputStream {
        private final byte[] one = new byte[1];

        public int read() throws IOException {
            int n = read(one, 0, 1);
            return n <= 0 ? -1 : one[0] & 0xFF;
        }

        public int read(byte[] b, int off, int len) throws IOException {
            if (b == null) {
                throw new NullPointerException();
            }
            if (off < 0 || len < 0 || off + len > b.length) {
                throw new IndexOutOfBoundsException();
            }
            if (len == 0) {
                return 0;
            }
            while (true) {
                check();
                int n = read0(h, b, off, len);
                if (n > 0) {
                    return n;
                }
                if (n == -1) {
                    return -1;
                }
                if (n < -1) {
                    throw new IOException("connection reset");
                }
                waitData0(h);
            }
        }

        public int available() throws IOException {
            check();
            return available0(h);
        }

        public void close() throws IOException {
            SocketImpl.this.close();
        }
    }

    private final class Out extends OutputStream {
        public void write(int b) throws IOException {
            check();
            if (!write1(h, b)) {
                throw new IOException("connection closed");
            }
        }

        public void write(byte[] b, int off, int len) throws IOException {
            if (off < 0 || len < 0 || off + len > b.length) {
                throw new IndexOutOfBoundsException();
            }
            check();
            if (!write0(h, b, off, len)) {
                throw new IOException("connection closed");
            }
        }

        public void flush() throws IOException {
            check();
        }

        public void close() throws IOException {
            SocketImpl.this.close();
        }
    }

    static native int open0(String host, int port);

    static native int status0(int h);

    static native void waitConnect0(int h);

    static native void waitData0(int h);

    /** Bytes copied, 0 if none yet, -1 at end of stream, -2 on error. */
    static native int read0(int h, byte[] b, int off, int len);

    static native int available0(int h);

    static native boolean write0(int h, byte[] b, int off, int len);

    static native boolean write1(int h, int b);

    static native void close0(int h);
}
