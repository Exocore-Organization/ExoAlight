package org.exocore.exoalight;

import android.Manifest;
import android.app.NativeActivity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.ClipboardManager;
import android.content.pm.PackageManager;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.IBinder;
import android.os.PersistableBundle;
import android.widget.Toast;
import android.view.View;
import android.view.WindowInsets;
import android.view.DisplayCutout;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import javax.net.ssl.HttpsURLConnection;
import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.system.Os;
import java.io.*;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicReference;

/** Native editor with a scoped Storage Access Framework document picker. */
public final class EditorActivity extends NativeActivity {
    private final ExportFiles exports = new ExportFiles(this);
    public String publishExport(String path,String name) { return exports.publish(path,name); }
    static { System.loadLibrary("exoalight_app"); }
    public Object openVideoReader(String path, int width, int height) throws IOException {
        return new VideoReader(path, width, height);
    }
    public Object openVideoWriter(String path, int w, int h, float fps, String audio, boolean copy) throws IOException {
        return new VideoWriter(path, w, h, fps, audio, copy);
    }
    public void showExports() {
        Intent folder = new Intent(Intent.ACTION_VIEW);
        folder.setDataAndType(android.provider.DocumentsContract.buildDocumentUri(
            "com.android.externalstorage.documents","primary:DCIM/ExoAlight"),
            android.provider.DocumentsContract.Document.MIME_TYPE_DIR);
        startActivity(folder);
    }
    private native void bind(boolean attach);
    private native void safeArea(int left, int top, int right, int bottom);

