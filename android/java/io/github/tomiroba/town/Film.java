package io.github.tomiroba.town;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaCodecList;
import android.media.MediaFormat;
import android.media.MediaMuxer;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.util.Log;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.RandomAccessFile;
import java.nio.ByteBuffer;
import java.util.ArrayList;

/**
 * Turns the growing town into an MP4 with music. Every call of {@link #step}
 * makes one frame, so slow phones only need more time for the same film.
 */
final class Film {
    interface Listener {
        /** All are called on the UI thread. */
        void onProgress(float p);
        void onDone(Uri uri);
        /** Also after cancelling. */
        void onFailed(boolean cancelled);
    }

    private static final int FPS = 30, RATE = 22050;
    private static final int[][] SIZES = {{720, 1280}, {480, 848}, {368, 640}, {240, 432}, {224, 400}, {144, 256}};
    @SuppressWarnings("deprecation")
    private static final int[] COLORS = {
        MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible,
        MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420SemiPlanar,
        MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Planar,
    };
    private static final long WAIT = 10000;

    private static final class Packet {
        ByteBuffer data;
        MediaCodec.BufferInfo info;
    }

    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Context context;
    private final Listener listener;
    private final File music, file;
    private final MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
    private final ArrayList<Packet> sound = new ArrayList<>();
    private MediaFormat soundFormat;
    private MediaCodec video;
    private MediaMuxer muxer;
    private int width, height, frames, frame, videoTrack, soundTrack = -1, played;
    private boolean begun, muxing, planar, direct;
    private volatile boolean cancelled;

    /** @param music WAV file for the background, may be missing */
    Film(Context context, File music, Listener listener) {
        this.context = context;
        this.music = music;
        this.listener = listener;
        file = new File(context.getCacheDir(), "film.mp4");
    }

    void cancel() {
        cancelled = true;
    }

    /** Makes one frame on the GL thread, returns false after the last one. */
    boolean step() {
        try {
            if (cancelled) return end(null, true);
            if (!begun) begin();
            byte[] picture = Native.filmFrame();
            if (picture == null) {
                if (frame < frames) throw new IllegalStateException("The film stopped at " + frame);
                feed(null);
                drain(true);
                muxer.stop();
                return end(store(), false);
            }
            feed(picture);
            drain(false);
            frame++;
            final float p = (float) frame / frames;
            handler.post(() -> listener.onProgress(p));
            return true;
        } catch (Exception e) {
            Log.w("Town", "Film failed", e);
            return end(null, false);
        }
    }

    private boolean end(Uri uri, boolean stopped) {
        Native.filmEnd();
        try {
            if (video != null) video.release();
            if (muxer != null) muxer.release();
        } catch (Exception e) {
            Log.w("Town", "Film", e);
        }
        file.delete();
        handler.post(() -> {
            if (uri != null) listener.onDone(uri);
            else listener.onFailed(stopped);
        });
        return false;
    }

    private void begin() throws Exception {
        begun = true;
        video = encoder();
        video.start();
        try {
            encodeSound();
        } catch (Exception e) {
            // Better a silent film than none.
            Log.w("Town", "No sound", e);
            soundFormat = null;
        }
        muxer = new MediaMuxer(file.getPath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
        frames = Native.filmStart(width, height);
        if (frames == 0) throw new IllegalStateException("Nothing to film");
    }

    /** The largest size which an encoder of this phone accepts. */
    private MediaCodec encoder() throws Exception {
        MediaCodecInfo[] all = new MediaCodecList(MediaCodecList.REGULAR_CODECS).getCodecInfos();
        for (int[] size : SIZES) {
            for (MediaCodecInfo c : all) {
                if (!c.isEncoder()) continue;
                MediaCodecInfo.CodecCapabilities can;
                try {
                    can = c.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC);
                } catch (IllegalArgumentException e) {
                    // Not an encoder for this kind of video.
                    continue;
                }
                if (can == null || !can.getVideoCapabilities().isSizeSupported(size[0], size[1])) continue;
                for (int color : COLORS) {
                    for (int f : can.colorFormats) {
                        if (f != color) continue;
                        MediaCodec codec = configure(c.getName(), can, size, color);
                        if (codec != null) return codec;
                    }
                }
            }
        }
        throw new IllegalStateException("No video encoder");
    }

