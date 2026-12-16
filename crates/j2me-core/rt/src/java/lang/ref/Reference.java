package java.lang.ref;

/** CLDC 1.1. The VM treats the `referent` field as weak (see gc.rs); do not rename it. */
public abstract class Reference {
    private Object referent;

    Reference(Object referent) { this.referent = referent; }

    public Object get() { return referent; }

    public void clear() { referent = null; }
}
