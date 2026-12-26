package io.github.tomiroba.town;

/** Bindings of android/native/src/lib.rs. Calls are thread safe, but attach, resize, frame and pixels need the GL thread. */
final class Native {
    static {
        System.loadLibrary("town");
    }

    private Native() {}

    static final int PLACE = 0, REMOVE = 1, SPLASH = 2, HOLD = 3, LEARNED = 4;
    static final int CAN_UNDO = 1, CAN_REDO = 2, ACTIVE = 4;

    /** Creates all GL objects, returns an error message or null. */
    static native String attach();
    static native void resize(int w, int h, float density);
    /** Draws a frame and returns the recommended render scale. */
    static native float frame(float dt);
    /** Next event as type &lt;&lt; 16 | level &lt;&lt; 8 | color, or -1. */
    static native int poll();
    static native void touch(int action, int id, float x, float y);
    static native int state();
    static native void color(int index);
    static native void erase(boolean on);
    static native void undo();
    static native void redo();
    static native void clear();
    static native void surprise(int seed);
    static native void day(float t, boolean now);
    /** @param tier 0..3, or -1 to adapt automatically beginning at step */
    static native void quality(int tier, int step);
    /** @param known finished lessons as a bit mask, lesson the current one or -1 */
    static native void teach(int known, int lesson);
    static native int step();
    static native int blocks();
    static native boolean unsaved();
    static native byte[] save();
    static native boolean load(byte[] data);
    static native String code();
    static native boolean loadCode(String code);
    static native int[] pixels();
    static native int[] palette();
    static native void sounds(String dir);
}
