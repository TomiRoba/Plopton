package io.github.tomiroba.town;

import android.annotation.SuppressLint;
import android.content.Context;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.VelocityTracker;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;
import android.widget.SeekBar;

/** Sheet on the right above the dimmed town. A tap beside it or a sideways swipe closes it. */
@SuppressLint("ViewConstructor")
final class Panel extends FrameLayout {
    private final View dim, sheet;
    private final int width;
    private final float slop, density;
    private final Runnable onClose;
    private VelocityTracker speed;
    private float downX, downY, from;
    private boolean dragging, blocked, closing;

    /** @param onClose called when the player closes the sheet, has to call {@link #leave} */
    Panel(Context c, View sheet, int width, Runnable onClose) {
        super(c);
        this.sheet = sheet;
        this.width = width;
        this.onClose = onClose;
        slop = ViewConfiguration.get(c).getScaledTouchSlop() * 1.3f;
        density = c.getResources().getDisplayMetrics().density;
        dim = new View(c);
        dim.setBackgroundColor(0x55203040);
        dim.setOnClickListener(v -> onClose.run());
        addView(dim);
        addView(sheet, new LayoutParams(width, ViewGroup.LayoutParams.MATCH_PARENT, Gravity.RIGHT));
    }

    void enter() {
        dim.setAlpha(0);
        dim.animate().alpha(1).setDuration(220);
        sheet.setTranslationX(width);
        settle();
    }

    private void settle() {
        dim.animate().alpha(1).setDuration(220);
        sheet.animate().translationX(0).setDuration(300).setInterpolator(new DecelerateInterpolator(2.4f)).withLayer();
    }

    /** Slides out from wherever the finger left it. The town gets all touches from now on. */
    void leave() {
        closing = true;
        dim.animate().alpha(0).setDuration(200);
        sheet.animate().translationX(width).setDuration(220).withLayer().withEndAction(() -> {
            ViewGroup parent = (ViewGroup) getParent();
            if (parent != null) parent.removeView(this);
        });
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent e) {
        if (closing) return false;
        if (speed == null) speed = VelocityTracker.obtain();
        speed.addMovement(e);
        boolean used = super.dispatchTouchEvent(e);
        int a = e.getActionMasked();
        if (speed != null && (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_CANCEL)) {
            speed.recycle();
            speed = null;
        }
        return used;
    }

    @Override
    public boolean onInterceptTouchEvent(MotionEvent e) {
        if (e.getActionMasked() == MotionEvent.ACTION_DOWN) {
            downX = e.getX();
            downY = e.getY();
            dragging = false;
            blocked = onSlider(this, downX, downY);
        } else if (e.getActionMasked() == MotionEvent.ACTION_MOVE && !blocked) {
            float dx = Math.abs(e.getX() - downX), dy = Math.abs(e.getY() - downY);
            if (dx > slop && dx > dy * 1.4f) {
                dragging = true;
                sheet.animate().cancel();
                dim.animate().cancel();
                downX = e.getX();
                from = sheet.getTranslationX();
            } else if (dy > slop) {
                // The list scrolls, leave it alone until the finger is up.
                blocked = true;
            }
        }
        return dragging;
    }

    @SuppressLint("ClickableViewAccessibility")
    @Override
    public boolean onTouchEvent(MotionEvent e) {
        if (!dragging) return true;
        float x = from + e.getX() - downX;
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_MOVE:
                sheet.setTranslationX(Math.max(0, Math.min(width, x)));
                dim.setAlpha(Math.max(0, 1 - Math.abs(x) / width));
                break;
            case MotionEvent.ACTION_UP:
                speed.computeCurrentVelocity(1000);
                float v = speed.getXVelocity();
                // A swipe to either side closes, unless the finger turned back.
                boolean far = Math.abs(x) > width * 0.3f, fast = Math.abs(v) > 500 * density && v * x > 0;
                boolean back = Math.abs(v) > 500 * density && v * x < 0;
                dragging = false;
                if ((far || fast) && !back) onClose.run();
                else settle();
                break;
            case MotionEvent.ACTION_CANCEL:
                dragging = false;
                settle();
                break;
            default:
                break;
        }
        return true;
    }

    /** Sliders need sideways moves for themselves. */
    private static boolean onSlider(View v, float x, float y) {
        if (v instanceof SeekBar) return true;
        if (!(v instanceof ViewGroup)) return false;
        ViewGroup g = (ViewGroup) v;
        for (int i = g.getChildCount() - 1; i >= 0; i--) {
            View k = g.getChildAt(i);
            float kx = x + g.getScrollX() - k.getX(), ky = y + g.getScrollY() - k.getY();
            if (kx >= 0 && ky >= 0 && kx < k.getWidth() && ky < k.getHeight()) return onSlider(k, kx, ky);
        }
        return false;
    }
}
