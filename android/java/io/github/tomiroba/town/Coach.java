package io.github.tomiroba.town;

import android.annotation.SuppressLint;
import android.content.res.Configuration;
import android.content.res.Resources;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.DecelerateInterpolator;
import android.view.animation.OvershootInterpolator;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Card which explains one lesson of the tutorial while the game shows where to tap. */
@SuppressLint("ViewConstructor")
final class Coach extends FrameLayout {
    static final int[] PICTURES = {
        R.drawable.lesson_0, R.drawable.lesson_1, R.drawable.lesson_2, R.drawable.lesson_3, R.drawable.lesson_4, R.drawable.lesson_5,
        R.drawable.lesson_6, R.drawable.lesson_7, R.drawable.lesson_8, R.drawable.lesson_9, R.drawable.lesson_10, R.drawable.lesson_11,
        R.drawable.lesson_12, R.drawable.lesson_13, R.drawable.lesson_14, R.drawable.lesson_15
    };
    static final int COUNT = PICTURES.length;
    /** The tutorial ends here, everything after it waits to be discovered. */
    static final int BASICS = 11;

    interface Listener {
        /** The lesson which the game should teach now, -1 for none. */
        void onLesson(int lesson);
        void onFinished(boolean everything);
    }

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Listener listener;
    private final Ui ui;
    private final LinearLayout card;
    private final ImageView picture, done;
    private final TextView title, text, count;
    private final String[] titles, texts;
    private final Runnable advance = this::next;
    private boolean single;
    private int known, lesson = -1;

    Coach(android.content.Context c, Ui ui, Listener listener) {
        super(c);
        this.ui = ui;
        this.listener = listener;
        titles = getResources().getStringArray(R.array.lesson_titles);
        texts = getResources().getStringArray(R.array.lesson_texts);

        card = new LinearLayout(c);
        card.setGravity(Gravity.CENTER_VERTICAL);
        card.setPadding(ui.dp(10), ui.dp(10), ui.dp(4), ui.dp(10));
        card.setBackground(Ui.shape(Ui.fade(Ui.PAPER, 0xF7), ui.dp(20)));
        card.setElevation(ui.dp(4));
        // Taps on the card must not build something behind it.
        card.setClickable(true);

        FrameLayout frame = new FrameLayout(c);
        picture = ui.picture();
        frame.addView(picture);
        done = new ImageView(c);
        done.setImageResource(R.drawable.ic_check);
        done.setPadding(ui.dp(14), ui.dp(14), ui.dp(14), ui.dp(14));
        done.setBackground(Ui.shape(0xE66FB56A, ui.dp(14)));
        done.setVisibility(GONE);
        frame.addView(done);
        card.addView(frame, new LinearLayout.LayoutParams(ui.dp(76), ui.dp(76)));

        LinearLayout words = new LinearLayout(c);
        words.setOrientation(LinearLayout.VERTICAL);
        words.setPadding(ui.dp(12), 0, 0, 0);
        LinearLayout head = new LinearLayout(c);
        head.setGravity(Gravity.CENTER_VERTICAL);
        title = ui.text("", 16, Ui.INK, true);
        count = ui.text("", 12, Ui.SOFT, false);
        count.setPadding(ui.dp(8), 0, 0, 0);
        head.addView(title);
        head.addView(count);
        words.addView(head);
        text = ui.text("", 14, Ui.INK, false);
        text.setLineSpacing(ui.dp(1), 1);
        words.addView(text);
        TextView skip = ui.text(getResources().getString(R.string.skip), 14, Ui.ACCENT, true);
        skip.setPadding(0, ui.dp(8), ui.dp(16), ui.dp(4));
        skip.setOnClickListener(v -> skip());
        words.addView(skip);
        card.addView(words, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));

        ImageView close = new ImageView(c);
        close.setImageResource(R.drawable.ic_close);
        close.setColorFilter(Ui.SOFT);
        close.setPadding(ui.dp(11), ui.dp(11), ui.dp(11), ui.dp(11));
        close.setContentDescription(getResources().getString(R.string.close));
        close.setOnClickListener(v -> finish(false));
        LinearLayout.LayoutParams x = new LinearLayout.LayoutParams(ui.dp(40), ui.dp(40));
        x.gravity = Gravity.TOP;
        card.addView(close, x);
        addView(card);
        setVisibility(GONE);
        place();
    }

    boolean single() {
        return single;
    }

    int lesson() {
        return lesson;
    }

    /** @param only teach nothing but this lesson */
    void start(int known, int lesson, boolean only) {
        handler.removeCallbacks(advance);
        this.known = known;
        single = only;
        show(lesson);
    }

    /** Called for everything the player did for the first time. */
    void learned(int what) {
        known |= 1 << what;
        if (what != lesson) return;
        done.setVisibility(VISIBLE);
        done.setAlpha(0f);
        done.setScaleX(0.4f);
        done.setScaleY(0.4f);
        done.animate().alpha(1).scaleX(1).scaleY(1).setDuration(320).setInterpolator(new OvershootInterpolator(2.4f));
        handler.removeCallbacks(advance);
        handler.postDelayed(advance, 1500);
    }

    private void skip() {
        handler.removeCallbacks(advance);
        known |= 1 << lesson;
        next();
    }

    private void next() {
        int l = lesson + 1;
        while (l < BASICS && (known >> l & 1) == 1) l++;
        if (single || l >= BASICS) finish(!single);
        else show(l);
    }

    private void show(int l) {
        lesson = l;
        done.animate().cancel();
        done.setVisibility(GONE);
        picture.setImageResource(PICTURES[l]);
        title.setText(titles[l]);
        text.setText(texts[l]);
        count.setText(single ? "" : (l + 1) + "/" + BASICS);
        setVisibility(VISIBLE);
        card.setAlpha(0f);
        card.setTranslationY(ui.dp(24));
        card.animate().alpha(1).translationY(0).setDuration(320).setInterpolator(new DecelerateInterpolator(2)).withEndAction(null);
        listener.onLesson(l);
    }

    private void finish(boolean everything) {
        handler.removeCallbacks(advance);
        lesson = -1;
        card.animate().alpha(0).translationY(ui.dp(24)).setDuration(220).withEndAction(() -> setVisibility(GONE));
        listener.onLesson(-1);
        listener.onFinished(everything);
    }

    void release() {
        handler.removeCallbacks(advance);
    }

    /** Above the tools on upright screens, left of them on wide ones. */
    void place() {
        Resources r = getResources();
        boolean wide = r.getConfiguration().orientation == Configuration.ORIENTATION_LANDSCAPE;
        int screen = r.getDisplayMetrics().widthPixels;
        int room = screen - ui.dp(wide ? 66 + 190 : 66 + 10);
        LayoutParams p = new LayoutParams(Math.min(room, ui.dp(400)), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | (wide ? Gravity.LEFT : Gravity.RIGHT));
        p.setMargins(ui.dp(wide ? 66 : 0), 0, ui.dp(wide ? 0 : 10), ui.dp(wide ? 12 : 78));
        card.setLayoutParams(p);
    }
}
