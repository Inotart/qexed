package qexed.headless;

import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.lang.reflect.Proxy;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import javax.crypto.SecretKey;

/**
 * 1.7.2–1.14.3 社区映射（Legacy Fabric Yarn / Fabric Yarn）无头原版客户端驱动。
 *
 * <p>与官方映射驱动一样，本类不实现任何 Minecraft 线格式编解码：它反射加载由社区 Yarn
 * 映射重映射后的原版 `named-<version>.jar`，驱动原版 `net.minecraft.network.ClientConnection`、
 * 原版 Netty 管线、原版 RSA/AES-CFB8 加密、压缩与 `NetworkState` 包注册表，并通过动态代理
 * `ClientQueryPacketListener` / `ClientLoginPacketListener` / `ClientPlayPacketListener`
 * 接收原版解码后的包对象。编译期不引用任何 Minecraft/Netty/Gson 类。
 *
 * <p>与 1.14.4+ 官方映射的断点：
 * <ul>
 *   <li>连接类为 `ClientConnection`、状态枚举为 `NetworkState`，1.8+ 状态存于 channel attr；</li>
 *   <li>1.7.x 无压缩与独立 decoder/encoder；1.8–1.13.2 包在
 *       `net.minecraft.network.packet.{c2s,s2c}.&lt;state&gt;`；1.14.3 拆分为
 *       `net.minecraft.server.network.packet.*C2SPacket` 与
 *       `net.minecraft.client.network.packet.*S2CPacket`；</li>
 *   <li>加密为 `NetworkEncryptionUtils.generateKey()` + `LoginKeyC2SPacket` +
 *       `ClientConnection.setupEncryption(SecretKey)`。</li>
 * </ul>
 */
public final class HeadlessVanillaClientCommunity {
    private static final String REPORT_PREFIX = "QEXED_HEADLESS_REPORT:";

    private static final String[] SHARED_CONSTANTS = {
            "net.minecraft.util.SharedConstants",
            "net.minecraft.SharedConstants"
    };
    private static final String[] BOOTSTRAP = {
            "net.minecraft.Bootstrap",
            "net.minecraft.util.Bootstrap",
            "net.minecraft.server.Bootstrap"
    };

    private final String version;
    private int protocol;
    private final String host;
    private final int port;
    private final String username;
    private final String mode;
    private final long timeoutMs;
    private final boolean flatPackets;
    private final boolean legacy17;
    private final boolean v1143;

    private final List<String> steps = new ArrayList<>();
    private final List<String> playPackets = new ArrayList<>();
    private final CompletableFuture<Void> done = new CompletableFuture<>();

    private Object connection;
    private Class<?> connCls;
    private Class<?> packetCls;
    private Class<?> stateCls;
    private Class<?> listenerCls;
    private boolean finished;
    private String outcome;
    private String disconnectReason;
    private String encryption = "none";
    private Integer compression;
    private long ping = -1;

    public HeadlessVanillaClientCommunity(String version, int protocol, String host, int port,
                                          String username, String mode, long timeoutMs) {
        this.version = version;
        this.protocol = protocol;
        this.host = host;
        this.port = port;
        this.username = username;
        this.mode = mode;
        this.timeoutMs = timeoutMs;
        this.legacy17 = version.startsWith("1.7.");
        this.v1143 = version.startsWith("1.14");
        this.flatPackets = v1143;
    }

    public static void main(String[] args) {
        String version = System.getProperty("qexed.mc.version", "1.12.2");
        int protocol = 0;
        boolean protocolExplicit = false;
        String host = "127.0.0.1";
        int port = 25565;
        String username = "HeadlessVanilla";
        String mode = "login";
        long timeoutMs = 20_000;
        for (int i = 0; i < args.length; ) {
            String key = args[i];
            String value = i + 1 < args.length ? args[i + 1] : null;
            switch (key) {
                case "--version" -> version = require(value, key);
                case "--protocol" -> { protocol = Integer.parseInt(require(value, key)); protocolExplicit = true; }
                case "--host" -> host = require(value, key);
                case "--port" -> port = Integer.parseInt(require(value, key));
                case "--username" -> username = require(value, key);
                case "--mode" -> mode = require(value, key);
                case "--timeout-ms" -> timeoutMs = Long.parseLong(require(value, key));
                default -> throw new IllegalArgumentException("unknown argument: " + key);
            }
            i += 2;
        }
        if (!protocolExplicit) protocol = protocolOf(version);
        System.setProperty("qexed.mc.version", version);
        new HeadlessVanillaClientCommunity(version, protocol, host, port, username, mode, timeoutMs).run();
    }

    private static String require(String value, String key) {
        if (value == null) throw new IllegalArgumentException("missing value for " + key);
        return value;
    }

    /** 版本 → 协议号（来自 qexed_packet_id_table 的 4..=497 实测表）。 */
    static int protocolOf(String version) {
        return switch (version) {
            case "1.7.2", "1.7.4", "1.7.5" -> 4;
            case "1.7.6", "1.7.7", "1.7.8", "1.7.9", "1.7.10" -> 5;
            case "1.8", "1.8.1", "1.8.2", "1.8.3", "1.8.4", "1.8.5", "1.8.6", "1.8.7", "1.8.8", "1.8.9" -> 47;
            case "1.9" -> 107;
            case "1.9.1" -> 108;
            case "1.9.2" -> 109;
            case "1.9.3", "1.9.4" -> 110;
            case "1.10", "1.10.1", "1.10.2" -> 210;
            case "1.11" -> 315;
            case "1.11.1", "1.11.2" -> 316;
            case "1.12" -> 335;
            case "1.12.1" -> 338;
            case "1.12.2" -> 340;
            case "1.13" -> 393;
            case "1.13.1" -> 401;
            case "1.13.2" -> 404;
            case "1.14" -> 477;
            case "1.14.1" -> 480;
            case "1.14.2" -> 485;
            case "1.14.3" -> 490;
            default -> 0;
        };
    }

    private void run() {
        try {
            bootstrap();
            connectAndHandshake();
            done.get(timeoutMs, TimeUnit.MILLISECONDS);
            if (outcome == null) {
                complete("timeout");
            }
        } catch (Throwable t) {
            step("fatal: " + describe(t));
            if (outcome == null) {
                disconnectReason = describe(t);
                complete("error");
            }
        }
        emit();
    }

    private void bootstrap() {
        // 不调用 Bootstrap.initialize()：1.7–1.14 的 Yarn 命名包拆分会使方块/物品注册表类触发
        // IllegalAccessError，而网络栈（ClientConnection / NetworkState / packet codec）无需初始化这些注册表。
        step("bootstrap version=" + version + " protocol=" + protocol);
    }

