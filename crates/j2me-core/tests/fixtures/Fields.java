// Instance fields of every type, mixed with inherited fields, long/double in odd positions,
// references kept alive only through fields while garbage is churned, and clone().
class FBase {
    byte b = -3;
    long l1 = 0x123456789ABCDEFL;
    Object ref1;
    char c = 'Z';
    double d1 = -2.75;
}

class FMid extends FBase {
    short s = -1234;
    float f = 1.5f;
    FMid next;
    long l2 = Long.MIN_VALUE;
    boolean z = true;
}

class FLeaf extends FMid implements Cloneable {
    int i = 42;
    double d2 = Double.MAX_VALUE;
    String name;
    int[] arr;

    public Object copy() throws CloneNotSupportedException {
        return clone();
    }
}

public class Fields {
    static String show(FLeaf x) {
        return x.b + " " + x.l1 + " " + (x.ref1 == null ? "null" : x.ref1.toString()) + " " + x.c + " " + x.d1
            + " | " + x.s + " " + x.f + " " + (x.next == null ? "null" : ((FLeaf) x.next).name) + " " + x.l2 + " " + x.z
            + " | " + x.i + " " + x.d2 + " " + x.name + " " + (x.arr == null ? -1 : x.arr.length);
    }

    public static void main(String[] args) throws Exception {
        FLeaf a = new FLeaf();
        System.out.println(show(a));

        a.b = 127;
        a.l1 = -1L;
        a.ref1 = "hello";
        a.c = 'Q';
        a.d1 = 1e-300;
        a.s = 32767;
        a.f = -0.0f;
        a.l2 = 0x7FFFFFFF00000001L;
        a.z = false;
        a.i = Integer.MIN_VALUE;
        a.d2 = Double.NaN;
        a.name = "leaf-a";
        a.arr = new int[7];
        System.out.println(show(a));

        // Long increments that carry across the word boundary.
        a.l1 = 0xFFFFFFFFL;
        a.l1++;
        a.l2 += 0xFFFFFFFFL;
        System.out.println(a.l1 + " " + a.l2);

        // A linked list reachable only through fields, while lots of garbage is allocated.
        FLeaf head = null;
        for (int n = 0; n < 2000; n++) {
            FLeaf x = new FLeaf();
            x.name = "n" + n;
            x.l1 = n * 1000000007L;
            x.d1 = n / 3.0;
            x.arr = new int[n % 5];
            x.next = head;
            x.ref1 = new StringBuffer("sb").append(n);
            head = x;
            byte[] junk = new byte[200];
            junk[0] = (byte) n;
        }
        long sum = 0;
        double dsum = 0;
        int count = 0;
        StringBuffer last = new StringBuffer();
        for (FMid p = head; p != null; p = p.next) {
            FLeaf q = (FLeaf) p;
            sum += q.l1 + q.arr.length;
            dsum += q.d1;
            count++;
            if (count <= 3) {
                last.append(q.name).append('/').append(q.ref1).append(' ');
            }
        }
        System.out.println(count + " " + sum + " " + dsum + " " + last);

        // clone copies every word, including both halves of longs and doubles.
        FLeaf b = (FLeaf) a.copy();
        a.l1 = 5;
        a.name = "changed";
        System.out.println(show(b));
        System.out.println(show(a));
    }
}
