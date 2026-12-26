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

    private double fps;
    private int count, batch, first = -1;
    private java.util.List<Bitmap> pictures;

    VideoReader(String path, int w, int h, double constantFps) throws IOException {
        width = w;
        height = h;
        video = new MediaMetadataRetriever();
        try (FileInputStream in = new FileInputStream(path)) {
            video.setDataSource(in.getFD());
            if (constantFps > 0) {
                try {
                    count = Integer.parseInt(video.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_FRAME_COUNT));
                    int x = Integer.parseInt(video.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH));
                    int y = Integer.parseInt(video.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT));
                    // At most 12 MiB of ARGB pictures per stream. Prefer scaled
                    // timestamp reads for large sources or small thumbnails.
                    long pixels = (long)x*y;
                    if (pixels > 0 && pixels <= (long)w*h*3 && count > 1) {
                        batch = (int)Math.min(6, (3L*1024*1024)/pixels);
                        if (batch >= 2) fps = constantFps;
                    }
                } catch (RuntimeException badMetadata) { fps = 0; }
            }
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

    private void clearBatch() {
        if (pictures != null) {
            for (Bitmap b : pictures) if (b != null) b.recycle();
            pictures = null;
        }
    }

    private Bitmap indexed(long us) {
        if (fps <= 0) return null;
        int index = (int)Math.min(count - 1, Math.round(us * fps / 1000000.0));
        try {
            if (pictures == null || index < first || index >= first + pictures.size()) {
                clearBatch();
                first = index;
                pictures = video.getFramesAtIndex(index, Math.min(count-index, batch));
            }
            return pictures.get(index-first);
        } catch (RuntimeException unsupported) {
            clearBatch();
            fps = 0;
            return null;
        }
    }

    public void transfer(long us, ByteBuffer out) throws IOException {
        Bitmap frame = indexed(us);
        boolean borrowed = frame != null;
        try {
            if (!borrowed) frame = video.getScaledFrameAtTime(us, MediaMetadataRetriever.OPTION_CLOSEST, width, height);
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
            if (!borrowed && frame != null) frame.recycle();
        }
    }

    public void close() throws IOException {
        clearBatch();
        if (scaled != null) scaled.recycle();
        if (video != null) video.release();
    }
}
