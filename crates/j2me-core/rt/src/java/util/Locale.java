package java.util;

public final class Locale {
    public static final Locale ENGLISH = new Locale("en");
    public static final Locale ROOT = new Locale("");
    private final String language;
    public Locale(String language) { this.language = language.toLowerCase(); }
    public String getLanguage() { return language; }
    public String toString() { return language; }
    public int hashCode() { return language.hashCode(); }
    public boolean equals(Object o) {
        return o instanceof Locale && language.equals(((Locale)o).language);
    }
}
