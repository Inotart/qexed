package qexed.headless;

import java.io.IOException;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.lang.reflect.Proxy;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.IvParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/**
 * 全版本通用「官方映射无头原版 Minecraft 客户端」驱动。
 *
 * <p>与手写 TCP 协议客户端不同，本类不实现任何 Minecraft 线格式编解码：
 * 它使用 VanillaGradle 提供的 Mojang 官方映射 `joined-<version>.jar`，
 * 通过反射驱动原版 `net.minecraft.network.Connection`、原版 Netty 管线、
 * 原版加密/压缩、原版 `ConnectionProtocol` / `ProtocolInfo` 包注册表与
 * 原版 packet codec，并动态代理原版客户端 PacketListener 接收解码后的包对象。
 * 因此每个版本的进服结论都来自该版本真正的原版客户端网络栈。
 *
 * <p>编译期不引用任何 Minecraft/Netty/Gson 类，可在 1.14.4..26.4.1 全部版本上运行。
 */
public final class HeadlessVanillaClientAny {
    private static final String REPORT_PREFIX = "QEXED_HEADLESS_REPORT:";

    private final String host;
    private final int port;
    private final String username;
    private final String mode;
    private final long timeoutMs;

    private final List<String> steps = new ArrayList<>();
    private final List<String> playPackets = new ArrayList<>();
    private final CompletableFuture<Void> done = new CompletableFuture<>();

    private Object connection;
    private Class<?> connCls;
    private boolean modeB;
    private Class<?> protocolEnum;
    private boolean configurationPhase;
    private boolean modeC;
    private Object registryDataCollector;
    private boolean finished;
    private String outcome;
    private String disconnectReason;
    private String encryption = "none";
    private Integer compression;
    private Integer vanillaProtocol;
    private String vanillaVersion;
    private long ping = -1;

    private SecretKey secretKey;
    private Object pendingCompressionThreshold;
    private Object pendingOptions;
    private int registryCount;
    private int registryEntries;
    private int tagCount;

    public HeadlessVanillaClientAny(String host, int port, String username, String mode, long timeoutMs) {
        this.host = host;
        this.port = port;
        this.username = username;
        this.mode = mode;
        this.timeoutMs = timeoutMs;
    }

    public static void main(String[] args) {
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
        new HeadlessVanillaClientAny(host, port, username, mode, timeoutMs).run();
    }

    private static String require(String value, String key) {
        if (value == null) throw new IllegalArgumentException("missing value for " + key);
        return value;
    }

    private void run() {
        try {
            bootstrap();
        } catch (Throwable t) {
            outcome = "error";
            disconnectReason = "bootstrap: " + describe(t);
            step("bootstrap failed: " + describe(t));
            emit();
            return;
        }
        try {
            attemptConnect();
        } catch (Throwable t) {
            if (outcome == null) outcome = "error";
            disconnectReason = describe(t);
            step("exception: " + disconnectReason);
            t.printStackTrace(System.err);
        } finally {
            try {
                if (connection != null) {
                    Object reason = callStatic(cls("net.minecraft.network.chat.Component"), "literal", String.class, "headless test finished");
                    invoke(connection, findMethod(connCls, "disconnect", 1, cls("net.minecraft.network.chat.Component")), reason);
                }
            } catch (Throwable ignored) {
                // 连接可能已关闭
            }
        }
        emit();
    }

    private void bootstrap() throws Exception {
        Class<?> shared = cls("net.minecraft.SharedConstants");
        Method detect = findMethod(shared, "tryDetectVersion", 0);
        if (detect != null) invoke(shared, detect);
        Method protoMethod = findMethod(shared, "getProtocolVersion", 0);
        if (protoMethod != null) vanillaProtocol = (Integer) invoke(null, protoMethod);
        if (vanillaProtocol == null) {
            Object cur = callStatic(shared, "getCurrentVersion");
            if (cur != null) {
                vanillaProtocol = intProperty(cur, "getProtocolVersion", "getProtocol");
            }
        }
        try {
            Field versionField = shared.getField("VERSION_STRING");
            vanillaVersion = (String) versionField.get(null);
        } catch (Throwable ignored) {
            Object cur = callStatic(shared, "getCurrentVersion");
            Object name = cur == null ? null : firstCall(cur, "getName", "getId");
            vanillaVersion = name instanceof String s ? s : ("mc-" + vanillaProtocol);
        }
        for (String name : List.of("net.minecraft.server.Bootstrap", "net.minecraft.Bootstrap")) {
            try {
                Class<?> boot = cls(name);
                for (Method m : boot.getDeclaredMethods()) {
                    if (m.getParameterCount() == 0
                            && (m.getName().equals("bootStrap") || m.getName().equals("bootstrap"))
                            && Modifier.isStatic(m.getModifiers())) {
                        m.setAccessible(true);
                        m.invoke(null);
                        break;
                    }
                }
                break;
            } catch (IllegalStateException ignored) {
                // 尝试下一个名字
            }
        }
        connCls = cls("net.minecraft.network.Connection");
        protocolEnum = cls("net.minecraft.network.ConnectionProtocol");
        modeB = findMethod(connCls, "setProtocol", 1) == null;
        configurationPhase = enumConstant(protocolEnum, "CONFIGURATION") != null;
        modeC = modeB && findMethod(connCls, "setupInboundProtocol", 2) == null
                && getStaticField(connCls.getName(), "ATTRIBUTE_CLIENTBOUND_PROTOCOL") != null;
        step("bootstrap version=" + vanillaVersion + " protocol=" + vanillaProtocol
                + " connectionMode=" + (modeC ? "ConnectionProtocol" : modeB ? "ProtocolInfo" : "setProtocol"));
    }

