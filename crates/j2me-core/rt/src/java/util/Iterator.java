package java.util;

/** Java SE API (not CLDC), for games built against a desktop JDK and run on MicroEmulator. */
public interface Iterator {
    boolean hasNext();

    Object next();

    void remove();
}
