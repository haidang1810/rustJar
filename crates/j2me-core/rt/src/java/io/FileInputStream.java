package java.io;

/** Keep the MIDlet filesystem sandboxed. Persistent data belongs in RMS. */
public class FileInputStream extends InputStream {
    public FileInputStream(String path) throws FileNotFoundException { this(new File(path)); }
    public FileInputStream(File file) throws FileNotFoundException { throw new FileNotFoundException(file.getPath()); }
    public int read() throws IOException { throw new IOException("No filesystem"); }
}