    private void attemptConnect() throws Exception {
        connect();
        if ("status".equals(mode)) {
            doStatus();
        } else if ("login".equals(mode) || "play-ready".equals(mode) || "play-entities".equals(mode)) {
            doLogin();
        } else {
            throw new IllegalArgumentException("unsupported mode: " + mode);
        }
        if (!done.isDone()) {
            outcome = "timeout";
            step("timeout after " + timeoutMs + "ms");
        }
    }

    private void connect() throws Exception {
        InetSocketAddress address = new InetSocketAddress(host, port);
        Object clientboundFlow = enumConstant(cls("net.minecraft.network.protocol.PacketFlow"), "CLIENTBOUND");
        if (modeB) {
            // 1.21+：原版 Connection.connect(...) + initiateServerbound*Connection(...)
            Object conn = connCls.getConstructor(cls("net.minecraft.network.protocol.PacketFlow")).newInstance(clientboundFlow);
            Method connect = findMethod(connCls, "connect", 3);
            if (connect == null) throw new IllegalStateException("Connection.connect(InetSocketAddress, ..., Connection) missing");
            Object[] args = new Object[3];
            Class<?>[] params = connect.getParameterTypes();
            for (int i = 0; i < 3; i++) {
                Class<?> p = params[i];
                if (p.isAssignableFrom(InetSocketAddress.class)) args[i] = address;
                else if (p.isAssignableFrom(connCls)) args[i] = conn;
                else if (p == boolean.class || p == Boolean.class) args[i] = false;
                else if (p.getName().contains("EventLoopGroupHolder")) {
                    args[i] = callStatic(p, "remote", false);
                } else args[i] = null;
            }
            Object future = invoke(null, connect, args);
            invoke(future, findMethod(future.getClass(), "syncUninterruptibly", 0));
            attachPipelineLogger(future);
            connection = conn;
        } else {
            Method connectToServer = findMethod(connCls, "connectToServer", -1);
            if (connectToServer == null) throw new IllegalStateException("Connection.connectToServer missing");
            Object[] args = new Object[connectToServer.getParameterCount()];
            Class<?>[] params = connectToServer.getParameterTypes();
            for (int i = 0; i < params.length; i++) {
                if (params[i].isAssignableFrom(InetSocketAddress.class)) args[i] = address;
                else if (params[i].isAssignableFrom(InetAddress.class)) args[i] = InetAddress.getByName(host);
                else if (params[i] == int.class || params[i] == Integer.class) args[i] = port;
                else if (params[i] == boolean.class || params[i] == Boolean.class) args[i] = false;
                else args[i] = null;
            }
            connection = invoke(null, connectToServer, args);
            long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(10);
            Boolean isConnected = (Boolean) invoke(connection, findMethod(connCls, "isConnected", 0));
            while (!Boolean.TRUE.equals(isConnected) && System.nanoTime() < deadline) {
                Thread.sleep(5);
                isConnected = (Boolean) invoke(connection, findMethod(connCls, "isConnected", 0));
            }
            if (!Boolean.TRUE.equals(isConnected)) {
                throw new IllegalStateException("vanilla channel did not become active");
            }
            attachPipelineLogger(null);
        }
        step("vanilla Connection connected (mode=" + (modeB ? "ProtocolInfo" : "setProtocol") + ")");
    }

    private void attachPipelineLogger(Object connectFuture) throws Exception {
        // 仅用于诊断，不参与协议；失败不影响主流程。
        try {
            Object channel = modeB
                    ? invoke(connectFuture, findMethod(connectFuture.getClass(), "channel", 0))
                    : getField(connection, "channel");
            if (channel == null) {
                step("logger skipped: channel null");
                return;
            }
            Method pipelineMethod = findMethod(channel.getClass(), "pipeline", 0);
            if (pipelineMethod == null) {
                step("logger skipped: pipeline method null on " + channel.getClass().getName());
                return;
            }
            Object pipeline = invoke(channel, pipelineMethod);
            Class<?> handlerAdapter = cls("io.netty.channel.ChannelInboundHandler");
            Method addBefore = findMethod(pipeline.getClass(), "addBefore", 3);
            if (addBefore == null) {
                step("logger skipped: addBefore null on " + pipeline.getClass().getName());
                return;
            }
            Object logger = Proxy.newProxyInstance(handlerAdapter.getClassLoader(), new Class<?>[]{handlerAdapter},
                    (proxy, method, args) -> {
                        try {
                            switch (method.getName()) {
                                case "exceptionCaught" -> {
                                    if (args != null && args.length >= 2) {
                                        System.err.println("[headless-vanilla-any] pipeline exception: " + describe((Throwable) args[1]));
                                        ((Throwable) args[1]).printStackTrace(System.err);
                                    }
                                }
                                case "channelRead" -> {
                                    if (args != null && args.length >= 2 && args[1] != null) {
                                        invoke(args[0], cls("io.netty.channel.ChannelHandlerContext").getMethod("fireChannelRead", Object.class), args[1]);
                                        return null;
                                    }
                                }
                                case "channelInactive" -> System.err.println("[headless-vanilla-any] channelInactive");
                                default -> {
                                }
                            }
                        } catch (Throwable t) {
                            System.err.println("[headless-vanilla-any] logger handler error: " + describe(t));
                            t.printStackTrace(System.err);
                        }
                        return defaultReturn(method);
                    });
            invoke(pipeline, addBefore, "packet_handler", "headless-exception-logger", logger);
            step("pipeline logger attached");
        } catch (Throwable t) {
            System.err.println("[headless-vanilla-any] pipeline logger failed: " + describe(t));
            t.printStackTrace(System.err);
        }
    }

