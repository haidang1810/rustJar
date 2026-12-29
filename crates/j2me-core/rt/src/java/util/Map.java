package java.util;

/** Java SE API (not CLDC). */
public interface Map {
    int size();

    boolean isEmpty();

    boolean containsKey(Object key);

    boolean containsValue(Object value);

    Object get(Object key);

    Object getOrDefault(Object key, Object fallback);
    Object replace(Object key, Object value);
    boolean replace(Object key, Object old, Object value);
    Object put(Object key, Object value);

    Object remove(Object key);

    void putAll(Map m);

    void clear();

    Set keySet();

    Collection values();

    Set entrySet();

    interface Entry {
        Object getKey();

        Object getValue();

        Object setValue(Object value);
    }
}
