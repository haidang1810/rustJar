package javax.microedition.media;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.Hashtable;
import java.util.Vector;
import javax.microedition.media.control.ToneControl;
import javax.microedition.media.control.VolumeControl;

/**
 * The only Player implementation (not a public MMAPI class). The data is decoded when the
 * player is created; the host plays it. Listener events go through the MIDP event queue and are
 * delivered on the event thread, in order.
 */
public final class PlayerImpl implements Player {
    // Event kinds, shared with natives/media.rs (END) and EventLoop (dispatch).
    static final int EV_STARTED = 1;
    static final int EV_STOPPED = 2;
    static final int EV_END = 3;
    static final int EV_CLOSED = 4;
    static final int EV_VOLUME = 5;

    /** Players that may still get events, by key. */
    private static final Hashtable live = new Hashtable();
    private static int nextSilentKey = -1;

    private final String type;
    /** Host sound handle (> 0), or 0 for a tone player without a sequence yet. */
    private int h;
    private final int key;
    private int state = UNREALIZED;
    private int loops = 1;
    private Vector listeners;
    private int level = 100;
    private boolean muted;
    private Control volume;
    private Control tone;

    PlayerImpl(byte[] data, String type) throws MediaException {
        this.type = type;
        if (data != null) {
            h = load0(data, 0, data.length, type);
            if (h < 0) {
                throw new MediaException("unsupported media" + (type == null ? "" : ": " + type));
            }
            key = h;
        } else {
            key = nextSilentKey--;
        }
        live.put(new Integer(key), this);
    }

    static byte[] readAll(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream(4096);
        byte[] buf = new byte[4096];
        int n;
        while ((n = in.read(buf)) > 0) {
            out.write(buf, 0, n);
        }
        return out.toByteArray();
    }

    private void checkClosed() {
        if (state == CLOSED) {
            throw new IllegalStateException("player is closed");
        }
    }

    public void realize() throws MediaException {
        checkClosed();
        if (state < REALIZED) {
            state = REALIZED;
        }
    }

    public void prefetch() throws MediaException {
        realize();
        if (state < PREFETCHED) {
            state = PREFETCHED;
        }
    }

    public void start() throws MediaException {
        prefetch();
        if (state == STARTED) {
            return;
        }
        if (h > 0) {
            play0(h, loops);
        }
        state = STARTED;
        post0(key, EV_STARTED);
    }

    public void stop() throws MediaException {
        checkClosed();
        if (state == STARTED) {
            if (h > 0) {
                stop0(h);
            }
            state = PREFETCHED;
            post0(key, EV_STOPPED);
        }
    }

    public void deallocate() {
        checkClosed();
        if (state == STARTED) {
            try {
                stop();
            } catch (MediaException e) {
            }
        }
        if (state == PREFETCHED) {
            state = REALIZED;
        }
    }

    public void close() {
        if (state == CLOSED) {
            return;
        }
        if (h > 0) {
            close0(h);
        }
        state = CLOSED;
        // Removed from `live` once the CLOSED event is delivered.
        post0(key, EV_CLOSED);
    }

    public void setTimeBase(TimeBase master) throws MediaException {
        checkClosed();
        if (state == UNREALIZED || state == STARTED) {
            throw new IllegalStateException();
        }
        if (master != null && master != Manager.getSystemTimeBase()) {
            throw new MediaException("time base not supported");
        }
    }

    public TimeBase getTimeBase() {
        checkClosed();
        return Manager.getSystemTimeBase();
    }

    public long setMediaTime(long now) throws MediaException {
        checkClosed();
        if (state == UNREALIZED) {
            throw new IllegalStateException();
        }
        if (now < 0) {
            now = 0;
        }
        long d = getDuration();
        if (d >= 0 && now > d) {
            now = d;
        }
        if (h > 0) {
            seek0(h, now);
        }
        return now;
    }

    public long getMediaTime() {
        checkClosed();
        return h > 0 ? time0(h) : 0;
    }

    public int getState() {
        return state;
    }

    public long getDuration() {
        checkClosed();
        return h > 0 ? duration0(h) : TIME_UNKNOWN;
    }

    public String getContentType() {
        checkClosed();
        return type == null ? "audio/x-wav" : type;
    }

    public void setLoopCount(int count) {
        checkClosed();
        if (count == 0) {
            throw new IllegalArgumentException("loop count 0");
        }
        if (state == STARTED) {
            throw new IllegalStateException();
        }
        loops = count;
    }