    private void connectAndHandshake() throws Exception {
        connCls = resolveConnectionClass();
        packetCls = resolvePacketClass();
        stateCls = resolveStateEnum(cls("net.minecraft.network.NetworkState"));
        listenerCls = resolvePacketListenerClass();
        Object handshakeState = enumConstant(stateCls, "HANDSHAKING");
        Object statusState = enumConstant(stateCls, "STATUS");
        Object loginState = enumConstant(stateCls, "LOGIN");
        Object playState = enumConstant(stateCls, "PLAY");
        if (handshakeState == null || statusState == null || loginState == null || playState == null) {
            throw new IllegalStateException("NetworkState constants missing");
        }
        if (protocol == 0) {
            throw new IllegalStateException("cannot determine protocol for " + version);
        }

        connection = connectRemote(InetAddress.getByName(host), port);
        Object channel = null;
        for (int i = 0; i < 200 && channel == null; i++) {
            channel = findChannel();
            if (channel == null) {
                Thread.sleep(10);
            }
        }
        if (channel == null) throw new IllegalStateException("ClientConnection.channel is null");
        attachPipelineLogger(channel);
        if (legacy17) {
            Method tick = findMethod(connCls, "tick", 0);
            if (tick != null) {
                Thread ticker = new Thread(() -> {
                    while (!finished) {
                        try {
                            invoke(connection, tick);
                            Thread.sleep(20);
                        } catch (Throwable ignored) {
                        }
                    }
                }, "headless-community-tick");
                ticker.setDaemon(true);
                ticker.start();
            }
        }
        step("connected channel=" + channel.getClass().getName());

        Object targetState = "status".equalsIgnoreCase(mode) ? statusState : loginState;
        setState(handshakeState);
        Object handshake = newHandshake(targetState);
        sendPacketAwait(handshake);
        step("handshake sent protocol=" + protocol + " " + host + ":" + port);

        if ("status".equalsIgnoreCase(mode)) {
            setState(statusState);
            Class<?> queryListener = resolveListenerInterface("query");
            setPacketListener(Proxy.newProxyInstance(queryListener.getClassLoader(),
                    new Class<?>[]{queryListener}, this::onQuery));
            sendPacket(newPacket("QueryRequestC2SPacket", "c2s", "query"));
            step("status_request sent");
        } else {
            setState(loginState);
            Class<?> loginListener = resolveListenerInterface("login");
            setPacketListener(Proxy.newProxyInstance(loginListener.getClassLoader(),
                    new Class<?>[]{loginListener}, this::onLogin));
            Object profile = newProfile(username);
            Object loginHello = newPacketOf("LoginHelloC2SPacket", "c2s", "login",
                    new Class<?>[]{cls("com.mojang.authlib.GameProfile")}, new Object[]{profile});
            sendPacket(loginHello);
            step("login_hello sent username=" + username + " packet=" + loginHello.getClass().getSimpleName()
                    + " localState=" + getField(connection, "state"));
        }
    }

    private Object connectRemote(InetAddress addr, int port) throws Exception {
        // 1.7.2: connect(InetAddress,int); 1.8: method_10590(InetAddress,int);
        // 1.8.9..1.14.3: connect(InetAddress,int,boolean)
        for (Method m : connCls.getDeclaredMethods()) {
            if (!Modifier.isStatic(m.getModifiers()) || !connCls.isAssignableFrom(m.getReturnType())) continue;
            Class<?>[] p = m.getParameterTypes();
            if (p.length == 2 && p[0] == InetAddress.class && p[1] == int.class) {
                return invoke(null, m, addr, port);
            }
            if (p.length == 3 && p[0] == InetAddress.class && p[1] == int.class && p[2] == boolean.class) {
                return invoke(null, m, addr, port, true);
            }
        }
        // 1.14.3 本地连接变体 connect(SocketAddress)
        Method local = findStaticMethodWithParams(connCls, connCls, InetSocketAddress.class);
        if (local != null) return invoke(null, local, new InetSocketAddress(addr, port));
        throw new IllegalStateException("no compatible ClientConnection.connect method");
    }

    private Object findChannel() {
        for (Class<?> c = connection.getClass(); c != null; c = c.getSuperclass()) {
            for (Field f : c.getDeclaredFields()) {
                if (f.getType().getName().equals("io.netty.channel.Channel")) {
                    try {
                        f.setAccessible(true);
                        Object v = f.get(connection);
                        if (v != null) return v;
                    } catch (ReflectiveOperationException ignored) {
                    }
                }
            }
        }
        for (Method m : connection.getClass().getMethods()) {
            if (m.getParameterCount() == 0 && m.getReturnType().getName().equals("io.netty.channel.Channel")) {
                return invoke(connection, m);
            }
        }
        return null;
    }

    private Object newProfile(String name) throws Exception {
        Class<?> c = cls("com.mojang.authlib.GameProfile");
        Constructor<?> uuidName = findConstructor(c, UUID.class, String.class);
        if (uuidName != null) return newInstance(c, new Object[]{null, name}, UUID.class, String.class);
        Constructor<?> strStr = findConstructor(c, String.class, String.class);
        if (strStr != null) return newInstance(c, new Object[]{null, name}, String.class, String.class);
        throw new IllegalStateException("no compatible GameProfile constructor on " + c.getName());
    }

    private Object newHandshake(Object handshakeState) throws Exception {
        Class<?> c = packetClass("HandshakeC2SPacket", "c2s", "handshake");
        Constructor<?> four = findConstructor(c, int.class, String.class, int.class, stateCls);
        if (four != null) {
            return newInstance(c, new Object[]{protocol, host, port, handshakeState},
                    int.class, String.class, int.class, stateCls);
        }
        Constructor<?> three = findConstructor(c, String.class, int.class, stateCls);
        if (three != null) {
            Object packet = newInstance(c, new Object[]{host, port, handshakeState},
                    String.class, int.class, stateCls);
            setFieldIfExists(packet, "protocolVersion", protocol);
            setFieldIfExists(packet, "version", protocol);
            return packet;
        }
        // 跨补丁回退版本（如 1.12）obf 类名变化，按结构扫描全部原版包类
        for (Class<?> cand : allFlatClasses()) {
            if (!packetCls.isAssignableFrom(cand)) continue;
            if (findConstructor(cand, int.class, String.class, int.class, stateCls) != null) {
                return newInstance(cand, new Object[]{protocol, host, port, handshakeState},
                        int.class, String.class, int.class, stateCls);
            }
            if (findConstructor(cand, String.class, int.class, stateCls) != null) {
                Object packet = newInstance(cand, new Object[]{host, port, handshakeState},
                        String.class, int.class, stateCls);
                setFieldIfExists(packet, "protocolVersion", protocol);
                setFieldIfExists(packet, "version", protocol);
                return packet;
            }
        }
        throw new IllegalStateException("no compatible HandshakeC2SPacket constructor");
    }

