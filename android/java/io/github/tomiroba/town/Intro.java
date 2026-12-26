package io.github.tomiroba.town;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.os.SystemClock;
import android.provider.Settings;
import android.view.MotionEvent;
import android.view.View;

/**
 * The house of the logo jumps, plops down, and the ripple opens the town.
 * It also covers the loading: the ripple waits until the town is drawn.
 */
@SuppressLint("ViewConstructor")
final class Intro extends View {
    /** Size of the system splash icon in dp and of the canvas of the logo. */
    private static final int ICON_DP = 288, UNITS = 108;
    private static final float GROUND = 83, LINE = 3.4f, GRAVITY = 1500;
    private static final float CROUCH = 0.17f, JUMP = 0.46f, FALL = 0.42f;
    private static final float REST = 0.34f, OPEN = 0.6f;
    private static final int INK = 0xFF24262E, WHITE = 0xFFFFFFFF, CORAL = 0xFFF2674A, SHADE = 0xFFE9EDF0;
    private static final int[] DROPS = {0xFF7FC0D3, 0xFFF2674A, 0xFFF6BE4B, 0xFF7FC0D3, 0xFFB9CF63, 0xFFE58FA8, 0xFF7FC0D3, 0xFF5C9CD6};

    private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG), line = new Paint(Paint.ANTI_ALIAS_FLAG);
    // The shapes of tools/icon.py.
    private final Path left = new Path(), right = new Path(), gable = new Path(), roof = new Path();
    private final Path window = new Path(), door = new Path();
    private final int sky;
    private final float dp;
    private final boolean fromLogo;
    private final Runnable onEnd;
    private float unit, offsetX, offsetY;
    private boolean started, ready, skipped, ended;
    private long shownAt, last;
    /** Seconds since the start and since the town began to open. */
    private float time, open = -1;

    /** fromLogo: the system already shows the logo, go on from there. */
    Intro(Context c, boolean fromLogo, Runnable onEnd) {
        super(c);
        this.fromLogo = fromLogo;
        this.onEnd = onEnd;
        sky = c.getResources().getColor(R.color.sky);
        dp = c.getResources().getDisplayMetrics().density;
        line.setStyle(Paint.Style.STROKE);
        line.setStrokeJoin(Paint.Join.ROUND);
        line.setStrokeCap(Paint.Cap.ROUND);
        size(ICON_DP * dp);
        started = !fromLogo;
    }

    /** Some people turn animations off for the whole phone. */
    static boolean wanted(Context c) {
        return Settings.Global.getFloat(c.getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1) > 0;
    }

    /** Starts where the system drew the logo: its size and the distance from the middle of the screen. */
    void begin(float icon, float dx, float dy) {
        if (started) return;
        if (icon > 0) {
            size(icon);
            offsetX = dx;
            offsetY = dy;
        }
        started = true;
        invalidate();
    }

    /** The town below is drawn. */
    void ready() {
        ready = true;
    }

    private void size(float icon) {
        unit = icon / UNITS;
        shape(left, 35, 53, 54, 62, 54, 83, 35, 74);
        shape(right, 54, 62, 73, 53, 73, 74, 54, 83);
        shape(gable, 31, 54, 45, 31, 54, 64);
        shape(roof, 45, 31, 64, 25, 77, 52.5f, 54, 64);
        shape(window, 41, 63.5f, 47.5f, 66.6f, 47.5f, 73.4f, 41, 70.3f);
        shape(door, 60.5f, 79.7f, 60.5f, 68.6f, 67, 65.5f, 67, 76.6f);
    }

    /** Relative to the point where the house stands. Paths never change, so old phones can cache them. */
    private void shape(Path p, float... xy) {
        p.rewind();
        for (int i = 0; i < xy.length; i += 2) {
            float x = (xy[i] - UNITS / 2f) * unit, y = (xy[i + 1] - GROUND) * unit;
            if (i == 0) p.moveTo(x, y);
            else p.lineTo(x, y);
        }
        p.close();
    }

    @SuppressLint("ClickableViewAccessibility")
    @Override
    public boolean onTouchEvent(MotionEvent e) {
        // Whoever is in a hurry gets the town at once.
        if (e.getActionMasked() == MotionEvent.ACTION_DOWN) {
            skipped = true;
            begin(0, 0, 0);
        }
        return open < 0;
    }

    @Override
    protected void onDraw(Canvas c) {
        long now = SystemClock.uptimeMillis();
        if (shownAt == 0) shownAt = now;
        // Without a system splash nobody calls begin().
        if (!started && now - shownAt > 1000) started = true;
        // A frame lost while loading slows the house down instead of making it jump ahead.
        float dt = last == 0 ? 0 : Math.min((now - last) / 1000f, 1 / 30f);
        last = now;
        if (started) time += dt;
        float landing = fromLogo ? CROUCH + JUMP : FALL;
        float rest = time - landing;
        if (open >= 0) open += dt;
        else if (ready && (skipped || rest > REST)) open = 0;
        draw(c, rest);
        if (open >= OPEN) {
            if (!ended) {
                ended = true;
                post(onEnd);
            }
        } else {
            postInvalidateOnAnimation();
        }
    }

    private void draw(Canvas c, float rest) {
        int w = getWidth(), h = getHeight();
        float x = w / 2f + offsetX, y = h / 2f + offsetY + (GROUND - UNITS / 2f) * unit;
        if (open < 0) {
            c.drawColor(sky);
        } else {
            // A very thick ring is a screen with a hole, without a path to rasterise for every frame.
            float far = (float) Math.hypot(Math.max(x, w - x), Math.max(y, h - y));
            float k = Math.min(1, open / OPEN);
            float hole = far * k * k * (3 - 2 * k);
            line.setColor(sky);
            line.setStrokeWidth(far + 8 * dp);
            c.drawCircle(x, y, hole + (far + 8 * dp) / 2, line);
            line.setColor(WHITE);
            line.setStrokeWidth(Math.min(hole, 7 * dp * (1 - k) + dp));
            c.drawCircle(x, y, hole, line);
        }

        float height = 0, squash = 1, gap = 0;
        if (rest >= 0) {
            squash = 1 - 0.34f * (float) (Math.exp(-7 * rest) * Math.sin(19 * rest));
            // The roof arrives a moment later and bounces once.
            if (rest < 0.09f) gap = 9 * (1 - rest / 0.09f);
            else if (rest < 0.25f) gap = 3 * arc((rest - 0.09f) / 0.16f);
            // The hole starts below the rings, they fade while it grows.
            float fade = open < 0 ? 1 : 1 - open / 0.2f;
            if (fade > 0) ripples(c, x, y, rest, fade);
            drops(c, x, y, rest);
        } else if (fromLogo && time < CROUCH) {
            squash = 1 - 0.17f * ease(time / CROUCH);
        } else if (fromLogo) {
            float k = (time - CROUCH) / JUMP;
            height = 74 * dp * arc(k);
            squash = k < 0.2f ? 0.83f + 0.25f * ease(k / 0.2f) : 1.08f - 0.04f * k;
            gap = k < 0.45f ? 0 : 9 * ease((k - 0.45f) / 0.55f);
        } else {
            float k = time / FALL;
            height = (y + 20 * dp) * (1 - k * k);
            squash = 1.1f;
            gap = 9 * k;
        }

        float scale = 1;
        if (open >= 0) {
            // Swells a little before it disappears into the town.
            float k = Math.min(1, open / 0.34f);
            scale = Math.max(0, 1 + 1.7f * k * k * (1 - k) * 0.9f - k * k * k);
        }
        if (scale > 0.01f) {
            c.save();
            c.translate(x, y - height);
            c.scale(scale * (2 - squash), scale * squash);
            house(c, gap * unit);
            c.restore();
        }
    }

    private void house(Canvas c, float gap) {
        part(c, left, WHITE);
        part(c, right, SHADE);
        fill.setColor(INK);
        c.drawPath(window, fill);
        c.drawPath(door, fill);
        c.save();
        c.translate(0, -gap);
        part(c, gable, CORAL);
        part(c, roof, CORAL);
        c.restore();
    }

    private void part(Canvas c, Path p, int color) {
        fill.setColor(color);
        c.drawPath(p, fill);
        line.setColor(INK);
        line.setStrokeWidth(LINE * unit);
        c.drawPath(p, line);
    }

    /** Rings on the water. They go on while the town is still loading. */
    private void ripples(Canvas c, float x, float y, float rest, float fade) {
        for (int i = 0; i < 3; i++) {
            float k = rest - i * 0.16f;
            if (k < 0) continue;
            k = k % 1.5f / 1.1f;
            if (k >= 1) continue;
            float r = (18 + 85 * (1 - (1 - k) * (1 - k))) * unit;
            line.setColor((int) (0xFF * (1 - k) * fade) << 24 | 0x7FC0D3);
            line.setStrokeWidth(unit * (3.2f - 2 * k));
            c.save();
            c.translate(x, y - 9 * unit);
            c.scale(1, 0.48f);
            c.drawCircle(0, 0, r, line);
            c.restore();
        }
    }

    /** Splashes in the colours of the palette. */
    private void drops(Canvas c, float x, float y, float rest) {
        for (int i = 0; i < DROPS.length; i++) {
            float side = (i + 0.5f) / DROPS.length * 2 - 1;
            float up = (290 + 70 * (i * 5 % 4)) * dp, life = 2 * up / (GRAVITY * dp);
            if (rest >= life) continue;
            float px = x + side * (30 * unit + 210 * dp * rest);
            float py = y - 6 * unit - up * rest + GRAVITY * dp * rest * rest / 2;
            float r = (6 + i * 3 % 4) * dp * Math.min(1, 3 * (1 - rest / life));
            fill.setColor(DROPS[i]);
            c.drawCircle(px, py, r, fill);
        }
    }

    private static float arc(float k) {
        return 4 * k * (1 - k);
    }

    private static float ease(float k) {
        return k * (2 - k);
    }
}