    private void doStatus() throws Exception {
        if (modeB) {
            invokeInitiate("initiateServerboundStatusConnection",
                    cls("net.minecraft.network.protocol.status.ClientStatusPacketListener"), this::handleStatus);
        } else {
            setProtocol("HANDSHAKING");
            setListener(cls("net.minecraft.network.PacketListener"), (p, m, a) -> null);
            Object intention = clientIntentionPacket("STATUS");
            invoke(connection, findMethod(connCls, "send", 1, cls("net.minecraft.network.protocol.Packet")), intention);
            setProtocol("STATUS");
            setListener(cls("net.minecraft.network.protocol.status.ClientStatusPacketListener"), this::handleStatus);
        }
        Object request = packetInstance("net.minecraft.network.protocol.status.ServerboundStatusRequestPacket");
        invoke(connection, findMethod(connCls, "send", 1, cls("net.minecraft.network.protocol.Packet")), request);
        tickUntilDone();
    }

    private void doLogin() throws Exception {
        if (modeB) {
            invokeInitiate("initiateServerboundPlayConnection",
                    cls("net.minecraft.network.protocol.login.ClientLoginPacketListener"), this::handleLogin);
        } else {
            setProtocol("HANDSHAKING");
            setListener(cls("net.minecraft.network.PacketListener"), (p, m, a) -> null);
            Object intention = clientIntentionPacket("LOGIN");
            sendRawPacketAwait(intention);
            step("client_intention sent (protocol=" + vanillaProtocol + ", target=LOGIN)");
            setProtocol("LOGIN");
            setListener(cls("net.minecraft.network.protocol.login.ClientLoginPacketListener"), this::handleLogin);
        }
        Object hello = serverboundHelloPacket();
        invoke(connection, findMethod(connCls, "send", 1, cls("net.minecraft.network.protocol.Packet")), hello);
        tickUntilDone();
    }

    private void invokeInitiate(String methodName, Class<?> listenerIface, InvocationHandler handler) throws Exception {
        Method init = null;
        for (Method m : connCls.getMethods()) {
            if (!m.getName().equals(methodName) || m.getParameterCount() > 3) continue;
            for (Class<?> p : m.getParameterTypes()) {
                if (p.isAssignableFrom(listenerIface)) {
                    init = m;
                    break;
                }
            }
            if (init != null) break;
        }
        if (init == null) throw new IllegalStateException("Connection." + methodName + " missing");
        Object listener = listener(listenerIface, handler);
        Object[] args = new Object[init.getParameterCount()];
        Class<?>[] params = init.getParameterTypes();
        for (int i = 0; i < args.length; i++) {
            Class<?> p = params[i];
            if (p == String.class) args[i] = host;
            else if (p == int.class || p == Integer.class) args[i] = port;
            else if (p.getName().contains("ServerConnectionDetails")) args[i] = serverConnectionDetails();
            else if (p.isAssignableFrom(listenerIface)) args[i] = listener;
        }
        invoke(connection, init, args);
    }

    private Object serverConnectionDetails() throws Exception {
        Method plain = findMethod(cls("net.minecraft.network.ServerConnectionDetails"), "plain", 1);
        return invoke(null, plain, new InetSocketAddress(host, port));
    }

    private void tickUntilDone() throws Exception {
        Method tick = findMethod(connCls, "tick", 0);
        long deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(timeoutMs);
        while (!done.isDone() && System.nanoTime() < deadline) {
            invoke(connection, tick);
            Thread.sleep(25);
        }
    }

    private void setProtocol(String name) throws Exception {
        Object value = enumConstant(protocolEnum, name);
        Method setProto = findMethod(connCls, "setProtocol", 1, protocolEnum);
        if (setProto != null) {
            invoke(connection, setProto, value);
            return;
        }
        // 1.20.2/1.20.3：Connection 通过 channel _attribute(ATTRIBUTE_*_PROTOCOL) 保存 CodecData。
        Object channel = getField(connection, "channel");
        if (channel == null) throw new IllegalStateException("Connection.channel missing");
        Method attr = findMethod(channel.getClass(), "attr", 1, cls("io.netty.util.AttributeKey"));
        Method codec = findMethod(protocolEnum, "codec", 1);
        Class<?> flows = cls("net.minecraft.network.protocol.PacketFlow");        for (String attrName : new String[]{"ATTRIBUTE_CLIENTBOUND_PROTOCOL", "ATTRIBUTE_SERVERBOUND_PROTOCOL"}) {
            Object key = getStaticField(connCls.getName(), attrName);
            String flowName = attrName.contains("CLIENTBOUND") ? "CLIENTBOUND" : "SERVERBOUND";
            Object attribute = invoke(channel, attr, key);
            invoke(attribute, findMethod(attribute.getClass(), "set", 1),
                    invoke(value, codec, enumConstant(flows, flowName)));
        }
    }

    private void setListener(Class<?> iface, InvocationHandler handler) throws Exception {
        Object proxy = listener(iface, handler);
        invoke(connection, findMethod(connCls, "setListener", 1, cls("net.minecraft.network.PacketListener")), proxy);
    }

    private Object clientIntentionPacket(String target) throws Exception {
        Class<?> c = cls("net.minecraft.network.protocol.handshake.ClientIntentionPacket");
        Object targetEnum = enumConstant(protocolEnum, target);
        for (Constructor<?> ctor : c.getConstructors()) {
            Class<?>[] p = ctor.getParameterTypes();
            if (p.length == 3 && p[0] == String.class && p[1] == int.class && p[2] == protocolEnum) {
                return ctor.newInstance(host, port, targetEnum);
            }
            if (p.length == 4 && p[0] == int.class && p[1] == String.class && p[2] == int.class && p[3].isEnum()) {
                Object intent = enumConstant(p[3], target);
                return ctor.newInstance(vanillaProtocol == null ? 0 : vanillaProtocol, host, port, intent);
            }
        }
        throw new IllegalStateException("no compatible ClientIntentionPacket constructor in " + c.getName());
    }

