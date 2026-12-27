package io.github.tomiroba.town;

import android.annotation.SuppressLint;
import android.content.Context;
import android.opengl.GLSurfaceView;
import android.os.SystemClock;
import android.util.Log;
import android.view.MotionEvent;

import javax.microedition.khronos.egl.EGL10;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.egl.EGLDisplay;
import javax.microedition.khronos.opengles.GL10;

/** Surface which runs the native game on its own thread. */
@SuppressLint("ViewConstructor")
final class GameView extends GLSurfaceView implements GLSurfaceView.Renderer {
    interface Listener {
        /** Called on the GL thread. */
        void onGameEvent(int type, int level, int color);
        /** Called on the UI thread. */
        void onStateChanged(boolean undo, boolean redo);
        void onFirstFrame();
    }

    interface Shot {
        /** Called on the GL thread with width, height and pixels. */
        void onPixels(int[] data);
    }

    private static final int MAX_SHORT_SIDE = 1080;

    private final Listener listener;
    private volatile float touchScale = 1;
    private int viewWidth, viewHeight;
    private float scale = 0;
    private long last;
    private int lastState = -1;
    private boolean drawn;
    private volatile Shot shot;
    private volatile Film film;
    volatile boolean saver = true;

    GameView(Context context, Listener listener, boolean smooth) {
        super(context);
        this.listener = listener;
        setEGLContextClientVersion(2);
        setEGLConfigChooser(new Chooser(smooth));
        setPreserveEGLContextOnPause(true);
        setRenderer(this);
    }

    /** Runs something on the GL thread, where the game lives. */
    void run(Runnable r) {
        queueEvent(r);
    }

    /** Reads back the next frame. */
    void takeShot(Shot s) {
        shot = s;
    }

    /** Draws the frames of a film instead of the game until it is finished. */
    void record(Film f) {
        film = f;
    }

    @Override
    protected void onSizeChanged(int w, int h, int oldW, int oldH) {
        super.onSizeChanged(w, h, oldW, oldH);
        viewWidth = w;
        viewHeight = h;
        applyScale();
    }

    private void applyScale() {
        if (viewWidth == 0 || scale == 0) return;
        float cap = Math.min(1f, (float) MAX_SHORT_SIDE / Math.min(viewWidth, viewHeight));
        float s = cap * scale;
        // The display hardware scales the buffer up, which costs no GPU time.
        getHolder().setFixedSize(Math.max(1, Math.round(viewWidth * s)), Math.max(1, Math.round(viewHeight * s)));
    }

    @Override
    public void onSurfaceCreated(GL10 gl, EGLConfig config) {
        String error = Native.attach();
        if (error != null) Log.e("Town", error);
        lastState = -1;
    }

    @Override
    public void onSurfaceChanged(GL10 gl, int w, int h) {
        touchScale = viewWidth > 0 ? (float) w / viewWidth : 1;
        Native.resize(w, h, getResources().getDisplayMetrics().density * touchScale);
        last = 0;
    }

    @Override
    public void onDrawFrame(GL10 gl) {
        Film f = film;
        if (f != null) {
            if (!f.step()) film = null;
            last = 0;
            return;
        }
        long now = System.nanoTime();
        float dt = last == 0 ? 1 / 60f : (now - last) * 1e-9f;
        last = now;
        final float wanted = Native.frame(dt);
        Shot s = shot;
        if (s != null) {
            shot = null;
            int[] px = Native.pixels();
            if (px != null) s.onPixels(px);
        }
        if (wanted != scale) {
            scale = wanted;
            post(this::applyScale);
        }
        for (int e = Native.poll(); e >= 0; e = Native.poll()) {
            listener.onGameEvent(e >> 16, e >> 8 & 255, e & 255);
        }
        int state = Native.state();
        final int buttons = state & (Native.CAN_UNDO | Native.CAN_REDO);
        if (buttons != lastState) {
            lastState = buttons;
            post(() -> listener.onStateChanged((buttons & Native.CAN_UNDO) != 0, (buttons & Native.CAN_REDO) != 0));
        }
        if (!drawn) {
            drawn = true;
            post(listener::onFirstFrame);
        }
        // Only the water moves: half the frame rate is enough and saves battery.
        if (saver && (state & Native.ACTIVE) == 0) SystemClock.sleep(18);
    }

    @SuppressLint("ClickableViewAccessibility")
    @Override
    public boolean onTouchEvent(MotionEvent e) {
        final float s = touchScale;
        int index = e.getActionIndex();
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_POINTER_DOWN:
                send(0, e.getPointerId(index), e.getX(index) * s, e.getY(index) * s);
                break;
            case MotionEvent.ACTION_MOVE:
                for (int i = 0; i < e.getPointerCount(); i++) {
                    send(1, e.getPointerId(i), e.getX(i) * s, e.getY(i) * s);
                }
                break;
            case MotionEvent.ACTION_UP:
            case MotionEvent.ACTION_POINTER_UP:
                send(2, e.getPointerId(index), 0, 0);
                break;
            case MotionEvent.ACTION_CANCEL:
                for (int i = 0; i < e.getPointerCount(); i++) send(3, e.getPointerId(i), 0, 0);
                break;
            default:
                break;
        }
        return true;
    }

    private void send(final int action, final int id, final float x, final float y) {
        queueEvent(() -> Native.touch(action, id, x, y));
    }

    /** Prefers four samples per pixel, but takes anything with a depth buffer. */
    private static final class Chooser implements EGLConfigChooser {
        private final boolean smooth;

        Chooser(boolean smooth) {
            this.smooth = smooth;
        }

        @Override
        public EGLConfig chooseConfig(EGL10 egl, EGLDisplay display) {
            int[][] wishes = {{8, 24, 4}, {8, 16, 4}, {8, 24, 0}, {8, 16, 0}, {5, 16, 0}};
            for (int[] w : wishes) {
                if (w[2] > 0 && !smooth) continue;
                int[] spec = {
                    EGL10.EGL_RED_SIZE, w[0], EGL10.EGL_GREEN_SIZE, w[0], EGL10.EGL_BLUE_SIZE, w[0],
                    EGL10.EGL_DEPTH_SIZE, w[1],
                    EGL10.EGL_SAMPLE_BUFFERS, w[2] > 0 ? 1 : 0, EGL10.EGL_SAMPLES, w[2],
                    0x3040 /* EGL_RENDERABLE_TYPE */, 4 /* EGL_OPENGL_ES2_BIT */,
                    EGL10.EGL_NONE
                };
                EGLConfig[] found = new EGLConfig[1];
                int[] count = new int[1];
                if (egl.eglChooseConfig(display, spec, found, 1, count) && count[0] > 0) return found[0];
            }
            throw new IllegalStateException("No OpenGL ES 2.0 config");
        }
    }
}
