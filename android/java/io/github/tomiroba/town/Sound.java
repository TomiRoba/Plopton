package io.github.tomiroba.town;

import android.content.Context;
import android.content.SharedPreferences;
import android.media.AudioAttributes;
import android.media.MediaPlayer;
import android.media.SoundPool;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import java.io.File;

/** Plays the synthesised sounds. */
final class Sound {
    // Pentatonic steps, so quick building sounds like a tune.
    private static final int[] SCALE = {0, 2, 4, 7, 9};

    private final SoundPool pool;
    private int place, remove, splash, click, sea;
    private int seaStream;
    private volatile float volume, ambience;
    private boolean paused;

    private final File music;
    private final Handler handler = new Handler(Looper.getMainLooper());
    /** Tunes for the day and the night, only one is heard apart from the moment they change. */
    private final MediaPlayer[] tunes = new MediaPlayer[2];
    private final float[] heard = new float[2];
    private int tune;
    private float musicVolume;
    private boolean ready, released, fading;
    private final Runnable fade = this::fade;

    Sound(Context context, SharedPreferences prefs) {
        volume = prefs.getInt("sound", 80) / 100f;
        ambience = prefs.getInt("ambience", 50) / 100f;
        pool = new SoundPool.Builder()
                .setMaxStreams(8)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build())
                .build();
        pool.setOnLoadCompleteListener((p, id, status) -> {
            synchronized (this) {
                if (id == sea && status == 0) startSea();
            }
        });
        final File dir = context.getCacheDir();
        musicVolume = prefs.getInt("music", 45) / 100f;
        tune = night(prefs.getInt("day", 42)) ? 1 : 0;
        // The name changes with the tunes.
        music = new File(context.getFilesDir(), "music1");
        new Thread(() -> {
            Native.sounds(dir.getPath());
            synchronized (this) {
                place = load(dir, "place");
                remove = load(dir, "remove");
                splash = load(dir, "splash");
                click = load(dir, "click");
                sea = load(dir, "sea");
            }
            music.mkdirs();
            if (!tuneFile(0).exists() || !tuneFile(1).exists()) Native.music(music.getPath());
            handler.post(() -> {
                ready = true;
                playMusic();
            });
        }, "sounds").start();
    }

    // ---- music, only on the UI thread --------------------------------------

    private File tuneFile(int i) {
        return new File(music, i == 0 ? "day.wav" : "night.wav");
    }

    /** What is playing now, for films. */
    File tuneFile() {
        return tuneFile(tune);
    }

    private static boolean night(int day) {
        return day >= 78;
    }

    /** @param day position of the slider for the time of day */
    void setDay(int day) {
        tune = night(day) ? 1 : 0;
        playMusic();
    }

    void setMusic(float v) {
        musicVolume = v;
        playMusic();
    }

    private void playMusic() {
        if (!ready || released || paused || fading) return;
        fading = true;
        handler.post(fade);
    }

    /** Moves both volumes a little closer to where they should be. */
    private void fade() {
        fading = false;
        if (released || paused) return;
        boolean again = false;
        for (int i = 0; i < 2; i++) {
            float goal = i == tune ? musicVolume * 0.7f : 0;
            float step = Math.max(0.012f, Math.abs(goal - heard[i]) * 0.05f);
            heard[i] += Math.max(-step, Math.min(step, goal - heard[i]));
            again |= heard[i] != goal;
            try {
                if (heard[i] > 0 && tunes[i] == null) {
                    MediaPlayer p = new MediaPlayer();
                    tunes[i] = p;
                    p.setDataSource(tuneFile(i).getPath());
                    p.setLooping(true);
                    p.setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_GAME)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                            .build());
                    p.prepare();
                }
                if (tunes[i] == null) continue;
                tunes[i].setVolume(heard[i], heard[i]);
                if (heard[i] > 0 && !tunes[i].isPlaying()) tunes[i].start();
                if (heard[i] == 0 && tunes[i].isPlaying()) tunes[i].pause();
            } catch (Exception e) {
                // Without music the game is still a game.
                ready = false;
                Log.w("Town", "Music", e);
                return;
            }
        }
        if (again) {
            fading = true;
            handler.postDelayed(fade, 60);
        }
    }

    private void pauseMusic() {
        handler.removeCallbacks(fade);
        fading = false;
        for (MediaPlayer p : tunes) if (p != null && p.isPlaying()) p.pause();
    }

    private int load(File dir, String name) {
        return pool.load(new File(dir, name + ".wav").getPath(), 1);
    }

    private void startSea() {
        seaStream = pool.play(sea, ambience, ambience, 2, -1, 1);
        if (paused) pool.pause(seaStream);
    }

    void place(int level, int color) {
        int step = level + color % 3;
        double note = SCALE[step % 5] + 12 * Math.min(step / 5, 1);
        play(place, 1f, (float) Math.pow(2, (note - 5) / 12));
    }

    void remove(int level) {
        play(remove, 0.9f, 0.9f + 0.03f * Math.min(level, 12));
    }

    void splash() {
        play(splash, 0.7f, 0.95f + (float) Math.random() * 0.15f);
    }

    void click() {
        play(click, 0.5f, 1);
    }

    private void play(int id, float gain, float rate) {
        if (id != 0 && volume > 0) pool.play(id, volume * gain, volume * gain, 1, 0, rate);
    }

    void setVolume(float v) {
        volume = v;
    }

    void setAmbience(float v) {
        ambience = v;
        pool.setVolume(seaStream, v, v);
    }

    synchronized void pause() {
        paused = true;
        pool.autoPause();
        pauseMusic();
    }

    synchronized void resume() {
        paused = false;
        pool.autoResume();
        playMusic();
    }

    void release() {
        pool.release();
        released = true;
        handler.removeCallbacks(fade);
        for (MediaPlayer p : tunes) if (p != null) p.release();
    }
}