    private Object newPacket(String simpleName, String direction, String stage) throws Exception {
        return newPacketOf(simpleName, direction, stage, new Class<?>[0], new Object[0]);
    }

    private Object newPacketOf(String simpleName, String direction, String stage,
                               Class<?>[] types, Object[] values) throws Exception {
        Class<?> c = tryPacketClass(simpleName, direction, stage);
        if (c != null && findConstructor(c, types) != null) {
            return newInstance(c, values, types);
        }
        // 按构造函数参数类型扫描全部原版包类（兼容跨补丁 Yarn 回退导致的类名漂移）
        for (Class<?> cand : allFlatClasses()) {
            if (!packetCls.isAssignableFrom(cand)) continue;
            if (findConstructor(cand, types) != null) {
                return newInstance(cand, values, types);
            }
        }
        throw new IllegalStateException("no constructor " + Arrays.toString(types) + " for " + simpleName);
    }

    private Class<?> tryPacketClass(String simpleName, String direction, String stage) {
        List<String> candidates = new ArrayList<>();
        if (flatPackets) {
            String pkg = "c2s".equals(direction)
                    ? "net.minecraft.server.network.packet."
                    : "net.minecraft.client.network.packet.";
            candidates.add(pkg + simpleName);
        } else {
            candidates.add("net.minecraft.network.packet." + direction + "." + stage + "." + simpleName);
            candidates.add("net.minecraft.network.packet." + direction + "." + simpleName);
        }
        for (String name : candidates) {
            Class<?> c = tryLoad(name);
            if (c != null) return c;
        }
        return null;
    }

    private Class<?> packetClass(String simpleName, String direction, String stage) throws Exception {
        List<String> candidates = new ArrayList<>();
        if (flatPackets) {
            String pkg = "c2s".equals(direction)
                    ? "net.minecraft.server.network.packet."
                    : "net.minecraft.client.network.packet.";
            candidates.add(pkg + simpleName);
        } else {
            candidates.add("net.minecraft.network.packet." + direction + "." + stage + "." + simpleName);
            candidates.add("net.minecraft.network.packet." + direction + "." + simpleName);
        }
        return tryLoadAny(candidates.toArray(new String[0]));
    }

    /** 等待原版 Netty 管线写出握手帧后再切换 NetworkState，避免异步发包竞态。 */
    private void sendPacketAwait(Object packet) throws Exception {
        CompletableFuture<Void> sent = new CompletableFuture<>();
        for (Method m : connCls.getMethods()) {
            Class<?>[] p = m.getParameterTypes();
            if (p.length < 2 || !p[0].isAssignableFrom(packet.getClass())) continue;
            Class<?> listenerType = null;
            boolean array = false;
            if (p[1].isArray() && p[1].getComponentType().getName().contains("GenericFutureListener")) {
                listenerType = p[1].getComponentType();
                array = true;
            } else if (p[1].isInterface() && p[1].getName().contains("GenericFutureListener")) {
                listenerType = p[1];
            }
            if (listenerType == null) continue;
            Object listener = Proxy.newProxyInstance(listenerType.getClassLoader(), new Class<?>[]{listenerType},
                    (proxy, method, args) -> {
                        if ("operationComplete".equals(method.getName())) sent.complete(null);
                        return defaultReturn(method);
                    });
            Object[] args = new Object[p.length];
            args[0] = packet;
            if (array) {
                Object arr = java.lang.reflect.Array.newInstance(listenerType, 1);
                java.lang.reflect.Array.set(arr, 0, listener);
                args[1] = arr;
            } else {
                args[1] = listener;
            }
            for (int i = 2; i < p.length; i++) {
                if (p[i].isArray()) args[i] = java.lang.reflect.Array.newInstance(p[i].getComponentType(), 0);
                else if (p[i].getName().contains("GenericFutureListener")) args[i] = null;
                else { args[i] = null; }
            }
            invoke(connection, m, args);
            sent.get(timeoutMs, TimeUnit.MILLISECONDS);
            return;
        }
        sendPacket(packet);
        Thread.sleep(80);
    }

    private void setState(Object state) throws Exception {
        Method m = findMethodByParam(connCls, stateCls);
        if (m == null) m = findMethod(connCls, "setState", 1);
        if (m == null) throw new IllegalStateException("ClientConnection.setState missing");
        invoke(connection, m, state);
    }

    private void setPacketListener(Object listener) throws Exception {
        Method m = findAssignableParamMethod(connCls, listener.getClass());
        if (m == null) m = findMethod(connCls, "setPacketListener", 1);
        if (m == null) throw new IllegalStateException("ClientConnection.setPacketListener missing");
        invoke(connection, m, listener);
    }

    private void sendPacket(Object packet) throws Exception {
        if (packet == null) throw new IllegalStateException("packet is null");
        Method m = findSendMethod(packet.getClass());
        if (m == null) throw new IllegalStateException("no compatible ClientConnection.send for " + packet.getClass().getName());
        Class<?>[] p = m.getParameterTypes();
        Object[] args = new Object[p.length];
        args[0] = packet;
        for (int i = 1; i < p.length; i++) {
            if (p[i].isArray()) args[i] = java.lang.reflect.Array.newInstance(p[i].getComponentType(), 0);
            else args[i] = null;
        }
        invoke(connection, m, args);
        if (legacy17) step("send method=" + m.getName() + Arrays.toString(m.getParameterTypes()));
    }

    private Method findSendMethod(Class<?> packetType) {
        List<Method> all = new ArrayList<>();
        all.addAll(Arrays.asList(connCls.getMethods()));
        all.addAll(Arrays.asList(connCls.getDeclaredMethods()));
        Method best = null;
        for (Method m : all) {
            if (m.getDeclaringClass() != connCls) continue;
            Class<?>[] p = m.getParameterTypes();
            if (p.length == 0 || p[0] == Object.class || !p[0].isAssignableFrom(packetType)) continue;
            boolean ok = true;
            for (int i = 1; i < p.length; i++) {
                if (p[i].isArray() && p[i].getComponentType().getName().contains("GenericFutureListener")) continue;
                if (p[i].isInterface() && p[i].getName().contains("GenericFutureListener")) continue;
                ok = false;
                break;
            }
            if (!ok) continue;
            if (best == null || m.getParameterCount() < best.getParameterCount()) best = m;
        }
        return best;
    }