    private Object serverboundHelloPacket() throws Exception {
        Class<?> c = cls("net.minecraft.network.protocol.login.ServerboundHelloPacket");
        UUID uuid = UUID.randomUUID();
        for (Constructor<?> ctor : c.getConstructors()) {
            Class<?>[] p = ctor.getParameterTypes();
            if (p.length == 1 && p[0].getName().equals("com.mojang.authlib.GameProfile")) {
                Object profile = cls(p[0].getName()).getConstructor(UUID.class, String.class).newInstance(uuid, username);
                return ctor.newInstance(profile);
            }
            if (p.length == 1 && p[0] == String.class) return ctor.newInstance(username);
            if (p.length == 2 && p[0] == String.class && p[1] == Optional.class) {
                String generic = ctor.getGenericParameterTypes()[1].getTypeName();
                return ctor.newInstance(username, generic.contains("UUID") ? Optional.of(uuid) : Optional.empty());
            }
            if (p.length == 3 && p[0] == String.class && p[1] == Optional.class && p[2] == Optional.class) {
                return ctor.newInstance(username, Optional.empty(), Optional.of(uuid));
            }
            if (p.length == 2 && p[0] == String.class && p[1] == UUID.class) {
                return ctor.newInstance(username, uuid);
            }
        }
        throw new IllegalStateException("no compatible ServerboundHelloPacket constructor in " + c.getName());
    }

    private static String protocolNameFor(Class<?> iface) {
        String n = iface.getSimpleName();
        if (n.contains("Configuration")) return "CONFIGURATION";
        if (n.contains("Game")) return "PLAY";
        if (n.contains("Status")) return "STATUS";
        if (n.contains("Handshake")) return "HANDSHAKING";
        return "LOGIN";
    }

    private Object listener(Class<?> iface, InvocationHandler specific) {
        Object clientboundFlow = enumConstant(cls("net.minecraft.network.protocol.PacketFlow"), "CLIENTBOUND");
        return Proxy.newProxyInstance(iface.getClassLoader(), new Class<?>[]{iface}, (proxy, method, args) -> {
            String name = method.getName();
            switch (name) {
                case "flow": return clientboundFlow;
                case "protocol": return enumConstant(method.getReturnType(), protocolNameFor(iface));
                case "isAcceptingMessages": return true;
                case "getConnection": return connection;
                case "onDisconnect":
                    failOnDisconnect(componentText(args == null || args.length == 0 ? "disconnect" : args[0]));
                    return null;
                case "toString": return "HeadlessVanillaAnyListener[" + iface.getSimpleName() + "]";
                case "hashCode": return System.identityHashCode(proxy);
                case "equals": return proxy == args[0];
                default: break;
            }
            if (method.isDefault()) return InvocationHandler.invokeDefault(proxy, method, args);
            try {
                return specific.invoke(proxy, method, args);
            } catch (InvocationTargetException e) {
                System.err.println("[headless-vanilla-any] listener " + name + " threw: " + describe(e.getCause()));
                e.getCause().printStackTrace(System.err);
                throw e.getCause();
            } catch (Throwable t) {
                System.err.println("[headless-vanilla-any] listener " + name + " threw: " + describe(t));
                t.printStackTrace(System.err);
                throw t;
            }
        });
    }

    private Object handleStatus(Object proxy, Method method, Object[] args) throws Exception {
        switch (method.getName()) {
            case "handleStatusResponse" -> {
                Object status = call(args[0], "getStatus");
                Object desc = call(status, "getDescription");
                step("status_response " + componentText(desc));
                Object ver = call(status, "getVersion");
                if (ver != null) {
                    Object vName = call(ver, "getName");
                    Object vProto = call(ver, "getProtocol");
                    if (vName != null) reportField("version_name", vName);
                    if (vProto != null) reportField("version_protocol", vProto);
                }
                long nonce = 72623859790382089L;
                ping = nonce;
                sendPacket("net.minecraft.network.protocol.status.ServerboundPingRequestPacket", nonce);
            }
            case "handlePongResponse" -> {
                Object time = firstCall(args[0], "getTime", "time");
                if (time instanceof Number n && n.longValue() != ping) {
                    failOnDisconnect("pong nonce mismatch: " + n.longValue() + " != " + ping);
                } else {
                    step("ping/pong echo verified");
                    complete("Status");
                }
            }
            case "handleDisconnect" -> failOnDisconnect(componentText(call(args[0], "getReason")));
            default -> step("status." + method.getName());
        }
        return null;
    }

    private Object handleLogin(Object proxy, Method method, Object[] args) throws Exception {
        String name = method.getName();
        switch (name) {
            case "handleHello", "handleKey" -> {
                Object packet = args[0];
                step("clientbound_key " + packet.getClass().getSimpleName());
                handleKeyExchange(packet);
            }
            case "handleCompression" -> {
                Integer threshold = intProperty(args[0],
                        "getCompressionThreshold", "compressionThreshold", "threshold");
                if (threshold != null) {
                    pendingCompressionThreshold = threshold;
                    compression = threshold;
                    step("login_compression threshold=" + threshold);
                    applyCompression(threshold);
                }
            }
            case "handleEnableOptions" -> {
                pendingOptions = firstCall(args[0], "options", "getOptions");
                step("login_apply_options options=" + pendingOptions);
            }
            case "handleGameProfile", "handleLoginFinished" -> {
                step("login_success " + packetSummary(args[0]));
                if (modeC) {
                    sendPacket("net.minecraft.network.protocol.login.ServerboundLoginAcknowledgedPacket");
                    setProtocol("CONFIGURATION");
                    setListener(cls("net.minecraft.network.protocol.configuration.ClientConfigurationPacketListener"), this::handleConfiguration);
                    step("enter configuration (ConnectionProtocol)");
                } else if (modeB) {
                    enterConfigurationModeB();
                } else if (configurationPhase) {
                    setProtocol("CONFIGURATION");
                    setListener(cls("net.minecraft.network.protocol.configuration.ClientConfigurationPacketListener"), this::handleConfiguration);
                    sendPacket("net.minecraft.network.protocol.login.ServerboundLoginAcknowledgedPacket");
                } else {
                    enterPlayModeA();
                }
            }
            case "handleCustomQuery" -> {
                Object txId = firstCall(args[0], "getTransactionId", "transactionId");
                step("login_custom_query id=" + txId);
                sendPacket("net.minecraft.network.protocol.login.ServerboundCustomQueryAnswerPacket", txId, null);
            }
            case "handleDisconnect", "handleLoginDisconnect" -> failOnDisconnect(componentText(firstCall(args[0], "getReason", "reason")));
            default -> step("login." + name);
        }
        return null;
    }

