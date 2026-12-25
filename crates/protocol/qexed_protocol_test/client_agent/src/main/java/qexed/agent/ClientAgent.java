package qexed.agent;

import org.objectweb.asm.ClassReader;
import org.objectweb.asm.ClassVisitor;
import org.objectweb.asm.ClassWriter;
import org.objectweb.asm.Label;
import org.objectweb.asm.MethodVisitor;
import org.objectweb.asm.Opcodes;
import org.objectweb.asm.Type;

import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.security.ProtectionDomain;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.atomic.AtomicLong;

/**
 * 真实原版 `net.minecraft.client.main.Main` 进程的注入代理：
 * - 拦截 GUI（setScreen / Screen.render / GameRenderer.render 置空）
 * - 监听全部 Client*PacketListener.handle* 事件与 Connection.send 出站包
 * - 捕获未处理异常、CrashReport 与包处理异常，落盘为 JSONL
 *
 * 启动参数示例：
 * -javaagent:client_agent.jar=events=C:\path\events.jsonl,noGui=true
 * 或等价系统属性 -Dqexed.agent.events=... -Dqexed.agent.no-gui=true
 */
public final class ClientAgent {
    private static final AtomicLong SEQ = new AtomicLong();
    private static volatile Path eventsPath;
    private static volatile boolean noGui = true;
    private static volatile String guiMode = "window";
    private static volatile boolean captureErrors = true;
    private static volatile int autoWalkSteps = 0;
    private static volatile long autoWalkTimeoutMs = 30_000L;
    private static final AtomicLong CHUNK_ENTERS = new AtomicLong();
    private static final java.util.concurrent.atomic.AtomicBoolean WALK_STARTED =
            new java.util.concurrent.atomic.AtomicBoolean();

    private static final Set<String> LISTENERS = Set.of(
            "net/minecraft/network/protocol/status/ClientStatusPacketListener",
            "net/minecraft/network/protocol/login/ClientLoginPacketListener",
            "net/minecraft/network/protocol/configuration/ClientConfigurationPacketListener",
            "net/minecraft/network/protocol/game/ClientGamePacketListener",
            "net/minecraft/network/protocol/common/ClientCommonPacketListener",
            "net/minecraft/client/multiplayer/ClientPacketListener",
            "net/minecraft/client/multiplayer/ClientCommonPacketListenerImpl",
            "net/minecraft/client/multiplayer/ClientConfigurationPacketListenerImpl",
            "net/minecraft/client/multiplayer/ClientHandshakePacketListenerImpl"
    );

    private ClientAgent() { }

    public static void premain(String args, Instrumentation inst) {
        configure(args);
        emit("agent_start", "java=" + System.getProperty("java.version")
                + " noGui=" + noGui + " captureErrors=" + captureErrors);
        if (captureErrors) {
            Thread.setDefaultUncaughtExceptionHandler((thread, throwable) -> {
                emit("uncaught_exception", "thread=" + thread.getName() + " " + describe(throwable));
            });
            Runtime.getRuntime().addShutdownHook(new Thread(() -> emit("agent_shutdown", "ok"), "qexed-agent-shutdown"));
        }
        inst.addTransformer(new VanillaTransformer(), true);
    }

