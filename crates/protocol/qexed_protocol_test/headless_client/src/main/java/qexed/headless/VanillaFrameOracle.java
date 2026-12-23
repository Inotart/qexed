package qexed.headless;

import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;

import java.io.IOException;
import java.io.InputStream;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;

/**
 * 全版本通用无头原版客户端包解码器。
 *
 * <p>不依赖任何编译期 Minecraft 类名：用 ASM 扫描指定版本的官方客户端 jar，
 * 定位该版本真实的协议枚举与包解码入口（Packet.read / ConnectionProtocol.createPacket /
 * StreamCodec.decode），再用原版解码器逐帧校验真实客户端/服务端会话中捕获的线格式帧。
 * 每帧都是对应版本原版客户端代码的真实执行，无窗口、无渲染器。
 *
 * <p>配置与帧文件均为简单文本格式（避免与老版本自带 Gson 冲突）：
 * <pre>
 * version=1.7.2
 * runtimeDir=...
 * driverDir=...
 * frames=/path/to/frames.tsv
 * </pre>
 * 帧文件每行：{@code stage\tdirection\tid\thexPayload}。
 */
public final class VanillaFrameOracle {
    private static final String REPORT_PREFIX = "QEXED_HEADLESS_REPORT:";

    private static final class Reg {
        String name;
        String superName;
        List<String> interfaces = new ArrayList<>();
        int access;
        List<String> methods = new ArrayList<>();
        List<String> descMethods = new ArrayList<>();
        List<String> descFields = new ArrayList<>();
        Set<String> stringConstants = new HashSet<>();
        int enumConstantCount;
    }

    private static List<Reg> scan(Path jar) throws IOException {
        List<Reg> out = new ArrayList<>();
        try (JarFile jf = new JarFile(jar.toFile())) {
            Enumeration<JarEntry> en = jf.entries();
            while (en.hasMoreElements()) {
                JarEntry e = en.nextElement();
                if (!e.getName().endsWith(".class")) continue;
                try (InputStream in = jf.getInputStream(e)) {
                    Reg r = new Reg();
                    byte[] classBytes = in.readAllBytes();
                    // ASM 9.9 predates Java 25's class-file major 69. We only inspect
                    // structure and skip all code/frames, so lower the in-memory major
                    // for ASM parsing without modifying the official client jar.
                    if (classBytes.length >= 8) {
                        int major = ((classBytes[6] & 0xff) << 8) | (classBytes[7] & 0xff);
                        if (major > 68) {
                            classBytes[6] = 0;
                            classBytes[7] = 68;
                        }
                    }
                    new org.objectweb.asm.ClassReader(classBytes).accept(
                            new org.objectweb.asm.ClassVisitor(org.objectweb.asm.Opcodes.ASM9) {
                                @Override
                                public void visit(int v, int a, String n, String sig, String sup, String[] ifs) {
                                    r.access = a;
                                    r.name = n.replace('/', '.');
                                    r.superName = sup == null ? null : sup.replace('/', '.');
                                    if (ifs != null) {
                                        for (String i : ifs) r.interfaces.add(i.replace('/', '.'));
                                    }
                                }

                                @Override
                                public org.objectweb.asm.FieldVisitor visitField(int a, String n, String d,
                                                                                String sig, Object val) {
                                    r.descFields.add(d);
                                    if ((a & org.objectweb.asm.Opcodes.ACC_ENUM) != 0
                                            && (a & org.objectweb.asm.Opcodes.ACC_STATIC) != 0) {
                                        r.enumConstantCount++;
                                    }
                                    return null;
                                }

                                @Override
                                public org.objectweb.asm.MethodVisitor visitMethod(int a, String n, String d,
                                                                                  String sig, String[] ex) {
                                    r.methods.add(n);
                                    r.descMethods.add(n + d);
                                    return new org.objectweb.asm.MethodVisitor(org.objectweb.asm.Opcodes.ASM9) {
                                        @Override
                                        public void visitLdcInsn(Object value) {
                                            if (value instanceof String s) r.stringConstants.add(s);
                                        }
                                    };
                                }
                            }, org.objectweb.asm.ClassReader.SKIP_DEBUG
                                    | org.objectweb.asm.ClassReader.SKIP_FRAMES);
                    out.add(r);
                }
            }
        }
        return out;
    }

