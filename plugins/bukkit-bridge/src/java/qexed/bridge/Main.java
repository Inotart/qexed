package qexed.bridge;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.List;
import java.util.logging.Level;
import java.util.logging.Logger;
import org.bukkit.Bukkit;

/** JVM bridge entry point: stdio frame loop; all diagnostics go to stderr via standard logging. */
public final class Main {
    private static final Logger LOG = Logger.getLogger("qexed.bridge.main");

    public static void main(String[] args) {
        configureLogging();
        Path pluginsDir = parsePluginsDir(args);
        LOG.info("starting qexed Bukkit bridge (plugins=" + pluginsDir + ")");
        Bridge bridge = new Bridge(pluginsDir);
        bridge.loadPlugins();

        DataInputStream in = new DataInputStream(new BufferedInputStream(System.in));
        DataOutputStream out = new DataOutputStream(new BufferedOutputStream(System.out));
        bridge.setPushSink((event, payload) -> {
            synchronized (out) {
                Protocol.writeFrame(out, Protocol.encodePush(event, payload));
            }
        });
        try {
            while (true) {
                byte[] frame = Protocol.readFrame(in);
                if (frame == null) break;
                try {
                    byte[] response = handle(bridge, out, frame);
                    if (response != null) {
                        synchronized (out) {
                            Protocol.writeFrame(out, response);
                        }
                    }
                } catch (Throwable ex) {
                    LOG.log(Level.WARNING, "request failed", ex);
                    int seq = frame.length >= 5 ? Protocol.readU32(frame, 1) : 0;
                    synchronized (out) {
                        Protocol.writeFrame(out, Protocol.encodeResponse(seq, Protocol.STATUS_ERROR,
                                String.valueOf(ex.getMessage()).getBytes(StandardCharsets.UTF_8)));
                    }
                }
            }
        } catch (IOException ex) {
            LOG.log(Level.WARNING, "stdio frame loop ended: " + ex.getMessage(), ex);
        } finally {
            bridge.shutdown();
        }
    }

    private static byte[] handle(Bridge bridge, DataOutputStream out, byte[] frame) throws IOException {
        if (frame.length < 6) throw new IllegalArgumentException("frame too short: " + frame.length);
        int version = frame[0] & 0xff;
        if (version != Protocol.VERSION) {
            return Protocol.encodeResponse(Protocol.readU32(frame, 1), Protocol.STATUS_ERROR,
                    ("unsupported protocol version " + version).getBytes(StandardCharsets.UTF_8));
        }
        int seq = Protocol.readU32(frame, 1);
        int op = frame[5] & 0xff;
        byte[] payload = new byte[frame.length - 6];
        System.arraycopy(frame, 6, payload, 0, payload.length);
        return switch (op) {
            case Protocol.OP_PING -> Protocol.encodeResponse(seq, Protocol.STATUS_OK,
                    "pong".getBytes(StandardCharsets.UTF_8));
            case Protocol.OP_DESCRIBE -> Protocol.encodeResponse(seq, Protocol.STATUS_OK,
                    Protocol.encodeMethodList(List.of("dispatch", "plugins", "commands",
                            "stats", "subscriptions", "push", "kill")));
            case Protocol.OP_CALL -> {
                Protocol.NamedPayload named = Protocol.readNamedPayload(payload, 0);
                byte[] result = bridge.callMethod(named.name(), named.payload());
                yield Protocol.encodeResponse(seq, Protocol.STATUS_OK, result);
            }
            case Protocol.OP_NOTIFY -> {
                Protocol.NamedPayload named = Protocol.readNamedPayload(payload, 0);
                bridge.notify(named.name(), named.payload());
                yield Protocol.encodeResponse(seq, Protocol.STATUS_OK, new byte[0]);
            }
            case Protocol.OP_SHUTDOWN -> {
                synchronized (out) {
                    Protocol.writeFrame(out, Protocol.encodeResponse(seq, Protocol.STATUS_OK, new byte[0]));
                }
                bridge.shutdown();
                System.err.flush();
                System.out.flush();
                System.exit(0);
                yield null;
            }
            default -> Protocol.encodeResponse(seq, Protocol.STATUS_ERROR,
                    ("unsupported op " + op).getBytes(StandardCharsets.UTF_8));
        };
    }

    private static Path parsePluginsDir(String[] args) {
        for (int i = 0; i < args.length; i++) {
            if ("--plugins".equals(args[i]) && i + 1 < args.length) return Path.of(args[i + 1]);
        }
        String env = System.getenv("QEXED_BUKKIT_PLUGINS_DIR");
        return Path.of(env == null || env.isBlank() ? "plugins" : env);
    }

    private static void configureLogging() {
        Logger root = Logger.getLogger("");
        root.setUseParentHandlers(false);
        for (var handler : root.getHandlers()) root.removeHandler(handler);
        var handler = new java.util.logging.Handler() {
            @Override public void publish(java.util.logging.LogRecord record) {
                System.err.println("[" + record.getLevel().getName() + "] " + record.getMessage());
                if (record.getThrown() != null) record.getThrown().printStackTrace(System.err);
            }
            @Override public void flush() { System.err.flush(); }
            @Override public void close() { }
        };
        handler.setLevel(Level.INFO);
        root.addHandler(handler);
        root.setLevel(Level.INFO);
        Bukkit.getLogger().setLevel(Level.ALL);
    }
}