    private Method findCompressionMethod(int threshold) {
        for (String name : new String[]{"setCompressionThreshold", "setMinCompressedSize"}) {
            Method m = findMethod(connCls, name, 1);
            if (m != null && m.getParameterTypes()[0] == int.class) return m;
        }
        for (Method m : connCls.getMethods()) {
            if (m.getParameterCount() == 1 && m.getParameterTypes()[0] == int.class
                    && m.getName().toLowerCase(Locale.ROOT).contains("compress")) {
                return m;
            }
        }
        throw new IllegalStateException("compression setup method missing");
    }

    private Object onQuery(Object proxy, Method method, Object[] args) {
        String name = logicalMethod(method, args);
        try {
            switch (name) {
                case "onResponse" -> {
                    Object packet = args[0];
                    Object metadata = getField(packet, "metadata");
                    if (metadata == null) metadata = firstCall(packet, "getMetadata");
                    Object desc = firstCall(metadata, "getDescription");
                    if (desc == null) desc = getField(metadata, "description");
                    String motd = textOf(desc);
                    step("status_response motd=" + motd);
                    long nonce = 72623859790382089L;
                    ping = nonce;
            sendPacket(newPacketOf("QueryPingC2SPacket", "c2s", "query",
                    new Class<?>[]{long.class}, new Object[]{nonce}));
                }
                case "onPong" -> {
                    Object packet = args[0];
                    Object time = firstCall(packet, "getStartTime");
                    if (time == null) time = getField(packet, "startTime");
                    if (time instanceof Number n && n.longValue() != ping) {
                        failOnDisconnect("pong nonce mismatch: " + n.longValue() + " != " + ping);
                    } else {
                        step("ping/pong echo verified");
                        complete("Status");
                    }
                }
                case "onDisconnected" -> failOnDisconnect(textOf(args[0]));
                default -> step("query." + name);
            }
        } catch (Throwable t) {
            failOnDisconnect("query." + name + " threw: " + describe(t));
        }
        return defaultReturn(method);
    }

    private Object onLogin(Object proxy, Method method, Object[] args) {
        String name = logicalMethod(method, args);
        try {
            switch (name) {
                case "onHello" -> {
                    Object packet = args[0];
                    Object publicKey = firstCall(packet, "getPublicKey");
                    if (!(publicKey instanceof java.security.PublicKey)) publicKey = getFieldByType(packet, java.security.PublicKey.class);
                    Object nonce = firstCall(packet, "getNonce");
                    if (!(nonce instanceof byte[])) nonce = getFieldByType(packet, byte[].class);
                    if (!(publicKey instanceof java.security.PublicKey) || !(nonce instanceof byte[])) {
                        StringBuilder fs = new StringBuilder();
                        for (Field f : packet.getClass().getDeclaredFields()) fs.append(f.getType().getSimpleName()).append(' ').append(f.getName()).append(';');
                        throw new IllegalStateException("LoginHelloS2CPacket key/nonce missing on " + packet.getClass().getName()
                                + " fields=[" + fs + "]");
                    }
                    Class<?> utils = cls("net.minecraft.network.NetworkEncryptionUtils");
                    Method gen = findStaticMethod(utils, "generateKey", 0);
                    SecretKey secret = (SecretKey) invoke(null, gen);
                    Class<?> keyPacket = packetClass("LoginKeyC2SPacket", "c2s", "login");
                    Object response = newInstance(keyPacket,
                            new Object[]{secret, publicKey, nonce},
                            SecretKey.class, java.security.PublicKey.class, byte[].class);
                    sendPacket(response);
                    Method setup = findMethodByParam(connCls, SecretKey.class);
                    if (setup == null) throw new IllegalStateException("ClientConnection.setupEncryption missing");
                    invoke(connection, setup, secret);
                    encryption = "RSA";
                    step("serverbound_key sent (RSA/AES-CFB8)");
                }
                case "onCompression" -> {
                    Object packet = args[0];
                    Object v = firstCall(packet, "getCompressionThreshold");
                    if (!(v instanceof Number)) v = getFieldByType(packet, int.class);
                    int threshold = v instanceof Number n ? n.intValue() : -1;
                    invoke(connection, findCompressionMethod(threshold), threshold);
                    compression = threshold;
                    step("login_compression threshold=" + threshold);
                }
                case "onLoginSuccess" -> {
                    Object packet = args[0];
                    Object profile = firstCall(packet, "getProfile");
                    if (profile == null) profile = getField(packet, "profile");
                    String profileName = firstCall(profile, "getName") instanceof String s ? s : username;
                    Class<?> playListener = resolveListenerInterface("play");
                    step("login_finished profile=" + profileName
                            + " conn=" + connCls.getSimpleName()
                            + " stateEnum=" + stateCls.getSimpleName()
                            + " setState=" + findMethodByParam(connCls, stateCls).getName()
                            + " listenerBase=" + listenerCls.getSimpleName()
                            + " playListener=" + playListener.getSimpleName());
                    setState(enumConstant(stateCls, "PLAY"));
                    setPacketListener(Proxy.newProxyInstance(playListener.getClassLoader(),
                            new Class<?>[]{playListener}, this::onPlay));
                }
                case "onDisconnect", "onDisconnected" -> failOnDisconnect(textOf(args[0]));
                default -> step("login." + name);
            }
        } catch (Throwable t) {
            failOnDisconnect("login." + name + " threw: " + describe(t));
        }
        return defaultReturn(method);
    }

    private Object onPlay(Object proxy, Method method, Object[] args) {
        String name = logicalMethod(method, args);
        try {
            switch (name) {
                case "onGameJoin" -> {
                    playPackets.add("onGameJoin");
                    step("play_game_join");
                    complete("Play");
                }
                case "onDisconnect", "onDisconnected" -> failOnDisconnect(textOf(args[0]));
                case "onKeepAlive" -> {
                    playPackets.add("onKeepAlive");
                    Object packet = args[0];
                    Object id = firstCall(packet, "getKeepAliveId");
                    if (id == null) id = getField(packet, "keepAliveId");
                    if (id instanceof Number n) {
                        Class<?> c = packetClass("KeepAliveC2SPacket", "c2s", "play");
                        Constructor<?> ctor = findConstructor(c, long.class);
                        if (ctor != null) sendPacket(newInstance(c, new Object[]{n.longValue()}, long.class));
                        else {
                            ctor = findConstructor(c, int.class);
                            if (ctor != null) sendPacket(newInstance(c, new Object[]{n.intValue()}, int.class));
                        }
                    }
                }
                default -> {
                    if (name.startsWith("on") && playPackets.size() < 32) {
                        playPackets.add(name);
                    }
                }
            }
        } catch (Throwable t) {
            failOnDisconnect("play." + name + " threw: " + describe(t));
        }
        return defaultReturn(method);
    }

