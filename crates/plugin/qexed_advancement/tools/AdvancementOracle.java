import com.google.gson.JsonElement;
import com.google.gson.JsonParser;
import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import net.minecraft.SharedConstants;
import net.minecraft.core.RegistryAccess;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.RegistryOps;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.packs.PackResources;
import net.minecraft.server.packs.resources.Resource;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.server.packs.repository.KnownPack;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStackTemplate;
import net.minecraft.world.item.Items;
import net.minecraft.core.registries.BuiltInRegistries;

import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.*;

/**
 * 官方 26.4.1 (protocol 779) 成就线格式 oracle（JDK 25 + joined-26.4.1.jar，无窗口/无服务器）。
 *
 * 用法（工作区根目录）：
 *   javac -cp "<runtime-libs>/*.jar" -d <out> tools/AdvancementOracle.java
 *   java  -cp "<out>;<runtime-libs>/*.jar" AdvancementOracle --export-icon-wire <jar> <assets/vanilla/icon_wire.json>
 *
 * 导出数据中 `items` 是 26.4.1 Item 注册表数字 ID（Item.STREAM_CODEC 线格式），
 * `patches` 是 DataComponentPatch.STREAM_CODEC 的精确十六进制字节，供 build.rs 静态化。
 */
public final class AdvancementOracle {
    private static String hex(ByteBuf buf) {
        byte[] bytes = new byte[buf.readableBytes()];
        buf.getBytes(buf.readerIndex(), bytes);
        StringBuilder sb = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) sb.append(String.format("%02x", b & 0xff));
        return sb.toString();
    }

    private static RegistryFriendlyByteBuf buf() {
        return new RegistryFriendlyByteBuf(Unpooled.buffer(),
            RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY));
    }

    private static void exportIconWire(Path jar, Path out) throws Exception {
        Map<Identifier, Resource> resources = new HashMap<>();
        try (java.util.zip.ZipFile zip = new java.util.zip.ZipFile(jar.toFile())) {
            var entries = zip.entries();
            while (entries.hasMoreElements()) {
                var entry = entries.nextElement();
                String path = entry.getName();
                if (!path.startsWith("data/") || !path.endsWith(".json")) continue;
                String rel = path.substring("data/".length());
                String[] parts = rel.split("/", -1);
                if (parts.length != 3) continue; // data/<namespace>/<registry>/<file>.json
                Identifier id = Identifier.parse(parts[0] + ":" + parts[1] + "/" + parts[2]);
                byte[] content = zip.getInputStream(entry).readAllBytes();
                resources.put(id, new Resource(null, () -> new java.io.ByteArrayInputStream(content)) {
                    @Override public String sourcePackId() { return "vanilla"; }
                    @Override public Optional<KnownPack> knownPackInfo() { return Optional.empty(); }
                });
            }
        }
        ResourceManager manager = new ResourceManager() {
            @Override public Set<String> getNamespaces() { return Set.of("minecraft"); }
            @Override public List<Resource> getResourceStack(Identifier id) {
                Resource r = resources.get(id);
                return r == null ? List.of() : List.of(r);
            }
            @Override public Map<Identifier, Resource> listResources(String path, Selector selector) {
                Map<Identifier, Resource> found = new HashMap<>();
                for (var e : resources.entrySet()) {
                    if (e.getKey().getPath().startsWith(path) && selector.isIncluded(e.getKey())) {
                        found.put(e.getKey(), e.getValue());
                    }
                }
                return found;
            }
            @Override public Map<Identifier, List<Resource>> listResourceStacks(String path, Selector selector) {
                Map<Identifier, List<Resource>> found = new HashMap<>();
                for (var e : listResources(path, selector).entrySet()) found.put(e.getKey(), List.of(e.getValue()));
                return found;
            }
            @Override public java.util.stream.Stream<PackResources> listPacks() {
                return java.util.stream.Stream.empty();
            }
            @Override public Optional<Resource> getResource(Identifier id) {
                return Optional.ofNullable(resources.get(id));
            }
        };
        var selected = net.minecraft.resources.RegistryDataLoader.WORLD_REGISTRIES.stream()
            .filter(rd -> rd.key().identifier().getPath().equals("banner_pattern"))
            .toList();
        RegistryAccess.Frozen worldAccess = net.minecraft.resources.RegistryDataLoader.load(
            manager, List.of(), selected, Runnable::run).join();
        RegistryAccess access = new net.minecraft.core.LayeredRegistryAccess<String>(List.of("base", "world"))
            .replaceFrom("base",
                RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY),
                worldAccess)
            .compositeAccess();
        RegistryOps<JsonElement> ops = RegistryOps.create(com.mojang.serialization.JsonOps.INSTANCE, access);

        Map<String, Integer> items = new TreeMap<>();
        Map<String, String> patches = new TreeMap<>();
        Set<String> iconItems = new TreeSet<>();
        com.google.gson.Gson gson = new com.google.gson.Gson();
        try (java.util.zip.ZipFile zip = new java.util.zip.ZipFile(jar.toFile())) {
            var entries = zip.entries();
            while (entries.hasMoreElements()) {
                var entry = entries.nextElement();
                String path = entry.getName();
                if (!path.startsWith("data/minecraft/advancement/") || !path.endsWith(".json")) continue;
                JsonElement root = JsonParser.parseString(new String(zip.getInputStream(entry).readAllBytes(), StandardCharsets.UTF_8));
                JsonElement display = root.getAsJsonObject().get("display");
                if (display == null || !display.isJsonObject()) continue;
                JsonElement icon = display.getAsJsonObject().get("icon");
                if (icon == null) continue;
                String itemId = icon.isJsonObject() ? icon.getAsJsonObject().get("id").getAsString() : icon.getAsString();
                iconItems.add(itemId);
                if (!icon.isJsonObject() || !icon.getAsJsonObject().has("components")) continue;
                String key = icon.toString();
                if (patches.containsKey(key)) continue;
                var parsed = ItemStackTemplate.CODEC.parse(ops, icon);
                ItemStackTemplate template = parsed.getOrThrow(err -> new IllegalStateException("icon parse failed: " + err));
                RegistryFriendlyByteBuf b = new RegistryFriendlyByteBuf(Unpooled.buffer(), access);
                ItemStackTemplate.STREAM_CODEC.encode(b, template);
                patches.put(key, hex(b));
            }
        }
        for (var entry : BuiltInRegistries.ITEM.entrySet()) {
            Identifier key = entry.getKey().identifier();
            int id = BuiltInRegistries.ITEM.getId(entry.getValue());
            if (id < 0) throw new IllegalStateException("unregistered item " + key);
            items.put(key.toString(), id);
        }
        for (String itemId : iconItems) {
            if (!items.containsKey(itemId)) throw new IllegalStateException("unknown item " + itemId);
        }
        StringBuilder sb = new StringBuilder("{\n  \"items\": {\n");
        int i = 0;
        for (var e : items.entrySet()) {
            if (i++ > 0) sb.append(",\n");
            sb.append("    ").append(gson.toJson(e.getKey())).append(": ").append(e.getValue());
        }
        sb.append("\n  },\n  \"patches\": {\n");
        i = 0;
        for (var e : patches.entrySet()) {
            if (i++ > 0) sb.append(",\n");
            sb.append("    ").append(gson.toJson(e.getKey())).append(": \"").append(e.getValue()).append("\"");
        }
        sb.append("\n  }\n}\n");
        java.nio.file.Files.writeString(out, sb.toString(), StandardCharsets.UTF_8);
        System.err.println("exported " + items.size() + " icon item ids and " + patches.size() + " patches");
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        if (args.length >= 3 && args[0].equals("--export-icon-wire")) {
            exportIconWire(Path.of(args[1]), Path.of(args[2]));
            return;
        }
        System.err.println("usage: AdvancementOracle --export-icon-wire <jar> <out.json>");
    }
}
