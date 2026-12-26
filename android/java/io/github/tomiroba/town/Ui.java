package io.github.tomiroba.town;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.os.Build;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.DecelerateInterpolator;
import android.view.animation.OvershootInterpolator;
import android.widget.CompoundButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.SeekBar;
import android.widget.Switch;
import android.widget.TextView;

/** Small toolkit for the look of the interface: cream paper, ink text, brick accent. */
final class Ui {
    static final int INK = 0xFF35414B, SOFT = 0xFF7B858C, PAPER = 0xFFFBF6EC, LINE = 0xFFE9E0D0, ACCENT = 0xFFD9573F;

    interface OnFloat {
        void set(int percent);
    }

    interface OnToggle {
        void set(boolean on);
    }

    private final Context c;
    private final float density;

    Ui(Context c) {
        this.c = c;
        density = c.getResources().getDisplayMetrics().density;
    }

    int dp(float v) {
        return Math.round(v * density);
    }

    static GradientDrawable shape(int color, float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(radius);
        return d;
    }

    Drawable touchable(int color, float radiusDp) {
        float r = dp(radiusDp);
        return new RippleDrawable(ColorStateList.valueOf(0x22000000), shape(color, r), shape(-1, r));
    }

    /** Shrinks a little under the finger and springs back. */
    static void springy(View v) {
        v.setOnTouchListener((view, e) -> {
            if (e.getActionMasked() == MotionEvent.ACTION_DOWN) {
                view.animate().scaleX(0.9f).scaleY(0.9f).setDuration(80).setInterpolator(new DecelerateInterpolator());
            } else if (e.getActionMasked() == MotionEvent.ACTION_UP || e.getActionMasked() == MotionEvent.ACTION_CANCEL) {
                view.animate().scaleX(1).scaleY(1).setDuration(260).setInterpolator(new OvershootInterpolator(3));
            }
            return false;
        });
    }

    ImageView round(int icon, int label, View.OnClickListener l) {
        ImageView v = new ImageView(c);
        v.setImageResource(icon);
        v.setColorFilter(INK);
        v.setPadding(dp(11), dp(11), dp(11), dp(11));
        v.setBackground(touchable(0xF2FBF6EC, 24));
        v.setElevation(dp(3));
        v.setContentDescription(c.getString(label));
        v.setOnClickListener(l);
        springy(v);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(dp(46), dp(46));
        p.setMargins(dp(4), dp(5), dp(4), dp(5));
        v.setLayoutParams(p);
        return v;
    }

    TextView text(CharSequence s, float sp, int color, boolean bold) {
        TextView v = new TextView(c);
        v.setText(s);
        v.setTextSize(sp);
        v.setTextColor(color);
        if (bold) v.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        return v;
    }

    /** Picture with round corners. */
    ImageView picture() {
        ImageView v = new ImageView(c);
        v.setScaleType(ImageView.ScaleType.CENTER_CROP);
        v.setBackground(shape(LINE, dp(14)));
        v.setClipToOutline(true);
        return v;
    }

    TextView heading(int s) {
        TextView v = text(c.getString(s), 13, ACCENT, true);
        v.setPadding(0, dp(22), 0, dp(6));
        return v;
    }

    TextView button(CharSequence s, boolean primary, View.OnClickListener l) {
        TextView v = text(s, 15, primary ? 0xFFFFFFFF : INK, true);
        v.setGravity(Gravity.CENTER);
        v.setMinHeight(dp(46));
        v.setPadding(dp(16), dp(8), dp(16), dp(8));
        v.setBackground(touchable(primary ? ACCENT : LINE, 14));
        v.setOnClickListener(l);
        springy(v);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        p.setMargins(0, dp(5), 0, dp(5));
        v.setLayoutParams(p);
        return v;
    }

    /** Label on the left, current value on the right. */
    LinearLayout row(CharSequence label, CharSequence value, View.OnClickListener l) {
        LinearLayout r = new LinearLayout(c);
        r.setGravity(Gravity.CENTER_VERTICAL);
        r.setMinimumHeight(dp(48));
        r.addView(text(label, 16, INK, false), new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        TextView v = text(value, 15, SOFT, false);
        v.setPadding(dp(10), 0, 0, 0);
        r.addView(v);
        if (l != null) {
            r.setBackground(touchable(PAPER, 8));
            r.setOnClickListener(l);
        }
        return r;
    }

    View slider(int label, int value, OnFloat f) {
        LinearLayout r = new LinearLayout(c);
        r.setOrientation(LinearLayout.VERTICAL);
        TextView t = text(c.getString(label), 16, INK, false);
        t.setPadding(0, dp(10), 0, 0);
        r.addView(t);
        SeekBar s = new SeekBar(c);
        s.setMax(100);
        s.setProgress(value);
        s.setContentDescription(t.getText());
        s.setProgressTintList(ColorStateList.valueOf(ACCENT));
        s.setThumbTintList(ColorStateList.valueOf(ACCENT));
        s.setPadding(dp(10), dp(12), dp(10), dp(12));
        s.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
            @Override
            public void onProgressChanged(SeekBar bar, int p, boolean user) {
                if (user) f.set(p);
            }

            @Override
            public void onStartTrackingTouch(SeekBar bar) {}

            @Override
            public void onStopTrackingTouch(SeekBar bar) {}
        });
        r.addView(s, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        return r;
    }

    View toggle(int label, boolean on, OnToggle t) {
        Switch s = new Switch(c);
        s.setText(label);
        s.setTextSize(16);
        s.setTextColor(INK);
        s.setChecked(on);
        s.setMinHeight(dp(48));
        int[][] states = {{android.R.attr.state_checked}, {}};
        // Older versions use the accent colour of the theme.
        if (Build.VERSION.SDK_INT >= 23) {
            s.setThumbTintList(new ColorStateList(states, new int[] {ACCENT, 0xFFFFFFFF}));
            s.setTrackTintList(new ColorStateList(states, new int[] {0x88D9573F, 0xFFC9C2B4}));
        }
        s.setOnCheckedChangeListener((CompoundButton b, boolean v) -> t.set(v));
        return s;
    }
}
