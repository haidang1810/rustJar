package java.io;

/** Java SE API (not CLDC). Always fails: there is no file system. */
public class FileReader extends Reader {
    public FileReader(String name) throws FileNotFoundException {
        throw new FileNotFoundException(name);
    }

    public FileReader(File file) throws FileNotFoundException {
        throw new FileNotFoundException(file.getPath());
    }

    public int read(char[] cbuf, int off, int len) throws IOException {
        return -1;
    }

    public void close() throws IOException {
    }
}