    private static void configure(String args) {
        String events = System.getProperty("qexed.agent.events");
        String gui = System.getProperty("qexed.agent.no-gui");
        String mode = System.getProperty("qexed.agent.gui-mode");
        String errors = System.getProperty("qexed.agent.capture-errors");
        String walk = System.getProperty("qexed.agent.auto-walk");
        String walkTimeout = System.getProperty("qexed.agent.walk-timeout");
        if (args != null && !args.isBlank()) {
            for (String pair : args.split(",")) {
                String[] kv = pair.split("=", 2);
                if (kv.length != 2) continue;
                String key = kv[0].trim().toLowerCase(Locale.ROOT);
                String value = kv[1].trim();
                if (key.equals("events")) events = value;
                else if (key.equals("nogui")) gui = value;
                else if (key.equals("guimode")) mode = value;
                else if (key.equals("captureerrors")) errors = value;
                else if (key.equals("autowalk")) walk = value;
                else if (key.equals("walktimeout")) walkTimeout = value;
            }
        }
        noGui = gui == null || !"false".equalsIgnoreCase(gui);
        guiMode = mode == null ? "window" : mode.toLowerCase(Locale.ROOT);
        captureErrors = errors == null || !"false".equalsIgnoreCase(errors);
        try {
            autoWalkSteps = walk == null ? 0 : Math.max(0, Integer.parseInt(walk.trim()));
        } catch (NumberFormatException ignored) {
            autoWalkSteps = 0;
        }
        try {
            autoWalkTimeoutMs = walkTimeout == null ? 30_000L : Math.max(1_000L, Long.parseLong(walkTimeout.trim()));
        } catch (NumberFormatException ignored) {
            autoWalkTimeoutMs = 30_000L;
        }
        if (events != null && !events.isBlank()) {
            eventsPath = Path.of(events);
            try {
                if (eventsPath.getParent() != null) Files.createDirectories(eventsPath.getParent());
                Files.writeString(eventsPath, "", StandardCharsets.UTF_8,
                        StandardOpenOption.CREATE, StandardOpenOption.TRUNCATE_EXISTING);
            } catch (Exception ignored) {
                eventsPath = null;
            }
        }
    }

    /** 由被注入的字节码调用，避免 ClassFileTransformer 持有 Agent 类引用。 */
    public static void onPacketEnter(String listener, String method, Object packet) {
        if ("handleLevelChunkWithLight".equals(method)) CHUNK_ENTERS.incrementAndGet();
        emit("packet_enter", "listener=" + simple(listener) + " method=" + method + " packet=" + packetDetail(packet));
    }

    /** 记录 ClientPacketListener.setClientLoaded(boolean)，即「加载地形中」是否解除。 */
    public static void onClientLoaded(boolean loaded) {
        emit("client_loaded", "loaded=" + loaded);
    }

    public static void onPacketError(String listener, String method, Object packet, Throwable error) {
        emit("packet_error", "listener=" + simple(listener) + " method=" + method
                + " packet=" + (packet == null ? "null" : safeClass(packet)) + " " + describe(error));
    }

    public static void onOutbound(Object packet) {
        String name = packet == null ? "null" : safeClass(packet);
        emit("packet_out", "packet=" + name);
        if (autoWalkSteps > 0 && name.endsWith(".ServerboundPlayerLoadedPacket")
                && WALK_STARTED.compareAndSet(false, true)) {
            startAutoWalk();
        }
    }

    /**
     * 进服后自动沿 +X 跨区块移动，用于触发真实客户端的区块加载/卸载与服务端流式下发。
     * 通过 Minecraft.execute 把 setPos 排到主线程，下一 tick LocalPlayer.tick() 会发出
     * ServerboundMovePlayerPacket.PosRot，与玩家实际按键移动走完全相同的网络路径。
     */
    private static void startAutoWalk() {
        Thread walker = new Thread(() -> {
            try {
                Thread.sleep(1_200L);
                Class<?> mcClass = Class.forName("net.minecraft.client.Minecraft");
                Object mc = mcClass.getMethod("getInstance").invoke(null);
                java.lang.reflect.Field playerField = mcClass.getField("player");
                java.lang.reflect.Method setPos = Class.forName("net.minecraft.world.entity.Entity")
                        .getMethod("setPos", double.class, double.class, double.class);
                for (int step = 1; step <= autoWalkSteps; step++) {
                    final double x = step * 16.0;
                    final int current = step;
                    long before = CHUNK_ENTERS.get();
                    mcClass.getMethod("execute", Runnable.class).invoke(mc, (Runnable) () -> {
                        try {
                            Object player = playerField.get(mc);
                            if (player != null) setPos.invoke(player, x, 64.0, 0.0);
                        } catch (Throwable t) {
                            emit("auto_walk_error", "step=" + current + " " + describe(t));
                        }
                    });
                    emit("auto_walk_step", "step=" + current + " x=" + x + " y=64.0 z=0.0");
                    // 原版地形生成是异步的，等新中心区块实际解码后再走下一步，避免跑过生成队列。
                    long deadline = System.currentTimeMillis() + autoWalkTimeoutMs;
                    while (System.currentTimeMillis() < deadline && CHUNK_ENTERS.get() < before + 2) {
                        Thread.sleep(200L);
                    }
                    long waited = autoWalkTimeoutMs - Math.max(0L, deadline - System.currentTimeMillis());
                    if (CHUNK_ENTERS.get() < before + 2) {
                        emit("auto_walk_timeout", "step=" + current + " waited_ms=" + waited);
                    } else {
                        emit("auto_walk_chunk", "step=" + current + " waited_ms=" + waited);
                    }
                }
                emit("auto_walk_done", "steps=" + autoWalkSteps);
            } catch (Throwable t) {
                emit("auto_walk_error", describe(t));
            }
        }, "qexed-agent-autowalk");
        walker.setDaemon(true);
        walker.start();
    }

