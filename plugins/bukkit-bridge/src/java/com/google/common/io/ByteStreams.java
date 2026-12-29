package com.google.common.io;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/** Guava ByteStreams subset for third-party jar loading. */
public final class ByteStreams {
    private ByteStreams() {}

    public static byte[] toByteArray(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        copy(in, out);
        return out.toByteArray();
    }

    public static long copy(InputStream from, OutputStream to) throws IOException {
        byte[] buf = new byte[8192];
        long total = 0;
        int read;
        while ((read = from.read(buf)) >= 0) {
            to.write(buf, 0, read);
            total += read;
        }
        return total;
    }
}
