package io.github.tomiroba.town;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;

/** Column of little houses, one for each colour. Slide or tap to choose. */
@SuppressLint("ViewConstructor")
final class PaletteView extends View {
    interface Listener {
        void onColor(int index);
    }

    private final int[] colors;
    private final Listener listener;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path roof = new Path();
    private final float[] grow;
    private int selected;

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
        float step = (float) getHeight() / n;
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
            float s = Math.min(step * 0.40f, 15 * d) * (1 + 0.32f * grow[i]);
            float cx = 24 * d + 11 * d * grow[i];
            float cy = step * (i + 0.5f);
            paint.setColor(0x26000000);
            canvas.drawRoundRect(cx - s, cy - s * 0.15f + 2 * d, cx + s, cy + s + 2 * d, 3 * d, 3 * d, paint);
            paint.setColor(colors[i * 2]);
            canvas.drawRect(cx - s * 0.86f, cy - s * 0.2f, cx + s * 0.86f, cy + s, paint);
            paint.setColor(colors[i * 2 + 1]);
            roof.rewind();
            roof.moveTo(cx - s * 1.1f, cy - s * 0.1f);
            roof.lineTo(cx, cy - s);
            roof.lineTo(cx + s * 1.1f, cy - s * 0.1f);
            roof.close();
            canvas.drawPath(roof, paint);
            if (grow[i] > 0.02f) {
                paint.setColor(0xFFFFF3CF);
                paint.setAlpha((int) (255 * grow[i]));
                canvas.drawRect(cx - s * 0.24f, cy + s * 0.2f, cx + s * 0.24f, cy + s * 0.68f, paint);
            }
        }
        if (moving) postInvalidateOnAnimation();
    }

    @SuppressLint("ClickableViewAccessibility")
    @Override
    public boolean onTouchEvent(MotionEvent e) {
        int a = e.getActionMasked();
        if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_MOVE) {
            int i = Math.max(0, Math.min(grow.length - 1, (int) (e.getY() * grow.length / getHeight())));
            if (i != selected) {
                select(i);
                performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP);
                listener.onColor(i);
            }
        }
        return true;
    }
}
