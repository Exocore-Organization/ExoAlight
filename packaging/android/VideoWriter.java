package org.exocore.exoalight;

import android.media.Image;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaMuxer;
import android.os.SystemClock;
import java.io.FileInputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;

/** One AVC encoder and one bounded audio source on the export worker. */
final class VideoWriter {
    private static final int EOS = MediaCodec.BUFFER_FLAG_END_OF_STREAM;
    private static final int CONFIG = MediaCodec.BUFFER_FLAG_CODEC_CONFIG;
    private final MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
    private MediaCodec encoder;
    private MediaMuxer mux;
    private int track = -1;
    private final int width, height;
    private Audio audio;

    VideoWriter(String path, int w, int h, float fps, String sound, boolean copy) throws IOException {
        width = w;
        height = h;
        try {
            if (!sound.isEmpty()) {
                audio = new Audio();
                audio.open(sound, copy);
            }
            MediaFormat format = MediaFormat.createVideoFormat("video/avc", w, h);
            format.setInteger(MediaFormat.KEY_COLOR_FORMAT,
                MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible);
            format.setInteger(MediaFormat.KEY_BIT_RATE,
                Math.max(800000, Math.min(60000000, Math.round(w * (float)h * fps * 0.20f))));
            format.setFloat(MediaFormat.KEY_FRAME_RATE, fps);
            format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1);
            format.setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT601_NTSC);
            format.setInteger(MediaFormat.KEY_COLOR_RANGE, MediaFormat.COLOR_RANGE_LIMITED);
            encoder = MediaCodec.createEncoderByType("video/avc");
            encoder.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
            encoder.start();
            mux = new MediaMuxer(path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
        } catch (IOException | RuntimeException e) {
            close();
            throw e;
        }
    }

    // Flexible YUV allows both planar and interleaved UV, including row padding.
    static void plane(ByteBuffer src, ByteBuffer dst, int width, int height, int row, int step) {
        int start = dst.position();
        int end = src.limit();
        for (int y = 0; y < height; y++) {
            int offset = start + y * row;
            if (step == 1) {
                dst.position(offset);
                src.limit(src.position() + width);
                dst.put(src);
            } else {
                for (int x = 0; x < width; x++) dst.put(offset + x * step, src.get());
            }
        }
        src.limit(end);
    }

    private int input() throws IOException {
        long until = SystemClock.elapsedRealtime() + 10000;
        while (SystemClock.elapsedRealtime() < until) {
            int index = encoder.dequeueInputBuffer(5000);
            if (index >= 0) return index;
            drain(false);
        }
        throw new IOException("AVC encoder timeout");
    }

    public void transfer(long us, ByteBuffer src) throws IOException {
        int index = input();
        Image image = encoder.getInputImage(index);
        if (image == null) throw new IOException("No encoder YUV planes");
        Image.Plane[] planes = image.getPlanes();
        for (int i = 0; i < 3; i++) {
            Image.Plane p = planes[i];
            int divisor = i == 0 ? 1 : 2;
            plane(src, p.getBuffer(), width / divisor, height / divisor,
                  p.getRowStride(), p.getPixelStride());
        }
        encoder.queueInputBuffer(index, 0, src.capacity(), us, 0);
        drain(false);
    }

    private void drain(boolean last) throws IOException {
        long until = SystemClock.elapsedRealtime() + 15000;
        while (SystemClock.elapsedRealtime() < until) {
            int index = encoder.dequeueOutputBuffer(info, last ? 10000 : 0);
            if (index == MediaCodec.INFO_TRY_AGAIN_LATER) {
                if (!last) return;
            } else if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                track = mux.addTrack(encoder.getOutputFormat());
                if (audio != null) audio.track = mux.addTrack(audio.format);
                mux.start();
            } else if (index >= 0) {
                if ((info.flags & CONFIG) == 0 && info.size > 0) {
                    if (audio != null) audio.writeUntil(mux, info.presentationTimeUs);
                    mux.writeSampleData(track, encoder.getOutputBuffer(index), info);
                }
                encoder.releaseOutputBuffer(index, false);
                if ((info.flags & EOS) != 0) return;
            }
        }
        throw new IOException("AVC drain timed out");
    }

    public void finish(long endUs) throws IOException {
        encoder.queueInputBuffer(input(), 0, 0, endUs, EOS);
        drain(true);
        if (track < 0) throw new IOException("No video track");
        if (audio != null) audio.writeUntil(mux, endUs - 1);
        // Specify the duration of the final frame, even for a one-frame project.
        info.set(0, 0, endUs, EOS);
        mux.writeSampleData(track, ByteBuffer.allocateDirect(0), info);
        mux.stop();
    }

    public void close() {
        if (encoder != null) encoder.release();
        if (audio != null) audio.close();
        if (mux != null) mux.release();
    }

    // Keep at most one encoded packet pending while the video encoder catches up.
    private static final class Audio {
        private final MediaCodec.BufferInfo packet = new MediaCodec.BufferInfo();
        private MediaExtractor source;
        private MediaCodec aac;
        private FileChannel pcm;
        private ByteBuffer bytes;
        private MediaFormat format;
        private int track;
        private long samples;
        private boolean done, sentEnd;
        private int held = -1;

        void open(String path, boolean copy) throws IOException {
            if (copy) {
                source = new MediaExtractor();
                try (FileInputStream in = new FileInputStream(path)) {
                    source.setDataSource(in.getFD());
                }
                for (int i = 0; i < source.getTrackCount(); i++) {
                    MediaFormat f = source.getTrackFormat(i);
                    if ("audio/mp4a-latm".equals(f.getString(MediaFormat.KEY_MIME))) {
                        source.selectTrack(i);
                        format = f;
                        bytes = ByteBuffer.allocateDirect(65536);
                        break;
                    }
                }
                if (format == null) throw new IOException("AAC track missing");
            } else {
                pcm = new FileInputStream(path).getChannel();
                MediaFormat f = MediaFormat.createAudioFormat("audio/mp4a-latm", 48000, 2);
                f.setInteger(MediaFormat.KEY_BIT_RATE, 256000);
                f.setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC);
                aac = MediaCodec.createEncoderByType("audio/mp4a-latm");
                aac.configure(f, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
                aac.start();
            }
            advance();
            if (format == null) throw new IOException("Cannot encode audio");
        }

        void writeUntil(MediaMuxer mux, long us) throws IOException {
            while (!done && packet.presentationTimeUs <= us) {
                if (packet.presentationTimeUs >= 0) mux.writeSampleData(track, bytes, packet);
                advance();
            }
        }

        private void advance() throws IOException {
            if (source != null) {
                bytes.clear();
                long pts = source.getSampleTime();
                if (source.getSampleSize() > bytes.capacity()) throw new IOException("Oversized AAC packet");
                int n = source.readSampleData(bytes, 0);
                if (n < 0) { done = true; return; }
                packet.set(0, n, pts, MediaCodec.BUFFER_FLAG_KEY_FRAME);
                source.advance();
                return;
            }
            if (held >= 0) {
                aac.releaseOutputBuffer(held, false);
                held = -1;
                if ((packet.flags & EOS) != 0) { done = true; return; }
            }
            long until = SystemClock.elapsedRealtime() + 10000;
            while (SystemClock.elapsedRealtime() < until) {
                int in = sentEnd ? -1 : aac.dequeueInputBuffer(0);
                if (in >= 0) {
                    ByteBuffer buf = aac.getInputBuffer(in);
                    buf.clear();
                    buf.limit(Math.min(4096, buf.capacity() & ~3));
                    while (buf.hasRemaining() && pcm.read(buf) > 0) {}
                    int size = buf.position();
                    sentEnd = size == 0;
                    aac.queueInputBuffer(in, 0, size, samples * 1000000L / 48000, sentEnd ? EOS : 0);
                    samples += size / 4;
                }
                int out = aac.dequeueOutputBuffer(packet, in < 0 ? 5000 : 0);
                if (out == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    format = aac.getOutputFormat();
                } else if (out >= 0) {
                    if (packet.size > 0 && (packet.flags & CONFIG) == 0) {
                        held = out;
                        bytes = aac.getOutputBuffer(out);
                        return;
                    }
                    aac.releaseOutputBuffer(out, false);
                    if ((packet.flags & EOS) != 0) { done = true; return; }
                }
            }
            throw new IOException("AAC encoder timeout");
        }

        void close() {
            if (source != null) source.release();
            if (aac != null) aac.release();
            if (pcm != null) try { pcm.close(); } catch (IOException ignored) {}
        }
    }
}