    private void handleKeyExchange(Object packet) throws Exception {
        Object challenge = firstCall(packet, "getChallenge", "getNonce", "challenge", "nonce");
        Object serverKey = firstCall(packet, "getPublicKey", "serverKey", "publicKey");
        Object shouldAuth = firstCall(packet, "shouldAuthenticate", "shouldAuthenticate");
        step("key_challenge present=" + (challenge != null) + " shouldAuthenticate=" + shouldAuth);

        if (serverKey != null && challenge instanceof byte[] bytes) {
            KeyGenerator kg = KeyGenerator.getInstance("AES");
            kg.init(128);
            secretKey = kg.generateKey();
            Method setEnc = findMethod(connCls, "setEncryptionKey", -1);
            if (setEnc == null) throw new IllegalStateException("Connection.setEncryptionKey missing");
            Class<?>[] params = setEnc.getParameterTypes();
            if (params.length == 1 && params[0].isAssignableFrom(SecretKey.class)) {
                invoke(connection, setEnc, secretKey);
            } else if (params.length == 2 && params[0] == Cipher.class) {
                invoke(connection, setEnc, aesCipher(Cipher.DECRYPT_MODE, secretKey), aesCipher(Cipher.ENCRYPT_MODE, secretKey));
            } else {
                throw new IllegalStateException("unsupported setEncryptionKey signature: " + Arrays.toString(params));
            }
            Object keyPacket = newServerboundKeyPacket(secretKey, serverKey, bytes);
            sendRawPacket(keyPacket);
            encryption = "RSA";
            step("serverbound_key sent (RSA/AES-CFB8)");
        } else {
            // 26.4.x X25519/HKDF 由专用 26.4.1 驱动处理；此处仅记录。
            throw new IllegalStateException("X25519 key exchange requires HeadlessVanillaClient 26.4 driver");
        }
    }

    private Cipher aesCipher(int mode, SecretKey key) throws Exception {
        Cipher cipher = Cipher.getInstance("AES/CFB8/NoPadding");
        cipher.init(mode, key, new IvParameterSpec(key.getEncoded()));
        return cipher;
    }

    private Object newServerboundKeyPacket(SecretKey secret, Object publicKey, byte[] challenge) throws Exception {
        Class<?> c = cls("net.minecraft.network.protocol.login.ServerboundKeyPacket");
        for (Constructor<?> ctor : c.getConstructors()) {
            Class<?>[] p = ctor.getParameterTypes();
            if (p.length == 3 && p[0].isAssignableFrom(SecretKey.class)
                    && p[1].isAssignableFrom(publicKey.getClass()) && p[2] == byte[].class) {
                return ctor.newInstance(secret, publicKey, challenge);
            }
        }
        throw new IllegalStateException("no compatible ServerboundKeyPacket constructor");
    }

    private void applyCompression(int threshold) throws Exception {
        Method setup = findMethod(connCls, "setupCompression", -1);
        if (setup == null) return;
        Class<?>[] p = setup.getParameterTypes();
        if (p.length == 1) invoke(connection, setup, threshold);
        else if (p.length == 2) invoke(connection, setup, threshold, true);
    }

    private void enterConfigurationModeB() throws Exception {
        Object clientbound = getStaticField("net.minecraft.network.protocol.configuration.ConfigurationProtocols", "CLIENTBOUND");
        Object serverbound = getStaticField("net.minecraft.network.protocol.configuration.ConfigurationProtocols", "SERVERBOUND");
        if (clientbound == null) {
            // 1.20.5/1.21 早期：使用未绑定模板
            Object template = getStaticField("net.minecraft.network.protocol.configuration.ConfigurationProtocols", "CLIENTBOUND_TEMPLATE");
            Object emptyBuf = callStatic(cls("net.minecraft.network.FriendlyByteBuf"), "decorator");
            clientbound = invoke(template, findMethod(template.getClass(), "bind", 1), emptyBuf);
            Object sTemplate = getStaticField("net.minecraft.network.protocol.configuration.ConfigurationProtocols", "SERVERBOUND_TEMPLATE");
            serverbound = invoke(sTemplate, findMethod(sTemplate.getClass(), "bind", 1), emptyBuf);
        }
        if (pendingOptions instanceof Byte options && (options & 0x01) != 0 && secretKey != null) {
            invoke(connection, findMethod(connCls, "setEncryptionKey", 2, Cipher.class, Cipher.class),
                    aesCipher(Cipher.DECRYPT_MODE, secretKey), aesCipher(Cipher.ENCRYPT_MODE, secretKey));
        }
        if (modeB) {
            try {
                registryDataCollector = cls("net.minecraft.client.multiplayer.RegistryDataCollector")
                        .getConstructor().newInstance();
            } catch (Throwable ignored) {
                registryDataCollector = null;
            }
        }
        Method setupInbound = findMethod(connCls, "setupInboundProtocol", 2);
        Object configListener = listener(cls("net.minecraft.network.protocol.configuration.ClientConfigurationPacketListener"), this::handleConfiguration);
        invoke(connection, setupInbound, clientbound, configListener);
        sendPacket("net.minecraft.network.protocol.login.ServerboundLoginAcknowledgedPacket");
        Method setupOutbound = findMethod(connCls, "setupOutboundProtocol", 1);
        if (serverbound != null) invoke(connection, setupOutbound, serverbound);
        step("enter configuration (ProtocolInfo)");
    }

