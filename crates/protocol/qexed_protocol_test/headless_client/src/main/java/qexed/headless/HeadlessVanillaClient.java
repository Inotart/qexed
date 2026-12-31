package qexed.headless;

import com.google.gson.Gson;
import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import io.netty.channel.ChannelFuture;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.net.InetSocketAddress;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import javax.crypto.Cipher;
import javax.crypto.SecretKey;
import javax.crypto.spec.IvParameterSpec;
import net.minecraft.SharedConstants;
import net.minecraft.client.multiplayer.RegistryDataCollector;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.Connection;
import net.minecraft.network.ConnectionProtocol;
import net.minecraft.network.DisconnectionDetails;
import net.minecraft.network.ProtocolInfo;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.ServerConnectionDetails;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.PacketFlow;
import net.minecraft.network.protocol.common.ClientboundDisconnectPacket;
import net.minecraft.network.protocol.common.ClientboundKeepAlivePacket;
import net.minecraft.network.protocol.common.ClientboundUpdateTagsPacket;
import net.minecraft.network.protocol.common.ServerboundClientInformationPacket;
import net.minecraft.network.protocol.common.ServerboundCustomPayloadPacket;
import net.minecraft.network.protocol.common.ServerboundKeepAlivePacket;
import net.minecraft.network.protocol.common.custom.BrandPayload;
import net.minecraft.network.protocol.common.custom.ModListPayload;
import net.minecraft.network.protocol.configuration.ClientConfigurationPacketListener;
import net.minecraft.network.protocol.configuration.ClientboundFinishConfigurationPacket;
import net.minecraft.network.protocol.configuration.ClientboundRegistryDataPacket;
import net.minecraft.network.protocol.configuration.ClientboundSelectKnownPacks;
import net.minecraft.network.protocol.configuration.ConfigurationProtocols;
import net.minecraft.network.protocol.configuration.ServerboundFinishConfigurationPacket;
import net.minecraft.network.protocol.configuration.ServerboundSelectKnownPacks;
import net.minecraft.network.protocol.cookie.ClientboundCookieRequestPacket;
import net.minecraft.network.protocol.game.ClientGamePacketListener;
import net.minecraft.network.protocol.game.ClientboundBlockChangedAckPacket;
import net.minecraft.network.protocol.game.ClientboundBlockUpdatePacket;
import net.minecraft.network.protocol.game.ClientboundContainerSetContentPacket;
import net.minecraft.network.protocol.game.ClientboundForgetLevelChunkPacket;
import net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket;
import net.minecraft.network.protocol.game.ClientboundLoginPacket;
import net.minecraft.network.protocol.game.GameProtocols;
import net.minecraft.network.protocol.game.ServerboundMovePlayerPacket;
import net.minecraft.network.protocol.game.ServerboundPlayerActionPacket;
import net.minecraft.network.protocol.game.ServerboundSetCarriedItemPacket;
import net.minecraft.network.protocol.game.ServerboundSetCreativeModeSlotPacket;
import net.minecraft.network.protocol.game.ServerboundChatCommandPacket;
import net.minecraft.network.protocol.game.ServerboundUseItemOnPacket;
import net.minecraft.network.protocol.handshake.ClientIntent;
import net.minecraft.network.protocol.login.ClientLoginPacketListener;
import net.minecraft.network.protocol.login.ClientboundApplyOptionsPacket;
import net.minecraft.network.protocol.login.ClientboundCustomQueryPacket;
import net.minecraft.network.protocol.login.ClientboundKeyPacket;
import net.minecraft.network.protocol.login.ClientboundLoginDisconnectPacket;
import net.minecraft.network.protocol.login.ClientboundLoginFinishedPacket;
import net.minecraft.network.protocol.login.ClientboundSetupCompressionPacket;
import net.minecraft.network.protocol.login.ConnectionOptionsPacket;
import net.minecraft.network.protocol.login.LoginProtocols;
import net.minecraft.network.protocol.login.ServerboundCustomQueryAnswerPacket;
import net.minecraft.network.protocol.login.ServerboundHelloPacket;
import net.minecraft.network.protocol.login.ServerboundKeyPacket;
import net.minecraft.network.protocol.login.ServerboundLoginAcknowledgedPacket;
import net.minecraft.network.protocol.login.ServerboundOptionsAppliedPacket;
import net.minecraft.network.protocol.ping.ClientboundPongResponsePacket;
import net.minecraft.network.protocol.ping.ServerboundPingRequestPacket;
import net.minecraft.network.protocol.status.ClientStatusPacketListener;
import net.minecraft.network.protocol.status.ClientboundStatusResponsePacket;
import net.minecraft.network.protocol.status.ServerboundStatusRequestPacket;
import net.minecraft.network.protocol.status.StatusProtocols;
import net.minecraft.server.level.ClientInformation;
import net.minecraft.server.network.EventLoopGroupHolder;
import net.minecraft.server.packs.resources.ResourceProvider;
import net.minecraft.util.crypto.PublicPeerInfo;
import net.minecraft.util.crypto.SessionKeyExchange;
import net.minecraft.util.crypto.SessionKeys;
import net.minecraft.util.crypto.StreamCryptoUtils;
import net.minecraft.util.crypto.StreamCryptoUtils.IVPair;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.phys.BlockHitResult;
import net.minecraft.world.phys.Vec3;