    private static byte[] hex(String s) {
        int n = s.length() / 2;
        byte[] b = new byte[n];
        for (int i = 0; i < n; i++) {
            b[i] = (byte) Integer.parseInt(s.substring(i * 2, i * 2 + 2), 16);
        }
        return b;
    }

    private static void writeVarInt(ByteBuf out, int value) {
        int v = value;
        while (true) {
            if ((v & ~0x7F) == 0) {
                out.writeByte(v);
                return;
            }
            out.writeByte((v & 0x7F) | 0x80);
            v >>>= 7;
        }
    }

    private static String protoIndex(String stage) {
        return switch (stage) {
            case "handshake" -> "HANDSHAKING";
            case "status" -> "STATUS";
            case "login" -> "LOGIN";
            case "configuration" -> "CONFIGURATION";
            case "play" -> "PLAY";
            default -> null;
        };
    }

    private static Method findMethod(Class<?> c, String name, int params) {
        for (Method m : c.getMethods()) {
            if (m.getName().equals(name) && m.getParameterCount() == params) return m;
        }
        for (Method m : c.getDeclaredMethods()) {
            if (m.getName().equals(name) && m.getParameterCount() == params) return m;
        }
        return null;
    }

    private static String jsonString(String s) {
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
            b.append(jsonString(xs.get(i)));
        }
        return b.append(']').toString();
    }

    private static Map<String, String> readConfig(Path p) throws IOException {
        Map<String, String> m = new HashMap<>();
        for (String line : Files.readAllLines(p, StandardCharsets.UTF_8)) {
            int i = line.indexOf('=');
            if (i > 0) m.put(line.substring(0, i).trim(), line.substring(i + 1).trim());
        }
        return m;
    }

    private static String detectGeneration(List<Reg> regs) {
        boolean protocolInfo = regs.stream().anyMatch(r ->
                (r.access & org.objectweb.asm.Opcodes.ACC_INTERFACE) != 0
                        && r.methods.contains("codec") && r.methods.contains("flow"));
        if (protocolInfo) return "STREAM_CODEC";
        return "ENUM_REGISTRY";
    }

    private interface Decoder {
        String decode(String stage, String direction, int id, byte[] payload) throws Exception;
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            System.err.println("usage: VanillaFrameOracle <config.txt>");
            System.exit(2);
            return;
        }
        Map<String, String> cfg = readConfig(Path.of(args[0]));
        String version = cfg.get("version");
        Path runtimeDir = Path.of(cfg.get("runtimeDir"));
        Path driverDir = Path.of(cfg.get("driverDir"));
        Path framesFile = Path.of(cfg.get("frames"));

        List<Path> jars = new ArrayList<>();
        Path primary = null;
        try (var stream = Files.list(runtimeDir)) {
            for (Path p : stream.filter(p -> p.toString().endsWith(".jar")).sorted().toList()) {
                String n = p.getFileName().toString();
                // Prefer VanillaGradle's joined (officially mapped) jar when present;
                // fetchVanilla versions only have the official obfuscated client jar.
                if (n.equals("joined-" + version + ".jar")) {
                    primary = p;
                } else if (primary == null && n.equals("client-" + version + ".jar")) {
                    primary = p;
                } else {
                    jars.add(p);
                }
            }
        }
        if (primary == null) {
            throw new IllegalStateException("primary vanilla jar not found for " + version + " in " + runtimeDir);
        }
        jars.add(0, primary);
        try (var stream = Files.list(driverDir)) {
            for (Path p : stream.filter(p -> p.toString().endsWith(".jar")).sorted().toList()) jars.add(p);
        }

        List<Reg> regs = scan(primary);
        URL[] urls = new URL[jars.size()];
        for (int i = 0; i < jars.size(); i++) urls[i] = jars.get(i).toUri().toURL();
        ClassLoader loader = new URLClassLoader(urls, VanillaFrameOracle.class.getClassLoader());

        String generation = detectGeneration(regs);
        Decoder decoder = createDecoder(generation, regs, loader);

        int decoded = 0;
        int failed = 0;
        List<String> errors = new ArrayList<>();
        List<String> samples = new ArrayList<>();
        for (String line : Files.readAllLines(framesFile, StandardCharsets.UTF_8)) {
            if (line.isBlank()) continue;
            String[] parts = line.split("\t");
            String stage = parts[0];
            String direction = parts[1];
            int id = Integer.parseInt(parts[2]);
            byte[] payload = hex(parts.length > 3 ? parts[3] : "");
            try {
                String cls = decoder.decode(stage, direction, id, payload);
                decoded++;
                if (samples.size() < 12) samples.add(stage + "/" + direction + "/" + id + "=" + cls);
            } catch (Throwable t) {
                failed++;
                Throwable root = t;
                while (root.getCause() != null) root = root.getCause();
                String msg = stage + "/" + direction + "/" + id + ": "
                        + root.getClass().getSimpleName() + ": " + root.getMessage();
                if (errors.size() < 40) errors.add(msg);
            }
        }
        StringBuilder report = new StringBuilder();
        report.append("{\"ok\":").append(failed == 0 && decoded > 0)
                .append(",\"version\":").append(jsonString(version))
                .append(",\"generation\":").append(jsonString(generation))
                .append(",\"decoded\":").append(decoded)
                .append(",\"failed\":").append(failed)
                .append(",\"totalFrames\":").append(decoded + failed)
                .append(",\"samples\":").append(jsonArray(samples))
                .append(",\"errors\":").append(jsonArray(errors))
                .append('}');
        System.out.println(REPORT_PREFIX + report);
    }

    /** 定位版本自带的 ByteBuf 包装类（PacketBuffer / FriendlyByteBuf）。 */
    private static Class<?> findBufClass(List<Reg> regs, ClassLoader loader) throws Exception {
        for (Reg r : regs) {
            if (r.superName == null) continue;
            if (!(r.superName.equals("io.netty.buffer.ByteBuf")
                    || r.superName.contains("ByteBuf") || r.superName.contains("PacketBuffer"))) continue;
            if (!r.descMethods.contains("<init>(Lio/netty/buffer/ByteBuf;)V")) continue;
            try {
                Class<?> c = Class.forName(r.name, true, loader);
                if (c.getConstructor(ByteBuf.class) != null) return c;
            } catch (Throwable ignored) {
            }
        }
        throw new IllegalStateException("ByteBuf wrapper not found");
    }

    private static Decoder createDecoder(String generation, List<Reg> regs, ClassLoader loader) throws Exception {
        Class<?> buf = findBufClass(regs, loader);
        tryBootstrap(loader);
        if ("STREAM_CODEC".equals(generation)) return new StreamCodecDecoder(regs, loader, buf);
        return new EnumRegistryDecoder(regs, loader, buf);
    }

    /** 新版本协议枚举的初始化会引用全局 codec/registry；按原版客户端顺序先完成 bootstrap。 */
    private static void tryBootstrap(ClassLoader loader) {
        try {
            Class<?> shared = Class.forName("net.minecraft.SharedConstants", true, loader);
            for (Method method : shared.getDeclaredMethods()) {
                if (method.getParameterCount() == 0
                        && (method.getName().equals("tryDetectVersion")
                        || method.getName().equals("detectVersion"))) {
                    method.setAccessible(true);
                    method.invoke(null);
                    break;
                }
            }
        } catch (Throwable ignored) {
            // Obfuscated and legacy clients do not have SharedConstants.
        }
        for (String name : List.of("net.minecraft.server.Bootstrap", "net.minecraft.Bootstrap")) {
            try {
                Class<?> bootstrap = Class.forName(name, true, loader);
                for (Method method : bootstrap.getDeclaredMethods()) {
                    if (method.getParameterCount() == 0
                            && (method.getName().equals("bootStrap") || method.getName().equals("bootstrap"))) {
                        method.setAccessible(true);
                        method.invoke(null);
                        return;
                    }
                }
            } catch (Throwable ignored) {
                // Old obfuscated clients may not expose a named bootstrap entry point.
            }
        }
    }

    /** ProtocolInfo 协议：通过原版 *Protocols 类所暴露的 direction-specific codec 解码。 */
    private static final class StreamCodecDecoder implements Decoder {
        private final Map<String, Object> codecs = new HashMap<>();
        private final Class<?> buf;

        StreamCodecDecoder(List<Reg> regs, ClassLoader loader, Class<?> buf) throws Exception {
            this.buf = buf;
            int protocolClasses = 0;
            for (Reg r : regs) {
                if (!r.name.endsWith("Protocols")) continue;
                String stem = r.name.substring(r.name.lastIndexOf('.') + 1,
                        r.name.length() - "Protocols".length());
                String key = stem.toUpperCase(Locale.ROOT);
                if (!List.of("HANDSHAKE", "STATUS", "LOGIN", "CONFIGURATION", "GAME").contains(key)) continue;
                protocolClasses++;
                try {
                    Class<?> c = Class.forName(r.name, true, loader);
                    for (Field f : c.getDeclaredFields()) {
                        if (!Modifier.isStatic(f.getModifiers())) continue;
                        String dir = f.getName().contains("CLIENTBOUND") ? "clientbound"
                                : f.getName().contains("SERVERBOUND") ? "serverbound" : null;
                        if (dir == null) continue;
                        // A protocol can expose only one direction (notably handshake),
                        // so resolve each field independently instead of abandoning the
                        // entire protocol class when the other direction is absent.
                        try {
                            Object info = f.get(null);
                            if (info == null) continue;
                            Method codecMethod = findMethod(info.getClass(), "codec", 0);
                            if (codecMethod == null) {
                                for (Class<?> iface : info.getClass().getInterfaces()) {
                                    codecMethod = findMethod(iface, "codec", 0);
                                    if (codecMethod != null) break;
                                }
                            }
                            if (codecMethod == null) continue;
                            codecMethod.setAccessible(true);
                            Object codec = codecMethod.invoke(info);
                            String stage = key.equals("GAME") ? "play" : key.toLowerCase(Locale.ROOT);
                            codecs.put(stage + "/" + dir, codec);
                        } catch (Throwable fieldFailure) {
                            System.err.println("[oracle] couldn't resolve " + r.name + "." + f.getName()
                                    + ": " + fieldFailure);
                        }
                    }
                } catch (Throwable t) {
                    System.err.println("[oracle] couldn't load vanilla protocol codec " + r.name + ": " + t);
                }
            }
            System.err.println("[oracle] codec discovery classes=" + protocolClasses + " codecs=" + codecs.keySet());
        }

        @Override
        public String decode(String stage, String direction, int id, byte[] payload) throws Exception {
            String key = stage + "/" + direction;
            Object codec = codecs.get(key);
            if (codec == null) throw new IllegalStateException("no vanilla codec for " + key);
            Method decode = findMethod(codec.getClass(), "decode", 1);
            if (decode == null) throw new IllegalStateException("no decode method on " + codec.getClass());
            decode.setAccessible(true);
            ByteBuf raw = Unpooled.buffer(payload.length + 8);
            writeVarInt(raw, id);
            raw.writeBytes(payload);
            Object in = buf.getConstructor(ByteBuf.class).newInstance(raw);
            Object packet = decode.invoke(codec, in);
            return packet == null ? "null" : packet.getClass().getName();
        }
    }

    /**
     * 1.7.2–1.25.x 通用原版协议枚举解码器。
     *
     * <p>通过 ASM 找到带 HANDSHAKING/STATUS/LOGIN/PLAY 常量的协议枚举（即使类被混淆，
     * 枚举常量的 {@code Enum.name()} 仍保留原名）。某些旧版方向枚举自身的常量名也被
     * 混淆，因此反射调用工厂时尝试版本枚举的各方向值，并以原版 packet reader 消费完整
     * payload 作为成功条件。再按优先级尝试：
     * <ol>
     *   <li>{@code createPacket(direction, id[, buf])}（Mojmap 映射的 1.14.4–1.21.x）</li>
     *   <li>协议枚举上的 {@code a(direction, id[, buf])} 工厂（混淆的 1.8–1.21.x）</li>
     *   <li>返回 {@code Map<Integer, Class>} 的方法或字段（1.7.2 BiMap 等）</li>
     * </ol>
     * 所有读路径都要求把载荷完整消费（{@code readerIndex == payload.length}），
     * 避免把写方法或错误的包类误判为成功。
     */
    private static final class EnumRegistryDecoder implements Decoder {
        private final Class<?> bufClass;
        private final Constructor<?> bufCtor;
        private final Class<?> protocolEnum;
        private final List<Method> factories2;
        private final List<Method> factories3;
        private final List<Method> mapAccessors;
        private final List<Field> mapFields;

        EnumRegistryDecoder(List<Reg> regs, ClassLoader loader, Class<?> buf) throws Exception {
            this.bufClass = buf;
            this.bufCtor = buf.getConstructor(ByteBuf.class);

            Class<?> foundProtocol = null;
            for (Reg r : regs) {
                if ((r.access & org.objectweb.asm.Opcodes.ACC_ENUM) == 0) continue;
                if (r.enumConstantCount < 4 || r.enumConstantCount > 5) continue;
                if (!r.stringConstants.contains("HANDSHAKING")
                        || !r.stringConstants.contains("STATUS")
                        || !r.stringConstants.contains("LOGIN")) continue;
                if (r.descFields.stream().noneMatch(d -> d.contains("Map"))
                        && r.descMethods.stream().noneMatch(m -> m.contains("Map"))) continue;
                Class<?> c = tryLoad(r.name, loader);
                if (c == null || c.getEnumConstants() == null) continue;
                Set<String> names = new HashSet<>();
                for (Object constant : c.getEnumConstants()) names.add(((Enum<?>) constant).name());
                if (names.contains("HANDSHAKING") && names.contains("STATUS") && names.contains("LOGIN")) {
                    foundProtocol = c;
                    break;
                }
            }
            if (foundProtocol == null) throw new IllegalStateException("vanilla protocol enum not found");
            this.protocolEnum = foundProtocol;

            List<Method> f2 = new ArrayList<>();
            List<Method> f3 = new ArrayList<>();
            List<Method> mapM = new ArrayList<>();
            for (Method m : foundProtocol.getDeclaredMethods()) {
                Class<?>[] pt = m.getParameterTypes();
                if (pt.length == 2 && isDirectionSelector(pt[0]) && pt[1] == int.class
                        && m.getReturnType() != int.class && m.getReturnType() != Integer.class) {
                    f2.add(m);
                } else if (pt.length == 3 && isDirectionSelector(pt[0]) && pt[1] == int.class
                        && pt[2].isAssignableFrom(buf)) {
                    f3.add(m);
                } else if (Map.class.isAssignableFrom(m.getReturnType())
                        && (pt.length == 0 || pt.length == 1 && isDirectionSelector(pt[0]))) {
                    mapM.add(m);
                }
            }
            f2.forEach(m -> m.setAccessible(true));
            f3.forEach(m -> m.setAccessible(true));
            mapM.forEach(m -> m.setAccessible(true));
            this.factories2 = f2;
            this.factories3 = f3;
            this.mapAccessors = mapM;

            List<Field> mf = new ArrayList<>();
            for (Field f : foundProtocol.getDeclaredFields()) {
                if (Map.class.isAssignableFrom(f.getType())) {
                    f.setAccessible(true);
                    mf.add(f);
                }
            }
            this.mapFields = mf;
        }

        @Override
        public String decode(String stage, String direction, int id, byte[] payload) throws Exception {
            String proto = protoIndex(stage);
            Object protoConst = null;
            for (Object c : protocolEnum.getEnumConstants()) {
                if (((Enum<?>) c).name().equals(proto)) protoConst = c;
            }
            if (protoConst == null) throw new IllegalStateException("no protocol " + proto);
            List<Object> candidates = new ArrayList<>();

            for (Method factory : factories2) {
                for (Object flow : selectorValues(factory.getParameterTypes()[0])) {
                    try {
                        Object packet = factory.invoke(protoConst, flow, id);
                        if (packet != null) candidates.add(packet);
                    } catch (Throwable ignored) {
                        // 方向枚举可能没有具名常量；每个实际枚举值都由原版工厂尝试。
                    }
                }
            }
            for (Method factory : factories3) {
                for (Object flow : selectorValues(factory.getParameterTypes()[0])) {
                    try {
                        // 新版 createPacket 在工厂中直接读取 PacketByteBuf。
                        ByteBuf raw = Unpooled.buffer(payload.length + 8);
                        raw.writeBytes(payload);
                        Object in = bufCtor.newInstance(raw);
                        Object packet = factory.invoke(protoConst, flow, id, in);
                        if (packet != null && raw.readerIndex() == payload.length) {
                            return packet.getClass().getName();
                        }
                        if (packet != null) candidates.add(packet);
                    } catch (Throwable ignored) {
                        // 其他方向值/工厂签名不适用当前包时继续检查其余原版分支。
                    }
                }
            }
            for (Method accessor : mapAccessors) {
                Class<?>[] pt = accessor.getParameterTypes();
                List<Object> args = pt.length == 0 ? List.of() : selectorValues(pt[0]);
                for (Object arg : args) {
                    try {
                        Object map = pt.length == 0 ? accessor.invoke(protoConst) : accessor.invoke(protoConst, arg);
                        collectPacketClasses(map, id, candidates, Collections.newSetFromMap(new IdentityHashMap<>()));
                    } catch (Throwable ignored) {
                        // Continue across direction selectors: old protocols use a boolean,
                        // while later protocols use an enum or a nested direction map.
                    }
                }
            }
            for (Field mapField : mapFields) {
                try {
                    Object value = mapField.get(Modifier.isStatic(mapField.getModifiers()) ? null : protoConst);
                    collectPacketClasses(value, id, candidates, Collections.newSetFromMap(new IdentityHashMap<>()));
                } catch (Throwable ignored) {
                    // Some static maps are unrelated metadata; inspect remaining maps.
                }
            }
            if (candidates.isEmpty()) throw new IllegalStateException("no packet class for id " + id);

            Throwable last = null;
            for (Object packet : candidates) {
                List<Method> reads = new ArrayList<>();
                for (Method cand : packet.getClass().getMethods()) {
                    if (cand.getParameterCount() == 1
                            && cand.getParameterTypes()[0].isAssignableFrom(bufClass)
                            && cand.getReturnType() == void.class) {
                        reads.add(cand);
                    }
                }
                for (Method read : reads) {
                    read.setAccessible(true);
                    ByteBuf raw = Unpooled.buffer(payload.length + 8);
                    raw.writeBytes(payload);
                    Object in = bufCtor.newInstance(raw);
                    try {
                        read.invoke(packet, in);
                        if (raw.readerIndex() == payload.length) return packet.getClass().getName();
                    } catch (Throwable t) {
                        last = t;
                    }
                }
            }
            throw new IllegalStateException("vanilla read failed for " + proto + "/" + direction + "/" + id, last);
        }

        private static boolean isDirectionSelector(Class<?> type) {
            return type == boolean.class || type.isEnum();
        }

        private static List<Object> selectorValues(Class<?> type) {
            if (type == boolean.class) return List.of(Boolean.TRUE, Boolean.FALSE);
            if (type.isEnum()) return Arrays.asList(type.getEnumConstants());
            return List.of();
        }

        private static void collectPacketClasses(Object value, int id, List<Object> packets,
                                                 Set<Object> seen) throws Exception {
            if (!(value instanceof Map<?, ?> map) || !seen.add(value)) return;
            Object direct = map.get(id);
            if (direct instanceof Class<?> cls) packets.add(instantiate(cls));
            for (Object nested : map.values()) {
                if (nested instanceof Map<?, ?>) collectPacketClasses(nested, id, packets, seen);
            }
        }

        private static Object instantiate(Class<?> cls) throws Exception {
            return cls.getDeclaredConstructor().newInstance();
        }
    }

    private static Class<?> tryLoad(String name, ClassLoader loader) {
        try {
            return Class.forName(name, false, loader);
        } catch (Throwable ignored) {
            return null;
        }
    }
}
