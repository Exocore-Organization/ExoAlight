package org.exocore.exoalight;

import android.app.Activity;
import android.content.*;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.provider.MediaStore;
import android.widget.Toast;
import java.io.*;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;

/** Publish a completed file. No broad external-storage permission. */
final class ExportFiles {
    private static final String ROOT = "DCIM/ExoAlight";
    private static final int PICK = 4851;
    private static final int ACCESS = Intent.FLAG_GRANT_READ_URI_PERMISSION |
                                      Intent.FLAG_GRANT_WRITE_URI_PERMISSION;
    private final Context app;
    private final AtomicReference<CountDownLatch> choosing = new AtomicReference<>();

    ExportFiles(Context app) { this.app = app; }

    void cancel() {
        CountDownLatch latch = choosing.getAndSet(null);
        if (latch != null) latch.countDown();
    }

    private static boolean allowed(Uri uri) {
        if (uri == null || !"com.android.externalstorage.documents".equals(uri.getAuthority())
            || !DocumentsContract.isTreeUri(uri)) return false;
        String id = DocumentsContract.getTreeDocumentId(uri);
        return id.equals("primary:DCIM") || id.equals("primary:" + ROOT);
    }

    void result(int request, int result, Intent data) {
        if (request != PICK || choosing.get() == null) return;
        try {
            if (result == Activity.RESULT_OK && data != null && allowed(data.getData())) {
                app.getContentResolver().takePersistableUriPermission(data.getData(), ACCESS);
            }
        } catch (SecurityException denied) {
            // The worker checks the persisted permission before creating any files.
        } finally { cancel(); }
    }

    private Uri permission() {
        for (UriPermission p : app.getContentResolver().getPersistedUriPermissions()) {
            if (p.isReadPermission() && p.isWritePermission() && allowed(p.getUri())) return p.getUri();
        }
        return null;
    }

    private Uri directory() throws Exception {
        Uri tree = permission();
        if (tree == null) {
            if (!(app instanceof Activity)) throw new IOException("Choose DCIM in the editor before saving from MCP");
            Activity editor = (Activity) app;
            CountDownLatch latch = new CountDownLatch(1);
            if (!choosing.compareAndSet(null, latch)) throw new IOException("Finish the folder request first");
            editor.runOnUiThread(() -> {
                if (choosing.get() != latch) return;
                Toast.makeText(app, "Choose DCIM or DCIM/ExoAlight, then Use this folder", Toast.LENGTH_LONG).show();
                Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                pick.putExtra(DocumentsContract.EXTRA_INITIAL_URI, DocumentsContract.buildDocumentUri(
                        "com.android.externalstorage.documents", "primary:DCIM"));
                pick.addFlags(ACCESS | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION |
                              Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
                try { editor.startActivityForResult(pick, PICK); }
                catch (RuntimeException e) { cancel(); }
            });
            try { latch.await(3, TimeUnit.MINUTES); }
            finally { choosing.compareAndSet(latch, null); }
            tree = permission();
            if (tree == null) throw new IOException("Choose DCIM or DCIM/ExoAlight to save files");
        }
        String id = DocumentsContract.getTreeDocumentId(tree);
        Uri folder = DocumentsContract.buildDocumentUriUsingTree(tree, id);
        if (id.equals("primary:" + ROOT)) return folder;
        ContentResolver resolver = app.getContentResolver();
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree,id);
        try (Cursor c = resolver.query(children, new String[]{Document.COLUMN_DOCUMENT_ID},null,null,null)) {
            if (c == null) throw new IOException("Cannot read DCIM");
            while (c.moveToNext()) {
                if (("primary:" + ROOT).equalsIgnoreCase(c.getString(0)))
                    return DocumentsContract.buildDocumentUriUsingTree(tree,c.getString(0));
            }
        }
        return DocumentsContract.createDocument(resolver, folder, Document.MIME_TYPE_DIR, "ExoAlight");
    }

    String publish(String source, String name) {
        ContentResolver resolver = app.getContentResolver();
        boolean video = name.endsWith(".mp4");
        boolean gif = name.endsWith(".gif");
        boolean media = Build.VERSION.SDK_INT >= 29 && (video || gif);
        String mime = video ? "video/mp4" : gif ? "image/gif" : "application/zip";
        Uri uri = null;
        try {
            if (media) {
                ContentValues values = new ContentValues();
                values.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
                values.put(MediaStore.MediaColumns.MIME_TYPE, mime);
                values.put(MediaStore.MediaColumns.RELATIVE_PATH, ROOT + "/");
                values.put(MediaStore.MediaColumns.IS_PENDING, 1);
                uri = resolver.insert(video ? MediaStore.Video.Media.EXTERNAL_CONTENT_URI :
                                      MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values);
            } else {
                Uri dir = directory();
                if (dir == null) throw new IOException("Cannot create " + ROOT);
                uri = DocumentsContract.createDocument(resolver, dir, mime, name);
            }
            if (uri == null) throw new IOException("Cannot create export");
            try (InputStream in = new FileInputStream(source);
                 OutputStream out = resolver.openOutputStream(uri, "w")) {
                if (out == null) throw new IOException("Cannot open export");
                byte[] buffer = new byte[131072];
                long written = 0;
                for (int n; (n = in.read(buffer)) != -1;) {
                    out.write(buffer, 0, n);
                    written += n;
                }
                if (written == 0 || written != new File(source).length()) throw new IOException("Incomplete export");
            }
            try (Cursor c = resolver.query(uri,new String[]{Document.COLUMN_DISPLAY_NAME},null,null,null)) {
                if (c != null && c.moveToFirst()) name = c.getString(0);
            }
            if (media) {
                ContentValues ready = new ContentValues();
                ready.put(MediaStore.MediaColumns.IS_PENDING, 0);
                if (resolver.update(uri,ready,null,null) != 1) throw new IOException("Cannot publish export");
            }
            return new File(Environment.getExternalStorageDirectory(), ROOT + "/" + name).getPath();
        } catch (Exception e) {
            if (uri != null) {
                try {
                    if (media) resolver.delete(uri, null, null);
                    else DocumentsContract.deleteDocument(resolver, uri);
                } catch (Exception ignored) {}
            }
            return "!" + (e.getMessage() != null ? e.getMessage() : "Cannot save to " + ROOT);
        }
    }
}
