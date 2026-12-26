package io.github.tomiroba.town;

import android.content.Context;
import android.content.SharedPreferences;
import android.media.AudioAttributes;
import android.media.SoundPool;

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
        new Thread(() -> {
            Native.sounds(dir.getPath());
            synchronized (this) {
                place = load(dir, "place");
                remove = load(dir, "remove");
                splash = load(dir, "splash");
                click = load(dir, "click");
                sea = load(dir, "sea");
            }
        }, "sounds").start();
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
    }

    synchronized void resume() {
        paused = false;
        pool.autoResume();
    }

    void release() {
        pool.release();
    }
}
