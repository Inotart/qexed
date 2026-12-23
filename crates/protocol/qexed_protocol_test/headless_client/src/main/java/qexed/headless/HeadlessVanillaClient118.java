package qexed.headless;

import com.google.gson.Gson;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.mojang.authlib.GameProfile;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;

import javax.crypto.Cipher;
import javax.crypto.SecretKey;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.net.InetSocketAddress;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;

import net.minecraft.SharedConstants;
import net.minecraft.network.Connection;
import net.minecraft.network.ConnectionProtocol;
import net.minecraft.network.PacketListener;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.TextComponent;
import net.minecraft.network.protocol.PacketFlow;
import net.minecraft.network.protocol.handshake.ClientIntentionPacket;
import net.minecraft.network.protocol.login.ClientLoginPacketListener;
import net.minecraft.network.protocol.login.ClientboundHelloPacket;
import net.minecraft.network.protocol.login.ClientboundLoginCompressionPacket;
import net.minecraft.network.protocol.login.ClientboundLoginDisconnectPacket;
import net.minecraft.network.protocol.login.ClientboundGameProfilePacket;
import net.minecraft.network.protocol.login.ServerboundHelloPacket;
import net.minecraft.network.protocol.login.ServerboundKeyPacket;
import net.minecraft.network.protocol.status.ClientStatusPacketListener;
import net.minecraft.network.protocol.status.ClientboundPongResponsePacket;
import net.minecraft.network.protocol.status.ClientboundStatusResponsePacket;
import net.minecraft.network.protocol.status.ServerStatus;
import net.minecraft.network.protocol.status.ServerboundPingRequestPacket;
import net.minecraft.network.protocol.status.ServerboundStatusRequestPacket;
import net.minecraft.network.protocol.game.ClientGamePacketListener;
import net.minecraft.network.protocol.game.ClientboundDisconnectPacket;
import net.minecraft.network.protocol.game.ClientboundKeepAlivePacket;
import net.minecraft.network.protocol.game.ClientboundLoginPacket;
import net.minecraft.network.protocol.game.ServerboundKeepAlivePacket;
import net.minecraft.util.Crypt;

/**
 * 1.18.2（协议 758）无头<strong>原版 Minecraft 客户端</strong>网络栈驱动。
 *
 * <p>由 `org.spongepowered.gradle.vanilla` 0.2.x 提供 Mojang 官方映射的
 * `joined-1.18.2.jar`，直接驱动原版 {@link Connection}、原版 Netty 管线、
 * 原版 {@link ConnectionProtocol} 包注册表、原版 RSA 加密与压缩，以及原版
 * {@link ClientboundLoginPacket}（内部经 {@code RegistryAccess.NETWORK_CODEC}
 * 与 {@code DimensionType.CODEC} 解码服务端维度 NBT）。不启动窗口/渲染器。
 *
 * <p>因此服务端若发送缺少 `min_y` / `height` 的 1.18 维度 NBT，原版解码器会
 * 直接抛出并断开连接，本驱动会如实报告失败；不会绕过真实客户端解码。
 */
public final class HeadlessVanillaClient118 {
    private static final Gson GSON = new Gson();

    private final String host;
    private final int port;
    private final String username;
    private final String mode;
    private final long timeoutMs;
    private final JsonObject report = new JsonObject();
    private final List<String> steps = new ArrayList<>();
    private final List<String> playPackets = new ArrayList<>();
    private CompletableFuture<Void> done = new CompletableFuture<>();

    private Connection connection;
    private String encryption = "None";
    private Integer compression;
    private String outcome;
    private String disconnectReason;
    private boolean finished;
    private long ping = -1;

    private HeadlessVanillaClient118(String host, int port, String username, String mode, long timeoutMs) {
        this.host = host;
        this.port = port;
        this.username = username;
        this.mode = mode;
        this.timeoutMs = timeoutMs;
        report.addProperty("mode", mode);
        report.addProperty("username", username);
        report.addProperty("host", host);
        report.addProperty("port", port);
        report.add("steps", new JsonArray());
        report.add("play_packets", new JsonArray());
    }

    public static void main(String[] args) {
        SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        String host = "127.0.0.1";
        int port = 25565;
        String username = "HeadlessVanilla";
        String mode = "login";
        long timeoutMs = 20_000;
        for (int i = 0; i < args.length; ) {
            String key = args[i];
            String value = i + 1 < args.length ? args[i + 1] : null;
            switch (key) {
                case "--host" -> host = require(value, key);
                case "--port" -> port = Integer.parseInt(require(value, key));
                case "--username" -> username = require(value, key);
                case "--mode" -> mode = require(value, key);
                case "--timeout-ms" -> timeoutMs = Long.parseLong(require(value, key));
                default -> throw new IllegalArgumentException("unknown argument: " + key);
            }
            i += 2;
        }
        new HeadlessVanillaClient118(host, port, username, mode, timeoutMs).run();
    }

    private static String require(String value, String key) {
        if (value == null) throw new IllegalArgumentException("missing value for " + key);
        return value;
    }

