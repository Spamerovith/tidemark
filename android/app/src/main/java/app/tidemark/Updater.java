package app.tidemark;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.util.Log;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * Self-update helper called from Rust over JNI (from a background thread).
 * Downloads the new APK into the app cache and hands it to the system
 * package installer. The update keeps the same package name and signing
 * key, so Android installs it over the old version and keeps all app data
 * (saves, maps, settings).
 */
public final class Updater {
    private static final String TAG = "Tidemark";
    private static volatile long done = 0;
    private static volatile long total = -1;

    private Updater() {}

    private static HttpURLConnection open(String url) throws Exception {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setInstanceFollowRedirects(true);
        c.setConnectTimeout(15000);
        c.setReadTimeout(30000);
        c.setRequestProperty("User-Agent", "Tidemark-Updater");
        c.setRequestProperty("Cache-Control", "no-cache");
        return c;
    }

    /** GET a small text resource; null on any failure. */
    public static String fetchText(String url) {
        try {
            HttpURLConnection c = open(url);
            int code = c.getResponseCode();
            if (code != 200) {
                Log.w(TAG, "update check: HTTP " + code);
                return null;
            }
            try (InputStream in = c.getInputStream()) {
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] buf = new byte[8192];
                int n;
                while ((n = in.read(buf)) > 0) {
                    out.write(buf, 0, n);
                }
                return out.toString("UTF-8");
            } finally {
                c.disconnect();
            }
        } catch (Exception e) {
            Log.w(TAG, "update check failed: " + e);
            return null;
        }
    }

    /** Download to {@code path} (via a temp file); progress via done()/total(). */
    public static boolean download(String url, String path) {
        done = 0;
        total = -1;
        File dst = new File(path);
        File tmp = new File(path + ".part");
        try {
            dst.getParentFile().mkdirs();
            HttpURLConnection c = open(url);
            int code = c.getResponseCode();
            if (code != 200) {
                Log.w(TAG, "update download: HTTP " + code);
                return false;
            }
            total = c.getContentLengthLong();
            try (InputStream in = c.getInputStream(); OutputStream out = new FileOutputStream(tmp)) {
                byte[] buf = new byte[65536];
                int n;
                while ((n = in.read(buf)) > 0) {
                    out.write(buf, 0, n);
                    done += n;
                }
            } finally {
                c.disconnect();
            }
            if (total > 0 && done != total) {
                Log.w(TAG, "update download truncated: " + done + "/" + total);
                tmp.delete();
                return false;
            }
            dst.delete();
            return tmp.renameTo(dst);
        } catch (Exception e) {
            Log.w(TAG, "update download failed: " + e);
            tmp.delete();
            return false;
        }
    }

    public static long done() {
        return done;
    }

    public static long total() {
        return total;
    }

    /** Directory for downloaded updates (served by {@link UpdateProvider}). */
    public static String updatesDir(Activity a) {
        return new File(a.getCacheDir(), "updates").getAbsolutePath();
    }

    /**
     * Start the system installer for the downloaded APK.
     * @return 0 installer started, 1 "install unknown apps" permission screen opened, -1 error
     */
    public static int install(Activity a, String path) {
        try {
            if (Build.VERSION.SDK_INT >= 26 && !a.getPackageManager().canRequestPackageInstalls()) {
                Intent s = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + a.getPackageName()));
                s.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                a.startActivity(s);
                return 1;
            }
            File f = new File(path);
            Uri uri = Uri.parse("content://" + UpdateProvider.AUTHORITY + "/" + f.getName());
            Intent i = new Intent(Intent.ACTION_VIEW);
            i.setDataAndType(uri, "application/vnd.android.package-archive");
            i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
            a.startActivity(i);
            return 0;
        } catch (Exception e) {
            Log.w(TAG, "update install failed: " + e);
            return -1;
        }
    }
}