    /** Some encoders of Android 5 list formats and sizes which they refuse. */
    private MediaCodec configure(String name, MediaCodecInfo.CodecCapabilities can, int[] size, int color) {
        MediaCodec codec = null;
        try {
            MediaFormat f = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, size[0], size[1]);
            f.setInteger(MediaFormat.KEY_COLOR_FORMAT, color);
            f.setInteger(MediaFormat.KEY_BIT_RATE, can.getVideoCapabilities().getBitrateRange().clamp(size[0] * size[1] * 9));
            f.setInteger(MediaFormat.KEY_FRAME_RATE, FPS);
            f.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1);
            codec = MediaCodec.createByCodecName(name);
            codec.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
            width = size[0];
            height = size[1];
            planar = color == MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Planar;
            Log.i("Town", "Film with " + name + ", " + width + "x" + height + ", format " + color);
            return codec;
        } catch (Exception e) {
            Log.i("Town", name + " refused " + size[0] + "x" + size[1] + ", format " + color + ": " + e);
            if (codec != null) codec.release();
            return null;
        }
    }

    // ---- pictures -------------------------------------------------------

    private void feed(byte[] picture) throws Exception {
        int i;
        int tries = 0;
        while ((i = video.dequeueInputBuffer(WAIT)) < 0) {
            drain(false);
            if (++tries > 500) throw new IllegalStateException("The encoder is stuck");
        }
        long at = frame * 1000000L / FPS;
        if (picture == null) {
            video.queueInputBuffer(i, 0, 0, at, MediaCodec.BUFFER_FLAG_END_OF_STREAM);
            return;
        }
        Image image = direct ? null : video.getInputImage(i);
        int size = width * height;
        if (image == null) {
            // Android 5 cannot always describe its own buffers, these formats are simple enough.
            direct = true;
            ByteBuffer b = video.getInputBuffer(i);
            b.clear();
            if (!planar) mixColours(picture);
            b.put(picture, 0, size * 3 / 2);
            video.queueInputBuffer(i, 0, size * 3 / 2, at, 0);
            return;
        }
        Image.Plane[] planes = image.getPlanes();
        copy(picture, 0, width, height, planes[0]);
        copy(picture, size, width / 2, height / 2, planes[1]);
        copy(picture, size * 5 / 4, width / 2, height / 2, planes[2]);
        video.queueInputBuffer(i, 0, size * 3 / 2, at, 0);
    }

    /** From all U and then all V to pairs of both. */
    private void mixColours(byte[] picture) {
        int size = width * height, n = size / 4;
        byte[] both = new byte[2 * n];
        for (int i = 0; i < n; i++) {
            both[2 * i] = picture[size + i];
            both[2 * i + 1] = picture[size + n + i];
        }
        System.arraycopy(both, 0, picture, size, both.length);
    }

    private byte[] line = new byte[0];

    /** Encoders arrange their rows in many ways. */
    private void copy(byte[] from, int start, int w, int h, Image.Plane plane) {
        ByteBuffer to = plane.getBuffer();
        int row = plane.getRowStride(), pixel = plane.getPixelStride(), base = to.position();
        if (pixel == 1) {
            for (int y = 0; y < h; y++) {
                to.position(base + y * row);
                to.put(from, start + y * w, w);
            }
            return;
        }
        int length = (w - 1) * pixel + 1;
        if (line.length < length) line = new byte[length];
        for (int y = 0; y < h; y++) {
            // The other colour may lie in between, so read before writing.
            to.position(base + y * row);
            to.get(line, 0, length);
            for (int x = 0; x < w; x++) line[x * pixel] = from[start + y * w + x];
            to.position(base + y * row);
            to.put(line, 0, length);
        }
    }

    private void drain(boolean all) throws Exception {
        int tries = 0;
        while (true) {
            int i = video.dequeueOutputBuffer(info, all ? WAIT : 0);
            if (i == MediaCodec.INFO_TRY_AGAIN_LATER) {
                if (!all) return;
                if (++tries > 500) throw new IllegalStateException("The encoder is stuck");
            } else if (i == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                videoTrack = muxer.addTrack(video.getOutputFormat());
                if (soundFormat != null) soundTrack = muxer.addTrack(soundFormat);
                muxer.start();
                muxing = true;
            } else if (i >= 0) {
                ByteBuffer b = video.getOutputBuffer(i);
                boolean config = (info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0;
                if (b != null && info.size > 0 && !config && muxing) {
                    b.position(info.offset);
                    b.limit(info.offset + info.size);
                    muxer.writeSampleData(videoTrack, b, info);
                    play(info.presentationTimeUs);
                }
                boolean end = (info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0;
                video.releaseOutputBuffer(i, false);
                if (end) {
                    play(Long.MAX_VALUE);
                    return;
                }
            }
        }
    }

    // ---- music ----------------------------------------------------------

    /** Writes the music up to a moment next to the pictures. */
    private void play(long until) {
        if (soundTrack < 0) return;
        for (; played < sound.size() && sound.get(played).info.presentationTimeUs <= until; played++) {
            Packet p = sound.get(played);
            muxer.writeSampleData(soundTrack, p.data, p.info);
        }
    }

    private void encodeSound() throws Exception {
        if (!music.exists()) return;
        // The film fades out with its last second.
        int total = RATE * 10;
        byte[] pcm = new byte[total * 2];
        try (RandomAccessFile f = new RandomAccessFile(music, "r")) {
            f.seek(44);
            f.readFully(pcm);
        }
        for (int i = 0; i < total; i++) {
            float gain = Math.min(1f, (total - i) / (RATE * 1.4f));
            int v = Math.round((short) (pcm[2 * i] & 255 | pcm[2 * i + 1] << 8) * gain);
            pcm[2 * i] = (byte) v;
            pcm[2 * i + 1] = (byte) (v >> 8);
        }
        MediaFormat f = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, RATE, 1);
        f.setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC);
        f.setInteger(MediaFormat.KEY_BIT_RATE, 64000);
        MediaCodec c = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_AUDIO_AAC);
        try {
            c.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
            c.start();
            int at = 0, tries = 0;
            boolean fed = false;
            while (tries < 1000) {
                int i = fed ? -1 : c.dequeueInputBuffer(WAIT);
                if (i >= 0) {
                    ByteBuffer b = c.getInputBuffer(i);
                    b.clear();
                    int n = Math.min(b.remaining() & ~1, pcm.length - at);
                    b.put(pcm, at, n);
                    fed = at + n == pcm.length;
                    c.queueInputBuffer(i, 0, n, at / 2 * 1000000L / RATE, fed ? MediaCodec.BUFFER_FLAG_END_OF_STREAM : 0);
                    at += n;
                }
                MediaCodec.BufferInfo out = new MediaCodec.BufferInfo();
                int o = c.dequeueOutputBuffer(out, WAIT);
                if (o == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    soundFormat = c.getOutputFormat();
                } else if (o >= 0) {
                    if (out.size > 0 && (out.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0) {
                        ByteBuffer b = c.getOutputBuffer(o);
                        b.position(out.offset);
                        b.limit(out.offset + out.size);
                        Packet p = new Packet();
                        p.data = ByteBuffer.allocateDirect(out.size);
                        p.data.put(b);
                        p.data.flip();
                        p.info = new MediaCodec.BufferInfo();
                        p.info.set(0, out.size, out.presentationTimeUs, 0);
                        sound.add(p);
                    }
                    c.releaseOutputBuffer(o, false);
                    if ((out.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) return;
                } else {
                    tries++;
                }
            }
            throw new IllegalStateException("The sound encoder is stuck");
        } finally {
            c.release();
        }
    }

    // ---- gallery --------------------------------------------------------

    @SuppressWarnings("deprecation")
    private Uri store() throws Exception {
        ContentResolver r = context.getContentResolver();
        ContentValues v = new ContentValues();
        String name = "town-" + System.currentTimeMillis() + ".mp4", album = context.getString(R.string.app_name);
        v.put(MediaStore.Video.Media.DISPLAY_NAME, name);
        v.put(MediaStore.Video.Media.MIME_TYPE, "video/mp4");
        if (Build.VERSION.SDK_INT >= 29) {
            v.put(MediaStore.Video.Media.RELATIVE_PATH, "Movies/" + album);
        } else {
            // Here the gallery only takes films which already have their place.
            File dir = new File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MOVIES), album);
            if (!dir.isDirectory() && !dir.mkdirs()) throw new IllegalStateException("No folder " + dir);
            File to = new File(dir, name);
            try (OutputStream out = new FileOutputStream(to)) {
                copy(out);
            } catch (Exception e) {
                to.delete();
                throw e;
            }
            v.put(MediaStore.Video.Media.DATA, to.getPath());
            v.put(MediaStore.Video.Media.SIZE, to.length());
        }
        Uri uri = r.insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, v);
        if (uri == null) throw new IllegalStateException("No gallery");
        if (Build.VERSION.SDK_INT < 29) return uri;
        try (OutputStream out = r.openOutputStream(uri)) {
            copy(out);
        } catch (Exception e) {
            r.delete(uri, null, null);
            throw e;
        }
        return uri;
    }

    private void copy(OutputStream out) throws Exception {
        try (InputStream in = new FileInputStream(file)) {
            byte[] b = new byte[65536];
            for (int n = in.read(b); n > 0; n = in.read(b)) out.write(b, 0, n);
        }
    }
}
