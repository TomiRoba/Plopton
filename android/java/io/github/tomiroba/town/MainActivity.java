package io.github.tomiroba.town;

import android.Manifest;
import android.annotation.SuppressLint;
import android.annotation.TargetApi;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.content.res.Resources;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.view.Gravity;
import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.OutputStream;
import java.util.Calendar;
import java.util.Collections;
import java.util.Locale;

public final class MainActivity extends Activity implements GameView.Listener {
    private static final String[] LANGUAGES = {
        "", "en", "ru", "uk", "ja", "ko", "zh-CN", "zh-TW", "es", "pt", "fr", "de", "it", "pl", "tr", "id", "hi"
    };
    /** Countries where summer is in January. */
    private static final String SOUTH = "AR AU BO BR BW CL FJ LS MG MU MZ NA NZ PE PY SZ UY VU ZA ZM ZW";
    private static final int[] QUALITY = {R.string.auto, R.string.low, R.string.medium, R.string.high, R.string.ultra};

    private final Handler handler = new Handler(Looper.getMainLooper());
    private SharedPreferences prefs;
    private Towns towns;
    private Sound sound;
    private Ui ui;
    private GameView game;
    private FrameLayout root, hud;
    private PaletteView palette;
    private ImageView undo, redo, eraser, show;
    private View curtain;
    private Intro intro;
    private Film film;
    private FilmScreen filmScreen;
    private Panel sheet;
    private ScrollView sheetScroll;
    private Coach coach;
    private Updater updater;
    private UpdateScreen updateScreen;
    private boolean askedForUpdate, erasing;
    private volatile String town;

    private final Runnable autosave = new Runnable() {
        @Override
        public void run() {
            game.run(() -> saveIfNeeded());
            handler.postDelayed(this, 4000);
        }
    };

    // ---- life cycle -----------------------------------------------------