    private void enterPlayModeA() throws Exception {
        setProtocol("PLAY");
        setListener(cls("net.minecraft.network.protocol.game.ClientGamePacketListener"), this::handlePlay);
        step("enter play (setProtocol)");
    }

    private Object handleConfiguration(Object proxy, Method method, Object[] args) throws Exception {
        String name = method.getName();
        switch (name) {
            case "handleRegistryData" -> {
                registryCount++;
                Object entries = firstCall(args[0], "entries", "getEntries");
                if (entries instanceof java.util.Collection<?> c) registryEntries += c.size();
                if (registryDataCollector != null) {
                    Object key = firstCall(args[0], "registry", "getRegistry");
                    invoke(registryDataCollector,
                            findMethod(registryDataCollector.getClass(), "appendContents", 2),
                            key, entries);
                }
                step("registry_data count=" + registryCount);
            }
            case "handleUpdateTags" -> {
                Object tags = firstCall(args[0], "getTags", "tags");
                if (tags instanceof java.util.Map<?, ?> m) tagCount += m.size();
                if (registryDataCollector != null && tags != null) {
                    invoke(registryDataCollector,
                            findMethod(registryDataCollector.getClass(), "appendTags", 1),
                            tags);
                }
                step("update_tags registries=" + tagCount);
            }
            case "handleSelectKnownPacks" -> sendPacket("net.minecraft.network.protocol.configuration.ServerboundSelectKnownPacks", List.of());
            case "handleKeepAlive" -> {
                Object id = firstCall(args[0], "getId", "id");
                sendPacket("net.minecraft.network.protocol.configuration.ServerboundKeepAlivePacket", id);
                step("configuration.keep_alive " + id);
            }
            case "handleFinishConfiguration", "handleConfigurationFinished" -> {
                step("finish_configuration registries=" + registryCount + " entries=" + registryEntries + " tags=" + tagCount);
                if (modeC) {
                    sendPacket("net.minecraft.network.protocol.configuration.ServerboundFinishConfigurationPacket");
                    setProtocol("PLAY");
                    setListener(cls("net.minecraft.network.protocol.game.ClientGamePacketListener"), this::handlePlay);
                    step("enter play (ConnectionProtocol)");
                } else if (modeB) {
                    enterPlayModeB();
                } else {
                    sendPacket("net.minecraft.network.protocol.configuration.ServerboundFinishConfigurationPacket");
                    enterPlayModeA();
                }
            }
            case "handleDisconnect" -> failOnDisconnect(componentText(firstCall(args[0], "getReason", "reason")));
            default -> step("configuration." + name);
        }
        return null;
    }

    private void enterPlayModeB() throws Exception {
        // 用原版 GameProtocols.CLIENTBOUND_TEMPLATE 与 RegistryFriendlyByteBuf.decorator 绑定包注册表。
        Object template = getStaticField("net.minecraft.network.protocol.game.GameProtocols", "CLIENTBOUND_TEMPLATE");
        if (template == null) {
            template = getStaticField("net.minecraft.network.protocol.game.GameProtocols", "CLIENTBOUND");
        }
        Object registries = collectRegistries();        Class<?> registryBuf = cls("net.minecraft.network.RegistryFriendlyByteBuf");
        Method decorator = findMethod(registryBuf, "decorator", 1);
        Object dec = invoke(null, decorator, registries);
        Object inbound = invoke(template, findMethod(template.getClass(), "bind", 1), dec);
        Object gameListener = listener(cls("net.minecraft.network.protocol.game.ClientGamePacketListener"), this::handlePlay);
        invoke(connection, findMethod(connCls, "setupInboundProtocol", 2), inbound, gameListener);
        sendPacket("net.minecraft.network.protocol.configuration.ServerboundFinishConfigurationPacket");

        Object sTemplate = getStaticField("net.minecraft.network.protocol.game.GameProtocols", "SERVERBOUND_TEMPLATE");
        if (sTemplate == null) {
            sTemplate = getStaticField("net.minecraft.network.protocol.game.GameProtocols", "SERVERBOUND");
        }
        Method sBind = findMethod(sTemplate.getClass(), "bind", -1);
        Object sDec = sBind.getParameterCount() == 2
                ? invoke(sTemplate, sBind, dec, gameContext())
                : invoke(sTemplate, sBind, dec);
        invoke(connection, findMethod(connCls, "setupOutboundProtocol", 1), sDec);
        step("enter play (ProtocolInfo, registries=" + registryCount + ")");
    }

    private Object collectRegistries() throws Exception {
        Class<?> access = cls("net.minecraft.core.RegistryAccess");
        Object empty = getStaticField("net.minecraft.core.RegistryAccess", "EMPTY");
        if (empty == null) {
            Method of = findMethod(access, "empty", 0);
            empty = of == null ? null : invoke(null, of);
        }
        if (empty == null) throw new IllegalStateException("RegistryAccess.EMPTY missing");
        if (registryDataCollector != null) {
            Object provider = getStaticField("net.minecraft.server.packs.resources.ResourceProvider", "EMPTY");
            Method collect = findMethod(registryDataCollector.getClass(), "collectGameRegistries", 3);
            if (collect != null && provider != null) {
                return invoke(registryDataCollector, collect, provider, empty, false);
            }
        }
        Method freeze = findMethod(access, "freeze", 0);
        return freeze == null ? empty : invoke(empty, freeze);
    }

