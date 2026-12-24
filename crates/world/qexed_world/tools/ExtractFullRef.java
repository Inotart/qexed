import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import java.io.ByteArrayInputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.RandomAccessFile;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;
import java.util.zip.DeflaterOutputStream;
import java.util.zip.GZIPInputStream;
import java.util.zip.InflaterInputStream;
import net.minecraft.SharedConstants;
import net.minecraft.nbt.*;
import net.minecraft.server.Bootstrap;

/** Extracts saved full-status reference chunks (grouped by connectivity) from a vanilla world. */
public final class ExtractFullRef {
    private static final Map<String, String> DIM_DIRS = Map.of(
        "minecraft:overworld", "overworld",
        "minecraft:the_nether", "the_nether",
        "minecraft:the_end", "the_end"
    );

    static final class ChunkRec {
        int cx, cz;
        CompoundTag nbt;
        byte[] raw;
        int nonAir, leaves, logs;
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Path worldDir = Path.of(args[0]);
        JsonDummy.readSeed(Path.of(args[1]), 12345L); // optional full_manifest for seed
        long seed = JsonDummy.seed;
        Path outRoot = Path.of(args[2]);
        String presetName = args[3];

        Path presetDir = outRoot.resolve(presetName);
        Files.createDirectories(presetDir);
        Map<String, Object> manifest = new LinkedHashMap<>();
        manifest.put("source", "vanilla 26.4.1 server, default worldgen (features + structures enabled)");
        manifest.put("seed", seed);
        manifest.put("preset_name", presetName);
        manifest.put("data_version", 5141);
        Map<String, Object> dimsOut = new LinkedHashMap<>();
        manifest.put("dimensions", dimsOut);
        Map<String, Object> coverage = new TreeMap<>();

        Map<String, Integer> limitByDim = Map.of(
            "minecraft:overworld", presetName.equals("full_flat") ? 85 : 180,
            "minecraft:the_nether", 100,
            "minecraft:the_end", 100
        );