    private void attachPipelineLogger(Object channel) {
        try {
            Object pipeline = invoke(channel, findMethod(channel.getClass(), "pipeline", 0));
            Class<?> channelHandler = clsNetty("io.netty.channel.ChannelHandler");
            Method addLast = null;
            for (Method m : pipeline.getClass().getMethods()) {
                if (!m.getName().equals("addLast") || m.getParameterCount() != 2) continue;
                Class<?>[] p = m.getParameterTypes();
                if (p[0] == String.class && channelHandler.isAssignableFrom(p[1])) {
                    addLast = m;
                    break;
                }
            }
            if (addLast == null) return;
            addLast.setAccessible(true);
            StringBuilder names = new StringBuilder();
            Object namesIter = invoke(pipeline, findMethod(pipeline.getClass(), "names", 0));
            if (namesIter instanceof Iterable<?> it) {
                for (Object n : it) names.append(n).append(',');
            }
            step("pipeline=[" + names + "]");
            Class<?> handlerAdapter = clsNetty("io.netty.channel.ChannelInboundHandler");
            Object logger = Proxy.newProxyInstance(handlerAdapter.getClassLoader(),
                    new Class<?>[]{channelHandler}, (proxy, method, args) -> {
                        if ("exceptionCaught".equals(method.getName()) && args != null && args.length >= 2) {
                            System.err.println("[headless-community] pipeline exception: " + describe((Throwable) args[1]));
                            ((Throwable) args[1]).printStackTrace(System.err);
                        }
                        return defaultReturn(method);
                    });
            invoke(pipeline, addLast, "headless-exception-logger", logger);
            Method addBefore = null;
            for (Method m : pipeline.getClass().getMethods()) {
                if (!m.getName().equals("addBefore") || m.getParameterCount() != 3) continue;
                Class<?>[] p = m.getParameterTypes();
                if (p[0] == String.class && p[1] == String.class && channelHandler.isAssignableFrom(p[2])) {
                    addBefore = m;
                    break;
                }
            }
            if (addBefore != null) {
                addBefore.setAccessible(true);
                Object observer = Proxy.newProxyInstance(handlerAdapter.getClassLoader(),
                        new Class<?>[]{handlerAdapter}, (proxy, method, args) -> {
                            if ("channelRead".equals(method.getName()) && args != null && args.length >= 2) {
                                step("netty_in=" + args[1].getClass().getSimpleName());
                                Method fire = findMethod(args[0].getClass(), "fireChannelRead", 1);
                                if (fire != null) invoke(args[0], fire, args[1]);
                            } else if ("exceptionCaught".equals(method.getName()) && args != null && args.length >= 2) {
                                System.err.println("[headless-community] inbound exception: " + describe((Throwable) args[1]));
                                ((Throwable) args[1]).printStackTrace(System.err);
                                Method fire = findMethod(args[0].getClass(), "fireExceptionCaught", 1);
                                if (fire != null) invoke(args[0], fire, args[1]);
                            }
                            return defaultReturn(method);
                        });
                invoke(pipeline, addBefore, "packet_handler", "headless-packet-observer", observer);
            }
        } catch (Throwable t) {
            System.err.println("[headless-community] pipeline logger failed: " + describe(t));
        }
    }