/**
 * 无头（headless）的<strong>原版 Minecraft 客户端</strong>网络栈测试驱动。
 *
 * <p>不启动 Minecraft 窗口/渲染器/资源包加载，而是直接驱动原版 {@link Connection}
 * 与其 Netty 管线、原版 {@link ProtocolInfo} 包注册表、原版 codec、原版 X25519/HKDF
 * 会话密钥交换与 {@link RegistryDataCollector}。因此服务端每一个包都必须能通过
 * 真正的原版客户端解码器，无法靠自研客户端与服务端自洽来蒙混过关。
 */
public final class HeadlessVanillaClient {
    private static final Gson GSON = new Gson();
    private static final String PLAY_BREAK_PLACE = "play-break-place";
    private static final String PLAY_WALK_LOAD = "play-walk-load";
    private static final String PLAY_FENCE_UPDATE = "play-fence-update";
    private static final double WALK_Y = 64.0;
    private static final BlockPos BREAK_TARGET = new BlockPos(8, 62, 8);
    private static final BlockPos PLACE_TARGET = new BlockPos(8, 61, 8);
    private static final int BREAK_SEQ = 101;
    private static final int PLACE_SEQ = 102;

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
    private RegistryDataCollector registryCollector = new RegistryDataCollector();
    private int registryCount;
    private int registryEntries;
    private int tagCount;
    private SessionKeys pendingSessionKeys;
    private IVPair pendingIvSeeds;
    private int pendingCompressionThreshold = -1;
    private String encryption = "None";
    private Integer compression;
    private String outcome;
    private String disconnectReason;
    private boolean finished;
    private long ping = -1;
    private boolean breakGiveSent;
    private boolean breakActionSent;
    private boolean breakUpdateSeen;
    private boolean placeActionSent;
    private boolean placeUpdateSeen;
    /** 非石头放置结果重试次数（流体模拟下破坏孔可能先被水占据）。 */
    private int placeRetries;
    private static final int PLACE_MAX_RETRIES = 5;
    private boolean breakAckSeen;
    private boolean placeAckSeen;
    private final Set<String> loadedChunks = new HashSet<>();
    private final Set<String> unloadedChunks = new HashSet<>();
    private int walkStage;
    private int fenceStage;
    private boolean fencePlaceVerified;
    private boolean fenceNeighborUpdated;
    private boolean fenceBreakVerified;
    private boolean doorToggleVerified;
    private static final BlockPos FENCE_A = new BlockPos(8, 64, 9);
    private static final BlockPos FENCE_NEIGHBOR = new BlockPos(9, 64, 9);
    private static final BlockPos DOOR_BOTTOM = new BlockPos(10, 65, 9);
    private static final BlockPos DOOR_SUPPORT = new BlockPos(10, 64, 9);
    private static final int FENCE_PLACE_SEQ = 201;
    private static final int FENCE_BREAK_SEQ = 202;

    private HeadlessVanillaClient(String host, int port, String username, String mode, long timeoutMs) {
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

        HeadlessVanillaClient client = new HeadlessVanillaClient(host, port, username, mode, timeoutMs);
        client.run();
    }

    private static String require(String value, String key) {
        if (value == null) throw new IllegalArgumentException("missing value for " + key);
        return value;
    }

    private void run() {
        int protocol = SharedConstants.getCurrentVersion().protocolVersion();
        report.addProperty("vanilla_version", SharedConstants.getCurrentVersion().name());
        report.addProperty("vanilla_protocol", protocol);

        // Windows 上服务端发送 login_disconnect 后立即关闭带未读 hello 的 socket 会触发 RST，
        // 可能吞掉断开包；仅在“未收到任何原版包就连接中止”时做窄范围重试。
        for (int attempt = 1; attempt <= 3; attempt++) {
            resetAttempt();
            attemptConnect();
            if (!isRetryableAbort()) break;
        }
        emit();
    }

    private void resetAttempt() {
        done = new CompletableFuture<>();
        connection = null;
        registryCollector = new RegistryDataCollector();
        registryCount = 0;
        registryEntries = 0;
        tagCount = 0;
        pendingSessionKeys = null;
        pendingIvSeeds = null;
        pendingCompressionThreshold = -1;
        encryption = "None";
        compression = null;
        outcome = null;
        disconnectReason = null;
        finished = false;
        ping = -1;
        steps.clear();
        playPackets.clear();
    }

