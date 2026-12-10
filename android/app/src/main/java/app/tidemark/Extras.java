package app.tidemark;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;
import android.text.InputFilter;
import android.util.Log;
import android.widget.EditText;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Small things the native UI cannot do itself, called from Rust over JNI:
 * a text input dialog, the clipboard and short synthesised sounds.
 */
public final class Extras {
    private static final String TAG = "Tidemark";
    private static final AtomicReference<String> answer = new AtomicReference<>();
    private static final ExecutorService audio = Executors.newSingleThreadExecutor();

    private Extras() {}

    /** Ask for a line of text; the result is picked up with {@link #takeText()}. */
    public static void prompt(final Activity a, final String title, final String initial) {
        answer.set(null);
        a.runOnUiThread(() -> {
            EditText input = new EditText(a);
            input.setSingleLine(true);
            input.setFilters(new InputFilter[] {new InputFilter.LengthFilter(32)});
            input.setText(initial);
            input.selectAll();
            new AlertDialog.Builder(a, android.R.style.Theme_Material_Dialog_Alert)
                    .setTitle(title)
                    .setView(input)
                    .setPositiveButton(android.R.string.ok,
                            (d, w) -> answer.set(input.getText().toString()))
                    .setNegativeButton(android.R.string.cancel, (d, w) -> answer.set(""))
                    .setOnCancelListener(d -> answer.set(""))
                    .show();
            input.requestFocus();
        });
    }

    /** The answer since the last call ("" = cancelled), or null while open. */
    public static String takeText() {
        return answer.getAndSet(null);
    }

    public static boolean copy(final Activity a, final String text) {
        final CountDownLatch done = new CountDownLatch(1);
        final boolean[] ok = {false};
        a.runOnUiThread(() -> {
            try {
                ClipboardManager c = (ClipboardManager) a.getSystemService(Context.CLIPBOARD_SERVICE);
                c.setPrimaryClip(ClipData.newPlainText("Tidemark", text));
                ok[0] = true;
            } catch (Exception e) {
                Log.w(TAG, "copy failed: " + e);
            } finally {
                done.countDown();
            }
        });
        return await(done) && ok[0];
    }

    public static String paste(final Activity a) {
        final CountDownLatch done = new CountDownLatch(1);
        final String[] out = {null};
        a.runOnUiThread(() -> {
            try {
                ClipboardManager c = (ClipboardManager) a.getSystemService(Context.CLIPBOARD_SERVICE);
                ClipData d = c.getPrimaryClip();
                if (d != null && d.getItemCount() > 0) {
                    CharSequence s = d.getItemAt(0).coerceToText(a);
                    out[0] = s == null ? null : s.toString();
                }
            } catch (Exception e) {
                Log.w(TAG, "paste failed: " + e);
            } finally {
                done.countDown();
            }
        });
        return await(done) ? out[0] : null;
    }

    private static boolean await(CountDownLatch l) {
        try {
            return l.await(1, TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            return false;
        }
    }

    /** 0 attack, 1 alarm, 2 victory, 3 defeat. */
    public static void sound(final int kind) {
        audio.execute(() -> {
            try {
                play(kind);
            } catch (Exception e) {
                Log.w(TAG, "sound failed: " + e);
            }
        });
    }

    private static void play(int kind) throws InterruptedException {
        double[][] notes; // {from Hz, to Hz, seconds}
        switch (kind) {
            case 0:
                notes = new double[][] {{280, 620, 0.16}};
                break;
            case 1:
                notes = new double[][] {{440, 440, 0.09}, {330, 330, 0.14}};
                break;
            case 2:
                notes = new double[][] {{523, 523, 0.12}, {659, 659, 0.12}, {784, 784, 0.28}};
                break;
            default:
                notes = new double[][] {{392, 392, 0.18}, {311, 311, 0.18}, {262, 220, 0.34}};
        }
        final int rate = 22050;
        int total = 0;
        for (double[] n : notes) {
            total += (int) (n[2] * rate);
        }
        short[] pcm = new short[total];
        int at = 0;
        for (double[] n : notes) {
            int len = (int) (n[2] * rate);
            double phase = 0;
            for (int i = 0; i < len; i++) {
                double t = (double) i / len;
                phase += 2 * Math.PI * (n[0] + (n[1] - n[0]) * t) / rate;
                double envelope = Math.min(1.0, i / (rate * 0.008)) * (1.0 - t) * (1.0 - t);
                pcm[at++] = (short) (Math.sin(phase) * envelope * 7000);
            }
        }
        AudioTrack track = new AudioTrack.Builder()
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build())
                .setAudioFormat(new AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                        .setSampleRate(rate)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                        .build())
                .setBufferSizeInBytes(pcm.length * 2)
                .setTransferMode(AudioTrack.MODE_STATIC)
                .build();
        try {
            track.write(pcm, 0, pcm.length);
            track.play();
            Thread.sleep(total * 1000L / rate + 60);
        } finally {
            track.release();
        }
    }
}