    public static void onCrash(Throwable error) {
        emit("crash", describe(error));
    }

    public static void onGuiBlocked(String target) {
        emit("gui_blocked", target);
        if (target.contains("Window.show")) {
            emit("window_suppressed", target);
        }
    }

    /** 记录真实窗口 show() 的 SDL 句柄与尺寸，供测试断言窗口确实存在。 */
    public static void onWindowShown(Object window) {
        String detail = "window=" + safeClass(window);
        if (window != null) {
            try {
                Class<?> cls = window.getClass();
                detail += " handle=" + readLong(cls, window, "handle")
                        + " size=" + readInt(cls, window, "width") + "x" + readInt(cls, window, "height")
                        + " fb=" + readInt(cls, window, "framebufferWidth") + "x"
                        + readInt(cls, window, "framebufferHeight");
            } catch (Throwable t) {
                detail += " reflect_error=" + describe(t);
            }
        }
        emit("window_shown", detail);
    }

    private static long readLong(Class<?> cls, Object target, String name) throws Exception {
        java.lang.reflect.Field field = cls.getDeclaredField(name);
        field.setAccessible(true);
        return field.getLong(target);
    }

    private static int readInt(Class<?> cls, Object target, String name) throws Exception {
        java.lang.reflect.Field field = cls.getDeclaredField(name);
        field.setAccessible(true);
        return field.getInt(target);
    }

    public static void onMethodEnter(String target) {
        emit("method_enter", target);
    }

    private static String simple(String internalName) {
        int slash = internalName.lastIndexOf('/');
        return slash >= 0 ? internalName.substring(slash + 1) : internalName;
    }

    private static String safeClass(Object value) {
        try {
            return value.getClass().getName();
        } catch (Throwable ignored) {
            return "<unknown>";
        }
    }

    /** 对关键包输出语义字段，便于自动定位协议错配（如 game_event 的 Type 名称）。 */
    private static String packetDetail(Object packet) {
        String base = safeClass(packet);
        if (packet == null || !base.equals("net.minecraft.network.protocol.game.ClientboundGameEventPacket")) {
            return base;
        }
        try {
            Object event = packet.getClass().getMethod("getEvent").invoke(packet);
            for (java.lang.reflect.Field field : packet.getClass().getFields()) {
                if (field.getType().isInstance(event) && field.get(null) == event) {
                    return base + " type=" + field.getName();
                }
            }
            java.lang.reflect.Field id = event.getClass().getDeclaredField("id");
            id.setAccessible(true);
            return base + " eventId=" + id.getInt(event);
        } catch (Throwable ignored) {
            return base;
        }
    }

