package java.io;

/** Keep the MIDlet filesystem sandboxed. Persistent data belongs in RMS. */
public class FileOutputStream extends OutputStream {
    public FileOutputStream(String path) throws FileNotFoundException { this(new File(path)); }
    public FileOutputStream(File file) throws FileNotFoundException { throw new FileNotFoundException(file.getPath()); }
    public void write(int b) throws IOException { throw new IOException("No filesystem"); }
}
