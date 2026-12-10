// java.util, java.io and the wrapper classes. Expected output comes from a real JVM.
import java.io.*;
import java.util.*;

public class Library {
    public static void main(String[] args) throws Exception {
        // Vector / Stack / Enumeration
        Vector v = new Vector(2);
        for (int i = 0; i < 6; i++) v.addElement("e" + i);
        v.insertElementAt("first", 0);
        v.removeElementAt(3);
        v.removeElement("e4");
        v.setElementAt("X", 1);
        System.out.println(v + " size=" + v.size() + " idx=" + v.indexOf("e5") + " has=" + v.contains("e9"));
        StringBuffer sb = new StringBuffer();
        for (Enumeration e = v.elements(); e.hasMoreElements();) sb.append(e.nextElement()).append(';');
        System.out.println(sb);
        try {
            v.elementAt(99);
        } catch (ArrayIndexOutOfBoundsException e) {
            System.out.println("AIOOBE");
        }
        Stack st = new Stack();
        st.push("a");
        st.push("b");
        System.out.println("" + st.peek() + st.pop() + st.pop() + st.empty());
        try {
            st.pop();
        } catch (EmptyStackException e) {
            System.out.println("empty");
        }

        // Hashtable with String and Integer keys
        Hashtable h = new Hashtable();
        for (int i = 0; i < 50; i++) h.put("k" + i, new Integer(i * i));
        h.put(new Integer(7), "seven");
        System.out.println(h.size() + " " + h.get("k7") + " " + h.get(new Integer(7)) + " " + h.containsKey("k49")
                + " " + h.get("nope"));
        h.remove("k7");
        int total = 0;
        for (Enumeration e = h.keys(); e.hasMoreElements();) {
            Object k = e.nextElement();
            if (k instanceof String) total += ((Integer) h.get(k)).intValue();
        }
        System.out.println("total=" + total + " size=" + h.size());
        Hashtable small = new Hashtable();
        small.put("x", "1");
        System.out.println(small);

        // Random with a seed matches the JDK sequence
        Random r = new Random(42);
        System.out.println(r.nextInt() + " " + r.nextInt(100) + " " + r.nextInt(1024) + " " + r.nextLong());
        System.out.println(r.nextFloat() + " " + r.nextDouble());

        // Calendar in GMT
        Calendar cal = Calendar.getInstance(TimeZone.getTimeZone("GMT"));
        cal.setTime(new Date(1700000000123L));
        System.out.println(cal.get(Calendar.YEAR) + "-" + cal.get(Calendar.MONTH) + "-" + cal.get(Calendar.DATE) + " "
                + cal.get(Calendar.HOUR_OF_DAY) + ":" + cal.get(Calendar.MINUTE) + ":" + cal.get(Calendar.SECOND) + "."
                + cal.get(Calendar.MILLISECOND) + " dow=" + cal.get(Calendar.DAY_OF_WEEK) + " ampm="
                + cal.get(Calendar.AM_PM) + " h=" + cal.get(Calendar.HOUR));
        cal.setTime(new Date(-86400000L * 365));
        System.out.println(cal.get(Calendar.YEAR) + "-" + cal.get(Calendar.MONTH) + "-" + cal.get(Calendar.DATE)
                + " dow=" + cal.get(Calendar.DAY_OF_WEEK));
        cal.set(Calendar.YEAR, 2024);
        cal.set(Calendar.MONTH, Calendar.FEBRUARY);
        cal.set(Calendar.DATE, 29);
        System.out.println(cal.getTime().getTime());

        // Data streams round trip
        ByteArrayOutputStream bos = new ByteArrayOutputStream();
        DataOutputStream dos = new DataOutputStream(bos);
        dos.writeInt(-123456789);
        dos.writeShort(-2);
        dos.writeByte(200);
        dos.writeLong(0x1122334455667788L);
        dos.writeBoolean(true);
        dos.writeChar('Z');
        dos.writeFloat(1.5f);
        dos.writeDouble(-2.25);
        dos.writeUTF("Xin chào Việt Nam \u0000!");
        dos.close();
        byte[] data = bos.toByteArray();
        System.out.println("bytes=" + data.length + " written=" + dos.size());
        DataInputStream dis = new DataInputStream(new ByteArrayInputStream(data));
        System.out.println(dis.readInt() + " " + dis.readShort() + " " + dis.readUnsignedByte() + " "
                + Long.toString(dis.readLong(), 16) + " " + dis.readBoolean() + " " + dis.readChar() + " "
                + dis.readFloat() + " " + dis.readDouble());
        String utf = dis.readUTF();
        System.out.println(utf.length() + " " + (utf.equals("Xin chào Việt Nam \u0000!")) + " avail=" + dis.available());
        try {
            dis.readByte();
        } catch (EOFException e) {
            System.out.println("EOF");
        }

        // Reader / Writer in UTF-8
        ByteArrayOutputStream b2 = new ByteArrayOutputStream();
        Writer w = new OutputStreamWriter(b2, "UTF-8");
        w.write("Hải Tặc €");
        w.close();
        byte[] u8 = b2.toByteArray();
        System.out.println("utf8 bytes=" + u8.length);
        Reader rd = new InputStreamReader(new ByteArrayInputStream(u8), "UTF-8");
        StringBuffer back = new StringBuffer();
        int ch;
        while ((ch = rd.read()) != -1) back.append((char) ch);
        System.out.println(back.toString().equals("Hải Tặc €") + " " + back.length());

        // Wrappers
        System.out.println(Long.parseLong("-9223372036854775808") + " " + Long.parseLong("7fffffff", 16) + " "
                + Long.toString(-255, 16) + " " + new Long(5).hashCode() + " " + new Long(5).equals(new Long(5)));
        try {
            Long.parseLong("12x");
        } catch (NumberFormatException e) {
            System.out.println("NFE long");
        }
        System.out.println(Double.parseDouble("3.25") + " " + Double.parseDouble("-1e3") + " " + Float.parseFloat("0.1")
                + " " + Double.isNaN(0.0 / 0.0) + " " + Float.floatToIntBits(1.0f) + " "
                + Double.doubleToLongBits(-0.0) + " " + Float.intBitsToFloat(0x40490fdb));
        System.out.println(Character.toUpperCase('ệ') == 'Ệ');
        System.out.println(Character.toLowerCase('A') + "" + Character.isDigit('7') + Character.isUpperCase('a')
                + Character.digit('f', 16) + Character.forDigit(11, 16));
        System.out.println(Boolean.TRUE + " " + new Boolean(false).booleanValue() + " " + Short.parseShort("-300") + " "
                + Byte.parseByte("7f", 16) + " " + new Character('q').charValue());
        System.out.println(new Integer(5).equals(new Integer(5)) + " " + new Double(1.5).intValue());

        // Arrays clone, Runtime
        int[] arr = { 3, 1, 2 };
        int[] copy = (int[]) arr.clone();
        copy[0] = 9;
        System.out.println(arr[0] + " " + copy[0] + " " + copy.length);
        Runtime rt = Runtime.getRuntime();
        System.out.println("mem ok=" + (rt.totalMemory() >= rt.freeMemory() && rt.freeMemory() > 0));

        // Resources
        InputStream in = Library.class.getResourceAsStream("/res.txt");
        byte[] buf = new byte[64];
        int n = in.read(buf);
        System.out.println("res=" + new String(buf, 0, n).trim());
        System.out.println("missing=" + Library.class.getResourceAsStream("/nope.bin"));
        System.out.println("done");
    }
}
