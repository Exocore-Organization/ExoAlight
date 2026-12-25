package org.exocore.exoalight;

import android.graphics.*;
import android.media.MediaMetadataRetriever;
import java.io.IOException;
import java.io.FileInputStream;
import java.nio.ByteBuffer;

/** Synchronous reads on the decoder worker. Reuse the destination for scaling. */
final class VideoReader {
    private MediaMetadataRetriever video;
    private final int width, height;
    private Bitmap scaled;
    private Canvas canvas;
    private final Paint filter = new Paint(Paint.FILTER_BITMAP_FLAG);

    VideoReader(String path, int w, int h) throws IOException {
        width = w;
        height = h;
        video = new MediaMetadataRetriever();
        try (FileInputStream in = new FileInputStream(path)) {
            video.setDataSource(in.getFD());
        } catch (IOException | RuntimeException error) {
            close();
            throw error;
        }
    }

    private void prepare() {
        if (scaled != null) return;
        scaled = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        canvas = new Canvas(scaled);
    }

    public void transfer(long us, ByteBuffer out) throws IOException {
        Bitmap frame = null;
        try {
            frame = video.getScaledFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST, width, height);
            if (frame == null) frame = video.getFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST);
            if (frame == null) throw new IOException("Missing picture");
            if (frame.getWidth() == width && frame.getHeight() == height &&
                frame.getConfig() == Bitmap.Config.ARGB_8888 && frame.getRowBytes() == width * 4) {
                frame.copyPixelsToBuffer(out);
                return;
            }
            prepare();
            canvas.drawBitmap(frame, null, new Rect(0,0,width,height), filter);
            scaled.copyPixelsToBuffer(out);
        } finally {
            if (frame != null) frame.recycle();
        }
    }

    public void close() throws IOException {
        if (scaled != null) scaled.recycle();
        if (video != null) video.release();
    }
}