    private Object gameContext() {
        Class<?> ctxCls;
        try {
            ctxCls = cls("net.minecraft.network.protocol.game.GameProtocols$Context");
        } catch (IllegalStateException e) {
            return null;
        }
        return Proxy.newProxyInstance(ctxCls.getClassLoader(), new Class<?>[]{ctxCls},
                (p, m, a) -> m.getName().equals("hasInfiniteMaterials") || m.getName().equals("canUseCommandBlocks")
                        ? false : defaultReturn(m));
    }

    private Object handlePlay(Object proxy, Method method, Object[] args) throws Exception {
        String name = method.getName();
        playPackets.add(name);
        switch (name) {
            case "handleLogin" -> {
                Object packet = args[0];
                reportField("player_id", firstCall(packet, "getPlayerId", "playerId"));
                Object dim = firstCall(packet, "getDimensionType", "dimensionType", "getDimension", "dimension");
                if (dim != null) {
                    for (String prop : List.of("minY", "height", "logicalHeight", "min_y", "height", "logical_height")) {
                        Object val = firstCall(dim, prop);
                        if (val instanceof Number n) {
                            reportField("dimension_" + prop, n);
                        }
                    }
                }
                step("handleLogin " + packet.getClass().getSimpleName() + " " + packetSummary(packet));
                if (!"play-ready".equals(mode) && !"play-entities".equals(mode)) {
                    complete("Play");
                }
            }
            case "handleLevelChunkWithLight", "handleLevelChunk" -> {
                step("play.level_chunk " + packetSummary(args[0]));
                if ("play-ready".equals(mode)) {
                    complete("Play");
                }
            }
            case "handleAddEntity" -> {
                // 原版 codec 已完整解码该帧（解码失败会在 Netty 管线抛 DecoderException）。
                Object entityId = firstCall(args[0], "getId", "getEntityId", "entityId");
                Object type = firstCall(args[0], "getType", "type");
                String typeName = type == null ? "?" : String.valueOf(
                        firstCall(type, "getName", "toString"));
                step("play.add_entity id=" + entityId + " type=" + typeName);
                if ("play-entities".equals(mode)) {
                    complete("Play-Entities");
                }
            }
            case "handleKeepAlive" -> {
                Object id = firstCall(args[0], "getId", "id");
                sendPacket("net.minecraft.network.protocol.game.ServerboundKeepAlivePacket", id);
                step("play.keep_alive " + id);
            }
            case "handleDisconnect" -> failOnDisconnect(componentText(firstCall(args[0], "getReason", "reason")));
            default -> step("play." + name);
        }
        return null;
    }

    private String packetSummary(Object packet) {
        StringBuilder b = new StringBuilder();
        for (String getter : List.of("minY", "height", "logicalHeight", "playerId", "player_id")) {
            Object v = firstCall(packet, getter);
            if (v instanceof Number) b.append(getter).append('=').append(v).append(' ');
        }
        return b.toString().trim();
    }

    private void sendPacket(String className, Object... ctorArgs) throws Exception {
        Class<?> c = cls(className);
        Object packet;
        if (ctorArgs.length == 0) {
            try {
                Field instance = c.getField("INSTANCE");
                packet = instance.get(null);
            } catch (ReflectiveOperationException e) {
                packet = c.getConstructor().newInstance();
            }
        } else {
            packet = null;
            for (Constructor<?> ctor : c.getConstructors()) {
                if (compatible(ctor.getParameterTypes(), ctorArgs)) {
                    packet = ctor.newInstance(ctorArgs);
                    break;
                }
            }
            if (packet == null) throw new IllegalStateException("no compatible constructor: " + className);
        }
        sendRawPacket(packet);
    }

    private void sendRawPacket(Object packet) throws Exception {
        invoke(connection, findMethod(connCls, "send", 1, cls("net.minecraft.network.protocol.Packet")), packet);
    }

    /** 等待原版 Netty 管线真正写出握手帧后再切换 ConnectionProtocol，避免异步发包竞态。 */
    private void sendRawPacketAwait(Object packet) throws Exception {
        CompletableFuture<Void> sent = new CompletableFuture<>();
        Method send = null;
        for (Method m : connCls.getMethods()) {
            if (!m.getName().equals("send") || m.getParameterCount() != 2) continue;
            Class<?> second = m.getParameterTypes()[1];
            if (!second.isInterface() || !second.getName().contains("FutureListener")) continue;
            send = m;
            Object listener = Proxy.newProxyInstance(second.getClassLoader(), new Class<?>[]{second},
                    (p, method, args) -> {
                        if ("operationComplete".equals(method.getName())) sent.complete(null);
                        return null;
                    });
            invoke(connection, send, packet, listener);
            sent.get(timeoutMs, TimeUnit.MILLISECONDS);
            return;
        }
        sendRawPacket(packet);
        Thread.sleep(50);
    }

