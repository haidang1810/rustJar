import java.lang.ref.WeakReference;

/** Weak references: a referent held elsewhere survives GC, one held only weakly is cleared. */
public class WeakRefs {
    static class Tagged extends WeakReference {
        Object strong;
        String tag;
        Tagged(Object weak, Object strong, String tag) { super(weak); this.strong = strong; this.tag = tag; }
    }

    static Object keep;

    public static void main(String[] args) throws Exception {
        keep = new int[16];
        WeakReference held = new WeakReference(keep);
        WeakReference lost = new WeakReference(new byte[1024]);
        Tagged t = new Tagged(new Object(), new StringBuffer("strong"), "t");
        System.out.println("before: " + (held.get() != null) + " " + (lost.get() != null));

        boolean cleared = false;
        for (int i = 0; i < 50 && !cleared; i++) {
            byte[][] junk = new byte[64][];
            for (int j = 0; j < junk.length; j++) junk[j] = new byte[4096];
            System.gc();
            Thread.sleep(5);
            cleared = lost.get() == null && t.get() == null;
        }
        System.out.println("weak-only cleared: " + cleared);
        System.out.println("held survives: " + (held.get() == keep));
        System.out.println("subclass fields: " + t.strong + " " + t.tag);
        held.clear();
        System.out.println("after clear: " + held.get());
    }
}
