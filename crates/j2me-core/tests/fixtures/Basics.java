// Exercises the phase-1 interpreter. Expected output comes from a real JVM.
interface Shape {
    int area();
    String name();
}

abstract class Base implements Shape {
    protected int w, h;
    Base(int w, int h) { this.w = w; this.h = h; }
    public String name() { return "base"; }
    public String toString() { return name() + "(" + w + "x" + h + ")=" + area(); }
}

class Rect extends Base {
    Rect(int w, int h) { super(w, h); }
    public int area() { return w * h; }
    public String name() { return "rect"; }
}

class Tri extends Base {
    Tri(int w, int h) { super(w, h); }
    public int area() { return w * h / 2; }
}

class Animal {
    String sound() { return "..."; }
}

class Dog extends Animal {
    String sound() { return "woof"; }
    // super.sound() and other.sound() share one Methodref constant (Animal.sound):
    // the first is invokespecial, the second must still dispatch virtually.
    String both(Animal other) { return super.sound() + "/" + other.sound(); }
}

class MyException extends Exception {
    int code;
    MyException(String msg, int code) { super(msg); this.code = code; }
}

public class Basics {
    static int counter;
    static final String GREETING = "xin chao";
    static int[] table = new int[5];
    static {
        for (int i = 0; i < table.length; i++) table[i] = i * i;
        counter = 100;
    }

    static int fib(int n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }

    static long factorial(int n) {
        long r = 1;
        for (int i = 2; i <= n; i++) r *= i;
        return r;
    }

    static String classify(int x) {
        switch (x) {
            case 0: return "zero";
            case 1: return "one";
            case 2: return "two";
            case 10: return "ten";
            default: return "many";
        }
    }

    static String sparse(int x) {
        switch (x) {
            case -1000: return "neg";
            case 7: return "seven";
            case 100000: return "big";
            default: return "other";
        }
    }

    static void thrower(int code) throws MyException {
        if (code > 0) throw new MyException("code " + code, code);
    }

    static int tryFinally() {
        int x = 1;
        try {
            x = 2;
            return x;
        } finally {
            x = 3;
            System.out.println("finally ran, x=" + x);
        }
    }

