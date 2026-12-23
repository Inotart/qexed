package qexed.headless;

import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.HexFormat;

/**
 * 使用指定版本 Mojang 官方映射原版 codec 生成该版本合法的网络注册表 NBT，
 * 输出为未命名 NBT 根标签的十六进制字符串，供 qexed_door 服务端按版本发送。
 * 编译期不引用任何 Minecraft/Netty 类，运行中按官方映射名反射调用。
 */
public final class DumpNetworkCodec {
    private static Class<?> cls(String name) {
        try {
            return Class.forName(name, true, DumpNetworkCodec.class.getClassLoader());
        } catch (ClassNotFoundException e) {
            throw new IllegalStateException("minecraft class not found: " + name, e);
        }
    }

    private static Class<?> tryCls(String name) {
        try {
            return Class.forName(name, true, DumpNetworkCodec.class.getClassLoader());
        } catch (ClassNotFoundException e) {
            return null;
        }
    }

    private static Object callStatic(Class<?> owner, String name) {
        try {
            return owner.getMethod(name).invoke(null);
        } catch (NoSuchMethodException e) {
            return null;
        } catch (Exception e) {
            throw new IllegalStateException(name + " failed", e);
        }
    }

    private static Object field(Class<?> owner, String name) {
        try {
            Field f = owner.getField(name);
            return f.get(null);
        } catch (NoSuchFieldException e) {
            return null;
        } catch (Exception e) {
            throw new IllegalStateException(name + " failed", e);
        }
    }

    public static void main(String[] args) throws Exception {
        Class<?> shared = tryCls("net.minecraft.SharedConstants");
        if (shared != null) {
            try { shared.getMethod("tryDetectVersion").invoke(null); } catch (NoSuchMethodException ignored) {}
        }
        Class<?> bootstrap = tryCls("net.minecraft.server.Bootstrap");
        if (bootstrap == null) bootstrap = tryCls("net.minecraft.Bootstrap");
        if (bootstrap != null) callStatic(bootstrap, "bootStrap");

        Class<?> builtins = cls("net.minecraft.core.registries.BuiltInRegistries");
        Object rootRegistry = field(builtins, "REGISTRY");
        Class<?> registryAccess = cls("net.minecraft.core.RegistryAccess");
        Method from = null;
        for (Method m : registryAccess.getMethods()) {
            if (m.getName().equals("fromRegistryOfRegistries") && m.getParameterCount() == 1) from = m;
        }
        Object access = from.invoke(null, rootRegistry);
        Method freeze = null;
        for (Method m : registryAccess.getMethods()) {
            if (m.getName().equals("freeze") && m.getParameterCount() == 0) freeze = m;
        }
        if (freeze != null) access = freeze.invoke(access);
        Method registriesMethod = registryAccess.getMethod("registries");
        java.util.stream.Stream<?> entries = (java.util.stream.Stream<?>) registriesMethod.invoke(access);
        entries.forEach(e -> {
            try { System.err.println("[dump-codec] key=" + e.getClass().getMethod("key").invoke(e)); }
            catch (Exception ex) { throw new RuntimeException(ex); }
        });

        Class<?> sync = tryCls("net.minecraft.core.RegistrySynchronization");
        Object codec = null;
        if (sync != null) codec = field(sync, "NETWORK_CODEC");
        if (codec == null) {
            Class<?> collector = tryCls("net.minecraft.core.RegistryDataCollector");
            if (collector == null) collector = tryCls("net.minecraft.server.RegistryDataCollector");
            if (collector != null) {
                for (Method m : collector.getMethods()) {
                    if (m.getParameterCount() == 1 && m.getParameterTypes()[0].isAssignableFrom(registryAccess)) {
                        codec = m.invoke(null, access);
                        break;
                    }
                }
            }
        }
        if (codec == null) throw new IllegalStateException("NETWORK_CODEC not found");

        Class<?> nbtOps = cls("net.minecraft.nbt.NbtOps");
        Object ops = field(nbtOps, "INSTANCE");
        Method encodeStart = null;
        for (Method m : codec.getClass().getMethods()) {
            if (m.getName().equals("encodeStart") && m.getParameterCount() == 2) encodeStart = m;
        }
        Object result = encodeStart.invoke(codec, ops, access);
        Object tag = result.getClass().getMethod("result").invoke(result);
        if (tag == null || !((java.util.Optional<?>) tag).isPresent()) {
            throw new IllegalStateException("codec encode failed: " + result);
        }
        tag = ((java.util.Optional<?>) tag).get();
        Class<?> nbtIo = cls("net.minecraft.nbt.NbtIo");
        Method writeUnnamed = nbtIo.getMethod("writeUnnamedTag", cls("net.minecraft.nbt.Tag"), java.io.DataOutput.class);
        ByteArrayOutputStream baos = new ByteArrayOutputStream();
        try (DataOutputStream dos = new DataOutputStream(baos)) {
            writeUnnamed.invoke(null, tag, dos);
        }
        byte[] bytes = baos.toByteArray();
        System.out.println("QEXED_CODEC_HEX:" + HexFormat.of().formatHex(bytes) + ":" + bytes.length);
    }
}
