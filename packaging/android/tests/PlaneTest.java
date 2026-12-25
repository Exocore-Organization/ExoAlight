package org.exocore.exoalight;

import java.nio.ByteBuffer;

/** Run on the host JVM with android.jar on the classpath. No device required. */
public final class PlaneTest {
    public static void main(String[] args) {
        for (int step : new int[]{1, 2}) {
            ByteBuffer source = ByteBuffer.allocateDirect(24);
            for (int i = 0; i < 24; i++) source.put((byte)(i+1));
            source.flip();
            for (int plane = 0; plane < 3; plane++) {
                ByteBuffer destination = ByteBuffer.allocateDirect(2 * 12 + 4);
                destination.position(3);
                VideoWriter.plane(source, destination, 4, 2, 12, step);
                for (int i = 0; i < destination.capacity(); i++) {
                    int x = (i - 3) % 12;
                    int y = (i - 3) / 12;
                    int expected = x >= 0 && y < 2 && x % step == 0 && x / step < 4
                        ? plane * 8 + 4*y + x/step + 1 : 0;
                    if (destination.get(i) != expected)
                        throw new AssertionError("Plane " + plane + " byte " + i);
                }
            }
            if (source.hasRemaining()) throw new AssertionError("Incomplete I420 input");
        }
    }
}
