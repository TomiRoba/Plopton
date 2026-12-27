package io.github.tomiroba.town;

import android.annotation.SuppressLint;
import android.content.Context;
import android.content.res.ColorStateList;
import android.net.Uri;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;

/** Card over the game while a film is made, and afterwards the way to share it. */
@SuppressLint("ViewConstructor")
final class FilmScreen extends FrameLayout {
    interface Listener {
        void onCancel();
        void onShare(Uri uri);
        void onClose();
    }

    private final TextView title, main, second;
    private final ProgressBar bar;
    private final Listener listener;

    FilmScreen(Context c, Ui ui, Listener listener) {
        super(c);
        this.listener = listener;
        // Nothing can be built meanwhile.
        setClickable(true);
        LinearLayout card = new LinearLayout(c);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(ui.dp(20), ui.dp(16), ui.dp(20), ui.dp(14));
        card.setBackground(Ui.shape(Ui.fade(Ui.PAPER, 0xF7), ui.dp(20)));
        card.setElevation(ui.dp(4));
        title = ui.text(c.getString(R.string.film_making, 0), 17, Ui.INK, true);
        title.setGravity(Gravity.CENTER);
        card.addView(title);
        bar = new ProgressBar(c, null, android.R.attr.progressBarStyleHorizontal);
        bar.setMax(1000);
        bar.setProgressTintList(ColorStateList.valueOf(Ui.ACCENT));
        LinearLayout.LayoutParams b = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ui.dp(22));
        b.setMargins(0, ui.dp(6), 0, ui.dp(4));
        card.addView(bar, b);
        main = ui.button(c.getString(R.string.share), true, null);
        main.setVisibility(GONE);
        card.addView(main);
        second = ui.button(c.getString(R.string.cancel), false, v -> listener.onCancel());
        card.addView(second);
        int room = getResources().getDisplayMetrics().widthPixels - ui.dp(32);
        LayoutParams p = new LayoutParams(Math.min(room, ui.dp(380)), ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        p.setMargins(0, 0, 0, ui.dp(28));
        addView(card, p);
        card.setTranslationY(ui.dp(40));
        card.setAlpha(0);
        card.animate().alpha(1).translationY(0).setDuration(300);
    }

    void progress(float p) {
        title.setText(getResources().getString(R.string.film_making, Math.round(p * 100)));
        bar.setProgress(Math.round(p * 1000));
    }

    void done(Uri uri) {
        title.setText(R.string.film_saved);
        bar.setVisibility(GONE);
        main.setVisibility(VISIBLE);
        main.setOnClickListener(v -> listener.onShare(uri));
        second.setText(R.string.close);
        second.setOnClickListener((View v) -> listener.onClose());
    }
}
