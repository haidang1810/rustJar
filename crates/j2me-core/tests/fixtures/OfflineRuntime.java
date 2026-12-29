import java.io.*;
import java.lang.reflect.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.zip.CRC32;

public class OfflineRuntime {
    public int counter;
    public String name;
    public static int apply(boolean enabled, int value) { return enabled ? value : 0; }

    public static void main(String[] args) throws Exception {
        Class c = OfflineRuntime.class;
        Method m = c.getMethod("apply", new Class[] { Boolean.TYPE, Integer.TYPE });
        System.out.println(m.invoke(null, new Object[] { Boolean.TRUE, Integer.valueOf(42) }));
        OfflineRuntime obj = new OfflineRuntime();
        c.getField("counter").setInt(obj, 17);
        c.getField("name").set(obj, "save");
        System.out.println(obj.name + obj.counter);
        try {
            c.getField("name").set(obj, Integer.valueOf(9));
        } catch (IllegalArgumentException expected) { System.out.println("type checked"); }

        List values = new Vector();
        values.add("z");
        values.add("a");
        values.add("h");
        Collections.sort(values);
        values.removeAll(Collections.singletonList("h"));
        System.out.println(((String[])values.toArray(new String[0]))[0] + values.size());
        System.out.println(new Thread().getState() == Thread.State.NEW);
        Map map = Collections.synchronizedMap(new WeakHashMap());
        map.put(obj, "profile");
        System.out.println(map.get(obj));
        IdentityHashMap ids = new IdentityHashMap();
        ids.put(new String("s"), "first");
        ids.put(new String("s"), "second");
        System.out.println(ids.size());
        ThreadLocal local = new ThreadLocal();
        local.set("thread");
        System.out.println(local.get());
        local.remove();
        System.out.println(local.get() == null);

        BlockingQueue queue = new LinkedBlockingDeque();
        queue.add("ok");
        System.out.println(queue.take());
        System.out.println(queue.poll(10, TimeUnit.MILLISECONDS) == null);
        CopyOnWriteArrayList list = new CopyOnWriteArrayList();
        list.add("before");
        Iterator iter = list.iterator();
        list.clear();
        System.out.println(iter.next());
        list.add("after");
        System.out.println(((String[])list.toArray(new String[0]))[0]);

        byte[] data = "123456789".getBytes("UTF-8");
        CRC32 crc = new CRC32();
        crc.update(data, 0, data.length);
        System.out.println(Long.toHexString(crc.getValue()));
        ByteArrayOutputStream sink = new ByteArrayOutputStream();
        BufferedOutputStream out = new BufferedOutputStream(sink);
        out.write(data);
        out.close();
        BufferedInputStream in = new BufferedInputStream(new ByteArrayInputStream(sink.toByteArray()), 2);
        in.mark(8);
        in.read(); in.read(); in.read();
        in.reset();
        System.out.println(in.read());
        System.out.println(new StringReader("abc").read());
        System.out.println("offline".contains("line"));
        System.out.println(java.text.NumberFormat.getInstance(new Locale("vi")).format(1234567L));
    }
}
