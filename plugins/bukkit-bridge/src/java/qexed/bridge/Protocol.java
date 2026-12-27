package qexed.bridge;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/** Byte-level codec for qexed process frame protocol v1 (little-endian). */
public final class Protocol {
    private Protocol() {}

    public static final int VERSION = 1;
    public static final int MAX_FRAME_BYTES = 64 * 1024 * 1024;

    public static final int OP_PING = 1;
    public static final int OP_GENERATE = 2;
    public static final int OP_SHUTDOWN = 3;
    public static final int OP_DESCRIBE = 4;
    public static final int OP_CALL = 5;
    public static final int OP_NOTIFY = 6;

    public static final int STATUS_OK = 0;
    public static final int STATUS_ERROR = 1;
    public static final int STATUS_PUSH = 255;

    /** Read a `u32 body_len LE` + body frame; returns null at clean EOF. */
    public static byte[] readFrame(DataInputStream in) throws IOException {
        byte[] lenBytes = new byte[4];
        try {
            in.readFully(lenBytes);
        } catch (EOFException ex) {
            return null;
        }
        int len = readU32(lenBytes, 0);
        if (len < 0 || len > MAX_FRAME_BYTES) {
            throw new IOException("frame length " + len + " exceeds limit " + MAX_FRAME_BYTES);
        }
        byte[] body = new byte[len];
        in.readFully(body);
        return body;
    }

    /** Write a length-prefixed frame and flush the stream. */
    public static void writeFrame(DataOutputStream out, byte[] body) throws IOException {
        if (body.length > MAX_FRAME_BYTES) {
            throw new IOException("frame too large: " + body.length);
        }
        out.writeInt(Integer.reverseBytes(body.length));
        out.write(body);
        out.flush();
    }

    public static int readU16(byte[] data, int offset) {
        return (data[offset] & 0xff) | ((data[offset + 1] & 0xff) << 8);
    }

    public static int readU32(byte[] data, int offset) {
        return (data[offset] & 0xff)
                | ((data[offset + 1] & 0xff) << 8)
                | ((data[offset + 2] & 0xff) << 16)
                | ((data[offset + 3] & 0xff) << 24);
    }

    public static void writeU16(byte[] out, int offset, int value) {
        out[offset] = (byte) (value & 0xff);
        out[offset + 1] = (byte) ((value >>> 8) & 0xff);
    }

    public static void writeU32(byte[] out, int offset, int value) {
        out[offset] = (byte) (value & 0xff);
        out[offset + 1] = (byte) ((value >>> 8) & 0xff);
        out[offset + 2] = (byte) ((value >>> 16) & 0xff);
        out[offset + 3] = (byte) ((value >>> 24) & 0xff);
    }

    public static byte[] encodeResponse(int seq, int status, byte[] body) {
        byte[] out = new byte[6 + body.length];
        out[0] = (byte) VERSION;
        writeU32(out, 1, seq);
        out[5] = (byte) status;
        System.arraycopy(body, 0, out, 6, body.length);
        return out;
    }

    public static byte[] encodeMethodList(List<String> methods) {
        int total = 2;
        for (String method : methods) total += 2 + method.getBytes(StandardCharsets.UTF_8).length;
        byte[] out = new byte[total];
        writeU16(out, 0, methods.size());
        int cursor = 2;
        for (String method : methods) {
            byte[] name = method.getBytes(StandardCharsets.UTF_8);
            writeU16(out, cursor, name.length);
            cursor += 2;
            System.arraycopy(name, 0, out, cursor, name.length);
            cursor += name.length;
        }
        return out;
    }

    public static byte[] encodePush(String event, byte[] payload) {
        byte[] name = event.getBytes(StandardCharsets.UTF_8);
        byte[] out = new byte[6 + 2 + name.length + payload.length];
        out[0] = (byte) VERSION;
        writeU32(out, 1, 0);
        out[5] = (byte) STATUS_PUSH;
        writeU16(out, 6, name.length);
        System.arraycopy(name, 0, out, 8, name.length);
        System.arraycopy(payload, 0, out, 8 + name.length, payload.length);
        return out;
    }

    /** Read `u16 len + UTF-8 name` plus the remaining payload bytes from a request. */
    public static NamedPayload readNamedPayload(byte[] body, int offset) {
        if (body.length < offset + 2) throw new IllegalArgumentException("named payload truncated");
        int len = readU16(body, offset);
        if (body.length < offset + 2 + len) throw new IllegalArgumentException("name truncated");
        String name = new String(body, offset + 2, len, StandardCharsets.UTF_8);
        byte[] payload = new byte[body.length - offset - 2 - len];
        System.arraycopy(body, offset + 2 + len, payload, 0, payload.length);
        return new NamedPayload(name, payload);
    }

    public record NamedPayload(String name, byte[] payload) {}
}
