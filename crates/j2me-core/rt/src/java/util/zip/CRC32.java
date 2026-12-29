package java.util.zip;

/** IEEE CRC-32 for saved data. */
public class CRC32 {
    private static final int[] TABLE = new int[256];
    static {
        for (int i = 0; i < 256; i++) {
            int v = i;
            for (int j = 0; j < 8; j++) v = (v >>> 1) ^ ((v & 1) == 0 ? 0 : 0xedb88320);
            TABLE[i] = v;
        }
    }
    private int crc = -1;
    public void update(int b) { crc = (crc >>> 8) ^ TABLE[(crc ^ b) & 255]; }
    public void update(byte[] b) { update(b, 0, b.length); }
    public void update(byte[] b, int off, int len) {
        if (off < 0 || len < 0 || off > b.length - len) throw new IndexOutOfBoundsException();
        for (int i = 0; i < len; i++) update(b[off+i]);
    }
    public long getValue() { return (~crc) & 0xffffffffL; }
    public void reset() { crc = -1; }
}