    private static String describe(Throwable error) {
        if (error == null) return "null";
        StringBuilder sb = new StringBuilder(error.getClass().getName());
        if (error.getMessage() != null) sb.append(": ").append(error.getMessage().replace('\n', ' '));
        StackTraceElement[] trace = error.getStackTrace();
        for (int i = 0; i < Math.min(trace.length, 16); i++) {
            sb.append(" | at ").append(trace[i]);
        }
        return sb.toString();
    }

    private static synchronized void emit(String type, String detail) {
        Path path = eventsPath;
        if (path == null) return;
        long seq = SEQ.incrementAndGet();
        String line = "{\"seq\":" + seq + ",\"type\":\"" + escape(type)
                + "\",\"detail\":\"" + escape(detail) + "\"}\n";
        try {
            Files.writeString(path, line, StandardCharsets.UTF_8, StandardOpenOption.CREATE, StandardOpenOption.APPEND);
        } catch (Exception ignored) {
            // 事件落盘失败不应影响原版客户端行为
        }
    }

    private static String escape(String text) {
        if (text == null) return "";
        StringBuilder sb = new StringBuilder(text.length() + 16);
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            switch (c) {
                case '"' -> sb.append("\\\"");
                case '\\' -> sb.append("\\\\");
                case '\n' -> sb.append("\\n");
                case '\r' -> sb.append("\\r");
                case '\t' -> sb.append("\\t");
                default -> {
                    if (c < 0x20) sb.append(String.format("\\u%04x", (int) c));
                    else sb.append(c);
                }
            }
        }
        return sb.toString();
    }

    private static final class VanillaTransformer implements ClassFileTransformer {
        @Override
        public byte[] transform(ClassLoader loader, String className, Class<?> classBeingRedefined,
                                ProtectionDomain protectionDomain, byte[] classfileBuffer) {
            if (className == null) return null;
            boolean guiTarget = noGui && (
                    className.equals("net/minecraft/client/Minecraft")
                            || className.equals("com/mojang/blaze3d/platform/Window")
                            || className.equals("net/minecraft/client/gui/Gui")
                            || className.equals("net/minecraft/client/gui/screens/Screen")
                            || className.equals("net/minecraft/client/renderer/GameRenderer"));
            boolean listenerTarget = LISTENERS.contains(className);
            boolean outboundTarget = className.equals("net/minecraft/network/Connection");
            boolean crashTarget = captureErrors && className.equals("net/minecraft/CrashReport");
            boolean traceTarget = className.equals("net/minecraft/client/Minecraft")
                    || className.equals("net/minecraft/client/gui/Gui")
                    || className.equals("net/minecraft/client/quickplay/QuickPlay")
                    || className.equals("net/minecraft/client/multiplayer/ClientPacketListener")
                    || className.equals("net/minecraft/client/multiplayer/LevelLoadTracker");
            if (!guiTarget && !listenerTarget && !outboundTarget && !crashTarget && !traceTarget) return null;
            try {
                ClassReader reader = new ClassReader(classfileBuffer);
                ClassWriter writer = new ClassWriter(reader, ClassWriter.COMPUTE_FRAMES);
                ClassVisitor visitor = new VanillaClassVisitor(writer, className, guiTarget, listenerTarget,
                        outboundTarget, crashTarget, traceTarget);
                reader.accept(visitor, 0);
                emit("transform_ok", className);
                return writer.toByteArray();
            } catch (Throwable t) {
                emit("transform_error", className + " " + describe(t));
                return null;
            }
        }
    }

    private static final class VanillaClassVisitor extends ClassVisitor {
        private final String className;
        private final boolean guiTarget;
        private final boolean listenerTarget;
        private final boolean outboundTarget;
        private final boolean crashTarget;
        private final boolean traceTarget;
        private final java.util.List<HookMethod> hookMethods = new java.util.ArrayList<>();
        private final java.util.List<GuiBlock> guiBlocks = new java.util.ArrayList<>();

        VanillaClassVisitor(ClassVisitor next, String className, boolean guiTarget, boolean listenerTarget,
                            boolean outboundTarget, boolean crashTarget, boolean traceTarget) {
            super(Opcodes.ASM9, next);
            this.className = className;
            this.guiTarget = guiTarget;
            this.listenerTarget = listenerTarget;
            this.outboundTarget = outboundTarget;
            this.crashTarget = crashTarget;
            this.traceTarget = traceTarget;
        }

        private record HookMethod(int access, String name, String descriptor, String signature,
                                  String[] exceptions, String orig) { }

        private record GuiBlock(int access, String name, String descriptor, String signature,
                                String[] exceptions, String label, boolean returnFalse) { }

        @Override
        public MethodVisitor visitMethod(int access, String name, String descriptor,
                                         String signature, String[] exceptions) {
            boolean isAbstract = (access & (Opcodes.ACC_ABSTRACT | Opcodes.ACC_NATIVE)) != 0;
            if (guiTarget && !isAbstract && isGuiBlockMethod(name, descriptor)) {
                guiBlocks.add(new GuiBlock(access, name, descriptor, signature, exceptions,
                        className + "." + name, className.equals("net/minecraft/client/gui/Gui")));
                return null; // 跳过原方法体，visitEnd 中重建为空实现
            }
            if (listenerTarget && !isAbstract && name.startsWith("handle")) {
                String orig = "qexed$orig$" + name;
                hookMethods.add(new HookMethod(access, name, descriptor, signature, exceptions, orig));
                return super.visitMethod(access, orig, descriptor, signature, exceptions);
            }
            MethodVisitor mv = super.visitMethod(access, name, descriptor, signature, exceptions);
            if (mv == null) return null;
            if (className.equals("com/mojang/blaze3d/platform/Window")
                    && !isAbstract && name.equals("show") && descriptor.equals("()V")
                    && !isGuiBlockMethod(name, descriptor)) {
                return new WindowHook(mv);
            }
            if (className.equals("net/minecraft/client/multiplayer/ClientPacketListener")
                    && !isAbstract && name.equals("setClientLoaded") && descriptor.equals("(Z)V")) {
                return new ClientLoadedHook(mv);
            }
            if (outboundTarget && !isAbstract && name.equals("send")
                    && descriptor.startsWith("(Lnet/minecraft/network/protocol/Packet;)")) {
                return new OutboundHook(mv);
            }
            if (crashTarget && !isAbstract && name.equals("forThrowable")
                    && descriptor.startsWith("(Ljava/lang/Throwable;")) {
                return new CrashHook(mv);
            }
            if (traceTarget && !isAbstract && isTraceMethod(name)) {
                return new TraceHook(mv, className + "." + name);
            }
            return mv;
        }

        @Override
        public void visitEnd() {
            for (GuiBlock block : guiBlocks) {
                MethodVisitor mv = super.visitMethod(block.access(), block.name(), block.descriptor(),
                        block.signature(), block.exceptions());
                if (mv != null) {
                    int args = Type.getArgumentTypes(block.descriptor()).length;
                    int minLocals = args + ((block.access() & Opcodes.ACC_STATIC) != 0 ? 0 : 1);
                    mv.visitCode();
                    mv.visitLdcInsn(block.label());
                    mv.visitMethodInsn(Opcodes.INVOKESTATIC, "qexed/agent/ClientAgent",
                            "onGuiBlocked", "(Ljava/lang/String;)V", false);
                    if (block.returnFalse()) mv.visitInsn(Opcodes.ICONST_0);
                    mv.visitInsn(block.returnFalse() ? Opcodes.IRETURN : Opcodes.RETURN);
                    mv.visitMaxs(1, minLocals);
                    mv.visitEnd();
                }
            }
            for (HookMethod hook : hookMethods) {
                MethodVisitor mv = super.visitMethod(hook.access(), hook.name(), hook.descriptor(),
                        hook.signature(), hook.exceptions());
                if (mv != null) {
                    new PacketHookMethod(mv, hook.access(), hook.name(), hook.descriptor(),
                            hook.orig(), className).emit();
                }
            }
            super.visitEnd();
        }

        private boolean isTraceMethod(String name) {
            return name.equals("onGameLoadFinished") || name.equals("onResourceLoadFinished")
                    || name.equals("buildInitialScreens") || name.equals("connect") || name.equals("run")
                    || name.equals("notifyPlayerLoaded") || name.equals("loadingPacketsReceived");
        }

        private boolean isGuiBlockMethod(String name, String descriptor) {
            if (guiMode.equals("none")) {
                // 仅跳过新手引导屏以便 QuickPlay 直连，保留真实窗口与渲染管线。
                return className.equals("net/minecraft/client/gui/Gui")
                        && name.equals("addInitialScreens")
                        && descriptor.equals("(Ljava/util/List;)Z");
            }
            if (guiMode.equals("window")) {
                if (className.equals("com/mojang/blaze3d/platform/Window")) {
                    return name.equals("show") && descriptor.equals("()V");
                }
                if (className.equals("net/minecraft/client/gui/Gui")) {
                    return name.equals("addInitialScreens")
                            && descriptor.equals("(Ljava/util/List;)Z");
                }
            }
            if (guiMode.equals("screen")) {
                if (className.equals("net/minecraft/client/Minecraft")) {
                    return name.equals("setScreen") && descriptor.equals("(Lnet/minecraft/client/gui/screens/Screen;)V");
                }
                if (className.equals("net/minecraft/client/gui/screens/Screen")) {
                    return name.equals("render") && descriptor.equals("(Lnet/minecraft/client/gui/GuiGraphics;IIF)V");
                }
                if (className.equals("net/minecraft/client/renderer/GameRenderer")) {
                    return name.equals("render") && descriptor.equals("(FJZ)V");
                }
            }
            return false;
        }
    }

    /**
     * 在原方法名下生成 wrapper：进入时发 packet_enter，调用改名后的原实现，
     * 捕获 Throwable 发 packet_error 后原样抛出；异常表覆盖整段调用。
     */
    private static final class PacketHookMethod extends MethodVisitor {
        private final int access;
        private final String name;
        private final String descriptor;
        private final String orig;
        private final String owner;
        private boolean started;

        PacketHookMethod(MethodVisitor next, int access, String name, String descriptor,
                         String orig, String owner) {
            super(Opcodes.ASM9, next);
            this.access = access;
            this.name = name;
            this.descriptor = descriptor;
            this.orig = orig;
            this.owner = owner;
        }

        void emit() {
            super.visitCode();
            Type[] args = Type.getArgumentTypes(descriptor);
            int slot = (access & Opcodes.ACC_STATIC) != 0 ? 0 : 1;
            Label start = new Label();
            Label end = new Label();
            Label handler = new Label();

            super.visitLdcInsn(owner);
            super.visitLdcInsn(name);
            // 第一个参数通常是包对象；若参数列表为空传 null
            if (args.length > 0) {
                super.visitVarInsn(args[0].getOpcode(Opcodes.ILOAD), slot);
            } else {
                super.visitInsn(Opcodes.ACONST_NULL);
            }
            super.visitMethodInsn(Opcodes.INVOKESTATIC, "qexed/agent/ClientAgent",
                    "onPacketEnter", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/Object;)V", false);

            super.visitLabel(start);
            if ((access & Opcodes.ACC_STATIC) == 0) super.visitVarInsn(Opcodes.ALOAD, 0);
            for (Type arg : args) {
                super.visitVarInsn(arg.getOpcode(Opcodes.ILOAD), slot);
                slot += arg.getSize();
            }
            super.visitMethodInsn((access & Opcodes.ACC_STATIC) != 0 ? Opcodes.INVOKESTATIC : Opcodes.INVOKEVIRTUAL,
                    owner, orig, descriptor, false);
            super.visitLabel(end);
            Type ret = Type.getReturnType(descriptor);
            super.visitInsn(ret.getOpcode(Opcodes.IRETURN));

            super.visitLabel(handler);
            int throwableSlot = slot;
            super.visitVarInsn(Opcodes.ASTORE, throwableSlot);
            super.visitLdcInsn(owner);
            super.visitLdcInsn(name);
            if (args.length > 0) {
                super.visitVarInsn(args[0].getOpcode(Opcodes.ILOAD),
                        (access & Opcodes.ACC_STATIC) != 0 ? 0 : 1);
            } else {
                super.visitInsn(Opcodes.ACONST_NULL);
            }
            super.visitVarInsn(Opcodes.ALOAD, throwableSlot);
            super.visitMethodInsn(Opcodes.INVOKESTATIC, "qexed/agent/ClientAgent",
                    "onPacketError", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/Object;Ljava/lang/Throwable;)V", false);
            super.visitVarInsn(Opcodes.ALOAD, throwableSlot);
            super.visitInsn(Opcodes.ATHROW);

            super.visitTryCatchBlock(start, end, handler, "java/lang/Throwable");
            super.visitMaxs(Math.max(slot + 2, 4), throwableSlot + 1);
            super.visitEnd();
        }
    }

    private static final class OutboundHook extends MethodVisitor {
        private boolean emitted;

        OutboundHook(MethodVisitor next) {
            super(Opcodes.ASM9, next);
        }

        @Override
        public void visitCode() {
            super.visitCode();
            if (emitted) return;
            emitted = true;
            super.visitVarInsn(Opcodes.ALOAD, 1);
            super.visitMethodInsn(Opcodes.INVOKESTATIC, "qexed/agent/ClientAgent",
                    "onOutbound", "(Ljava/lang/Object;)V", false);
        }
    }

    private static final class CrashHook extends MethodVisitor {
        private boolean emitted;

        CrashHook(MethodVisitor next) {
            super(Opcodes.ASM9, next);
        }

        @Override
        public void visitCode() {
            super.visitCode();
            if (emitted) return;
            emitted = true;
            super.visitVarInsn(Opcodes.ALOAD, 0);
            super.visitMethodInsn(Opcodes.INVOKESTATIC, "qexed/agent/ClientAgent",
                    "onCrash", "(Ljava/lang/Throwable;)V", false);
        }
    }

    private static final class WindowHook extends MethodVisitor {
        private boolean emitted;

        WindowHook(MethodVisitor next) {
            super(Opcodes.ASM9, next);
        }

        @Override
        public void visitCode() {
            super.visitCode();
            if (emitted) return;
            emitted = true;
            super.visitVarInsn(Opcodes.ALOAD, 0);
            super.visitMethodInsn(Opcodes.INVOKESTATIC, "qexed/agent/ClientAgent",
                    "onWindowShown", "(Ljava/lang/Object;)V", false);
        }
    }

    private static final class ClientLoadedHook extends MethodVisitor {
        private boolean emitted;

        ClientLoadedHook(MethodVisitor next) {
            super(Opcodes.ASM9, next);
        }

        @Override
        public void visitCode() {
            super.visitCode();
            if (emitted) return;
            emitted = true;
            super.visitVarInsn(Opcodes.ILOAD, 1);
            super.visitMethodInsn(Opcodes.INVOKESTATIC, "qexed/agent/ClientAgent",
                    "onClientLoaded", "(Z)V", false);
        }
    }

    private static final class TraceHook extends MethodVisitor {
        private final String label;
        private boolean emitted;

        TraceHook(MethodVisitor next, String label) {
            super(Opcodes.ASM9, next);
            this.label = label;
        }

        @Override
        public void visitCode() {
            super.visitCode();
            if (emitted) return;
            emitted = true;
            super.visitLdcInsn(label);
            super.visitMethodInsn(Opcodes.INVOKESTATIC, "qexed/agent/ClientAgent",
                    "onMethodEnter", "(Ljava/lang/String;)V", false);
        }
    }
}