    private void run() {
        int protocol = SharedConstants.getProtocolVersion();
        report.addProperty("vanilla_version", SharedConstants.VERSION_STRING);
        report.addProperty("vanilla_protocol", protocol);
        try {
            attemptConnect();
        } catch (Throwable t) {
            if (outcome == null) outcome = "error";
            disconnectReason = t.getClass().getSimpleName() + ": " + t.getMessage();
            step("exception: " + disconnectReason);
        } finally {
            try {
                if (connection != null) connection.disconnect(new TextComponent("headless test finished"));
            } catch (Throwable ignored) {
                // 连接可能已关闭
            }
        }
        emit();
    }

    private void attemptConnect() {
        try {
            InetSocketAddress address = new InetSocketAddress(host, port);
            connection = Connection.connectToServer(address, false);
            // 1.18.2 的 connectToServer 返回时 channelActive 可能尚未触发（channel 字段仍为 null），
            // 必须等待原版设置 HANDSHAKING 协议并初始化管线后再发包，否则会出现协议/发包竞态。
            long connectDeadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(10);
            while (!connection.isConnected() && System.nanoTime() < connectDeadline) {
                Thread.sleep(5);
            }
            if (!connection.isConnected()) {
                throw new IllegalStateException("vanilla channel did not become active");
            }
            try {
                java.lang.reflect.Field channelField = Connection.class.getDeclaredField("channel");
                channelField.setAccessible(true);
                io.netty.channel.Channel ch = (io.netty.channel.Channel) channelField.get(connection);
                ch.pipeline().addBefore("packet_handler", "headless-exception-logger",
                        new ChannelInboundHandlerAdapter() {
                            @Override
                            public void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) {
                                System.err.println("[headless-vanilla-1.18.2] pipeline exception:");
                                cause.printStackTrace(System.err);
                                ctx.fireExceptionCaught(cause);
                            }
                        });
            } catch (ReflectiveOperationException e) {
                throw new IllegalStateException("cannot attach pipeline logger", e);
            }
            ConnectionProtocol target = "status".equals(mode) ? ConnectionProtocol.STATUS : ConnectionProtocol.LOGIN;
            connection.setProtocol(ConnectionProtocol.HANDSHAKING);
            connection.setListener(listener(PacketListener.class, ConnectionProtocol.HANDSHAKING, (proxy, method, args) -> null));
            CompletableFuture<Void> handshakeSent = new CompletableFuture<>();
            connection.send(new ClientIntentionPacket(host, port, target), future -> {
                if (future.isSuccess()) handshakeSent.complete(null);
                else handshakeSent.completeExceptionally(future.cause());
            });
            handshakeSent.get(timeoutMs, TimeUnit.MILLISECONDS);
            step("client_intention sent (protocol=" + SharedConstants.getProtocolVersion() + ", target=" + target + ")");
            if ("status".equals(mode)) {
                connection.setProtocol(ConnectionProtocol.STATUS);
                connection.setListener(listener(ClientStatusPacketListener.class, ConnectionProtocol.STATUS, this::handleStatus));
                connection.send(new ServerboundStatusRequestPacket());
            } else if ("login".equals(mode)) {
                connection.setProtocol(ConnectionProtocol.LOGIN);
                connection.setListener(listener(ClientLoginPacketListener.class, ConnectionProtocol.LOGIN, this::handleLogin));
                connection.send(new ServerboundHelloPacket(new GameProfile(UUID.randomUUID(), username)));
            } else {
                throw new IllegalArgumentException("unsupported mode: " + mode);
            }

            long deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(timeoutMs);
            while (!done.isDone() && System.nanoTime() < deadline) {
                connection.tick();
                Thread.sleep(25);
            }
            if (!done.isDone()) {
                if (outcome == null) outcome = "timeout";
                step("timeout after " + timeoutMs + "ms");
            }
        } catch (Throwable t) {
            if (outcome == null) outcome = "error";
            disconnectReason = t.getClass().getSimpleName() + ": " + t.getMessage();
            step("exception: " + disconnectReason);
        }
    }

    private void emit() {
        if (outcome == null) outcome = "incomplete";
        report.addProperty("ok", "Status".equals(outcome) || "Play".equals(outcome));
        report.addProperty("outcome", outcome);
        report.addProperty("encryption", encryption);
        if (compression != null) report.addProperty("compression", compression);
        if (ping >= 0) report.addProperty("ping", ping);
        if (disconnectReason != null) report.addProperty("disconnect_reason", disconnectReason);
        JsonArray stepsJson = new JsonArray();
        steps.forEach(stepsJson::add);
        report.add("steps", stepsJson);
        JsonArray playJson = new JsonArray();
        playPackets.forEach(playJson::add);
        report.add("play_packets", playJson);
        System.out.println("QEXED_HEADLESS_REPORT:" + GSON.toJson(report));
        System.out.flush();
        System.exit("Status".equals(outcome) || "Play".equals(outcome) ? 0 : 1);
    }

    private void step(String text) {
        steps.add(text);
    }

    private void complete(String result) {
        if (finished) return;
        finished = true;
        outcome = result;
        done.complete(null);
    }

    private void failOnDisconnect(String reason) {
        if (finished) return;
        disconnectReason = reason;
        complete("disconnected");
    }

    /** 用动态代理实现原版客户端监听器，协议/包解码由原版 Connection 完成。 */
    private <T> T listener(Class<T> iface, ConnectionProtocol protocol, InvocationHandler handler) {
        return iface.cast(Proxy.newProxyInstance(iface.getClassLoader(), new Class<?>[]{iface}, (proxy, method, args) -> {
            String name = method.getName();
            switch (name) {
                case "flow": return PacketFlow.CLIENTBOUND;
                case "protocol": return protocol;
                case "isAcceptingMessages": return true;
                case "onDisconnect":
                    failOnDisconnect(((Component) args[0]).getString());
                    return null;
                case "getConnection": return connection;
                case "toString": return "HeadlessVanilla118Listener[" + protocol + "]";
                case "hashCode": return System.identityHashCode(proxy);
                case "equals": return proxy == args[0];
                default: break;
            }
            if (method.isDefault()) return InvocationHandler.invokeDefault(proxy, method, args);
            try {
                return handler.invoke(proxy, method, args);
            } catch (InvocationTargetException e) {
                throw e.getCause();
            }
        }));
    }

    private Object handleStatus(Object proxy, Method method, Object[] args) {
        switch (method.getName()) {
            case "handleStatusResponse" -> {
                ServerStatus status = ((ClientboundStatusResponsePacket) args[0]).getStatus();
                report.addProperty("motd", status.getDescription().getString());
                ServerStatus.Version version = status.getVersion();
                if (version != null) {
                    report.addProperty("version_name", version.getName());
                    report.addProperty("version_protocol", version.getProtocol());
                }
                step("status_response " + status.getDescription().getString());
                long nonce = 72623859790382089L;
                ping = nonce;
                connection.send(new ServerboundPingRequestPacket(nonce));
            }
            case "handlePongResponse" -> {
                long time = ((ClientboundPongResponsePacket) args[0]).getTime();
                if (time != ping) {
                    failOnDisconnect("pong nonce mismatch: " + time + " != " + ping);
                } else {
                    step("ping/pong echo verified");
                    complete("Status");
                }
            }
            default -> step("status." + method.getName());
        }
        return null;
    }

    private Object handleLogin(Object proxy, Method method, Object[] args) {
        switch (method.getName()) {
            case "handleHello" -> {
                ClientboundHelloPacket packet = (ClientboundHelloPacket) args[0];
                step("clientbound_key serverId=" + packet.getServerId());
                try {
                    SecretKey secret = Crypt.generateSecretKey();
                    Cipher decrypt = Crypt.getCipher(Cipher.DECRYPT_MODE, secret);
                    Cipher encrypt = Crypt.getCipher(Cipher.ENCRYPT_MODE, secret);
                    connection.setEncryptionKey(decrypt, encrypt);
                    connection.send(new ServerboundKeyPacket(secret, packet.getPublicKey(), packet.getNonce()));
                    encryption = "RSA";
                    step("serverbound_key sent (RSA/AES-CFB8)");
                } catch (Exception e) {
                    throw new IllegalStateException("vanilla RSA key exchange failed", e);
                }
            }
            case "handleCompression" -> {
                int threshold = ((ClientboundLoginCompressionPacket) args[0]).getCompressionThreshold();
                compression = threshold;
                connection.setupCompression(threshold, true);
                step("login_compression threshold=" + threshold);
            }
            case "handleGameProfile" -> {
                step("handleGameProfile");
                connection.setProtocol(ConnectionProtocol.PLAY);
                connection.setListener(listener(ClientGamePacketListener.class, ConnectionProtocol.PLAY, this::handlePlay));
            }
            case "handleDisconnect" -> failOnDisconnect(((ClientboundLoginDisconnectPacket) args[0]).getReason().getString());
            default -> step("login." + method.getName());
        }
        return null;
    }

    private Object handlePlay(Object proxy, Method method, Object[] args) {
        String name = method.getName();
        playPackets.add(name);
        switch (name) {
            case "handleLogin" -> {
                ClientboundLoginPacket packet = (ClientboundLoginPacket) args[0];
                report.addProperty("player_id", packet.playerId());
                report.addProperty("levels", packet.levels().size());
                report.addProperty("dimension_min_y", packet.dimensionType().value().minY());
                report.addProperty("dimension_height", packet.dimensionType().value().height());
                report.addProperty("dimension_logical_height", packet.dimensionType().value().logicalHeight());
                step("handleLogin dimensionType min_y=" + packet.dimensionType().value().minY()
                        + " height=" + packet.dimensionType().value().height()
                        + " logical_height=" + packet.dimensionType().value().logicalHeight());
                complete("Play");
            }
            case "handleKeepAlive" -> {
                long id = ((ClientboundKeepAlivePacket) args[0]).getId();
                connection.send(new ServerboundKeepAlivePacket(id));
                step("handleKeepAlive " + id);
            }
            case "handleDisconnect" -> failOnDisconnect(((ClientboundDisconnectPacket) args[0]).getReason().getString());
            default -> step("play." + name);
        }
        return null;
    }
}
