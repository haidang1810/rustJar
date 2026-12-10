package javax.microedition.media;

import java.io.IOException;
import java.io.InputStream;

public final class Manager {
    public static final String TONE_DEVICE_LOCATOR = "device://tone";
    public static final String MIDI_DEVICE_LOCATOR = "device://midi";

    private static final String[] TYPES = {"audio/x-wav", "audio/wav", "audio/midi", "audio/mid", "audio/sp-midi", "audio/x-tone-seq"};

    private static TimeBase systemTimeBase;

    private Manager() {
    }

    public static String[] getSupportedContentTypes(String protocol) {
        if (protocol != null && !protocol.equals("device") && !protocol.equals("resource")) {
            return new String[0];
        }
        String[] r = new String[TYPES.length];
        System.arraycopy(TYPES, 0, r, 0, TYPES.length);
        return r;
    }

    public static String[] getSupportedProtocols(String contentType) {
        return new String[] {"device", "resource"};
    }

    public static Player createPlayer(String locator) throws IOException, MediaException {
        if (locator == null) {
            throw new IllegalArgumentException();
        }
        if (locator.equals(TONE_DEVICE_LOCATOR)) {
            return new PlayerImpl(null, "audio/x-tone-seq");
        }
        if (locator.startsWith("resource:")) {
            InputStream in = Manager.class.getResourceAsStream(locator.substring(9));
            if (in == null) {
                throw new MediaException("not found: " + locator);
            }
            return createPlayer(in, null);
        }
        throw new MediaException("unsupported locator: " + locator);
    }

    public static Player createPlayer(InputStream stream, String type) throws IOException, MediaException {
        if (stream == null) {
            throw new IllegalArgumentException();
        }
        return new PlayerImpl(PlayerImpl.readAll(stream), type);
    }

    public static void playTone(int note, int duration, int volume) throws MediaException {
        if (note < 0 || note > 127 || duration <= 0) {
            throw new IllegalArgumentException();
        }
        tone0(note, duration, volume < 0 ? 0 : volume > 100 ? 100 : volume);
    }

    public static TimeBase getSystemTimeBase() {
        if (systemTimeBase == null) {
            systemTimeBase = new TimeBase() {
                public long getTime() {
                    return System.currentTimeMillis() * 1000;
                }
            };
        }
        return systemTimeBase;
    }

    private static native void tone0(int note, int duration, int volume);
}