    private Object packetInstance(String className) throws Exception {
        Class<?> c = cls(className);
        try {
            return c.getField("INSTANCE").get(null);
        } catch (ReflectiveOperationException e) {
            return c.getConstructor().newInstance();
        }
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

    private void reportField(String key, Object value) {
        if (!steps.contains(key)) {
            steps.add(key + "=" + value);
        }
    }

    private void step(String text) {
        steps.add(text);
    }

    private void emit() {
        if (outcome == null) outcome = "incomplete";
        boolean ok = "Status".equals(outcome) || "Play".equals(outcome)
                || "Play-Entities".equals(outcome);
        StringBuilder json = new StringBuilder("{");
        json.append("\"ok\":").append(ok).append(',');
        json.append("\"outcome\":").append(quote(outcome)).append(',');
        json.append("\"encryption\":").append(quote(encryption)).append(',');
        if (compression != null) json.append("\"compression\":").append(compression).append(',');
        if (ping >= 0) json.append("\"ping\":").append(ping).append(',');
        if (disconnectReason != null) json.append("\"disconnect_reason\":").append(quote(disconnectReason)).append(',');
        if (vanillaVersion != null) json.append("\"vanilla_version\":").append(quote(vanillaVersion)).append(',');
        if (vanillaProtocol != null) json.append("\"vanilla_protocol\":").append(vanillaProtocol).append(',');
        json.append("\"registries\":").append(registryCount).append(',');
        json.append("\"registry_entries\":").append(registryEntries).append(',');
        json.append("\"tags\":").append(tagCount).append(',');
        json.append("\"steps\":").append(jsonArray(steps)).append(',');
        json.append("\"play_packets\":").append(jsonArray(playPackets));
        json.append('}');
        System.out.println(REPORT_PREFIX + json);
        System.out.flush();
        System.exit(ok ? 0 : 1);
    }

    // ---- 反射工具 ----

    private static Class<?> cls(String name) {
        try {
            return Class.forName(name, true, HeadlessVanillaClientAny.class.getClassLoader());
        } catch (ClassNotFoundException e) {
            throw new IllegalStateException("minecraft class not found: " + name, e);
        }
    }

    private static Object enumConstant(Class<?> enumCls, String name) {
        if (enumCls == null || !enumCls.isEnum()) return null;
        for (Object c : enumCls.getEnumConstants()) {
            if (((Enum<?>) c).name().equals(name)) return c;
        }
        return null;
    }

    private static Method findMethod(Class<?> c, String name, int paramCount, Class<?>... assignable) {
        if (c == null) return null;
        List<Method> all = new ArrayList<>();
        all.addAll(Arrays.asList(c.getMethods()));
        all.addAll(Arrays.asList(c.getDeclaredMethods()));
        for (Method m : all) {
            if (!m.getName().equals(name)) continue;
            if (paramCount >= 0 && m.getParameterCount() != paramCount) continue;
            if (assignable.length > 0 && !compatible(m.getParameterTypes(), assignable)) continue;
            m.setAccessible(true);
            return m;
        }
        return null;
    }

    private static boolean compatible(Class<?>[] params, Object[] args) {
        if (params.length != args.length) return false;
        for (int i = 0; i < params.length; i++) {
            if (args[i] == null) {
                if (params[i].isPrimitive()) return false;
            } else if (!params[i].isAssignableFrom(args[i].getClass())) {
                return false;
            }
        }
        return true;
    }

    private static boolean compatible(Class<?>[] params, Class<?>[] wanted) {
        if (params.length != wanted.length) return false;
        for (int i = 0; i < params.length; i++) {
            if (wanted[i] != null && !params[i].isAssignableFrom(wanted[i])) return false;
        }
        return true;
    }

    private static Object invoke(Object target, Method method, Object... args) {
        if (method == null) throw new IllegalStateException("reflection method is null");
        try {
            return method.invoke(target, args);
        } catch (InvocationTargetException e) {
            Throwable cause = e.getCause();
            if (cause instanceof RuntimeException re) throw re;
            throw new IllegalStateException("invoke " + method.getName() + " failed: " + describe(cause), cause);
        } catch (IllegalAccessException e) {
            throw new IllegalStateException("access " + method.getName() + " failed", e);
        }
    }

    private static Object call(Object target, String name, Object... args) {
        Method m = findMethod(target.getClass(), name, args.length);
        if (m == null) return null;
        return invoke(target, m, args);
    }

    private static Object callStatic(Class<?> c, String name, Object... args) {
        Method m = findMethod(c, name, args.length);
        if (m == null) return null;
        return invoke(null, m, args);
    }

    private static Object firstCall(Object target, String... names) {
        if (target == null) return null;
        for (String name : names) {
            for (Method m : target.getClass().getMethods()) {
                if (m.getName().equals(name) && m.getParameterCount() == 0) {
                    try {
                        return m.invoke(target);
                    } catch (Throwable ignored) {
                        // 尝试下一个候选
                    }
                }
            }
        }
        return null;
    }

    private static Integer intProperty(Object target, String... names) {
        Object v = firstCall(target, names);
        return v instanceof Number n ? n.intValue() : null;
    }

    private static Object getField(Object target, String name) {
        try {
            Field f = target.getClass().getDeclaredField(name);
            f.setAccessible(true);
            return f.get(target);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static Object getStaticField(String className, String name) {
        try {
            Field f = cls(className).getField(name);
            return f.get(null);
        } catch (Throwable ignored) {
            return null;
        }
    }

    private static String componentText(Object component) {
        if (component == null) return "unknown";
        if (component instanceof String s) return s;
        Object text = firstCall(component, "getString", "getContents");
        return text == null ? String.valueOf(component) : String.valueOf(text);
    }

    private static Object defaultReturn(Method method) {
        Class<?> r = method.getReturnType();
        if (r == boolean.class) return false;
        if (r == int.class) return 0;
        if (r == long.class) return 0L;
        return null;
    }

    private static String describe(Throwable t) {
        Throwable root = t;
        while (root.getCause() != null) root = root.getCause();
        return root.getClass().getSimpleName() + ": " + root.getMessage();
    }

    private static String quote(String s) {
        if (s == null) return "null";
        StringBuilder b = new StringBuilder("\"");
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '"' || c == '\\') b.append('\\').append(c);
            else if (c < 0x20) b.append(String.format("\\u%04x", (int) c));
            else b.append(c);
        }
        return b.append('"').toString();
    }

    private static String jsonArray(List<String> xs) {
        StringBuilder b = new StringBuilder("[");
        for (int i = 0; i < xs.size(); i++) {
            if (i > 0) b.append(',');
            b.append(quote(xs.get(i)));
        }
        return b.append(']').toString();
    }
}