    @Override
    protected void attachBaseContext(Context base) {
        String lang = base.getSharedPreferences("town", MODE_PRIVATE).getString("lang", "");
        if (!lang.isEmpty()) {
            Configuration c = new Configuration(base.getResources().getConfiguration());
            c.setLocale(Locale.forLanguageTag(lang));
            base = base.createConfigurationContext(c);
        }
        super.attachBaseContext(base);
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("town", MODE_PRIVATE);
        towns = new Towns(this, prefs);
        sound = new Sound(this, prefs);
        ui = new Ui(this);
        Ui.theme(prefs.getInt("theme", 0));
        town = towns.current();

        int tier = prefs.getInt("quality", -1);
        int step = prefs.getInt("step", 1);
        Native.quality(tier, step);
        Native.color(prefs.getInt("color", 0));
        Native.day(prefs.getInt("day", 42) / 100f, true);
        Native.seed((int) System.currentTimeMillis());
        applyWorld(true);
        // The native game outlives the activity, load only what it does not have yet.
        if (Native.blocks() == 0) {
            byte[] data = towns.load(town);
            if (data != null) Native.load(data);
        }

        root = new FrameLayout(this);
        game = new GameView(this, this, tier != 0 && step < 5);
        game.saver = prefs.getBoolean("saver", true);
        root.addView(game);
        hud = new FrameLayout(this);
        root.addView(hud);
        buildHud();
        curtain = new View(this);
        curtain.setBackgroundColor(getResources().getColor(R.color.sky));
        root.addView(curtain);
        if (state == null && Intro.wanted(this)) playIntro();
        setContentView(root);
        root.addOnLayoutChangeListener((v, l, t, r, b, ol, ot, or, ob) -> {
            if (r - l != or - ol || b - t != ob - ot) guardEdges();
        });
        fullscreen();
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            applyInsets(insets);
            return insets;
        });

        // Beginners are taught at once, a started tutorial goes on after a break.
        int lesson = prefs.getInt("lesson", Native.blocks() == 0 ? 0 : -1);
        if (lesson >= 0) coach.start(prefs.getInt("known", 0), lesson, false);
        else game.run(() -> Native.teach(prefs.getInt("known", 0), -1));

        updater = new Updater(this, new UpdateListener());
        if (state == null) {
            String version = Updater.version(this);
            String before = prefs.getString("version", version);
            prefs.edit().putString("version", version).apply();
            if (!before.equals(version)) toast(getString(R.string.updated_to, version));
            if (prefs.getBoolean("updates", true)) updater.start();
        }
    }

    private void playIntro() {
        curtain.setVisibility(View.GONE);
        intro = new Intro(this, Build.VERSION.SDK_INT >= 31, () -> {
            root.removeView(intro);
            intro = null;
        });
        root.addView(intro);
        if (Build.VERSION.SDK_INT >= 31) SystemSplash.handOver(this);
    }

    /** Android 12 and newer show the logo themselves, the intro takes over exactly there. */
    @TargetApi(31)
    private static final class SystemSplash {
        static void handOver(MainActivity a) {
            a.getSplashScreen().setOnExitAnimationListener(splash -> {
                View icon = splash.getIconView();
                if (a.intro != null) {
                    if (icon == null || icon.getWidth() == 0) {
                        a.intro.begin(0, 0, 0);
                    } else {
                        int[] at = new int[2], root = new int[2];
                        icon.getLocationInWindow(at);
                        a.root.getLocationInWindow(root);
                        a.intro.begin(icon.getWidth(),
                                at[0] - root[0] + (icon.getWidth() - a.root.getWidth()) / 2f,
                                at[1] - root[1] + (icon.getHeight() - a.root.getHeight()) / 2f);
                    }
                }
                splash.remove();
            });
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        game.onResume();
        applyWorld(false);
        sound.resume();
        handler.postDelayed(autosave, 4000);
    }

    /** The calendar may have moved on since the last time. */
    @SuppressWarnings("deprecation")
    private int season() {
        int s = prefs.getInt("season", 0);
        if (s > 0) return s - 1;
        int month = Calendar.getInstance().get(Calendar.MONTH);
        // Of the phone, a language chosen in the game has no country.
        String country = Resources.getSystem().getConfiguration().locale.getCountry();
        if (country.length() == 2 && SOUTH.contains(country)) month += 6;
        // December to February is winter, March begins spring.
        return (month + 10) % 12 / 3;
    }

    private void applyWorld(boolean now) {
        final int season = season(), weather = prefs.getInt("weather", 0);
        final boolean festive = prefs.getBoolean("festive", true);
        if (now) Native.world(season, weather, festive, true);
        else game.run(() -> Native.world(season, weather, festive, false));
    }

    @Override
    protected void onPause() {
        if (film != null) film.cancel();
        handler.removeCallbacks(autosave);
        game.onPause();
        sound.pause();
        saveIfNeeded();
        prefs.edit().putInt("step", Native.step()).apply();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        updater.release();
        coach.release();
        sound.release();
        super.onDestroy();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) fullscreen();
    }

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        if (filmScreen != null) {
            if (film != null) film.cancel();
            else closeFilm();
        } else if (sheet != null) {
            closeSheet();
        } else if (hud.getVisibility() != View.VISIBLE) {
            showHud(true);
        } else {
            super.onBackPressed();
        }
    }

    private void saveIfNeeded() {
        if (Native.unsaved()) towns.save(town, Native.save());
    }

    @SuppressWarnings("deprecation")
    private void fullscreen() {
        root.setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
                | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams p = getWindow().getAttributes();
            p.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(p);
        }
    }

    /** Swipes from the edges turn the town. They mean "back" only while a panel is open. */
    private void guardEdges() {
        if (Build.VERSION.SDK_INT < 29) return;
        Rect all = new Rect(0, 0, root.getWidth(), root.getHeight());
        root.setSystemGestureExclusionRects(sheet == null ? Collections.singletonList(all) : Collections.emptyList());
    }

    /** Keeps the buttons away from the camera hole. */
    private void applyInsets(WindowInsets insets) {
        if (Build.VERSION.SDK_INT < 28) return;
        android.view.DisplayCutout cut = insets.getDisplayCutout();
        Rect r = cut == null ? new Rect() : new Rect(cut.getSafeInsetLeft(), cut.getSafeInsetTop(), cut.getSafeInsetRight(), cut.getSafeInsetBottom());
        hud.setPadding(r.left, r.top, r.right, r.bottom);
    }

    // ---- interface ------------------------------------------------------

    private void buildHud() {
        int wrap = ViewGroup.LayoutParams.WRAP_CONTENT, fill = ViewGroup.LayoutParams.MATCH_PARENT;
        palette = new PaletteView(this, Native.palette(), prefs.getInt("color", 0), new PaletteView.Listener() {
            @Override
            public void onColor(int index) {
                prefs.edit().putInt("color", index).apply();
                erasing = false;
                tintEraser();
                sound.click();
                game.run(() -> Native.color(index));
            }

            @Override
            public void onDrag(MotionEvent e) {
                MotionEvent copy = MotionEvent.obtain(e);
                copy.offsetLocation(palette.getLeft() + hud.getLeft(), palette.getTop() + hud.getTop());
                game.onTouchEvent(copy);
                copy.recycle();
            }
        });
        hud.addView(palette, paletteSize());

        LinearLayout top = new LinearLayout(this);
        top.addView(ui.round(R.drawable.ic_guide, R.string.guide, v -> openGuide()));
        top.addView(ui.round(R.drawable.ic_photo, R.string.photo, v -> photo()));
        top.addView(ui.round(R.drawable.ic_hide, R.string.hide_ui, v -> showHud(false)));
        top.addView(ui.round(R.drawable.ic_towns, R.string.towns, v -> openTowns()));
        top.addView(ui.round(R.drawable.ic_settings, R.string.settings, v -> openSettings()));
        FrameLayout.LayoutParams t = new FrameLayout.LayoutParams(wrap, wrap, Gravity.TOP | Gravity.RIGHT);
        t.setMargins(0, ui.dp(8), ui.dp(8), 0);
        hud.addView(top, t);

        LinearLayout tools = new LinearLayout(this);
        undo = ui.round(R.drawable.ic_undo, R.string.undo, v -> game.run(Native::undo));
        redo = ui.round(R.drawable.ic_redo, R.string.redo, v -> game.run(Native::redo));
        eraser = ui.round(R.drawable.ic_erase, R.string.erase, v -> toggleEraser());
        tools.addView(undo);
        tools.addView(redo);
        tools.addView(eraser);
        FrameLayout.LayoutParams b = new FrameLayout.LayoutParams(wrap, wrap, Gravity.BOTTOM | Gravity.RIGHT);
        b.setMargins(0, 0, ui.dp(8), ui.dp(12));
        hud.addView(tools, b);
        onStateChanged(false, false);

        show = ui.round(R.drawable.ic_show, R.string.show_ui, v -> showHud(true));
        show.setVisibility(View.GONE);
        FrameLayout.LayoutParams s = new FrameLayout.LayoutParams(ui.dp(46), ui.dp(46), Gravity.TOP | Gravity.RIGHT);
        s.setMargins(0, ui.dp(13), ui.dp(13), 0);
        // Below the curtain, also when a new theme builds it again.
        root.addView(show, 2, s);

        coach = new Coach(this, ui, new Coach.Listener() {
            @Override
            public void onLesson(int lesson) {
                // Only the whole tutorial goes on after a restart.
                prefs.edit().putInt("lesson", coach.single() ? -1 : lesson).apply();
                final int known = prefs.getInt("known", 0) & (lesson < 0 ? -1 : ~(1 << lesson));
                game.run(() -> Native.teach(known, lesson));
            }

            @Override
            public void onFinished(boolean everything) {
                if (everything) toast(getString(R.string.tutorial_done));
            }
        });
        hud.addView(coach, new FrameLayout.LayoutParams(fill, fill));
        hud.setLayoutParams(new FrameLayout.LayoutParams(fill, fill));
    }

    private FrameLayout.LayoutParams paletteSize() {
        int height = getResources().getDisplayMetrics().heightPixels;
        return new FrameLayout.LayoutParams(ui.dp(58), Math.min(ui.dp(570), height - ui.dp(28)), Gravity.LEFT | Gravity.CENTER_VERTICAL);
    }

    /** Turning the screen keeps the game and a running update alive. */
    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        closeSheet();
        palette.setLayoutParams(paletteSize());
        coach.place();
    }

    private void toggleEraser() {
        erasing = !erasing;
        sound.click();
        tintEraser();
        final int color = prefs.getInt("color", 0);
        palette.select(erasing ? -1 : color);
        final boolean on = erasing;
        game.run(() -> Native.erase(on));
    }

    private void tintEraser() {
        eraser.setBackground(ui.touchable(erasing ? Ui.ACCENT : Ui.fade(Ui.PAPER, 0xF2), 24));
        eraser.setColorFilter(erasing ? 0xFFFFFFFF : Ui.INK);
    }

    private void showHud(boolean on) {
        if (on) {
            hud.setVisibility(View.VISIBLE);
            hud.animate().alpha(1).setDuration(200).withEndAction(null);
            show.setVisibility(View.GONE);
        } else {
            hud.animate().alpha(0).setDuration(200).withEndAction(() -> {
                hud.setVisibility(View.INVISIBLE);
                show.setVisibility(View.VISIBLE);
                show.setAlpha(0);
                show.animate().alpha(0.45f).setDuration(300);
            });
        }
    }

    private LinearLayout openSheet(int title) {
        return openSheet(title, true);
    }

    private LinearLayout openSheet(int title, boolean animated) {
        LinearLayout list = new LinearLayout(this);
        list.setOrientation(LinearLayout.VERTICAL);
        list.setPadding(ui.dp(20), ui.dp(18), ui.dp(20), ui.dp(28));
        LinearLayout head = new LinearLayout(this);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(ui.text(getString(title), 22, Ui.INK, true), new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        ImageView close = ui.round(R.drawable.ic_close, R.string.close, v -> closeSheet());
        close.setElevation(0);
        head.addView(close);
        list.addView(head);

        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(Ui.PAPER);
        scroll.setClickable(true);
        scroll.setElevation(ui.dp(12));
        scroll.setPadding(0, hud.getPaddingTop(), hud.getPaddingRight(), 0);
        scroll.addView(list);

        removeSheet();
        int screen = getResources().getDisplayMetrics().widthPixels;
        int width = Math.min(ui.dp(360), screen * 88 / 100) + hud.getPaddingRight();
        sheetScroll = scroll;
        sheet = new Panel(this, scroll, width, this::closeSheet);
        root.addView(sheet);
        guardEdges();
        if (animated) {
            sheet.enter();
            sound.click();
        }
        return list;
    }

    private void closeSheet() {
        if (sheet == null) return;
        sheet.leave();
        sheet = null;
        guardEdges();
    }

    private void removeSheet() {
        if (sheet == null) return;
        root.removeView(sheet);
        sheet = null;
        guardEdges();
    }

    /** Builds the interface again in new colours, the town goes on and the settings stay open. */
    private void changeTheme(int index) {
        prefs.edit().putInt("theme", index).apply();
        Ui.theme(index);
        sound.click();
        final int scrolled = sheetScroll.getScrollY();
        int lesson = coach.lesson();
        boolean single = coach.single(), canUndo = undo.isEnabled(), canRedo = redo.isEnabled();
        coach.release();
        View old = hud;
        root.removeView(old);
        root.removeView(show);
        hud = new FrameLayout(this);
        hud.setPadding(old.getPaddingLeft(), old.getPaddingTop(), old.getPaddingRight(), old.getPaddingBottom());
        root.addView(hud, 1);
        buildHud();
        onStateChanged(canUndo, canRedo);
        tintEraser();
        if (erasing) palette.select(-1);
        if (lesson >= 0) coach.start(prefs.getInt("known", 0), lesson, single);
        openSettings(false);
        final ScrollView s = sheetScroll;
        s.post(() -> s.scrollTo(0, scrolled));
    }

    private void openSettings() {
        openSettings(true);
    }

    private void openSettings(boolean animated) {
        LinearLayout l = openSheet(R.string.settings, animated);
        l.addView(ui.slider(R.string.time_of_day, prefs.getInt("day", 42), v -> {
            prefs.edit().putInt("day", v).apply();
            sound.setDay(v);
            game.run(() -> Native.day(v / 100f, false));
        }));
        String[] seasons = getResources().getStringArray(R.array.season_names);
        String[] weathers = getResources().getStringArray(R.array.weather_names);
        l.addView(ui.row(getString(R.string.season), seasons[prefs.getInt("season", 0)], v -> choose(R.string.season, seasons, "season")));
        l.addView(ui.row(getString(R.string.weather), weathers[prefs.getInt("weather", 0)], v -> choose(R.string.weather, weathers, "weather")));
        l.addView(ui.toggle(R.string.festive, prefs.getBoolean("festive", true), on -> {
            prefs.edit().putBoolean("festive", on).apply();
            applyWorld(false);
        }));

        l.addView(ui.heading(R.string.theme));
        l.addView(ui.themes(getResources().getStringArray(R.array.theme_names), prefs.getInt("theme", 0), this::changeTheme));

        l.addView(ui.heading(R.string.sound));
        l.addView(ui.slider(R.string.effects, prefs.getInt("sound", 80), v -> {
            prefs.edit().putInt("sound", v).apply();
            sound.setVolume(v / 100f);
        }));
        l.addView(ui.slider(R.string.music, prefs.getInt("music", 45), v -> {
            prefs.edit().putInt("music", v).apply();
            sound.setMusic(v / 100f);
        }));
        l.addView(ui.slider(R.string.sea, prefs.getInt("ambience", 50), v -> {
            prefs.edit().putInt("ambience", v).apply();
            sound.setAmbience(v / 100f);
        }));
        l.addView(ui.toggle(R.string.vibration, prefs.getBoolean("vibrate", true), on -> prefs.edit().putBoolean("vibrate", on).apply()));

        l.addView(ui.heading(R.string.graphics));
        int tier = prefs.getInt("quality", -1);
        l.addView(ui.row(getString(R.string.quality), getString(QUALITY[tier + 1]), v -> chooseQuality()));
        l.addView(ui.toggle(R.string.battery_saver, prefs.getBoolean("saver", true), on -> {
            prefs.edit().putBoolean("saver", on).apply();
            game.saver = on;
        }));

        l.addView(ui.heading(R.string.general));
        l.addView(ui.row(getString(R.string.language), languageName(prefs.getString("lang", "")), v -> chooseLanguage()));
        l.addView(ui.toggle(R.string.auto_update, prefs.getBoolean("updates", true), on -> prefs.edit().putBoolean("updates", on).apply()));
        l.addView(ui.row(getString(R.string.version), Updater.version(this), null));
        l.addView(ui.button(getString(R.string.check_updates), false, v -> {
            askedForUpdate = true;
            updater.start();
        }));
        l.addView(ui.button(getString(R.string.source_code), false, v -> browse(getString(R.string.source_url))));
    }

    private void choose(int title, String[] names, String key) {
        dialog().setTitle(title).setSingleChoiceItems(names, prefs.getInt(key, 0), (d, i) -> {
            d.dismiss();
            prefs.edit().putInt(key, i).apply();
            applyWorld(false);
            openSettings(false);
        }).show();
    }

    private void chooseQuality() {
        String[] names = new String[QUALITY.length];
        for (int i = 0; i < names.length; i++) names[i] = getString(QUALITY[i]);
        final int now = prefs.getInt("quality", -1) + 1;
        dialog().setTitle(R.string.quality).setSingleChoiceItems(names, now, (d, i) -> {
            d.dismiss();
            prefs.edit().putInt("quality", i - 1).putInt("step", 1).apply();
            game.run(() -> Native.quality(i - 1, 1));
            openSettings();
        }).show();
    }

    private AlertDialog.Builder dialog() {
        return new AlertDialog.Builder(this, Ui.night() ? R.style.NightDialog : R.style.PaperDialog);
    }

    private String languageName(String tag) {
        if (tag.isEmpty()) return getString(R.string.system_language);
        Locale l = Locale.forLanguageTag(tag);
        String n = tag.startsWith("zh") ? (tag.endsWith("CN") ? "简体中文" : "繁體中文") : l.getDisplayLanguage(l);
        return n.substring(0, 1).toUpperCase(l) + n.substring(1);
    }

    private void chooseLanguage() {
        String[] names = new String[LANGUAGES.length];
        int now = 0;
        for (int i = 0; i < names.length; i++) {
            names[i] = languageName(LANGUAGES[i]);
            if (LANGUAGES[i].equals(prefs.getString("lang", ""))) now = i;
        }
        dialog().setTitle(R.string.language).setSingleChoiceItems(names, now, (d, i) -> {
            d.dismiss();
            prefs.edit().putString("lang", LANGUAGES[i]).apply();
            recreate();
        }).show();
    }

    // ---- guide ----------------------------------------------------------

    /** Everything blocks can turn into. A tap on an entry shows how it is done. */
    private void openGuide() {
        LinearLayout l = openSheet(R.string.guide);
        l.addView(ui.button(getString(R.string.start_tutorial), true, v -> {
            closeSheet();
            prefs.edit().putInt("known", 0).apply();
            // The tutorial begins on empty water, the open town stays as it is.
            if (Native.blocks() > 0) switchTown(towns.create(), Native::clear);
            coach.start(0, 0, false);
        }));
        String[] titles = getResources().getStringArray(R.array.lesson_titles);
        String[] texts = getResources().getStringArray(R.array.lesson_texts);
        int known = prefs.getInt("known", 0);
        for (int i = 0; i < Coach.COUNT; i++) {
            final int lesson = i;
            LinearLayout row = new LinearLayout(this);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(0, ui.dp(8), 0, ui.dp(8));
            row.setBackground(ui.touchable(Ui.PAPER, 14));
            row.setOnClickListener(v -> {
                closeSheet();
                coach.start(prefs.getInt("known", 0), lesson, true);
            });
            ImageView picture = ui.picture();
            picture.setImageResource(Coach.PICTURES[i]);
            row.addView(picture, new LinearLayout.LayoutParams(ui.dp(92), ui.dp(76)));
            LinearLayout words = new LinearLayout(this);
            words.setOrientation(LinearLayout.VERTICAL);
            words.setPadding(ui.dp(12), 0, 0, 0);
            words.addView(ui.text(titles[i], 16, Ui.INK, true));
            words.addView(ui.text(texts[i], 13, Ui.SOFT, false));
            row.addView(words, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
            if ((known >> i & 1) == 1) {
                ImageView check = new ImageView(this);
                check.setImageResource(R.drawable.ic_check);
                check.setColorFilter(0xFF6FB56A);
                row.addView(check, new LinearLayout.LayoutParams(ui.dp(22), ui.dp(22)));
            }
            l.addView(row);
        }
    }

    // ---- towns ----------------------------------------------------------

    private void openTowns() {
        final String id = town;
        // Refresh the picture and the file of the open town before showing the list.
        game.takeShot(px -> {
            saveIfNeeded();
            if (Native.blocks() > 0) towns.savePicture(id, bitmap(px));
            handler.post(this::showTowns);
        });
    }

    private void showTowns() {
        if (isDestroyed()) return;
        LinearLayout l = openSheet(R.string.towns);
        l.addView(ui.button(getString(R.string.new_town), true, v -> switchTown(towns.create(), Native::clear)));
        l.addView(ui.button(getString(R.string.random_town), false, v -> {
            final int seed = (int) System.nanoTime();
            switchTown(towns.create(), () -> Native.surprise(seed));
        }));
        if (Native.blocks() > 0) l.addView(ui.button(getString(R.string.film), false, v -> makeFilm()));
        l.addView(ui.button(getString(R.string.share_code), false, v -> game.run(() -> {
            String code = Native.code();
            handler.post(() -> share(code));
        })));
        l.addView(ui.button(getString(R.string.paste_code), false, v -> pasteCode()));
        l.addView(ui.heading(R.string.saved));
        LinearLayout row = null;
        for (String id : towns.list()) {
            if (row == null || row.getChildCount() == 2) {
                row = new LinearLayout(this);
                l.addView(row);
            }
            row.addView(card(id), new LinearLayout.LayoutParams(0, ui.dp(150), 1));
        }
        if (row != null && row.getChildCount() == 1) {
            row.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1));
        }
    }

    private View card(String id) {
        FrameLayout f = new FrameLayout(this);
        f.setPadding(ui.dp(4), ui.dp(4), ui.dp(4), ui.dp(4));
        ImageView v = new ImageView(this);
        v.setScaleType(ImageView.ScaleType.CENTER_CROP);
        v.setImageBitmap(BitmapFactory.decodeFile(towns.picture(id).getPath()));
        boolean open = id.equals(town);
        v.setBackground(Ui.shape(open ? Ui.ACCENT : Ui.LINE, ui.dp(12)));
        int edge = ui.dp(open ? 3 : 0);
        v.setPadding(edge, edge, edge, edge);
        v.setCropToPadding(true);
        v.setClipToOutline(true);
        v.setContentDescription(getString(R.string.towns));
        v.setOnClickListener(x -> {
            if (id.equals(town)) {
                closeSheet();
                return;
            }
            byte[] data = towns.load(id);
            if (data != null) {
                towns.open(id);
                switchTown(id, () -> Native.load(data));
            }
        });
        f.addView(v, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        if (!open) {
            ImageView x = ui.round(R.drawable.ic_close, R.string.delete, b -> dialog()
                    .setMessage(R.string.delete_question)
                    .setNegativeButton(R.string.cancel, null)
                    .setPositiveButton(R.string.delete, (d, i) -> {
                        towns.delete(id);
                        showTowns();
                    }).show());
            x.setPadding(ui.dp(9), ui.dp(9), ui.dp(9), ui.dp(9));
            f.addView(x, new FrameLayout.LayoutParams(ui.dp(34), ui.dp(34), Gravity.TOP | Gravity.RIGHT));
        }
        return f;
    }

    private void switchTown(String id, Runnable load) {
        closeSheet();
        game.run(() -> {
            saveIfNeeded();
            town = id;
            load.run();
        });
    }

    private void share(String code) {
        ClipboardManager c = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
        c.setPrimaryClip(ClipData.newPlainText("town", code));
        toast(getString(R.string.code_copied));
    }

    private void pasteCode() {
        ClipboardManager c = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
        ClipData clip = c.getPrimaryClip();
        CharSequence s = clip == null || clip.getItemCount() == 0 ? "" : clip.getItemAt(0).coerceToText(this);
        final String code = s.toString().trim();
        game.run(() -> {
            saveIfNeeded();
            // Autosave must write the new town to a file of its own.
            boolean ok = !code.isEmpty() && Native.loadCode(code);
            if (ok) town = towns.create();
            handler.post(() -> {
                if (ok) closeSheet();
                else toast(getString(R.string.code_invalid));
            });
        });
    }

    // ---- photo ----------------------------------------------------------

    /** Between Android 6 and 9 the gallery needs a permission, which may have to be asked for first. */
    private boolean mayStore(int purpose) {
        boolean old = Build.VERSION.SDK_INT >= 23 && Build.VERSION.SDK_INT < 29;
        if (!old || checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED) return true;
        requestPermissions(new String[] {Manifest.permission.WRITE_EXTERNAL_STORAGE}, purpose);
        return false;
    }

    private void makeFilm() {
        if (film != null || !mayStore(2)) return;
        closeSheet();
        game.run(() -> saveIfNeeded());
        hud.setVisibility(View.INVISIBLE);
        filmScreen = new FilmScreen(this, ui, new FilmScreen.Listener() {
            @Override
            public void onCancel() {
                if (film != null) film.cancel();
            }

            @Override
            public void onShare(Uri uri) {
                Intent i = new Intent(Intent.ACTION_SEND).setType("video/mp4").putExtra(Intent.EXTRA_STREAM, uri);
                i.setClipData(ClipData.newRawUri(null, uri));
                i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                startActivity(Intent.createChooser(i, getString(R.string.share)));
            }

            @Override
            public void onClose() {
                closeFilm();
            }
        });
        root.addView(filmScreen);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        film = new Film(this, sound.tuneFile(), new Film.Listener() {
            @Override
            public void onProgress(float p) {
                if (filmScreen != null) filmScreen.progress(p);
            }

            @Override
            public void onDone(Uri uri) {
                film = null;
                if (filmScreen != null) filmScreen.done(uri);
            }

            @Override
            public void onFailed(boolean cancelled) {
                film = null;
                closeFilm();
                if (!cancelled) toast(getString(R.string.film_failed));
            }
        });
        game.record(film);
    }

    private void closeFilm() {
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (filmScreen != null) root.removeView(filmScreen);
        filmScreen = null;
        showHud(true);
    }

    private void photo() {
        if (!mayStore(1)) return;
        sound.click();
        curtain.setBackgroundColor(0xFFFFFFFF);
        curtain.setVisibility(View.VISIBLE);
        curtain.setAlpha(0.8f);
        curtain.animate().alpha(0).setDuration(350).withEndAction(() -> curtain.setVisibility(View.GONE));
        game.takeShot(px -> new Thread(() -> {
            boolean ok = storePhoto(bitmap(px));
            handler.post(() -> toast(getString(ok ? R.string.photo_saved : R.string.photo_failed)));
        }).start());
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED) {
            if (code == 2) makeFilm();
            else photo();
        }
    }

    private boolean storePhoto(Bitmap b) {
        ContentValues v = new ContentValues();
        v.put(MediaStore.Images.Media.DISPLAY_NAME, "town-" + System.currentTimeMillis() + ".png");
        v.put(MediaStore.Images.Media.MIME_TYPE, "image/png");
        if (Build.VERSION.SDK_INT >= 29) {
            v.put(MediaStore.Images.Media.RELATIVE_PATH, "Pictures/" + getString(R.string.app_name));
        }
        try {
            Uri uri = getContentResolver().insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, v);
            if (uri == null) return false;
            try (OutputStream out = getContentResolver().openOutputStream(uri)) {
                return out != null && b.compress(Bitmap.CompressFormat.PNG, 100, out);
            }
        } catch (Exception e) {
            return false;
        }
    }

    private static Bitmap bitmap(int[] px) {
        return Bitmap.createBitmap(px, 2, px[0], px[0], px[1], Bitmap.Config.ARGB_8888);
    }

    // ---- events ---------------------------------------------------------

    @Override
    public void onGameEvent(int type, int level, int color) {
        switch (type) {
            case Native.PLACE:
                sound.place(level, color);
                break;
            case Native.REMOVE:
                sound.remove(level);
                break;
            case Native.SPLASH:
                sound.splash();
                break;
            case Native.LEARNED:
                handler.post(() -> learned(level));
                break;
            case Native.HOLD:
                if (prefs.getBoolean("vibrate", true)) {
                    handler.post(() -> root.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS));
                }
                break;
            default:
                break;
        }
    }

    private void learned(int lesson) {
        prefs.edit().putInt("known", prefs.getInt("known", 0) | 1 << lesson).apply();
        coach.learned(lesson);
        if (lesson >= Coach.BASICS && coach.lesson() != lesson) {
            sound.click();
            toast(getString(R.string.discovered, getResources().getStringArray(R.array.lesson_titles)[lesson]));
        }
        if (coach.lesson() == lesson) sound.click();
    }

    @Override
    public void onStateChanged(boolean canUndo, boolean canRedo) {
        undo.setEnabled(canUndo);
        undo.setAlpha(canUndo ? 1 : 0.45f);
        redo.setEnabled(canRedo);
        redo.setAlpha(canRedo ? 1 : 0.45f);
    }

    @Override
    public void onFirstFrame() {
        if (intro != null) intro.ready();
        else curtain.animate().alpha(0).setDuration(700).withEndAction(() -> curtain.setVisibility(View.GONE));
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_SHORT).show();
    }

    private void browse(String url) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
        } catch (Exception e) {
            toast(url);
        }
    }

    private final class UpdateListener implements Updater.Listener {
        @Override
        public void onFound(String version) {
            if (isDestroyed()) return;
            closeSheet();
            updateScreen = new UpdateScreen(MainActivity.this, ui, version, () -> {
                updater.cancel();
                closeScreen();
            });
            root.addView(updateScreen);
        }

        @Override
        public void onProgress(float p) {
            if (updateScreen != null) updateScreen.progress(p);
        }

        @Override
        public void onInstalling() {
            if (updateScreen != null) updateScreen.message(R.string.update_installing);
            game.run(() -> saveIfNeeded());
        }

        @Override
        public void onUpToDate() {
            if (askedForUpdate) toast(getString(R.string.up_to_date));
            askedForUpdate = false;
        }

        @Override
        public void onFailed() {
            // Quiet at startup: being offline is not an error.
            if (askedForUpdate || updateScreen != null) toast(getString(R.string.update_failed));
            askedForUpdate = false;
            closeScreen();
        }

        private void closeScreen() {
            if (updateScreen != null) updateScreen.close();
            updateScreen = null;
        }
    }
}
