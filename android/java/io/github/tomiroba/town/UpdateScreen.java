package io.github.tomiroba.town;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Shader;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Full screen shown while an update loads: a town grows out of the sea with the progress. */
@SuppressLint("ViewConstructor")
final class UpdateScreen extends FrameLayout {
    private final Scene scene;
    private final TextView title, status, later;
    private boolean closing;

    UpdateScreen(Context c, Ui ui, String version, Runnable onLater) {
        super(c);
        setClickable(true);
        scene = new Scene(c);
        addView(scene, new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        LinearLayout box = new LinearLayout(c);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setGravity(Gravity.CENTER_HORIZONTAL);
        title = ui.text(c.getString(R.string.update_title, version), 24, Ui.DARK, true);
        title.setGravity(Gravity.CENTER);
        status = ui.text(c.getString(R.string.update_loading, 0), 16, Ui.DARK, false);
        status.setGravity(Gravity.CENTER);
        status.setPadding(0, ui.dp(8), 0, 0);
        box.addView(title);
        box.addView(status);
        LayoutParams top = new LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP);
        top.setMargins(ui.dp(24), ui.dp(72), ui.dp(24), 0);
        addView(box, top);
        later = ui.button(c.getString(R.string.later), false, v -> onLater.run());
        LayoutParams bottom = new LayoutParams(ui.dp(220), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        bottom.setMargins(0, 0, 0, ui.dp(40));
        addView(later, bottom);
        setAlpha(0);
        animate().alpha(1).setDuration(350);
    }

    void progress(float p) {
        scene.goal = p;
        status.setText(getContext().getString(R.string.update_loading, Math.round(p * 100)));
    }

    void message(int text) {
        scene.goal = 1;
        status.setText(text);
    }

    void close() {
        if (closing) return;
        closing = true;
        animate().alpha(0).setDuration(250).withEndAction(() -> {
            ViewGroup p = (ViewGroup) getParent();
            if (p != null) p.removeView(this);
        });
    }

    private static final class Scene extends View {
        private static final int[] WALLS = {0xFFE4573D, 0xFFF6BE4B, 0xFF6CC3C9, 0xFFF4EFE4, 0xFFE58FA8, 0xFF5C9CD6, 0xFFB9CF63};
        private static final int[] ROOFS = {0xFF9C4A3C, 0xFFC96F3B, 0xFF4A7387, 0xFFC2583F, 0xFF9A5068, 0xFF4A5F8C, 0xFF7F6A3F};
        private static final int[] FLOORS = {1, 3, 2, 4, 2, 5, 3, 1, 2};
        private static final int BLOCKS = 23;

        final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        final Path path = new Path();
        final long start = SystemClock.uptimeMillis();
        final float[] born = new float[BLOCKS];
        float goal, shown, time;
        Shader sky;

        Scene(Context c) {
            super(c);
        }

        @Override
        protected void onSizeChanged(int w, int h, int ow, int oh) {
            sky = new LinearGradient(0, 0, 0, h * 0.7f, 0xFF9CCBEA, 0xFFFFE9D2, Shader.TileMode.CLAMP);
        }

        @Override
        protected void onDraw(Canvas c) {
            float now = (SystemClock.uptimeMillis() - start) / 1000f;
            float dt = Math.min(now - time, 0.05f);
            time = now;
            shown += (goal - shown) * Math.min(1, dt * 5);
            int w = getWidth(), h = getHeight();
            float sea = h * 0.70f;
            paint.setShader(sky);
            c.drawRect(0, 0, w, h, paint);
            paint.setShader(null);
            float u = Math.min(w / 11f, h / 13f);
            float left = w / 2f - FLOORS.length * u / 2;

            int index = 0;
            // Lower storeys come first, so the town grows evenly.
            for (int level = 0; level < 5; level++) {
                for (int x = 0; x < FLOORS.length; x++) {
                    if (FLOORS[x] <= level) continue;
                    boolean there = shown * BLOCKS + 0.4f > index;
                    born[index] = there ? Math.min(1, born[index] + dt * 1.8f) : 0;
                    float k = born[index];
                    if (k > 0) house(c, left + (x + 0.5f) * u, sea - u * 0.3f - level * u * 0.9f, u, spring(k), x, crown(x, level, index));
                    index++;
                }
            }
            paint.setColor(0xFFCFC4B2);
            c.drawRect(left - u * 0.3f, sea - u * 0.3f, left + (FLOORS.length + 0.3f) * u, sea + u * 0.3f, paint);
            wave(c, sea, u * 0.10f, 0xFF7FC0D3, 1.1f, w, h);
            wave(c, sea + u * 0.5f, u * 0.13f, 0xFF6BB2C9, -0.8f, w, h);
            wave(c, sea + u * 1.2f, u * 0.16f, 0xFF5AA3BE, 0.6f, w, h);
            postInvalidateOnAnimation();
        }

        /** The roof belongs to the highest block that exists already. */
        private boolean crown(int x, int level, int index) {
            if (level + 1 >= FLOORS[x]) return true;
            int next = 0;
            for (int l = 0; l <= level + 1; l++) {
                for (int i = 0; i < FLOORS.length; i++) {
                    if (FLOORS[i] <= l) continue;
                    if (l == level + 1 && i == x) return born[next] == 0;
                    next++;
                }
            }
            return true;
        }

        private static float spring(float k) {
            return (float) (1 - Math.exp(-6 * k) * Math.cos(13 * k));
        }

        private void house(Canvas c, float x, float y, float u, float s, int color, boolean roof) {
            float hw = u * 0.48f * (2 - s), hh = u * 0.9f * s;
            paint.setColor(WALLS[color % WALLS.length]);
            c.drawRect(x - hw, y - hh, x + hw, y + 1, paint);
            paint.setColor(0xFFF8F3E6);
            c.drawRect(x - u * 0.17f, y - hh * 0.74f, x + u * 0.17f, y - hh * 0.28f, paint);
            paint.setColor(0xFF45586B);
            c.drawRect(x - u * 0.12f, y - hh * 0.69f, x + u * 0.12f, y - hh * 0.33f, paint);
            if (roof) {
                paint.setColor(ROOFS[color % ROOFS.length]);
                path.rewind();
                path.moveTo(x - hw * 1.15f, y - hh);
                path.lineTo(x, y - hh - u * 0.55f * s);
                path.lineTo(x + hw * 1.15f, y - hh);
                path.close();
                c.drawPath(path, paint);
            }
        }

        private void wave(Canvas c, float y, float size, int color, float speed, int w, int h) {
            paint.setColor(color);
            path.rewind();
            path.moveTo(0, h);
            float length = w / 3f;
            for (int i = 0; i <= 32; i++) {
                float x = w * i / 32f;
                path.lineTo(x, y + size * (float) Math.sin(x / length * 2 * Math.PI + time * speed * 2));
            }
            path.lineTo(w, h);
            path.close();
            c.drawPath(path, paint);
        }
    }
}