        for (String dim : List.of("minecraft:overworld", "minecraft:the_nether", "minecraft:the_end")) {
            String shortName = DIM_DIRS.get(dim);
            Path dimDir = presetDir.resolve(shortName);
            Files.createDirectories(dimDir);
            // clean stale files in dimDir written by us
            try (var s = Files.list(dimDir)) {
                for (Path p : s.filter(p -> p.getFileName().toString().endsWith(".nbt.z")).toList()) {
                    Files.delete(p);
                }
            }
            Path regionDir = worldDir.resolve("dimensions").resolve("minecraft").resolve(shortName).resolve("region");
            Map<Long, ChunkRec> allFull = new LinkedHashMap<>();
            if (Files.isDirectory(regionDir)) {
                List<Path> mca;
                try (var s = Files.list(regionDir)) {
                    mca = s.filter(p -> p.getFileName().toString().endsWith(".mca")).sorted().toList();
                }
                for (Path f : mca) {
                    try (RandomAccessFile raf = new RandomAccessFile(f.toFile(), "r")) {
                        for (int i = 0; i < 1024; i++) {
                            raf.seek(i * 4L);
                            int off = (raf.readUnsignedByte() << 16) | (raf.readUnsignedByte() << 8) | raf.readUnsignedByte();
                            if (off == 0) continue;
                            raf.seek(off * 4096L);
                            int len = raf.readInt();
                            int comp = raf.readUnsignedByte();
                            byte[] b = new byte[len - 1];
                            raf.readFully(b);
                            InputStream is = comp == 2 ? new InflaterInputStream(new ByteArrayInputStream(b)) : (comp == 1 ? new GZIPInputStream(new ByteArrayInputStream(b)) : null);
                            if (is == null) continue;
                            try (DataInputStream dis = new DataInputStream(is)) {
                                CompoundTag c = (CompoundTag) NbtIo.readUnnamedTag(dis, NbtAccounter.create(0x2000000L));
                                if (!"minecraft:full".equals(c.getStringOr("status", ""))) continue;
                                int cx = c.getIntOr("xPos", Integer.MIN_VALUE);
                                int cz = c.getIntOr("zPos", Integer.MIN_VALUE);
                                long k = (((long) cx) << 32) ^ (cz & 0xffffffffL);
                                ChunkRec rec = new ChunkRec();
                                rec.cx = cx; rec.cz = cz; rec.nbt = c;
                                try (var baos = new java.io.ByteArrayOutputStream()) {
                                    NbtIo.writeUnnamedTag(c, new DataOutputStream(baos));
                                    rec.raw = baos.toByteArray();
                                }
                                allFull.put(k, rec);
                            }
                        }
                    }
                }
            }
            // Connected components (8-neighbor) sorted by size desc, take up to limit
            Set<Long> unvisited = new HashSet<>(allFull.keySet());
            List<List<ChunkRec>> comps = new ArrayList<>();
            while (!unvisited.isEmpty()) {
                long seedK = unvisited.iterator().next();
                unvisited.remove(seedK);
                List<Long> queue = new ArrayList<>();
                queue.add(seedK);
                List<ChunkRec> comp = new ArrayList<>();
                while (!queue.isEmpty()) {
                    long cur = queue.remove(queue.size() - 1);
                    comp.add(allFull.get(cur));
                    long cx = cur >> 32, cz = (int) cur;
                    for (long dx = -1; dx <= 1; dx++) {
                        for (long dz = -1; dz <= 1; dz++) {
                            long nk = ((cx + dx) << 32) ^ ((cz + dz) & 0xffffffffL);
                            if (unvisited.remove(nk)) queue.add(nk);
                        }
                    }
                }
                comps.add(comp);
            }
            comps.sort((a, b) -> Integer.compare(b.size(), a.size()));
            List<ChunkRec> chosen = new ArrayList<>();
            for (List<ChunkRec> comp : comps) {
                if (chosen.size() >= limitByDim.get(dim)) break;
                // Keep whole components if small enough; otherwise take a compact square sub-block
                if (chosen.size() + comp.size() <= limitByDim.get(dim)) {
                    chosen.addAll(comp);
                } else {
                    int rem = limitByDim.get(dim) - chosen.size();
                    // choose square k x k around component centroid
                    int minX = comp.stream().mapToInt(r -> r.cx).min().orElse(0);
                    int maxX = comp.stream().mapToInt(r -> r.cx).max().orElse(0);
                    int minZ = comp.stream().mapToInt(r -> r.cz).min().orElse(0);
                    int maxZ = comp.stream().mapToInt(r -> r.cz).max().orElse(0);
                    comp.sort(Comparator.comparingInt((ChunkRec r) -> r.cz).thenComparingInt(r -> r.cx));
                    for (int side = 1; side <= 40 && side * side <= rem; side++) {
                        List<ChunkRec> sq = new ArrayList<>();
                        for (ChunkRec r : comp) {
                            if (r.cx >= minX && r.cx < minX + side && r.cz >= minZ && r.cz < minZ + side) sq.add(r);
                        }
                        if (sq.size() == side * side) {
                            int prevSize = chosen.size();
                            for (ChunkRec r : sq) if (!chosen.contains(r)) chosen.add(r);
                            if (chosen.size() - prevSize >= rem) break;
                        }
                    }
                    if (chosen.size() > limitByDim.get(dim)) {
                        chosen = new ArrayList<>(chosen.subList(0, limitByDim.get(dim)));
                    }
                }
            }
            chosen.sort(Comparator.comparingInt((ChunkRec r) -> r.cz).thenComparingInt(r -> r.cx));

            List<Map<String, Object>> entries = new ArrayList<>();
            Map<String, Integer> blockHist = new TreeMap<>();
            for (ChunkRec r : chosen) {
                String fn = String.format("c.%d.%d.nbt.z", r.cx, r.cz);
                try (var fos = Files.newOutputStream(dimDir.resolve(fn))) {
                    DeflaterOutputStream zos = new DeflaterOutputStream(fos);
                    zos.write(r.raw);
                    zos.close();
                }
                int[] stats = countBlocks(r.nbt, blockHist);
                Map<String, Object> e = new LinkedHashMap<>();
                e.put("x", r.cx); e.put("z", r.cz); e.put("file", fn);
                e.put("non_air", stats[0]); e.put("leaves", stats[1]); e.put("logs", stats[2]);
                entries.add(e);
            }
            dimsOut.put(dim, entries);
            int tl = entries.stream().mapToInt(e -> (int) e.get("leaves")).sum();
            int tlg = entries.stream().mapToInt(e -> (int) e.get("logs")).sum();
            long tna = entries.stream().mapToLong(e -> (long) (int) e.get("non_air")).sum();
            Map<String, Object> cov = new LinkedHashMap<>();
            cov.put("chunks", entries.size());
            cov.put("total_non_air", tna);
            cov.put("total_leaves", tl);
            cov.put("total_logs", tlg);
            cov.put("distinct_blocks", blockHist.size());
            coverage.put(shortName, cov);
            System.out.printf(Locale.ROOT, "%s %s: fullTotal=%d chosen=%d non_air=%d leaves=%d logs=%d distinct=%d%n",
                presetName, shortName, allFull.size(), entries.size(), tna, tl, tlg, blockHist.size());
        }
        manifest.put("coverage", coverage);
        Gson gson = new GsonBuilder().setPrettyPrinting().create();
        Files.writeString(presetDir.resolve("manifest.json"), gson.toJson(manifest), StandardCharsets.UTF_8);
    }

