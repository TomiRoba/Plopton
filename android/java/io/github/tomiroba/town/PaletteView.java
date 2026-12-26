package io.github.tomiroba.town;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;

/** Column of paint drops. The chosen one grows, gets a white rim and shows a house. */
@SuppressLint("ViewConstructor")
final class PaletteView extends View {
    interface Listener {
        void onColor(int index);

        /** A sideways swipe that began on the colours belongs to the town. */
        void onDrag(MotionEvent e);
    }

    private final int[] colors;
    private final Listener listener;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path shape = new Path();
    private final float[] grow;
    private int selected;

    private static final int IDLE = 0, WAITING = 1, CHOOSING = 2, DRAGGING = 3;
    private int mode = IDLE;
    private MotionEvent down;

    PaletteView(Context c, int[] colors, int selected, Listener l) {
        super(c);
        this.colors = colors;
        this.listener = l;
        this.selected = selected;
        grow = new float[colors.length / 2];
        if (selected >= 0) grow[selected] = 1;
        setContentDescription(c.getString(R.string.colors));
    }

    /** -1 when nothing is chosen, while erasing. */
    void select(int index) {
        selected = index;
        invalidate();
    }

    int selected() {
        return selected;
    }

    @Override
    protected void onDraw(Canvas canvas) {
        int n = grow.length;
        float step = (getHeight() - 2 * margin()) / n;
        float d = getResources().getDisplayMetrics().density;
        boolean moving = false;
        for (int i = 0; i < n; i++) {
            float goal = i == selected ? 1 : 0;
            float diff = goal - grow[i];
            if (Math.abs(diff) > 0.01f) {
                grow[i] += diff * 0.24f;
                moving = true;
            } else {
                grow[i] = goal;
            }
        }
        // The chosen drop goes last so that its neighbours do not cover it.
        for (int i = 0; i < n; i++) {
            if (i != selected) drawDrop(canvas, i, step, d);
        }
        if (selected >= 0) drawDrop(canvas, selected, step, d);
        if (moving) postInvalidateOnAnimation();
    }

    /** Room for the first and the last drop to grow. */
    private float margin() {
        return 10 * getResources().getDisplayMetrics().density;
    }

    private void drawDrop(Canvas canvas, int i, float step, float d) {
        float g = grow[i];
        float r = Math.min(step * 0.39f, 14 * d) * (1 + 0.45f * g);
        float cx = 24 * d + 9 * d * g;
        float cy = margin() + step * (i + 0.5f) + r * 0.12f;

        drop(cx, cy + 1.5f * d, r + 2.5f * d * g);
        paint.setColor(0x30000000);
        canvas.drawPath(shape, paint);
        if (g > 0.02f) {
            drop(cx, cy, r + 2.5f * d * g);
            paint.setColor(0xFFFFFFFF);
            canvas.drawPath(shape, paint);
        }
        drop(cx, cy, r);
        paint.setColor(colors[i * 2]);
        canvas.drawPath(shape, paint);

        // Wet shine, fading out where the house appears.
        paint.setColor(0xFFFFFFFF);
        paint.setAlpha((int) (120 * (1 - g)));
        canvas.drawCircle(cx - r * 0.38f, cy - r * 0.12f, r * 0.17f, paint);

        if (g > 0.02f) {
            float h = r * 0.5f * g;
            float y = cy + r * 0.08f;
            shape.rewind();
            shape.moveTo(cx, y - h);
            shape.lineTo(cx + h * 1.15f, y);
            shape.lineTo(cx + h * 0.8f, y);
            shape.lineTo(cx + h * 0.8f, y + h * 0.9f);
            shape.lineTo(cx - h * 0.8f, y + h * 0.9f);
            shape.lineTo(cx - h * 0.8f, y);
            shape.lineTo(cx - h * 1.15f, y);
            shape.close();
            paint.setColor(colors[i * 2 + 1]);
            canvas.drawPath(shape, paint);
        }
    }

    /** Round below, pointed on top. */
    private void drop(float cx, float cy, float r) {
        float k = r * 0.5523f;
        shape.rewind();
        shape.moveTo(cx, cy - r * 1.35f);
        shape.cubicTo(cx + r * 0.3f, cy - r * 0.95f, cx + r, cy - r * 0.6f, cx + r, cy);
        shape.cubicTo(cx + r, cy + k, cx + k, cy + r, cx, cy + r);
        shape.cubicTo(cx - k, cy + r, cx - r, cy + k, cx - r, cy);
        shape.cubicTo(cx - r, cy - r * 0.6f, cx - r * 0.3f, cy - r * 0.95f, cx, cy - r * 1.35f);
        shape.close();
    }

    @SuppressLint("ClickableViewAccessibility")
    @Override
    public boolean onTouchEvent(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                forget();
                down = MotionEvent.obtain(e);
                mode = WAITING;
                break;
            case MotionEvent.ACTION_MOVE:
                if (mode == WAITING) {
                    float dx = Math.abs(e.getX() - down.getX()), dy = Math.abs(e.getY() - down.getY());
                    if (Math.max(dx, dy) < 8 * getResources().getDisplayMetrics().density) break;
                    mode = dx > dy ? DRAGGING : CHOOSING;
                    if (mode == DRAGGING) listener.onDrag(down);
                }
                if (mode == DRAGGING) listener.onDrag(e);
                if (mode == CHOOSING) choose(e.getY());
                break;
            case MotionEvent.ACTION_UP:
                if (mode == DRAGGING) listener.onDrag(e);
                if (mode == WAITING) choose(e.getY());
                forget();
                break;
            case MotionEvent.ACTION_CANCEL:
                if (mode == DRAGGING) listener.onDrag(e);
                forget();
                break;
            default:
                if (mode == DRAGGING) listener.onDrag(e);
                break;
        }
        return true;
    }

    private void forget() {
        if (down != null) down.recycle();
        down = null;
        mode = IDLE;
    }

    private void choose(float y) {
        int i = Math.max(0, Math.min(grow.length - 1, (int) ((y - margin()) * grow.length / (getHeight() - 2 * margin()))));
        if (i == selected) return;
        select(i);
        performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP);
        listener.onColor(i);
    }
}