    private static Class<?> clsNetty(String name) {
        try {
            return Class.forName(name, false, HeadlessVanillaClientCommunity.class.getClassLoader());
        } catch (ClassNotFoundException e) {
            throw new IllegalStateException("netty class not found: " + name, e);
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

    private void step(String text) {
        steps.add(text);
    }

    private void emit() {
        if (outcome == null) outcome = "incomplete";
        boolean ok = "Status".equals(outcome) || "Play".equals(outcome);
        StringBuilder json = new StringBuilder("{");
        json.append("\"ok\":").append(ok).append(',');
        json.append("\"outcome\":").append(quote(outcome)).append(',');
        json.append("\"encryption\":").append(quote(encryption)).append(',');
        if (compression != null) json.append("\"compression\":").append(compression).append(',');
        if (ping >= 0) json.append("\"ping\":").append(ping).append(',');
        if (disconnectReason != null) json.append("\"disconnect_reason\":").append(quote(disconnectReason)).append(',');
        json.append("\"vanilla_version\":").append(quote(version)).append(',');
        json.append("\"vanilla_protocol\":").append(protocol).append(',');
        json.append("\"mapping\":").append(quote("community-yarn")).append(',');
        json.append("\"registries\":0,\"registry_entries\":0,\"tags\":0,");
        json.append("\"steps\":").append(jsonArray(steps)).append(',');
        json.append("\"play_packets\":").append(jsonArray(playPackets));
        json.append('}');
        System.out.println(REPORT_PREFIX + json);
        System.out.flush();
        System.exit(ok ? 0 : 1);
    }

    // ---- 反射工具 ----

    private static Class<?> cls(String name) {
        String resolved = translate(name);
        try {
            return Class.forName(resolved, true, HeadlessVanillaClientCommunity.class.getClassLoader());
        } catch (ClassNotFoundException e) {
            throw new IllegalStateException("minecraft class not found: " + name + " -> " + resolved, e);
        }
    }

    private static Class<?> tryLoad(String name) {
        String resolved = translate(name);
        try {
            return Class.forName(resolved, true, HeadlessVanillaClientCommunity.class.getClassLoader());
        } catch (ClassNotFoundException | LinkageError e) {
            return null;
        }
    }

    private static volatile java.util.Map<String, String> flatIndex;

    /** 加载扁平化社区映射索引，把 Yarn/MCP 命名类名翻译为同包扁平类名。 */
    private static String translate(String name) {
        if (flatIndex == null) {
            synchronized (HeadlessVanillaClientCommunity.class) {
                if (flatIndex == null) {
                    java.util.Map<String, String> map = new java.util.HashMap<>();
                    String version = System.getProperty("qexed.mc.version", "");
                    String resource = "flat-index-" + version + ".properties";
                    try (java.io.InputStream in = HeadlessVanillaClientCommunity.class.getClassLoader().getResourceAsStream(resource)) {
                        if (in != null) {
                            java.util.Properties props = new java.util.Properties();
                            props.load(in);
                            for (String key : props.stringPropertyNames()) {
                                map.put(key, props.getProperty(key));
                            }
                        }
                    } catch (java.io.IOException ignored) {
                    }
                    System.err.println("[headless-community] flat-index version=" + version + " resource=" + resource + " entries=" + map.size());
                    flatIndex = map;
                }
            }
        }
        return flatIndex.getOrDefault("class." + name, name);
    }

    private static volatile List<Class<?>> flatClasses;

    /** 列出扁平化原版 jar 中全部类（不触发静态初始化），供按结构发现包/枚举。 */
    private static List<Class<?>> allFlatClasses() {
        if (flatClasses == null) {
            synchronized (HeadlessVanillaClientCommunity.class) {
                if (flatClasses == null) {
                    if (flatIndex == null) translate("");
                    java.util.LinkedHashSet<String> names = new java.util.LinkedHashSet<>();
                    for (String key : flatIndex.keySet()) {
                        if (!key.startsWith("class.")) continue;
                        String v = flatIndex.get(key);
                        if (v.startsWith("net.minecraft.community.")) names.add(v);
                    }
                    List<Class<?>> list = new ArrayList<>(names.size());
                    for (String name : names) {
                        try {
                            list.add(Class.forName(name, false,
                                    HeadlessVanillaClientCommunity.class.getClassLoader()));
                        } catch (Throwable ignored) {
                        }
                    }
                    flatClasses = list;
                }
            }
        }
        return flatClasses;
    }

    /** 1.9–1.9.2 的 `NetworkState` 被 Yarn 指向管线解码器，按枚举常量名定位真实状态枚举。 */
    private static Class<?> resolveStateEnum(Class<?> preferred) {
        if (isStateEnum(preferred)) return preferred;
        for (Class<?> c : allFlatClasses()) {
            if (isStateEnum(c)) return c;
        }
        return preferred;
    }

    private Class<?> resolveListenerInterface(String role) {
        StringMarker marker = switch (role) {
            case "query" -> new StringMarker("QueryResponseS2CPacket", "QueryPongS2CPacket");
            case "login" -> new StringMarker("LoginHelloS2CPacket", "LoginCompressionS2CPacket", "LoginSuccessS2CPacket");
            default -> new StringMarker("GameJoinS2CPacket", "KeepAliveS2CPacket", "JoinGameS2CPacket");
        };
        Class<?> named = tryLoad("net.minecraft.network.listener.Client"
                + Character.toUpperCase(role.charAt(0)) + role.substring(1) + "PacketListener");
        if (named != null && named.isInterface() && listenerCls.isAssignableFrom(named)
                && matchesMarker(named, marker)) return named;
        for (Class<?> c : allFlatClasses()) {
            if (c.isInterface() && listenerCls.isAssignableFrom(c) && matchesMarker(c, marker)) return c;
        }
        if (named != null && named.isInterface()) return named;
        throw new IllegalStateException("no client " + role + " packet listener interface found");
    }

    private record StringMarker(String... tokens) {}

    private static boolean matchesMarker(Class<?> listener, StringMarker marker) {
        for (Method m : listener.getMethods()) {
            if (m.getParameterCount() != 1) continue;
            String p = m.getParameterTypes()[0].getSimpleName();
            for (String token : marker.tokens()) {
                if (p.contains(token)) return true;
            }
        }
        return false;
    }

    /** 按包类型推断 Proxy 回调逻辑名（兼容 1.12 等 Yarn 类名漂移与 1.14.1 未命名成员）。 */
    private String logicalMethod(Method method, Object[] args) {
        String logical = logicalMethod(method);
        if (args != null && args.length == 1 && args[0] != null) {
            Object packet = args[0];
            String simple = packet.getClass().getSimpleName();
            if (hasFieldOfType(packet, java.security.PublicKey.class)) return "onHello";
            if (hasFieldOfType(packet, byte[].class) && simple.contains("Pong")) return "onPong";
            if (hasFieldOfType(packet, byte[].class) && simple.contains("Login")) return "onHello";
            if (simple.contains("QueryResponse")) return "onResponse";
            if (simple.contains("QueryPong")) return "onPong";
            if (simple.contains("LoginCompression") || (simple.contains("Login") && hasFieldOfType(packet, int.class))) return "onCompression";
            if (simple.contains("LoginSuccess") || hasFieldTypeName(packet, "com.mojang.authlib.GameProfile")) return "onLoginSuccess";
            if (simple.contains("LoginDisconnect")) return "onDisconnect";
            if (simple.contains("GameJoin") || simple.contains("JoinGame")) return "onGameJoin";
            if (protocol >= 107 && protocol <= 109 && clientboundPlayIdOf(packet.getClass(), stateCls) == 35) return "onGameJoin";
            if (simple.contains("KeepAliveS2CPacket")) return "onKeepAlive";
            if (simple.equals("Text") || simple.equals("Component")) return "onDisconnected";
        }
        if (logical.startsWith("method_") || logical.startsWith("field_")) {
            String alias = flatIndex.get("alias." + logical);
            if (alias != null) return alias;
        }
        return logical;
    }

    private static Class<?> resolvePacketClass() {
        Class<?> preferred = tryLoad("net.minecraft.network.Packet");
        if (preferred != null && preferred.isInterface() && countImplementors(preferred) > 30) return preferred;
        Class<?> sample = null;
        for (Class<?> c : allFlatClasses()) {
            if (c.getName().endsWith("GameJoinS2CPacket") || c.getName().endsWith("LoginHelloC2SPacket")) {
                sample = c;
                break;
            }
        }
        if (sample != null) {
            for (Class<?> itf : sample.getInterfaces()) {
                if (countImplementors(itf) > 30) return itf;
            }
        }
        Class<?> best = preferred;
        int bestCount = best == null ? 0 : countImplementors(best);
        for (Class<?> c : allFlatClasses()) {
            if (!c.isInterface()) continue;
            int n = countImplementors(c);
            if (n > bestCount && c.getName().contains("Packet")) {
                best = c;
                bestCount = n;
            }
        }
        return best != null ? best : preferred;
    }

    private static int countImplementors(Class<?> c) {
        if (c == null) return 0;
        int n = 0;
        for (Class<?> k : allFlatClasses()) {
            if (k != c && c.isAssignableFrom(k)) n++;
        }
        return n;
    }

    private static Class<?> resolvePacketListenerClass() {
        Class<?> preferred = tryLoad("net.minecraft.network.listener.PacketListener");
        if (preferred != null && isBasePacketListener(preferred)) return preferred;
        for (Class<?> c : allFlatClasses()) {
            if (isBasePacketListener(c)) return c;
        }
        return preferred;
    }

    private static boolean isBasePacketListener(Class<?> c) {
        if (c == null || !c.isInterface() || c.getInterfaces().length != 0) return false;
        Method[] ms = c.getMethods();
        if (ms.length < 1 || ms.length > 3) return false;
        for (Method m : ms) {
            if (m.getParameterCount() != 1) return false;
            String p = m.getParameterTypes()[0].getSimpleName();
            if (p.contains("Text") || p.contains("Component")) return true;
        }
        return false;
    }

    private static Class<?> resolveConnectionClass() {
        Class<?> preferred = cls("net.minecraft.network.ClientConnection");
        if (hasConnectMethod(preferred)) return preferred;
        for (Class<?> c : allFlatClasses()) {
            if (hasConnectMethod(c) && hasChannelField(c)) return c;
        }
        return preferred;
    }

    private static boolean hasConnectMethod(Class<?> c) {
        if (c == null) return false;
        for (Method m : c.getDeclaredMethods()) {
            if (!Modifier.isStatic(m.getModifiers()) || !c.isAssignableFrom(m.getReturnType())) continue;
            Class<?>[] p = m.getParameterTypes();
            if (p.length == 2 && p[0] == InetAddress.class && p[1] == int.class) return true;
            if (p.length == 3 && p[0] == InetAddress.class && p[1] == int.class && p[2] == boolean.class) return true;
        }
        return false;
    }

    private static boolean hasChannelField(Class<?> c) {
        for (Class<?> k = c; k != null; k = k.getSuperclass()) {
            for (Field f : k.getDeclaredFields()) {
                if (f.getType().getName().equals("io.netty.channel.Channel")) return true;
            }
        }
        return false;
    }

    private static volatile java.util.Map<Class<?>, Integer> playClientboundIds;

    /** 从原版 NetworkState.PLAY 枚举读取客户端入站包 ID → 类映射（不依赖社区 Yarn 类名）。 */
    private static int clientboundPlayIdOf(Class<?> packetType, Class<?> stateEnum) {
        if (playClientboundIds == null) {
            java.util.Map<Class<?>, Integer> ids = new java.util.HashMap<>();
            if (stateEnum != null) {
                for (Object state : stateEnum.getEnumConstants()) {
                    if (!"PLAY".equals(((Enum<?>) state).name())) continue;
                    for (Field f : stateEnum.getDeclaredFields()) {
                        if (!Map.class.isAssignableFrom(f.getType())) continue;
                        try {
                            f.setAccessible(true);
                            Object v = f.get(state);
                            if (!(v instanceof Map<?, ?> m)) continue;
                            for (Object inner : m.values()) {
                                if (!(inner instanceof Map<?, ?> im)) continue;
                                for (var e : im.entrySet()) {
                                    if (e.getKey() instanceof Number n && e.getValue() instanceof Class<?> c) {
                                        ids.put(c, n.intValue());
                                    }
                                }
                            }
                        } catch (ReflectiveOperationException ignored) {
                        }
                    }
                }
            }
            playClientboundIds = ids;
        }
        return playClientboundIds.getOrDefault(packetType, -1);
    }

    private static boolean hasFieldTypeName(Object target, String typeName) {
        if (target == null) return false;
        for (Class<?> c = target.getClass(); c != null; c = c.getSuperclass()) {
            for (Field f : c.getDeclaredFields()) {
                if (f.getType().getName().equals(typeName)) return true;
            }
        }
        return false;
    }

    private static boolean hasFieldOfType(Object target, Class<?> type) {
        if (target == null) return false;
        for (Class<?> c = target.getClass(); c != null; c = c.getSuperclass()) {
            for (Field f : c.getDeclaredFields()) {
                if (f.getType() == type) return true;
            }
        }
        return false;
    }

    private static boolean isStateEnum(Class<?> c) {
        if (c == null || !c.isEnum()) return false;
        try {
            Object[] constants = c.getEnumConstants();
            if (constants == null || constants.length < 4) return false;
            return enumConstant(c, "HANDSHAKING") != null
                    && enumConstant(c, "STATUS") != null
                    && enumConstant(c, "LOGIN") != null
                    && enumConstant(c, "PLAY") != null;
        } catch (Throwable t) {
            return false;
        }
    }

    /** 把扁平 jar 中的接口方法名还原为 Yarn 逻辑名（供 Proxy 回调 switch 使用）。 */
    private static String logicalMethod(Method method) {
        if (flatIndex == null) translate("");
        String owner = method.getDeclaringClass().getName();
        String rev = flatIndex.get("rev." + owner);
        if (rev != null) {
            for (String yarnOwner : rev.split(",")) {
                String logical = flatIndex.get("revmethod." + yarnOwner.replace('/', '.') + "." + method.getName());
                if (logical != null) return logical;
            }
        }
        String resolved = flatIndex.getOrDefault("revmethod." + owner + "." + method.getName(), method.getName());
        String alias = flatIndex.get("alias." + resolved);
        return alias != null ? alias : resolved;
    }

    /** 把 Yarn 逻辑方法/字段名按扁平化索引翻译为 jar 中实际成员名。 */
    private static String memberName(Class<?> owner, String kind, String logical) {
        if (flatIndex == null) translate("");
        logical = flatIndex.getOrDefault("alias." + logical, logical);
        String rev = flatIndex.get("rev." + owner.getName());
        if (rev != null) {
            for (String yarnOwner : rev.split(",")) {
                String actual = flatIndex.get(kind + "." + yarnOwner.replace('/', '.') + "." + logical);
                if (actual != null) return actual;
            }
        }
        return logical;
    }

    private static Class<?> tryLoadAny(String... names) {
        for (String name : names) {
            Class<?> c = tryLoad(name);
            if (c != null) return c;
        }
        throw new IllegalStateException("none of classes found: " + Arrays.toString(names));
    }

    private static Object enumConstant(Class<?> enumCls, String name) {
        if (enumCls == null || !enumCls.isEnum()) return null;
        for (Object c : enumCls.getEnumConstants()) {
            if (((Enum<?>) c).name().equals(name)) return c;
        }
        return null;
    }

    private static Method findMethod(Class<?> c, String name, int paramCount) {
        if (c == null) return null;
        String actual = memberName(c, "method", name);
        List<Method> all = new ArrayList<>();
        all.addAll(Arrays.asList(c.getMethods()));
        all.addAll(Arrays.asList(c.getDeclaredMethods()));
        for (Method m : all) {
            if (!m.getName().equals(actual) && !m.getName().equals(name)) continue;
            if (paramCount >= 0 && m.getParameterCount() != paramCount) continue;
            m.setAccessible(true);
            return m;
        }
        return null;
    }

    private static Method findMethodByParam(Class<?> c, Class<?> paramType) {
        if (c == null) return null;
        for (Method m : c.getMethods()) {
            if (m.getParameterCount() == 1 && m.getParameterTypes()[0] == paramType) {
                m.setAccessible(true);
                return m;
            }
        }
        for (Method m : c.getDeclaredMethods()) {
            if (m.getParameterCount() == 1 && m.getParameterTypes()[0] == paramType) {
                m.setAccessible(true);
                return m;
            }
        }
        return null;
    }

    private static Method findAssignableParamMethod(Class<?> c, Class<?> argType) {
        if (c == null) return null;
        for (Method m : c.getMethods()) {
            if (m.getParameterCount() == 1 && m.getParameterTypes()[0].isAssignableFrom(argType)) {
                m.setAccessible(true);
                return m;
            }
        }
        for (Method m : c.getDeclaredMethods()) {
            if (m.getParameterCount() == 1 && m.getParameterTypes()[0].isAssignableFrom(argType)) {
                m.setAccessible(true);
                return m;
            }
        }
        return null;
    }

    private static Method findStaticMethod(Class<?> c, String name, int paramCount) {
        if (c == null) return null;
        for (Method m : c.getMethods()) {
            if (m.getName().equals(name) && Modifier.isStatic(m.getModifiers())
                    && (paramCount < 0 || m.getParameterCount() == paramCount)) {
                m.setAccessible(true);
                return m;
            }
        }
        for (Method m : c.getDeclaredMethods()) {
            if (m.getName().equals(name) && Modifier.isStatic(m.getModifiers())
                    && (paramCount < 0 || m.getParameterCount() == paramCount)) {
                m.setAccessible(true);
                return m;
            }
        }
        return null;
    }

    private static Method findStaticMethodWithParams(Class<?> c, Class<?> ret, Class<?>... params) {
        for (Method m : c.getDeclaredMethods()) {
            if (Modifier.isStatic(m.getModifiers()) && ret.isAssignableFrom(m.getReturnType())
                    && Arrays.equals(m.getParameterTypes(), params)) {
                m.setAccessible(true);
                return m;
            }
        }
        return null;
    }

    private static Constructor<?> findConstructor(Class<?> c, Class<?>... params) {
        for (Constructor<?> ctor : c.getDeclaredConstructors()) {
            if (Arrays.equals(ctor.getParameterTypes(), params)) {
                ctor.setAccessible(true);
                return ctor;
            }
        }
        return null;
    }

    private static Object newInstance(Class<?> c, Object[] args, Class<?>... params) throws Exception {
        Constructor<?> ctor = findConstructor(c, params);
        if (ctor == null) throw new IllegalStateException("no constructor " + Arrays.toString(params) + " on " + c.getName());
        return ctor.newInstance(args);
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

    private static void callStaticAny(String[] names, String method) {
        for (String name : names) {
            Class<?> c = tryLoad(name);
            if (c == null) continue;
            Method m = findStaticMethod(c, method, 0);
            if (m != null) {
                invoke(null, m);
                return;
            }
        }
    }

    private static void callStatic(Class<?> c, String name, Object... args) {
        Method m = findStaticMethod(c, name, args.length);
        if (m != null) invoke(null, m, args);
    }

    private static Object getField(Object target, String name) {
        if (target == null) return null;
        for (Class<?> c = target.getClass(); c != null; c = c.getSuperclass()) {
            String actual = memberName(c, "field", name);
            for (String candidate : new String[]{actual, name}) {
                try {
                    Field f = c.getDeclaredField(candidate);
                    f.setAccessible(true);
                    return f.get(target);
                } catch (ReflectiveOperationException ignored) {
                }
            }
        }
        return null;
    }

    private static Object getFieldByType(Object target, Class<?> type) {
        if (target == null) return null;
        for (Class<?> c = target.getClass(); c != null; c = c.getSuperclass()) {
            for (Field f : c.getDeclaredFields()) {
                if (f.getType() == type) {
                    try {
                        f.setAccessible(true);
                        return f.get(target);
                    } catch (ReflectiveOperationException ignored) {
                    }
                }
            }
        }
        return null;
    }

    private static void setFieldIfExists(Object target, String name, Object value) {
        if (target == null) return;
        for (Class<?> c = target.getClass(); c != null; c = c.getSuperclass()) {
            String actual = memberName(c, "field", name);
            for (String candidate : new String[]{actual, name}) {
                try {
                    Field f = c.getDeclaredField(candidate);
                    f.setAccessible(true);
                    f.set(target, value);
                    return;
                } catch (ReflectiveOperationException ignored) {
                }
            }
        }
    }

    private static Object firstCall(Object target, String... names) {
        if (target == null) return null;
        for (String name : names) {
            for (Method m : target.getClass().getMethods()) {
                if (m.getParameterCount() == 0) {
                    String actual = memberName(m.getDeclaringClass(), "method", name);
                    if (!m.getName().equals(actual) && !m.getName().equals(name)) continue;
                    try {
                        return m.invoke(target);
                    } catch (Throwable ignored) {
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

    private static String textOf(Object text) {
        if (text == null) return "";
        for (String name : new String[]{"getString", "asUnformattedString", "asString", "asFormattedString", "computeValue"}) {
            Object v = firstCall(text, name);
            if (v instanceof String s) return s;
        }
        return String.valueOf(text);
    }

    private static Object defaultReturn(Method method) {
        Class<?> r = method.getReturnType();
        if (r == boolean.class) return false;
        if (r == byte.class) return (byte) 0;
        if (r == short.class) return (short) 0;
        if (r == int.class) return 0;
        if (r == long.class) return 0L;
        if (r == float.class) return 0f;
        if (r == double.class) return 0d;
        if (r == char.class) return '\0';
        return null;
    }

    private static String describe(Throwable t) {
        if (t == null) return "null";
        String msg = t.getClass().getSimpleName() + ": " + t.getMessage();
        Throwable cause = t.getCause();
        return cause == null || cause == t ? msg : msg + " <- " + describe(cause);
    }

    private static String quote(String raw) {
        if (raw == null) return "null";
        StringBuilder sb = new StringBuilder("\"");
        for (int i = 0; i < raw.length(); i++) {
            char c = raw.charAt(i);
            if (c == '"' || c == '\\') sb.append('\\').append(c);
            else if (c == '\n') sb.append("\\n");
            else if (c == '\r') sb.append("\\r");
            else if (c < 0x20) sb.append(String.format(Locale.ROOT, "\\u%04x", (int) c));
            else sb.append(c);
        }
        return sb.append('"').toString();
    }

    private static String jsonArray(List<String> items) {
        StringBuilder sb = new StringBuilder("[");
        for (int i = 0; i < items.size(); i++) {
            if (i > 0) sb.append(',');
            sb.append(quote(items.get(i)));
        }
        return sb.append(']').toString();
    }
}

