package org.exocore.exoalight;

import android.app.NativeActivity;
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
    static { System.loadLibrary("exoalight_app"); }
    private native void bind(boolean attach);
    private final AtomicReference<Choice> pending = new AtomicReference<>();
    private static final int REQUEST = 81;

    @Override protected void onCreate(Bundle saved) {
        try {
            // The two APKs own different libraries. Never reuse the other app's MCP listener.
            if ((getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
                Os.setenv("EXOALIGN_MCP_PORT", "20344", true);
            }
            File base = getExternalFilesDir(null);
            if (base == null) base = getFilesDir();
            Os.setenv("EXOALIGHT_PROJECTS_DIR", new File(base, "exocore/ExoAlight").getPath(), true);
            Os.setenv("TMPDIR", getCacheDir().getPath(), true);
        } catch (android.system.ErrnoException e) {
            throw new IllegalStateException("Cannot configure project storage", e);
        }
        bind(true);
        super.onCreate(saved);
    }

    @Override protected void onDestroy() {
        bind(false);
        Choice choice = pending.getAndSet(null);
        if (choice != null) choice.ready.countDown();
        super.onDestroy();
    }

    private static final class Choice {
        final CountDownLatch ready = new CountDownLatch(1);
        Intent result;
        String error;
    }

    @Override protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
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
