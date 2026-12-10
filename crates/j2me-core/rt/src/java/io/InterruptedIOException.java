package java.io;

public class InterruptedIOException extends IOException {
    public int bytesTransferred;

    public InterruptedIOException() { super(); }
    public InterruptedIOException(String s) { super(s); }
}
