// Allocates far more garbage than any sane heap limit while keeping a small live set.
import java.util.Vector;

public class GcStress {
    public static void main(String[] args) {
        Vector keep = new Vector();
        long sum = 0;
        for (int i = 0; i < 20000; i++) {
            byte[] junk = new byte[4096];
            junk[i % 4096] = (byte) i;
            sum += junk[i % 4096];
            String s = "item" + i;
            if (i % 1000 == 0) keep.addElement(s);
            int[][] grid = new int[4][16];
            grid[1][2] = i;
            sum += grid[1][2];
        }
        System.out.println("kept=" + keep.size() + " first=" + keep.elementAt(0) + " last=" + keep.lastElement());
        System.out.println("sum=" + sum);
    }
}