    // NativeActivity draws into the entire window surface. Padding a child view
    // doesn't move that surface or its hit targets. Give egui the actual insets.
    @SuppressWarnings("deprecation")
    private void configureSafeArea() {
        View decor = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
        } else {
            decor.setSystemUiVisibility(decor.getSystemUiVisibility()
                    | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
        decor.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets safe = insets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime()
                        | WindowInsets.Type.mandatorySystemGestures());
                safeArea(safe.left, safe.top, safe.right, safe.bottom);
            } else {
                DisplayCutout cut = insets.getDisplayCutout();
                safeArea(Math.max(insets.getSystemWindowInsetLeft(), cut == null ? 0 : cut.getSafeInsetLeft()),
                         Math.max(insets.getSystemWindowInsetTop(), cut == null ? 0 : cut.getSafeInsetTop()),
                         Math.max(insets.getSystemWindowInsetRight(), cut == null ? 0 : cut.getSafeInsetRight()),
                         Math.max(insets.getSystemWindowInsetBottom(), cut == null ? 0 : cut.getSafeInsetBottom()));
            }
            return view.onApplyWindowInsets(insets);
        });
        decor.requestApplyInsets();
    }

    private final AtomicReference<Choice> pending = new AtomicReference<>();
    private static final int REQUEST = 81;
    private static final int NOTIFICATIONS = 82;
    private static final int MEDIA = 83;
    private static native void keepAliveStopped(boolean stopTunnel);
    // Accessed only on the main looper. Never restart the service after a task stop.
    private static boolean requested;
    private boolean resumed, askingPermission;
    private static final String RELEASES = "https://github.com/Exocore-Organization/ExoAlight/releases";

    @Override protected void onCreate(Bundle saved) {
        try {
            // The two APKs own different libraries. Never reuse the other app's MCP listener.
            if ((getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
                Os.setenv("EXOALIGN_MCP_PORT", "20344", true);
            }
            File base = getExternalFilesDir(null);
            if (base == null) base = getFilesDir();
            Os.setenv("EXOALIGHT_PROJECTS_DIR", new File(base, "exocore/ExoAlight").getPath(), true);
            Os.setenv("EXOALIGHT_NATIVE_LIB_DIR", getApplicationInfo().nativeLibraryDir, true);
            Os.setenv("TMPDIR", getCacheDir().getPath(), true);
        } catch (android.system.ErrnoException e) {
            throw new IllegalStateException("Cannot configure project storage", e);
        }
        bind(true);
        super.onCreate(saved);
        configureSafeArea();
        requestMediaPermission();
    }

    @Override protected void onDestroy() {
        stopKeepAlive();
        exports.cancel();
        bind(false);
        Choice choice = pending.getAndSet(null);
        if (choice != null) choice.ready.countDown();
        super.onDestroy();
    }

    @Override protected void onResume() {
        super.onResume();
        resumed = true;
        if (requested && !McpService.running) startKeepAlive();
    }

    @Override protected void onPause() {
        resumed = false;
        super.onPause();
    }

    public void setKeepAlive(boolean enable) {
        runOnUiThread(() -> {
            if (!enable || isFinishing() || isDestroyed()) {
                stopKeepAlive();
                return;
            }
            requested = true;
            startKeepAlive();
        });
    }

    private void stopKeepAlive() {
        requested = false;
        keepAliveStopped(false);
        stopService(new Intent(this, McpService.class));
    }

    private void requestMediaPermission() {
        try {
            if (Build.VERSION.SDK_INT >= 33) {
                String[] perms = new String[]{Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_AUDIO};
                boolean need = false;
                for (String p : perms) if (checkSelfPermission(p) != PackageManager.PERMISSION_GRANTED) { need = true; break; }
                if (need) requestPermissions(perms, MEDIA);
            } else if (Build.VERSION.SDK_INT >= 23) {
                if (checkSelfPermission(Manifest.permission.READ_EXTERNAL_STORAGE) != PackageManager.PERMISSION_GRANTED) {
                    requestPermissions(new String[]{Manifest.permission.READ_EXTERNAL_STORAGE}, MEDIA);
                }
            }
        } catch (RuntimeException ignored) {}
    }

    private void startKeepAlive() {
        if (!resumed || askingPermission || McpService.running) return;
        try {
            if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                    != PackageManager.PERMISSION_GRANTED) {
                askingPermission = true;
                requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, NOTIFICATIONS);
                return;
            }
            startForegroundService(new Intent(this, McpService.class));
        } catch (RuntimeException e) {
            askingPermission = false;
            stopKeepAlive();
            Toast.makeText(this, "Could not keep MCP active in the background", Toast.LENGTH_LONG).show();
        }
    }

    @Override public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(code, permissions, results);
        if (code == MEDIA) return;
        if (code != NOTIFICATIONS) return;
        askingPermission = false;
        if (!requested) return;
        if (results.length > 0 && results[0] == PackageManager.PERMISSION_GRANTED) {
            startKeepAlive();
        } else {
            stopKeepAlive();
            Toast.makeText(this, "Allow notifications to keep MCP active in the background",
                    Toast.LENGTH_LONG).show();
        }
    }

    /** The listener lives in Rust. This service only keeps its process in the foreground. */
    public static final class McpService extends Service {
        private static final String CHANNEL = "mcp";
        private static final String STOP = "org.exocore.exoalight.STOP_KEEP_ALIVE";
        private static boolean running;

        @Override public IBinder onBind(Intent intent) { return null; }

        @Override public int onStartCommand(Intent intent, int flags, int id) {
            if (!requested || intent == null || STOP.equals(intent.getAction())) {
                requested = false;
                keepAliveStopped(intent != null && STOP.equals(intent.getAction()));
                stopForeground(STOP_FOREGROUND_REMOVE);
                stopSelf(id);
                return START_NOT_STICKY;
            }
            try {
                NotificationManager manager = getSystemService(NotificationManager.class);
                manager.createNotificationChannel(new NotificationChannel(
                        CHANNEL, "MCP background editing", NotificationManager.IMPORTANCE_LOW));
                if (!manager.areNotificationsEnabled() ||
                        manager.getNotificationChannel(CHANNEL).getImportance() == NotificationManager.IMPORTANCE_NONE) {
                    throw new IllegalStateException("MCP notification disabled");
                }
                int options = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;
                PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, EditorActivity.class)
                        .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP), options);
                PendingIntent stop = PendingIntent.getService(this, 1,
                        new Intent(this, McpService.class).setAction(STOP), options);
                int icon = getResources().getIdentifier("ic_mcp", "drawable", getPackageName());
                if (icon == 0) icon = android.R.drawable.ic_dialog_info;
                Notification note = new Notification.Builder(this, CHANNEL)
                        .setSmallIcon(icon)
                        .setContentTitle("ExoAlight MCP")
                        .setContentText("Background editing is active")
                        .setContentIntent(open)
                        .setOngoing(true)
                        .setOnlyAlertOnce(true)
                        .setCategory(Notification.CATEGORY_SERVICE)
                        .addAction(new Notification.Action.Builder(Icon.createWithResource(this, icon),
                                "Stop tunnel & keep-alive", stop).build())
                        .build();
                startForeground(82, note);
                running = true;
            } catch (RuntimeException e) {
                requested = false;
                keepAliveStopped(false);
                stopSelf(id);
                Toast.makeText(this, "MCP keep-alive unavailable. Check notification settings.",
                        Toast.LENGTH_LONG).show();
            }
            return START_NOT_STICKY;
        }

        @Override public void onDestroy() {
            running = false;
            requested = false;
            keepAliveStopped(false);
            super.onDestroy();
        }
    }

    public void copyText(String text) {
        ClipData clip = ClipData.newPlainText("ExoAlight MCP", text);
        PersistableBundle extras = new PersistableBundle();
        extras.putBoolean("android.content.extra.IS_SENSITIVE", true);
        clip.getDescription().setExtras(extras);
        getSystemService(ClipboardManager.class).setPrimaryClip(clip);
    }

    public void openRelease(String url) {
        if (!url.equals(RELEASES) && !url.equals(RELEASES + "/latest")
                && !(url.startsWith(RELEASES + "/tag/v") && url.substring(RELEASES.length() + 6)
                         .matches("[0-9]+[.][0-9]+[.][0-9]+"))) {
            throw new IllegalArgumentException("Invalid release URL");
        }
        startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE));
    }

    // Called from a Rust worker. Never trust a redirect or allocate based on a remote length.
    public String latestRelease() throws IOException {
        URL url = new URL("https://api.github.com/repos/Exocore-Organization/ExoAlight/releases/latest");
        return fetch(url, null, 256 * 1024);
    }

    public String checkTunnel(String endpoint, String token) throws IOException {
        if (!endpoint.matches("https://[a-z0-9-]+[.]trycloudflare[.]com/mcp") || token.isEmpty()) {
            throw new IOException("Invalid MCP tunnel");
        }
        return fetch(new URL(endpoint), token, 4096);
    }

    private String fetch(URL url, String token, int limit) throws IOException {
        HttpsURLConnection conn = (HttpsURLConnection) url.openConnection();
        try {
            conn.setConnectTimeout(6000);
            conn.setReadTimeout(6000);
            conn.setInstanceFollowRedirects(false);
            conn.setRequestProperty("User-Agent", "ExoAlight-Android");
            conn.setUseCaches(false);
            if (token == null) {
                conn.setRequestProperty("Accept", "application/vnd.github+json");
            } else {
                byte[] ping = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}".getBytes(StandardCharsets.UTF_8);
                conn.setRequestMethod("POST");
                conn.setRequestProperty("Authorization", "Bearer " + token);
                conn.setRequestProperty("Content-Type", "application/json");
                conn.setRequestProperty("Accept", "application/json, text/event-stream");
                conn.setDoOutput(true);
                conn.setFixedLengthStreamingMode(ping.length);
                try (OutputStream out = conn.getOutputStream()) {
                    out.write(ping);
                }
            }
            if (conn.getResponseCode() != 200) throw new IOException("Service unavailable");
            try (InputStream in = conn.getInputStream()) {
                ByteArrayOutputStream bytes = new ByteArrayOutputStream();
                byte[] block = new byte[8192];
                for (int n; (n = in.read(block)) != -1;) {
                    if (bytes.size() + n > limit) throw new IOException("Oversized response");
                    bytes.write(block, 0, n);
                }
                return bytes.toString(StandardCharsets.UTF_8.name());
            }
        } finally {
            conn.disconnect();
        }
    }

    private static final class Choice {
        final CountDownLatch ready = new CountDownLatch(1);
        Intent result;
        String error;
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        exports.result(request, result, data);
        Choice choice = pending.get();
        if (request == REQUEST && choice != null) {
            if (result == RESULT_OK) choice.result = data;
            choice.ready.countDown();
        }
    }

    // Called on a Rust worker thread. Only dispatching the Intent needs the UI thread.
    public String pick(String kind, boolean multiple, String folder) {
        Choice choice = new Choice();
        if (!pending.compareAndSet(null, choice)) return "A picker is already open";
        try {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE);
            intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple);
            intent.setType("*/*");
            switch (kind) {
                case "media":
                    intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[]{"image/*", "video/mp4"});
                    break;
                case "image": intent.setType("image/*"); break;
                case "audio": intent.setType("audio/*"); break;
                case "zip": intent.setType("application/zip"); break;
            }
            runOnUiThread(() -> {
                if (isDestroyed() || isFinishing()) { choice.ready.countDown(); return; }
                try { startActivityForResult(intent, REQUEST); }
                catch (RuntimeException e) {
                    choice.error = "Could not open the file manager";
                    choice.ready.countDown();
                }
            });
            choice.ready.await();
            if (choice.error != null) return choice.error;
            if (choice.result == null) return "";
            ClipData items = choice.result.getClipData();
            int count = items == null ? 1 : items.getItemCount();
            if (count > (multiple ? 16 : 1)) return "Too many files selected";
            long remaining = (kind.equals("zip") ? 64 : kind.equals("font") ? 12 : 20) * 1048576L;
            byte[] buffer = new byte[65536];
            for (int i = 0; i < count; i++) {
                Uri uri = items == null ? choice.result.getData() : items.getItemAt(i).getUri();
                if (uri == null || !"content".equals(uri.getScheme())) return "Choose a document";
                String name;
                try (Cursor cursor = getContentResolver().query(uri,
                        new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
                    if (cursor == null || !cursor.moveToFirst()) return "Missing file name";
                    name = cursor.getString(0);
                }
                if (name == null || name.isEmpty() || name.equals(".") || name.equals("..")
                        || name.contains("/") || name.contains("\\")) return "Invalid file name";
                File dir = new File(folder, Integer.toString(i));
                if (!dir.mkdir()) return "Cannot stage file";
                try (InputStream in = getContentResolver().openInputStream(uri);
                     OutputStream out = new FileOutputStream(new File(dir, name))) {
                    if (in == null) return "Cannot read document";
                    for (int n; (n = in.read(buffer)) != -1;) {
                        remaining -= n;
                        if (remaining < 0) return "Selection exceeds the import limit";
                        out.write(buffer, 0, n);
                    }
                }
            }
            return "";
        } catch (IOException | RuntimeException e) {
            return "Could not read the selected files";
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return "Import interrupted";
        } finally {
            pending.compareAndSet(choice, null);
        }
    }
}
