package java.io;

/** Java SE API (not CLDC). MIDlets have no file system here: no file exists. */
public class File {
    public static final String separator = "/";
    public static final char separatorChar = '/';
    private final String path;

    public File(String pathname) {
        if (pathname == null) {
            throw new NullPointerException();
        }
        path = pathname;
    }

    public File(String parent, String child) {
        this(parent == null ? child : parent + "/" + child);
    }

    public File(File parent, String child) {
        this(parent == null ? child : parent.getPath() + "/" + child);
    }

    public String getPath() {
        return path;
    }

    public String getAbsolutePath() {
        return path;
    }

    public String getName() {
        int i = path.lastIndexOf('/');
        return i < 0 ? path : path.substring(i + 1);
    }

    public File getParentFile() {
        int i = path.lastIndexOf('/');
        if (i < 0 || path.length() == 1) return null;
        return new File(path.substring(0, Math.max(1, i)));
    }

    public boolean createNewFile() throws IOException { throw new IOException("No filesystem"); }
    public boolean renameTo(File dest) { return false; }

    public boolean exists() {
        return false;
    }

    public boolean isFile() {
        return false;
    }

    public boolean isDirectory() {
        return false;
    }

    public boolean canRead() {
        return false;
    }

    public long length() {
        return 0;
    }

    public boolean delete() {
        return false;
    }

    public boolean mkdirs() {
        return false;
    }

    public String toString() {
        return path;
    }
}
