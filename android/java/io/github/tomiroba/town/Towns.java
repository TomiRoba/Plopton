package io.github.tomiroba.town;

import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.util.AtomicFile;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.Arrays;
import java.util.Collections;

/** Saved towns, one file each with a small picture next to it. */
final class Towns {
    private final File dir;
    private final SharedPreferences prefs;

    Towns(Context c, SharedPreferences prefs) {
        dir = new File(c.getFilesDir(), "towns");
        dir.mkdirs();
        this.prefs = prefs;
    }

    /** Newest first. */
    String[] list() {
        String[] names = dir.list((d, n) -> n.endsWith(".town"));
        if (names == null) return new String[0];
        for (int i = 0; i < names.length; i++) names[i] = names[i].replace(".town", "");
        Arrays.sort(names, Collections.reverseOrder());
        return names;
    }

    String current() {
        String id = prefs.getString("town", null);
        return id != null ? id : create();
    }

    String create() {
        String id = String.valueOf(System.currentTimeMillis());
        open(id);
        return id;
    }

    void open(String id) {
        prefs.edit().putString("town", id).apply();
    }

    void delete(String id) {
        new AtomicFile(file(id)).delete();
        picture(id).delete();
    }

    synchronized void save(String id, byte[] data) {
        AtomicFile f = new AtomicFile(file(id));
        FileOutputStream out = null;
        try {
            out = f.startWrite();
            out.write(data);
            f.finishWrite(out);
        } catch (IOException e) {
            if (out != null) f.failWrite(out);
        }
    }

    synchronized byte[] load(String id) {
        try {
            return new AtomicFile(file(id)).readFully();
        } catch (IOException e) {
            return null;
        }
    }

    File picture(String id) {
        return new File(dir, id + ".jpg");
    }

    void savePicture(String id, Bitmap full) {
        int side = Math.min(full.getWidth(), full.getHeight());
        Bitmap square = Bitmap.createBitmap(full, (full.getWidth() - side) / 2, (full.getHeight() - side) / 2, side, side);
        Bitmap small = Bitmap.createScaledBitmap(square, 280, 280, true);
        try (FileOutputStream out = new FileOutputStream(picture(id))) {
            small.compress(Bitmap.CompressFormat.JPEG, 85, out);
        } catch (IOException ignored) {
            // The list shows an empty card instead.
        }
    }

    private File file(String id) {
        return new File(dir, id + ".town");
    }
}