    public void addPlayerListener(PlayerListener l) {
        checkClosed();
        if (l != null) {
            if (listeners == null) {
                listeners = new Vector();
            }
            listeners.addElement(l);
        }
    }

    public void removePlayerListener(PlayerListener l) {
        checkClosed();
        if (listeners != null) {
            listeners.removeElement(l);
        }
    }

    public Control getControl(String controlType) {
        checkClosed();
        if (state == UNREALIZED) {
            throw new IllegalStateException();
        }
        if (controlType == null) {
            throw new IllegalArgumentException();
        }
        if (controlType.equals("VolumeControl") || controlType.equals("javax.microedition.media.control.VolumeControl")) {
            if (volume == null) {
                volume = new Volume();
            }
            return volume;
        }
        if (h <= 0 && (controlType.equals("ToneControl") || controlType.equals("javax.microedition.media.control.ToneControl"))) {
            if (tone == null) {
                tone = new Tone();
            }
            return tone;
        }
        return null;
    }

    public Control[] getControls() {
        checkClosed();
        if (state == UNREALIZED) {
            throw new IllegalStateException();
        }
        Control v = getControl("VolumeControl");
        Control t = getControl("ToneControl");
        return t == null ? new Control[] {v} : new Control[] {v, t};
    }

    private void applyVolume() {
        if (h > 0) {
            volume0(h, muted ? 0 : level);
        }
    }

    /** A queued event for player `key` reached the event thread (see EventLoop). */
    public static void event(int key, int kind) {
        PlayerImpl p = (PlayerImpl) live.get(new Integer(key));
        if (p == null) {
            return;
        }
        String name;
        Object data = null;
        switch (kind) {
            case EV_STARTED:
                name = PlayerListener.STARTED;
                data = new Long(p.h > 0 ? time0(p.h) : 0);
                break;
            case EV_STOPPED:
                name = PlayerListener.STOPPED;
                data = new Long(p.h > 0 ? time0(p.h) : 0);
                break;
            case EV_END:
                if (p.state != STARTED) {
                    return;
                }
                p.state = PREFETCHED;
                name = PlayerListener.END_OF_MEDIA;
                data = new Long(p.h > 0 ? duration0(p.h) : 0);
                break;
            case EV_CLOSED:
                live.remove(new Integer(key));
                live.remove(new Integer(p.h));
                name = PlayerListener.CLOSED;
                break;
            case EV_VOLUME:
                name = PlayerListener.VOLUME_CHANGED;
                data = p.volume;
                break;
            default:
                return;
        }
        if (p.listeners == null) {
            return;
        }
        for (int i = 0; i < p.listeners.size(); i++) {
            try {
                ((PlayerListener) p.listeners.elementAt(i)).playerUpdate(p, name, data);
            } catch (Throwable e) {
                System.err.println("playerUpdate: " + e);
            }
        }
    }

    private final class Volume implements VolumeControl {
        public void setMute(boolean mute) {
            if (mute != muted) {
                muted = mute;
                applyVolume();
                post0(key, EV_VOLUME);
            }
        }

        public boolean isMuted() {
            return muted;
        }

        public int setLevel(int l) {
            l = l < 0 ? 0 : l > 100 ? 100 : l;
            if (l != level) {
                level = l;
                applyVolume();
                post0(key, EV_VOLUME);
            }
            return level;
        }

        public int getLevel() {
            return muted ? -1 : level;
        }
    }

    private final class Tone implements ToneControl {
        public void setSequence(byte[] sequence) {
            if (state == STARTED) {
                throw new IllegalStateException();
            }
            if (sequence == null) {
                throw new IllegalArgumentException();
            }
            int n = load0(sequence, 0, sequence.length, "audio/x-tone-seq");
            if (n < 0) {
                throw new IllegalArgumentException("bad tone sequence");
            }
            if (h > 0) {
                close0(h);
                live.remove(new Integer(h));
            }
            h = n;
            // The host reports the end of the sound by its handle.
            live.put(new Integer(h), PlayerImpl.this);
            applyVolume();
        }
    }

    private static native int load0(byte[] data, int off, int len, String type);

    private static native long duration0(int h);

    private static native void play0(int h, int loops);

    private static native void stop0(int h);

    private static native void close0(int h);

    private static native void volume0(int h, int level);

    private static native void seek0(int h, long us);

    private static native long time0(int h);

    private static native void post0(int key, int kind);
}