    public static void main(String[] args) {
        System.out.println("args=" + args.length);
        // ints and overflow
        int a = 2147483647;
        System.out.println(a + 1);
        int m7 = -7, m8 = -8, one = 1;
        System.out.println(m7 / 2);
        System.out.println(m7 % 2);
        System.out.println(m8 >> 1);
        System.out.println(m8 >>> 28);
        System.out.println(one << 33);
        int i200 = 200, i65 = 65, i70000 = 70000;
        System.out.println((byte) i200);
        System.out.println((char) i65);
        System.out.println((short) i70000);
        // longs
        long big = 1L << 40;
        System.out.println(big);
        System.out.println(factorial(20));
        System.out.println(9223372036854775807L);
        System.out.println(big >>> 3);
        System.out.println(-big >> 3);
        // floats and doubles
        double three = 3;
        double d = 1.0 / three;
        System.out.println(d);
        float f25 = 2.5f;
        System.out.println(f25 * 2);
        System.out.println(1e10);
        System.out.println(0.0001);
        double d399 = 3.99, e19 = 1e19;
        System.out.println((int) d399);
        System.out.println((int) -d399);
        System.out.println((long) e19);
        System.out.println(100.0);
        System.out.println(0.5f);
        // recursion
        System.out.println("fib(20)=" + fib(20));
        // static init and constants
        System.out.println(GREETING + " " + counter + " " + table[4]);
        // switch
        for (int i = -1; i <= 11; i += 3) System.out.print(classify(i) + " ");
        System.out.println();
        System.out.println(sparse(-1000) + sparse(7) + sparse(100000) + sparse(8));
        // objects, virtual and interface dispatch
        Shape[] shapes = { new Rect(3, 4), new Tri(5, 6) };
        int total = 0;
        for (int i = 0; i < shapes.length; i++) {
            total += shapes[i].area();
            System.out.println(shapes[i]);
        }
        System.out.println("total=" + total);
        System.out.println(shapes[0] instanceof Base);
        System.out.println(shapes[1] instanceof Rect);
        Dog dog = new Dog();
        System.out.println(dog.both(dog) + " " + dog.both(new Animal()) + " " + dog.both(dog));
        // exceptions
        try {
            thrower(0);
            thrower(42);
            System.out.println("not reached");
        } catch (MyException e) {
            System.out.println("caught " + e.getMessage() + " code=" + e.code);
        }
        try {
            int[] arr = new int[2];
            arr[5] = 1;
        } catch (ArrayIndexOutOfBoundsException e) {
            System.out.println("AIOOBE");
        }
        try {
            Object o = null;
            o.toString();
        } catch (NullPointerException e) {
            System.out.println("NPE");
        }
        try {
            int z = 0;
            System.out.println(5 / z);
        } catch (ArithmeticException e) {
            System.out.println(e.getMessage());
        }
        try {
            Object o = "str";
            Integer bad = (Integer) o;
            System.out.println(bad);
        } catch (ClassCastException e) {
            System.out.println("CCE");
        }
        System.out.println(tryFinally());
        // strings
        String s = "Hello, World";
        System.out.println(s.length() + " " + s.charAt(4) + " " + s.indexOf("World") + " " + s.substring(7));
        System.out.println(s.toUpperCase() + " " + s.toLowerCase());
        System.out.println("  trim me  ".trim() + "|");
        String ab = "ab";
        System.out.println("abc".equals(ab + "c") + " " + ("abc" == "abc") + " " + "abc".hashCode());
        System.out.println("b".compareTo("a") + " " + "apple".compareTo("apricot"));
        StringBuffer sb = new StringBuffer();
        for (int i = 0; i < 5; i++) sb.append(i).append(',');
        sb.setLength(sb.length() - 1);
        sb.insert(0, "[").append(']');
        System.out.println(sb.toString() + " rev=" + sb.reverse());
        int n1 = 1;
        System.out.println("x" + n1 + 2L + 'c' + true + 1.5 + 2.5f + null);
        System.out.println(Integer.parseInt("-123") + Integer.parseInt("ff", 16));
        System.out.println(Integer.toHexString(-1) + " " + Integer.toString(255, 2));
        try {
            Integer.parseInt("abc");
        } catch (NumberFormatException e) {
            System.out.println("NFE");
        }
        // arrays
        int[][] grid = new int[3][4];
        grid[2][3] = 7;
        System.out.println(grid.length + " " + grid[2].length + " " + grid[2][3]);
        char[] cs = "dcba".toCharArray();
        for (int i = 0; i < cs.length - 1; i++)
            for (int j = 0; j < cs.length - 1 - i; j++)
                if (cs[j] > cs[j + 1]) { char t = cs[j]; cs[j] = cs[j + 1]; cs[j + 1] = t; }
        System.out.println(new String(cs));
        int[] src = {1, 2, 3, 4, 5};
        int[] dst = new int[5];
        System.arraycopy(src, 1, dst, 0, 4);
        System.arraycopy(src, 0, src, 1, 4);
        System.out.println(dst[0] + "" + dst[3] + " " + src[0] + src[1] + src[4]);
        byte[] bytes = new byte[3];
        bytes[0] = (byte) i200;
        System.out.println(bytes[0]);
        long[] longs = new long[2];
        longs[1] = 5000000000L;
        System.out.println(longs[1] + longs[0]);
        // Math
        System.out.println(Math.abs(m7) + " " + Math.max(3, 9) + " " + Math.min(-1L, 2L));
        // misc
        Object o = new Rect(1, 1);
        System.out.println(o.getClass().getName());
        System.out.println(o.equals(o) + " " + o.equals(new Rect(1, 1)));
        System.out.println("done");
    }
}