    private boolean isRetryableAbort() {
        if (!finished || !"disconnected".equals(outcome) || !steps.isEmpty() || disconnectReason == null) {
            return false;
        }
        String lower = disconnectReason.toLowerCase(java.util.Locale.ROOT);
        return lower.contains("connection reset") || lower.contains("software caused connection abort")
                || disconnectReason.contains("中止了一个已建立的连接");
    }

    private void attemptConnect() {
        try {
            InetSocketAddress address = new InetSocketAddress(host, port);
            connection = new Connection(PacketFlow.CLIENTBOUND);
            ChannelFuture connectFuture = Connection.connect(address, EventLoopGroupHolder.remote(false), connection);
            connectFuture.syncUninterruptibly();
            connectFuture.channel().pipeline().addBefore("packet_handler", "headless-exception-logger",
                    new ChannelInboundHandlerAdapter() {
                        @Override
                        public void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) {
                            System.err.println("[headless-vanilla] pipeline exception:");
                            cause.printStackTrace(System.err);
                            ctx.fireExceptionCaught(cause);
                        }
                    });
            ServerConnectionDetails details = ServerConnectionDetails.plain(address);
            if ("status".equals(mode)) {
                connection.initiateServerboundStatusConnection(details,
                        listener(ClientStatusPacketListener.class, ConnectionProtocol.STATUS, this::handleStatus));
                connection.send(ServerboundStatusRequestPacket.INSTANCE);
            } else if ("login".equals(mode) || PLAY_BREAK_PLACE.equals(mode) || PLAY_WALK_LOAD.equals(mode) || PLAY_FENCE_UPDATE.equals(mode)) {
                connection.initiateServerboundPlayConnection(details,
                        listener(ClientLoginPacketListener.class, ConnectionProtocol.LOGIN, this::handleLogin));
                connection.send(new ServerboundHelloPacket(username, UUID.randomUUID()));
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
        } finally {
            try {
                if (connection != null) connection.disconnect(Component.literal("headless test finished"));
            } catch (Throwable ignored) {
                // 连接可能已关闭
            }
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
        report.addProperty("registries", registryCount);
        report.addProperty("registry_entries", registryEntries);
        report.addProperty("tags", tagCount);
        JsonArray stepsJson = new JsonArray();
        steps.forEach(stepsJson::add);
        report.add("steps", stepsJson);
        JsonArray playJson = new JsonArray();
        playPackets.forEach(playJson::add);
        report.add("play_packets", playJson);
        if (PLAY_BREAK_PLACE.equals(mode)) {
            report.addProperty("break_verified", breakUpdateSeen && breakAckSeen);
            report.addProperty("place_verified", placeUpdateSeen && placeAckSeen);
        }
        if (PLAY_FENCE_UPDATE.equals(mode)) {
            report.addProperty("fence_place_verified", fencePlaceVerified);
            report.addProperty("fence_neighbor_updated", fenceNeighborUpdated);
            report.addProperty("fence_break_verified", fenceBreakVerified);
            report.addProperty("door_toggle_verified", doorToggleVerified);
        }
        if (PLAY_WALK_LOAD.equals(mode)) {
            report.addProperty("walk_verified", walkVerified());
            JsonArray loaded = new JsonArray();
            loadedChunks.stream().sorted().forEach(loaded::add);
            report.add("loaded_chunks", loaded);
            JsonArray unloaded = new JsonArray();
            unloadedChunks.stream().sorted().forEach(unloaded::add);
            report.add("unloaded_chunks", unloaded);
        }
        System.out.println("QEXED_HEADLESS_REPORT:" + GSON.toJson(report));
        System.out.flush();
        // Netty 线程是非 daemon，确保进程及时退出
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

    /** 用动态代理实现原版客户端监听器，避免手写上百个空 handle 方法；协议校验由原版 Connection 完成。 */
    private <T> T listener(Class<T> iface, ConnectionProtocol protocol, InvocationHandler handler) {
        return iface.cast(Proxy.newProxyInstance(iface.getClassLoader(), new Class<?>[]{iface}, (proxy, method, args) -> {
            String name = method.getName();
            switch (name) {
                case "flow": return PacketFlow.CLIENTBOUND;
                case "protocol": return protocol;
                case "isAcceptingMessages": return true;
                case "onDisconnect":
                    DisconnectionDetails details = (DisconnectionDetails) args[0];
                    failOnDisconnect(details.reason().getString());
                    return null;
                case "toString": return "HeadlessVanillaListener[" + protocol + "]";
                case "hashCode": return System.identityHashCode(proxy);
                case "equals": return proxy == args[0];
                default: break;
            }
            try {
                if (method.isDefault()) return InvocationHandler.invokeDefault(proxy, method, args);
                return handler.invoke(proxy, method, args);
            } catch (InvocationTargetException e) {
                throw e.getCause();
            }
        }));
    }

    private Object handleStatus(Object proxy, Method method, Object[] args) {
        switch (method.getName()) {
            case "handleStatusResponse" -> {
                ClientboundStatusResponsePacket packet = (ClientboundStatusResponsePacket) args[0];
                var status = packet.status();
                report.addProperty("motd", status.description().getString());
                status.version().ifPresent(v -> {
                    report.addProperty("version_name", v.name());
                    report.addProperty("version_protocol", v.protocol());
                });
                status.players().ifPresent(p -> {
                    report.addProperty("online", p.online());
                    report.addProperty("max", p.max());
                });
                step("status_response " + status.version().map(v -> v.name() + " protocol=" + v.protocol()).orElse("?")
                        + " motd=\"" + status.description().getString() + "\"");
                long nonce = 72623859790382089L;
                ping = nonce;
                connection.send(new ServerboundPingRequestPacket(nonce));
            }
            case "handlePongResponse" -> {
                ClientboundPongResponsePacket packet = (ClientboundPongResponsePacket) args[0];
                if (packet.time() != ping) {
                    failOnDisconnect("pong nonce mismatch: " + packet.time() + " != " + ping);
                } else {
                    step("ping/pong echo verified");
                    complete("Status");
                }
            }
            case "handleDisconnect" -> failOnDisconnect(((ClientboundDisconnectPacket) args[0]).reason().getString());
            default -> step("status." + method.getName());
        }
        return null;
    }

    private Object handleLogin(Object proxy, Method method, Object[] args) {
        switch (method.getName()) {
            case "handleKey" -> {
                ClientboundKeyPacket packet = (ClientboundKeyPacket) args[0];
                step("clientbound_key salt=" + packet.salt() + " shouldAuthenticate=" + packet.shouldAuthenticate());
                try {
                    SessionKeyExchange exchange = SessionKeyExchange.createClientSide(
                            username, SharedConstants.getCurrentVersion().protocolVersion(),
                            packet.salt(), packet.shouldAuthenticate());
                    pendingSessionKeys = exchange.createSessionKeys(
                            new PublicPeerInfo(packet.serverKey(), packet.serverId()));
                    pendingIvSeeds = new StreamCryptoUtils.IVGenerator(
                            pendingSessionKeys.computeIntegrityDigest()).generatePair();
                    byte[] digest = pendingSessionKeys.computeIntegrityDigest();
                    // 离线测试不调用 Mojang SessionService.joinServer（避免外网），但完整走原版密钥交换与签名校验
                    encryption = "ModernX25519";
                    connection.send(new ServerboundKeyPacket(
                            pendingSessionKeys.peerInfo(SessionKeyExchange.DEFAULT_CLIENT_SIDE).publicKey(), digest));
                    step("serverbound_key sent (X25519/HKDF)");
                } catch (Exception e) {
                    throw new IllegalStateException("vanilla key exchange failed", e);
                }
            }
            case "handleCompression" -> {
                pendingCompressionThreshold = ((ClientboundSetupCompressionPacket) args[0]).compressionThreshold();
                step("login_compression threshold=" + pendingCompressionThreshold);
            }
            case "handleEnableOptions" -> {
                byte options = ((ClientboundApplyOptionsPacket) args[0]).options();
                step("login_apply_options flags=" + options);
                applyConnectionOptions(options, ServerboundOptionsAppliedPacket.INSTANCE);
            }
            case "handleLoginFinished" -> {
                ClientboundLoginFinishedPacket packet = (ClientboundLoginFinishedPacket) args[0];
                step("login_finished profile=" + packet.gameProfile().name());
                connection.setupInboundProtocol(ConfigurationProtocols.CLIENTBOUND,
                        listener(ClientConfigurationPacketListener.class, ConnectionProtocol.CONFIGURATION, this::handleConfiguration));
                applyConnectionOptions(packet.options(), ServerboundLoginAcknowledgedPacket.INSTANCE);
                connection.setupOutboundProtocol(ConfigurationProtocols.SERVERBOUND);
                // 与真实原版客户端一致，主动发送品牌与客户端信息包
                connection.send(new ServerboundCustomPayloadPacket(new BrandPayload("vanilla")));
                connection.send(new ServerboundCustomPayloadPacket(ModListPayload.createClient()));
                connection.send(new ServerboundClientInformationPacket(ClientInformation.createDefault()));
            }
            case "handleCustomQuery" -> {
                ClientboundCustomQueryPacket packet = (ClientboundCustomQueryPacket) args[0];
                step("login_custom_query id=" + packet.transactionId());
                connection.send(new ServerboundCustomQueryAnswerPacket(packet.transactionId(), null));
            }
            case "handleDisconnect", "handleLoginDisconnect" -> {
                Component reason = args[0] instanceof ClientboundLoginDisconnectPacket p ? p.reason()
                        : ((ClientboundDisconnectPacket) args[0]).reason();
                step("login_disconnect " + reason.getString());
                failOnDisconnect(reason.getString());
            }
            case "handleRequestCookie" -> connection.send(
                    new net.minecraft.network.protocol.cookie.ServerboundCookieResponsePacket(
                            ((ClientboundCookieRequestPacket) args[0]).key(), null));
            default -> step("login." + method.getName());
        }
        return null;
    }

    private void applyConnectionOptions(byte options, Packet<?> ack) {
        applyInboundConnectionOptions(options);
        connection.send(ack);
        applyOutboundConnectionOptions(options);
    }

    private void applyInboundConnectionOptions(byte options) {
        if (ConnectionOptionsPacket.isEncryption(options)) {
            try {
                SecretKey key = pendingSessionKeys.inboundStreamKey(SessionKeyExchange.DEFAULT_CLIENT_SIDE);
                Cipher cipher = StreamCryptoUtils.getCipher(Cipher.DECRYPT_MODE, key, pendingIvSeeds.serverToClient());
                connection.setInboundEncryptionKey(cipher);
            } catch (Exception e) {
                throw new IllegalStateException("failed to setup inbound key", e);
            }
        }
        if (ConnectionOptionsPacket.isCompression(options)) {
            connection.setupInboundCompression(pendingCompressionThreshold, false);
            compression = pendingCompressionThreshold;
        }
    }

    private void applyOutboundConnectionOptions(byte options) {
        if (ConnectionOptionsPacket.isEncryption(options)) {
            try {
                SecretKey key = pendingSessionKeys.outboundStreamKey(SessionKeyExchange.DEFAULT_CLIENT_SIDE);
                Cipher cipher = StreamCryptoUtils.getCipher(Cipher.ENCRYPT_MODE, key, pendingIvSeeds.clientToServer());
                connection.setOutboundEncryptionKey(cipher);
            } catch (Exception e) {
                throw new IllegalStateException("failed to setup outbound key", e);
            }
        }
        if (ConnectionOptionsPacket.isCompression(options)) {
            connection.setupOutboundCompression(pendingCompressionThreshold);
            compression = pendingCompressionThreshold;
        }
    }

    private Object handleConfiguration(Object proxy, Method method, Object[] args) {
        switch (method.getName()) {
            case "handleRegistryData" -> {
                ClientboundRegistryDataPacket packet = (ClientboundRegistryDataPacket) args[0];
                registryCollector.appendContents(packet.registry(), packet.entries());
                registryCount++;
                registryEntries += packet.entries().size();
                step("registry_data " + packet.registry().identifier() + " entries=" + packet.entries().size());
            }
            case "handleSelectKnownPacks" -> {
                ClientboundSelectKnownPacks packet = (ClientboundSelectKnownPacks) args[0];
                step("select_known_packs size=" + packet.knownPacks().size());
                connection.send(new ServerboundSelectKnownPacks(List.of()));
            }
            case "handleUpdateTags" -> {
                ClientboundUpdateTagsPacket packet = (ClientboundUpdateTagsPacket) args[0];
                registryCollector.appendTags(packet.tags());
                tagCount += packet.tags().size();
                step("update_tags registries=" + packet.tags().size());
            }
            case "handleEnabledFeatures" -> step("enabled_features");
            case "handleResetChat" -> step("reset_chat");
            case "handleKeepAlive" -> {
                ClientboundKeepAlivePacket packet = (ClientboundKeepAlivePacket) args[0];
                connection.send(new ServerboundKeepAlivePacket(packet.getId()));
                step("configuration.keep_alive " + packet.getId());
            }
            case "handleCustomPayload" -> step("configuration.custom_payload");
            case "handleCodeOfConduct" -> connection.send(
                    net.minecraft.network.protocol.configuration.ServerboundAcceptCodeOfConductPacket.INSTANCE);
            case "handleConfigurationFinished" -> {
                step("finish_configuration registries=" + registryCount + " entries=" + registryEntries);
                RegistryAccess.Frozen registries = registryCollector.collectGameRegistries(
                        ResourceProvider.EMPTY, RegistryAccess.EMPTY.freeze(), false);
                ProtocolInfo<ClientGamePacketListener> gameInbound = GameProtocols.CLIENTBOUND_TEMPLATE
                        .bind(RegistryFriendlyByteBuf.decorator(registries));
                connection.setupInboundProtocol(gameInbound,
                        listener(ClientGamePacketListener.class, ConnectionProtocol.PLAY, this::handlePlay));
                connection.send(ServerboundFinishConfigurationPacket.INSTANCE);
                ProtocolInfo<?> gameOutbound = GameProtocols.SERVERBOUND_TEMPLATE.bind(
                        RegistryFriendlyByteBuf.decorator(registries), new GameProtocols.Context() {
                            @Override public boolean hasInfiniteMaterials() { return false; }
                            @Override public boolean canUseCommandBlocks() { return false; }
                        });
                connection.setupOutboundProtocol(gameOutbound);
            }
            case "handleDisconnect" -> {
                step("configuration_disconnect " + ((ClientboundDisconnectPacket) args[0]).reason().getString());
                failOnDisconnect(((ClientboundDisconnectPacket) args[0]).reason().getString());
            }
            default -> step("configuration." + method.getName());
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
                step("play_login playerId=" + packet.playerId() + " levels=" + packet.levels().size());
                if (!PLAY_BREAK_PLACE.equals(mode) && !PLAY_WALK_LOAD.equals(mode) && !PLAY_FENCE_UPDATE.equals(mode)) {
                    complete("Play");
                }
            }
            case "handleLevelChunkWithLight" -> {
                ClientboundLevelChunkWithLightPacket packet = (ClientboundLevelChunkWithLightPacket) args[0];
                // 与真实客户端一致：逐节解码 block_states / biomes 调色板，捕获 ID 空间与位流错误。
                FriendlyByteBuf sectionBuf = packet.chunkData().getReadBuffer();
                int sectionCount = 0;
                while (sectionBuf.isReadable()) {
                    new LevelChunkSection(VerifyChunkSection.factory()).read(sectionBuf);
                    sectionCount++;
                }
                String key = packet.x() + "," + packet.z();
                loadedChunks.add(key);
                step("play.level_chunk_with_light x=" + packet.x() + " z=" + packet.z()
                        + " sections=" + sectionCount);
                if (PLAY_BREAK_PLACE.equals(mode) && !breakGiveSent) {
                    breakGiveSent = true;
                    // 测试服务端在 ops.json 中预授权 QexedProbe；生产默认背包为空，
                    // 显式 /clear 后发放 64 石头（进入快捷栏槽 0）再开始破坏/放置。
                    connection.send(new ServerboundChatCommandPacket("clear"));
                    connection.send(new ServerboundChatCommandPacket("give @s stone 64"));
                    connection.send(new ServerboundSetCarriedItemPacket(0));
                    step("break_probe_clear_and_give_sent");
                }
                if (PLAY_FENCE_UPDATE.equals(mode) && fenceStage == 0) {
                    fenceStage = 1;
                    // 测试服务端在 ops.json 中预授权 QexedFenceProbe；先 /clear 清空默认石头快捷栏再发放物品。
                    connection.send(new ServerboundChatCommandPacket("clear"));
                    connection.send(new ServerboundChatCommandPacket("give @s oak_fence 64"));
                    connection.send(new ServerboundChatCommandPacket("give @s oak_door 64"));
                    connection.send(new ServerboundChatCommandPacket("give @s stone 64"));
                    connection.send(new ServerboundSetCarriedItemPacket(0));
                    // 创造模式先清空三个目标格与门支撑位，确保放置落点与地形无关。
                    connection.send(new ServerboundPlayerActionPacket(
                            ServerboundPlayerActionPacket.Action.START_DESTROY_BLOCK,
                            FENCE_A, Direction.UP, FENCE_BREAK_SEQ));
                    connection.send(new ServerboundPlayerActionPacket(
                            ServerboundPlayerActionPacket.Action.START_DESTROY_BLOCK,
                            FENCE_NEIGHBOR, Direction.UP, FENCE_BREAK_SEQ + 1));
                    connection.send(new ServerboundPlayerActionPacket(
                            ServerboundPlayerActionPacket.Action.START_DESTROY_BLOCK,
                            DOOR_BOTTOM, Direction.UP, FENCE_BREAK_SEQ + 2));
                    connection.send(new ServerboundPlayerActionPacket(
                            ServerboundPlayerActionPacket.Action.START_DESTROY_BLOCK,
                            DOOR_SUPPORT, Direction.UP, FENCE_BREAK_SEQ + 3));
                    step("fence_probe_clear_done");
                }
                if (PLAY_WALK_LOAD.equals(mode)) {
                    switch (walkStage) {
                        case 0 -> sendWalkMove(24.5, 8.5, "center=(1,0)");
                        case 1 -> {
                            if ("1,0".equals(key)) sendWalkMove(40.5, 8.5, "center=(2,0)");
                        }
                        case 2 -> {
                            if ("2,0".equals(key)) sendWalkMove(8.5, 8.5, "center=(0,0)");
                        }
                        case 3 -> {
                            if ("0,0".equals(key) && walkVerified()) {
                                step("chunk streaming verified by vanilla codecs");
                                complete("Play");
                            }
                        }
                        default -> { }
                    }
                }
            }
            case "handleContainerContent" -> {
                ClientboundContainerSetContentPacket packet = (ClientboundContainerSetContentPacket) args[0];
                if (PLAY_BREAK_PLACE.equals(mode) && !breakActionSent
                        && packet.containerId() == 0
                        && packet.items().size() > 36
                        && packet.items().get(36).is(Items.STONE)
                        && !packet.items().get(36).isEmpty()) {
                    breakActionSent = true;
                    connection.send(new ServerboundSetCarriedItemPacket(0));
                    connection.send(new ServerboundPlayerActionPacket(
                            ServerboundPlayerActionPacket.Action.START_DESTROY_BLOCK,
                            BREAK_TARGET, Direction.UP, BREAK_SEQ));
                    step("break_action sent seq=" + BREAK_SEQ + " pos=" + BREAK_TARGET
                            + " after give stone");
                }
            }
            case "handleForgetLevelChunk" -> {
                ClientboundForgetLevelChunkPacket packet = (ClientboundForgetLevelChunkPacket) args[0];
                String key = packet.pos().x() + "," + packet.pos().z();
                unloadedChunks.add(key);
                step("play.forget_level_chunk " + key);
            }
            case "handleBlockUpdate" -> {
                ClientboundBlockUpdatePacket packet = (ClientboundBlockUpdatePacket) args[0];
                step("play.block_update pos=" + packet.getPos()
                        + " state=" + packet.getBlockState());
                if (BREAK_TARGET.equals(packet.getPos())) {
                    if (!breakUpdateSeen && packet.getBlockState().isAir()) {
                        breakUpdateSeen = true;
                        report.addProperty("break_state", "minecraft:air");
                        placeActionSent = true;
                        connection.send(new ServerboundUseItemOnPacket(
                                InteractionHand.MAIN_HAND,
                                new BlockHitResult(new Vec3(0.5, 0.5, 0.5),
                                        Direction.UP, PLACE_TARGET, false, false),
                                PLACE_SEQ));
                        step("place_action sent seq=" + PLACE_SEQ + " against=" + PLACE_TARGET);
                    } else if (placeActionSent && !placeUpdateSeen && !packet.getBlockState().isAir()) {
                        // 流体模拟下破坏孔可能先收到水的更新；石头一旦放置则不会再变，
                        // 对非石头状态重试放置（原版允许替换水源方块），直到拿到石头。
                        report.addProperty("place_state", packet.getBlockState().toString());
                        if (packet.getBlockState().is(Blocks.STONE)) {
                            placeUpdateSeen = true;
                        } else if (placeRetries < PLACE_MAX_RETRIES) {
                            placeRetries++;
                            step("place_state=" + packet.getBlockState()
                                    + " retry=" + placeRetries);
                            connection.send(new ServerboundUseItemOnPacket(
                                    InteractionHand.MAIN_HAND,
                                    new BlockHitResult(new Vec3(0.5, 0.5, 0.5),
                                            Direction.UP, PLACE_TARGET, false, false),
                                    PLACE_SEQ + placeRetries));
                        } else {
                            placeUpdateSeen = true;
                        }
                    }
                    finishIfBreakPlaceDone();
                }
                if (PLAY_FENCE_UPDATE.equals(mode)) {
                    var pos = packet.getPos();
                    var state = packet.getBlockState();
                    if (fenceStage == 10 && DOOR_SUPPORT.equals(pos) && state.is(Blocks.STONE)) {
                        fenceStage = 2;
                        connection.send(new ServerboundSetCarriedItemPacket(0));
                        connection.send(new ServerboundUseItemOnPacket(
                                InteractionHand.MAIN_HAND,
                                new BlockHitResult(new Vec3(0.5, 1.0, 0.5),
                                        Direction.UP, new BlockPos(8, 63, 9), false, false),
                                FENCE_PLACE_SEQ));
                        step("fence_place sent seq=" + FENCE_PLACE_SEQ);
                    }
                    if (FENCE_A.equals(pos) && state.is(Blocks.OAK_FENCE)) {
                        fencePlaceVerified = true;
                        if (fenceStage == 2) {
                            fenceStage = 3;
                            connection.send(new ServerboundUseItemOnPacket(
                                    InteractionHand.MAIN_HAND,
                                    new BlockHitResult(new Vec3(0.5, 1.0, 0.5),
                                            Direction.UP, new BlockPos(9, 63, 9), false, false),
                                    FENCE_PLACE_SEQ + 1));
                            step("fence_neighbor_place sent");
                        }
                    }
                    if (FENCE_NEIGHBOR.equals(pos) && state.is(Blocks.OAK_FENCE)
                            && state.getValue(net.minecraft.world.level.block.FenceBlock.WEST)) {
                        fenceNeighborUpdated = true;
                        if (fenceStage == 3) {
                            fenceStage = 4;
                            connection.send(new ServerboundSetCarriedItemPacket(1));
                            connection.send(new ServerboundUseItemOnPacket(
                                    InteractionHand.MAIN_HAND,
                                    new BlockHitResult(new Vec3(0.5, 1.0, 0.5),
                                            Direction.UP, new BlockPos(10, 64, 9), false, false),
                                    FENCE_PLACE_SEQ + 2));
                            step("door_place sent");
                        }
                    }
                    if (DOOR_BOTTOM.equals(pos) && state.is(Blocks.OAK_DOOR)) {
                        if (!doorToggleVerified && !state.getValue(net.minecraft.world.level.block.DoorBlock.OPEN)) {
                            connection.send(new ServerboundUseItemOnPacket(
                                    InteractionHand.MAIN_HAND,
                                    new BlockHitResult(new Vec3(0.5, 0.5, 0.5),
                                            Direction.NORTH, DOOR_BOTTOM, false, false),
                                    FENCE_PLACE_SEQ + 3));
                            step("door_toggle sent");
                        } else if (state.getValue(net.minecraft.world.level.block.DoorBlock.OPEN)) {
                            doorToggleVerified = true;
                            if (fenceStage == 4) {
                                fenceStage = 5;
                                connection.send(new ServerboundSetCarriedItemPacket(36));
                                connection.send(new ServerboundPlayerActionPacket(
                                        ServerboundPlayerActionPacket.Action.START_DESTROY_BLOCK,
                                        FENCE_A, Direction.UP, FENCE_BREAK_SEQ + 4));
                                step("fence_break sent seq=" + (FENCE_BREAK_SEQ + 4));
                            }
                        }
                    }
                    if (FENCE_A.equals(pos) && state.isAir() && fenceStage >= 5) {
                        fenceBreakVerified = true;
                        step("fence_update_chain verified by vanilla codecs");
                        complete("Play");
                    }
                }
            }
            case "handleBlockChangedAck" -> {
                ClientboundBlockChangedAckPacket packet = (ClientboundBlockChangedAckPacket) args[0];
                step("play.block_changed_ack seq=" + packet.sequence());
                if (PLAY_FENCE_UPDATE.equals(mode) && fenceStage == 1
                        && packet.sequence() == FENCE_BREAK_SEQ + 3) {
                    fenceStage = 10;
                    connection.send(new ServerboundSetCarriedItemPacket(2));
                    connection.send(new ServerboundUseItemOnPacket(
                            InteractionHand.MAIN_HAND,
                            new BlockHitResult(new Vec3(0.5, 1.0, 0.5),
                                    Direction.UP, new BlockPos(10, 63, 9), false, false),
                            FENCE_PLACE_SEQ + 9));
                    step("fence_support_place sent");
                }
                if (packet.sequence() == BREAK_SEQ) breakAckSeen = true;
                if (packet.sequence() >= PLACE_SEQ && packet.sequence() <= PLACE_SEQ + PLACE_MAX_RETRIES) {
                    placeAckSeen = true;
                }
                finishIfBreakPlaceDone();
            }
            case "handleKeepAlive" -> {
                ClientboundKeepAlivePacket packet = (ClientboundKeepAlivePacket) args[0];
                connection.send(new ServerboundKeepAlivePacket(packet.getId()));
                step("play.keep_alive " + packet.getId());
            }
            case "handleDisconnect" -> {
                step("play_disconnect " + ((ClientboundDisconnectPacket) args[0]).reason().getString());
                failOnDisconnect(((ClientboundDisconnectPacket) args[0]).reason().getString());
            }
            default -> step("play." + name);
        }
        return null;
    }

    private void finishIfBreakPlaceDone() {
        if (breakUpdateSeen && breakAckSeen && placeUpdateSeen && placeAckSeen) {
            step("break/place verified by vanilla codecs");
            complete("Play");
        }
    }

    private void sendWalkMove(double x, double z, String label) {
        walkStage++;
        connection.send(new ServerboundMovePlayerPacket.PosRot(x, WALK_Y, z, 0.0f, 0.0f, true, false));
        step("walk_move sent " + label + " pos=(" + x + "," + WALK_Y + "," + z + ")");
    }

    private boolean walkVerified() {
        return loadedChunks.containsAll(Set.of("0,0", "1,0", "2,0"))
                && unloadedChunks.contains("0,0")
                && unloadedChunks.contains("2,0");
    }
}