    private static int[] countBlocks(CompoundTag nbt, Map<String, Integer> hist) {
        int nonAir = 0, leaves = 0, logs = 0;
        ListTag sections = nbt.getListOrEmpty("sections");
        for (int i = 0; i < sections.size(); i++) {
            Optional<CompoundTag> so = sections.getCompound(i);
            if (so.isEmpty()) continue;
            CompoundTag bs = so.get().getCompoundOrEmpty("block_states");
            ListTag palette = bs.getListOrEmpty("palette");
            if (palette.isEmpty()) continue;
            if (palette.size() == 1) {
                String name = paletteName(palette.get(0));
                if (isAir(name)) continue;
                nonAir += 4096;
                if (name.contains("leaves")) leaves += 4096;
                if (name.contains("_log") || name.contains("stem") || name.contains("hyphae")) logs += 4096;
                hist.merge(name, 4096, Integer::sum);
                continue;
            }
            long[] data = bs.getLongArray("data").orElse(new long[0]);
            int bits = Math.max(4, 32 - Integer.numberOfLeadingZeros(palette.size() - 1));
            int perLong = 64 / bits;
            int[] counts = new int[palette.size()];
            long mask = (1L << bits) - 1;
            for (int j = 0; j < 4096; j++) {
                int word = j / perLong;
                if (word >= data.length) break;
                int shift = (j % perLong) * bits;
                int idx = (int) ((data[word] >>> shift) & mask);
                if (idx < counts.length) counts[idx]++;
            }
            for (int k = 0; k < palette.size(); k++) {
                String name = paletteName(palette.get(k));
                hist.merge(name, counts[k], Integer::sum);
                if (!isAir(name)) nonAir += counts[k];
                if (name.contains("leaves")) leaves += counts[k];
                if (name.contains("_log") || name.contains("stem") || name.contains("hyphae")) logs += counts[k];
            }
        }
        return new int[]{nonAir, leaves, logs};
    }

    private static String paletteName(Tag tag) {
        String s;
        if (tag instanceof StringTag st) s = st.value();
        else if (tag instanceof CompoundTag c) s = c.contains("id") ? c.getStringOr("id", "minecraft:air") : c.getStringOr("Name", "minecraft:air");
        else s = tag.toString().replace("\"", "");
        int br = s.indexOf('[');
        return br >= 0 ? s.substring(0, br) : s;
    }

    private static boolean isAir(String name) {
        return name.equals("minecraft:air") || name.equals("minecraft:cave_air") || name.equals("minecraft:void_air");
    }

    static final class JsonDummy {
        static long seed = 12345L;
        static void readSeed(Path p, long def) {
            try {
                String t = Files.readString(p, StandardCharsets.UTF_8);
                com.google.gson.JsonObject o = com.google.gson.JsonParser.parseString(t).getAsJsonObject();
                if (o.has("seed")) seed = o.get("seed").getAsLong();
            } catch (Exception ignored) {}
        }
    }
}
