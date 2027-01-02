package qexed.headless;

import java.io.IOException;
import java.io.InputStream;
import java.io.UncheckedIOException;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.net.URL;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.Executor;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;

import it.unimi.dsi.fastutil.objects.ObjectOpenHashSet;

import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.HolderSet;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.QuartPos;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.nbt.NbtIo;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.ReloadableServerRegistries;
import net.minecraft.server.level.WorldGenRegion;
import net.minecraft.server.packs.PackResources;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.resources.CloseableResourceManager;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.Difficulty;
import net.minecraft.world.DifficultyInstance;
import net.minecraft.world.flag.FeatureFlagSet;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.NoiseBiomeResolver;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.ChunkGeneratorStructureState;
import net.minecraft.world.level.chunk.DataLayer;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.LightChunk;
import net.minecraft.world.level.chunk.LightChunkGetter;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.chunk.storage.ChunkScanAccess;
import net.minecraft.world.level.chunk.storage.ChunkStructureScanner;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.dimension.LevelStem;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.WorldOptions;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.densityfunction.SamplerContext;
import net.minecraft.world.level.levelgen.presets.WorldPresets;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureCheck;
import net.minecraft.world.level.levelgen.structure.StructureCheckResult;
import net.minecraft.world.level.levelgen.structure.placement.ConcentricRingsStructurePlacement;
import net.minecraft.world.level.levelgen.structure.placement.RandomSpreadStructurePlacement;
import net.minecraft.world.level.levelgen.structure.placement.StructurePlacement;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplateManager;
import net.minecraft.world.level.lighting.LayerLightEventListener;
import net.minecraft.world.level.lighting.LevelLightEngine;
import net.minecraft.world.level.storage.LevelData;

/**
 * 原版 Minecraft 26.4.1 区块真值 oracle（Mojang 官方映射 joined-26.4.1.jar）。
 *
 * 当场从 jar 内 data/minecraft 数据包加载原版注册表与 normal 世界预设，
 * 直接运行原版 {@link NoiseBasedChunkGenerator}（噪声生物群系 → 上采样 → 地形/雕刻 →
 * 特征装饰）、{@link LevelLightEngine}（BlockLight/SkyLight 传播）并按 26.4.1
 * 原版命名写出区块 NBT（DataVersion/xPos/yPos/zPos/status/Heightmaps/sections/
 * block_states/biomes/BlockLight/SkyLight）。
 *
 * 用法：
 *   java -cp "<runtime-libs>/\*" qexed.headless.VanillaChunkDump \
 *        <seed> <cx> <cz> <outNbtPath> [locateStruct]
 *
 * 若带第五参数 locateStruct（如 minecraft:village），额外运行原版 /locate 的结构定位
 * 算法（ChunkGeneratorStructureState + StructureCheck + StructurePlacement），
 * 在 stdout 打印 QEXED_ORACLE_LOCATE:{...} 并将该位置区块写到 <outNbtPath>.locate.nbt。
 */
public final class VanillaChunkDump {
    private static final int PADDING = 2; // LevelLightEngine.LIGHT_SECTION_PADDING

    private VanillaChunkDump() {}

    /** 直接读取 joined-26.4.1.jar 内 data/ 资源的原版数据包。 */
    private static final class VanillaJarPack implements PackResources {
        private final JarFile jar;
        private final List<String> entries;

        VanillaJarPack(JarFile jar) {
            this.jar = jar;
            this.entries = jar.stream()
                    .map(JarEntry::getName)
                    .filter(n -> n.startsWith("data/") && !n.endsWith("/"))
                    .toList();
        }

        @Override
        public net.minecraft.server.packs.PackLocationInfo location() {
            return new net.minecraft.server.packs.PackLocationInfo(
                    "vanilla-26.4.1-joined",
                    net.minecraft.network.chat.Component.literal("Vanilla 26.4.1"),
                    net.minecraft.server.packs.repository.PackSource.BUILT_IN,
                    Optional.empty());
        }

        @Override
        public net.minecraft.server.packs.resources.IoSupplier<InputStream> getRootResource(String... path) {
            return null;
        }

        @Override
        public <T> T getMetadataSection(
                net.minecraft.server.packs.metadata.MetadataSectionType<T> type) {
            return null;
        }

        @Override
        public net.minecraft.server.packs.resources.IoSupplier<InputStream> getResource(
                PackType type, Identifier id) {
            String path = type.getDirectory() + "/" + id.getNamespace() + "/" + id.getPath();
            JarEntry entry = jar.getJarEntry(path);
            if (entry == null) {
                return null;
            }
            return () -> jar.getInputStream(entry);
        }

        @Override
        public void listResources(PackType type, String namespace, String prefix, ResourceOutput output) {
            String base = type.getDirectory() + "/" + namespace + "/"
                    + (prefix.isEmpty() ? "" : prefix + "/");
            for (String name : entries) {
                if (!name.startsWith(base) || name.endsWith("/")) {
                    continue;
                }
                String rel = name.substring((type.getDirectory() + "/" + namespace + "/").length());
                Identifier id = Identifier.tryParse(namespace + ":" + rel);
                if (id != null) {
                    output.accept(id, getResource(type, id));
                }
            }
        }

        @Override
        public Set<String> getNamespaces(PackType type) {
            Set<String> out = new HashSet<>();
            String base = type.getDirectory() + "/";
            for (String name : entries) {
                if (!name.startsWith(base)) {
                    continue;
                }
                int slash = name.indexOf('/', base.length());
                if (slash > base.length()) {
                    out.add(name.substring(base.length(), slash));
                }
            }
            return out;
        }

        @Override
        public String packId() {
            return "vanilla-26.4.1-joined";
        }

        @Override
        public void close() {
            try {
                jar.close();
            } catch (IOException e) {
                throw new UncheckedIOException(e);
            }
        }
    }

    private static JarFile findJoinedJar() throws IOException {
        String classpath = System.getProperty("java.class.path");
        for (String part : classpath.split(java.io.File.pathSeparator)) {
            Path p = Path.of(part);
            if (Files.isRegularFile(p) && p.getFileName().toString().startsWith("joined-26.4.1")) {
                return new JarFile(p.toFile());
            }
        }
        Enumeration<URL> urls = VanillaChunkDump.class.getClassLoader()
                .getResources("data/minecraft/worldgen/noise_settings/overworld.json");
        while (urls.hasMoreElements()) {
            URL url = urls.nextElement();
            if ("jar".equals(url.getProtocol())) {
                String spec = url.getFile();
                int bang = spec.indexOf('!');
                if (bang > 0) {
                    String jarPath = spec.substring(0, bang).replaceFirst("^file:", "");
                    return new JarFile(Path.of(jarPath).toFile());
                }
            }
        }
        throw new IllegalStateException("joined-26.4.1.jar not found on classpath");
    }

    private static Object proxy(Class<?> iface, InvocationHandler handler) {
        return Proxy.newProxyInstance(VanillaChunkDump.class.getClassLoader(), new Class<?>[] { iface }, handler);
    }

    private static Object defaultValue(Class<?> type) {
        if (!type.isPrimitive()) {
            return null;
        }
        if (type == boolean.class) {
            return false;
        }
        if (type == byte.class) {
            return (byte) 0;
        }
        if (type == short.class) {
            return (short) 0;
        }
        if (type == char.class) {
            return (char) 0;
        }
        if (type == int.class) {
            return 0;
        }
        if (type == long.class) {
            return 0L;
        }
        if (type == float.class) {
            return 0.0f;
        }
        if (type == double.class) {
            return 0.0d;
        }
        return null;
    }

    private static int minSectionY() {
        return SectionPos.blockToSectionCoord(VanillaState.minY);
    }

    private static int maxSectionY() {
        return SectionPos.blockToSectionCoord(VanillaState.minY + VanillaState.height - 1);
    }

    private static int sectionsCount() {
        return maxSectionY() - minSectionY() + 1;
    }

    private static boolean insideBuildHeight(int y) {
        return y >= VanillaState.minY && y <= VanillaState.minY + VanillaState.height - 1;
    }

    private static ChunkAccess workingChunk(int x, int z) {
        return VanillaState.chunks.get(ChunkPos.pack(
                SectionPos.blockToSectionCoord(x), SectionPos.blockToSectionCoord(z)));
    }

    /** 复刻 WorldGenRegion.getHeight：返回高度图第一处空位（ChunkAccess.getHeight + 1）。 */
    private static int levelHeight(Heightmap.Types type, int x, int z) {
        ChunkAccess c = workingChunk(x, z);
        if (c != null) {
            return c.getHeight(type, x & 15, z & 15) + 1;
        }
        return VanillaState.minY;
    }

    /** 复刻 WorldGenRegion.anyHeightMatches：直接读取已 prime 的高度图（OreFeature 使用）。 */
    private static boolean anyHeightMatches(
            Heightmap.Types type, int minX, int minZ, int maxX, int maxZ, int minY, int maxY) {
        int minCx = SectionPos.blockToSectionCoord(minX);
        int maxCx = SectionPos.blockToSectionCoord(maxX);
        int minCz = SectionPos.blockToSectionCoord(minZ);
        int maxCz = SectionPos.blockToSectionCoord(maxZ);
        for (int cx = minCx; cx <= maxCx; cx++) {
            for (int cz = minCz; cz <= maxCz; cz++) {
                ChunkAccess c = VanillaState.chunks.get(ChunkPos.pack(cx, cz));
                if (c == null) {
                    continue;
                }
                Heightmap hm = c.getHeightmap(type);
                if (hm == null) {
                    continue;
                }
                int x0 = Math.max(minX, SectionPos.sectionToBlockCoord(cx));
                int x1 = Math.min(maxX, SectionPos.sectionToBlockCoord(cx, 15));
                int z0 = Math.max(minZ, SectionPos.sectionToBlockCoord(cz));
                int z1 = Math.min(maxZ, SectionPos.sectionToBlockCoord(cz, 15));
                for (int x = x0; x <= x1; x++) {
                    for (int z = z0; z <= z1; z++) {
                        int h = hm.getFirstAvailable(x & 15, z & 15);
                        if (h >= minY && h <= maxY) {
                            return true;
                        }
                    }
                }
            }
        }
        return false;
    }

    /** 按 WorldGenRegion 的写入区语义把方块写入 5x5 工作区块。 */
    private static Object setBlockState(Object[] args) {
        if (args == null || args.length < 2 || !(args[0] instanceof BlockPos pos)
                || !(args[1] instanceof net.minecraft.world.level.block.state.BlockState state)) {
            return null;
        }
        ChunkAccess c = workingChunk(pos.getX(), pos.getZ());
        if (c == null) {
            return null;
        }
        int flags = args.length >= 3 && args[2] instanceof Integer f ? f : 3;
        net.minecraft.world.level.block.state.BlockState previous = c.setBlockState(pos, state, flags);
        if (state.hasBlockEntity() && c.getPersistedStatus().getChunkType()
                != net.minecraft.world.level.chunk.status.ChunkType.LEVELCHUNK) {
            CompoundTag be = new CompoundTag();
            be.putInt("x", pos.getX());
            be.putInt("y", pos.getY());
            be.putInt("z", pos.getZ());
            be.putString("id", "DUMMY");
            c.setBlockEntityNbt(be);
        }
        return previous;
    }

    private static Object invokeName(String name, Object[] args) {
        return switch (name) {
            case "getSeed" -> VanillaState.seed;
            case "getMinY" -> VanillaState.minY;
            case "getMinSectionY" -> minSectionY();
            case "getMaxY" -> VanillaState.minY + VanillaState.height - 1;
            case "getMaxSectionY" -> maxSectionY();
            case "getSectionsCount" -> sectionsCount();
            case "getSectionIndex" -> args != null && args.length >= 1 && args[0] instanceof Integer y
                    ? SectionPos.blockToSectionCoord(y) - minSectionY() : 0;
            case "getSectionIndexFromSectionY" -> args != null && args.length >= 1
                    && args[0] instanceof Integer sy ? sy - minSectionY() : 0;
            case "getSectionYFromSectionIndex" -> args != null && args.length >= 1
                    && args[0] instanceof Integer idx ? idx + minSectionY() : 0;
            case "isInsideBuildHeight" -> {
                if (args != null && args.length >= 1) {
                    int y = args[0] instanceof BlockPos pos ? pos.getY()
                            : args[0] instanceof Integer iy ? iy : VanillaState.minY;
                    yield insideBuildHeight(y);
                }
                yield false;
            }
            case "isOutsideBuildHeight" -> {
                if (args != null && args.length >= 1) {
                    int y = args[0] instanceof BlockPos pos ? pos.getY()
                            : args[0] instanceof Integer iy ? iy : VanillaState.minY;
                    yield !insideBuildHeight(y);
                }
                yield false;
            }
            case "getHeight" -> {
                if (args != null && args.length == 0) {
                    yield VanillaState.height;
                }
                if (args != null && args.length >= 3 && args[0] instanceof Heightmap.Types type
                        && args[1] instanceof Integer x && args[2] instanceof Integer z) {
                    yield levelHeight(type, x, z);
                }
                if (args != null && args.length >= 2 && args[0] instanceof Heightmap.Types type
                        && args[1] instanceof BlockPos pos) {
                    yield levelHeight(type, pos.getX(), pos.getZ());
                }
                yield 0;
            }
            case "anyHeightMatches" -> {
                if (args != null && args.length >= 7 && args[0] instanceof Heightmap.Types type
                        && args[1] instanceof Integer minX && args[2] instanceof Integer minZ
                        && args[3] instanceof Integer maxX && args[4] instanceof Integer maxZ
                        && args[5] instanceof Integer minY && args[6] instanceof Integer maxY) {
                    yield anyHeightMatches(type, minX, minZ, maxX, maxZ, minY, maxY);
                }
                yield false;
            }
            case "ensureCanWrite" -> args != null && args.length >= 1 && args[0] instanceof BlockPos pos
                    && workingChunk(pos.getX(), pos.getZ()) != null;
            case "getSeaLevel" -> VanillaState.generator.getSeaLevel();
            case "registryAccess" -> VanillaState.access;
            case "dimensionType" -> VanillaState.dimensionType;
            case "enabledFeatures" -> FeatureFlagSet.of();
            case "getRandom" -> VanillaState.worldgenRegionRandom != null
                    ? VanillaState.worldgenRegionRandom : RandomSource.create();
            case "getLevelData" -> VanillaState.levelData;
            case "getLightEngine" -> VanillaState.lightEngine;
            case "getBlockTicks", "getFluidTicks" -> VanillaState.noopTicks;
            case "getCurrentDifficultyAt" -> new DifficultyInstance(Difficulty.NORMAL, 0L, 0L, 0.0f);
            case "getChunk", "getChunkForLighting" -> {
                if (args != null && args.length >= 2 && args[0] instanceof Integer x
                        && args[1] instanceof Integer z) {
                    ChunkAccess c = VanillaState.chunks.get(ChunkPos.pack(x, z));
                    yield c != null ? c : VanillaState.region.getChunk(x, z);
                }
                if (args != null && args.length >= 1 && args[0] instanceof BlockPos pos) {
                    int x = SectionPos.blockToSectionCoord(pos.getX());
                    int z = SectionPos.blockToSectionCoord(pos.getZ());
                    ChunkAccess c = VanillaState.chunks.get(ChunkPos.pack(x, z));
                    yield c != null ? c : VanillaState.region.getChunk(x, z);
                }
                yield null;
            }
            case "hasChunk" -> args != null && args.length >= 2
                    && VanillaState.chunks.containsKey(ChunkPos.pack((Integer) args[0], (Integer) args[1]));
            case "getBlockState" -> {
                if (args != null && args.length >= 1 && args[0] instanceof BlockPos pos) {
                    ChunkAccess c = workingChunk(pos.getX(), pos.getZ());
                    if (c != null) {
                        yield c.getBlockState(pos);
                    }
                }
                yield net.minecraft.world.level.block.Blocks.AIR.defaultBlockState();
            }
            case "isEmptyBlock" -> {
                if (args != null && args.length >= 1 && args[0] instanceof BlockPos pos) {
                    ChunkAccess c = workingChunk(pos.getX(), pos.getZ());
                    yield c == null || c.getBlockState(pos).isAir();
                }
                yield true;
            }
            case "getFluidState" -> {
                if (args != null && args.length >= 1 && args[0] instanceof BlockPos pos) {
                    ChunkAccess c = workingChunk(pos.getX(), pos.getZ());
                    if (c != null) {
                        yield c.getFluidState(pos);
                    }
                }
                yield net.minecraft.world.level.material.Fluids.EMPTY.defaultFluidState();
            }
            case "setBlock" -> {
                if (args != null && args.length >= 3 && args[0] instanceof BlockPos pos
                        && args[1] instanceof net.minecraft.world.level.block.state.BlockState state
                        && Boolean.TRUE.equals(invokeName("ensureCanWrite", new Object[] { pos }))) {
                    int flags = args[2] instanceof Integer f ? f : 3;
                    setBlockState(new Object[] { pos, state, flags });
                    yield true;
                }
                yield false;
            }
            case "setBlockState" -> setBlockState(args);
            case "getUncachedBiome" -> {
                if (args != null && args.length >= 3) {
                    int x = (Integer) args[0], y = (Integer) args[1], z = (Integer) args[2];
                    ChunkAccess c = workingChunk(x, z);
                    if (c != null) {
                        yield c.getBiome(x, y, z);
                    }
                }
                yield VanillaState.access.lookupOrThrow(Registries.BIOME)
                        .get(Identifier.withDefaultNamespace("plains")).orElseThrow();
            }
            case "getBiome" -> {
                if (args != null && args.length >= 1 && args[0] instanceof BlockPos pos) {
                    yield invokeName("getUncachedBiome", new Object[] { pos.getX(), pos.getY(), pos.getZ() });
                }
                yield VanillaState.access.lookupOrThrow(Registries.BIOME)
                        .get(Identifier.withDefaultNamespace("plains")).orElseThrow();
            }
            case "getEntities", "players" -> List.of();
            case "isEmpty" -> false;
            case "isClientSide" -> false;
            default -> null;
        };
    }

    private static final class VanillaState {
        static long seed;
        static int minY;
        static int height;
        static ChunkGenerator generator;
        static DimensionType dimensionType;
        static net.minecraft.world.level.LevelHeightAccessor heightAccessor;
        static RegistryAccess.Frozen access;
        static LevelData levelData;
        static LevelLightEngine lightEngine;
        static net.minecraft.server.level.WorldGenRegion region;
        static RandomSource worldgenRegionRandom;
        static net.minecraft.world.ticks.LevelTickAccess<Object> noopTicks;
        static final Map<Long, ChunkAccess> chunks = new java.util.concurrent.ConcurrentHashMap<>();
    }

    /** WorldGenRegion 的轻量替身：只覆写 buildTerrain 雕刻阶段用到的 getChunk。 */
    public static final class DummyRegion extends WorldGenRegion {
        private PalettedContainerFactory factory;
        private LevelHeightAccessor heightAccessor;
        private NoiseBiomeResolver biomeResolver;

        private DummyRegion() {
            super(null, null, null, null);
        }

        void init(PalettedContainerFactory factory,
                  LevelHeightAccessor heightAccessor,
                  NoiseBiomeResolver biomeResolver) {
            this.factory = factory;
            this.heightAccessor = heightAccessor;
            this.biomeResolver = biomeResolver;
            this.lazyCache = new java.util.concurrent.ConcurrentHashMap<>();
        }

        private Map<Long, ChunkAccess> lazyCache;

        @Override
        public ChunkAccess getChunk(int cx, int cz) {
            long key = ChunkPos.pack(cx, cz);
            ChunkAccess existing = VanillaState.chunks.get(key);
            if (existing != null) {
                return existing;
            }
            if (lazyCache.size() > 1024) {
                lazyCache.clear();
            }
            return lazyCache.computeIfAbsent(key, ignored -> {
                ProtoChunk chunk = new ProtoChunk(
                        new ChunkPos(cx, cz), UpgradeData.EMPTY, heightAccessor, factory, null);
                chunk.fillNoiseBiomesFromNoise(factory, biomeResolver);
                chunk.setPersistedStatus(ChunkStatus.BIOMES);
                return chunk;
            });
        }
    }

    private static Path tmpDir() {
        try {
            return Files.createTempDirectory("qexed-vanilla-oracle");
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    private static <T> T allocateUnsafe(Class<T> type) throws Exception {
        Field field = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        field.setAccessible(true);
        sun.misc.Unsafe unsafe = (sun.misc.Unsafe) field.get(null);
        @SuppressWarnings("unchecked")
        T instance = (T) unsafe.allocateInstance(type);
        return instance;
    }

    private static CompoundTag writeChunkNbt(
            ChunkAccess chunk,
            PalettedContainerFactory factory,
            LevelLightEngine lightEngine,
            boolean includeLight) {
        CompoundTag root = new CompoundTag();
        net.minecraft.nbt.NbtUtils.addCurrentDataVersion(root);
        ChunkPos pos = chunk.getPos();
        root.putInt("xPos", pos.x());
        root.putInt("yPos", chunk.getMinY() >> 4);
        root.putInt("zPos", pos.z());
        root.putLong("LastUpdate", 0L);
        root.putLong("InhabitedTime", 0L);
        root.putString("status", "minecraft:full");
        if (includeLight && chunk.isLightCorrect()) {
            root.putBoolean("isLightOn", true);
        }

        CompoundTag heightmaps = new CompoundTag();
        for (Heightmap.Types type : List.of(
                Heightmap.Types.WORLD_SURFACE,
                Heightmap.Types.OCEAN_FLOOR,
                Heightmap.Types.MOTION_BLOCKING,
                Heightmap.Types.MOTION_BLOCKING_NO_LEAVES)) {
            Heightmap hm = chunk.getHeightmap(type);
            if (hm != null) {
                heightmaps.putLongArray(type.getSerializationKey(), hm.getRawData());
            }
        }
        root.put("Heightmaps", heightmaps);

        ListTag sections = new ListTag();
        LevelChunkSection[] secs = chunk.getSections();
        com.mojang.serialization.Codec<net.minecraft.world.level.chunk.PalettedContainer<net.minecraft.world.level.block.state.BlockState>>
                bsCodec = factory.blockStatesContainerCodec();
        com.mojang.serialization.Codec<net.minecraft.world.level.chunk.PalettedContainerRO<Holder<Biome>>> biomeCodec =
                factory.biomeContainerCodec();
        LayerLightEventListener blockListener = lightEngine.getLayerListener(LightLayer.BLOCK);
        LayerLightEventListener skyListener = lightEngine.getLayerListener(LightLayer.SKY);
        for (int i = 0; i < secs.length; i++) {
            int sy = chunk.getSectionYFromSectionIndex(i);
            LevelChunkSection sec = secs[i];
            SectionPos sectionPos = SectionPos.of(pos, sy);
            CompoundTag st = new CompoundTag();
            st.putByte("Y", (byte) sy);
            st.store("block_states", bsCodec, sec.getStates());
            st.store("biomes", biomeCodec, sec.getBiomes());
            if (includeLight) {
                DataLayer bl = blockListener.getDataLayerData(sectionPos);
                DataLayer sl = skyListener.getDataLayerData(sectionPos);
                if (bl != null) {
                    st.putByteArray("BlockLight", bl.getData());
                }
                if (sl != null) {
                    st.putByteArray("SkyLight", sl.getData());
                }
            }
            if (st.size() > 1) {
                sections.add(st);
            }
        }
        root.put("sections", sections);
        return root;
    }

    private static HolderSet<Structure> resolveStructureSet(
            HolderLookup.Provider lookup, RegistryAccess.Frozen access, String raw) {
        Registry<Structure> registry = access.lookupOrThrow(Registries.STRUCTURE);
        String name = raw.startsWith("minecraft:") ? raw.substring("minecraft:".length()) : raw;
        Identifier id = Identifier.tryParse(name);
        if (id == null || !id.getNamespace().equals("minecraft")) {
            id = Identifier.withDefaultNamespace(name);
        }
        Optional<Holder.Reference<Structure>> single = registry.get(id);
        if (single.isPresent()) {
            return HolderSet.direct(single.get());
        }
        TagKey<Structure> tag = TagKey.create(Registries.STRUCTURE, id);
        Optional<HolderSet.Named<Structure>> named = lookup.lookupOrThrow(Registries.STRUCTURE)
                .get(tag);
        if (named.isPresent()) {
            return named.get();
        }
        throw new IllegalArgumentException("unknown structure/tag: " + raw);
    }

    /** 复刻原版 ChunkGenerator.findNearestMapStructure 的定位算法（无磁盘世界）。 */
    private static BlockPos locate(
            ChunkGenerator generator,
            ChunkGeneratorStructureState state,
            StructureManager structureManager,
            StructureTemplateManager templateManager,
            StructureCheck check,
            HolderLookup.Provider lookup,
            RegistryAccess.Frozen access,
            String raw,
            ChunkPos origin) {
        HolderSet<Structure> set = resolveStructureSet(lookup, access, raw);
        BlockPos originPos = new BlockPos(origin.getMinBlockX(), 0, origin.getMinBlockZ());
        BlockPos bestPos = null;
        double bestDist = Double.MAX_VALUE;

        PalettedContainerFactory factory = PalettedContainerFactory.create(access);
        for (Holder<Structure> holder : set) {
            for (StructurePlacement placement : state.getPlacementsForStructure(holder)) {
                List<ChunkPos> candidates = new ArrayList<>();
                if (placement instanceof ConcentricRingsStructurePlacement rings) {
                    List<ChunkPos> ring = state.getRingPositionsFor(rings);
                    if (ring == null) {
                        continue;
                    }
                    candidates.addAll(ring);
                } else if (placement instanceof RandomSpreadStructurePlacement spread) {
                    int spacing = spread.spacing();
                    int radius = 8;
                    for (int dx = -radius; dx <= radius; dx++) {
                        for (int dz = -radius; dz <= radius; dz++) {
                            candidates.add(spread.getPotentialStructureChunk(
                                    VanillaState.seed, origin.x() + dx * spacing, origin.z() + dz * spacing));
                        }
                    }
                } else {
                    continue;
                }
                for (ChunkPos candidate : candidates) {
                    StructureCheckResult res = check.checkStart(candidate, holder.value(), placement, false);
                    if (res != StructureCheckResult.START_PRESENT) {
                        if (res == StructureCheckResult.CHUNK_LOAD_NEEDED) {
                            // 与原版 ChunkStatusTasks.generateStructureStarts 相同：当场生成该候选区块的 StructureStart。
                            ProtoChunk candidateChunk = new ProtoChunk(
                                    candidate, UpgradeData.EMPTY, VanillaState.heightAccessor, factory, null);
                            generator.createStructures(lookup, state, structureManager,
                                    candidateChunk, templateManager, Level.OVERWORLD).join();
                            net.minecraft.world.level.levelgen.structure.StructureStart start =
                                    structureManager.getStartForStructure(holder.value(), candidateChunk);
                            if (start != null && !start.getPieces().isEmpty()) {
                                if (start.canBeReferenced()) {
                                    structureManager.addReference(start);
                                }
                                BlockPos p = placement.getLocatePos(start.getChunkPos());
                                double dist = p.distSqr(originPos);
                                if (bestPos == null || dist < bestDist) {
                                    bestDist = dist;
                                    bestPos = p;
                                }
                            }
                        }
                        continue;
                    }
                    BlockPos p = placement.getLocatePos(candidate);
                    double dist = p.distSqr(originPos);
                    if (bestPos == null || dist < bestDist) {
                        bestDist = dist;
                        bestPos = p;
                    }
                }
            }
        }
        return bestPos;
    }

    public static void main(String[] args) throws Exception {
        if (args.length < 4) {
            throw new IllegalArgumentException(
                    "usage: VanillaChunkDump <seed> <cx> <cz> <outNbtPath> [locateStruct]");
        }
        long seed = Long.parseLong(args[0]);
        int cx = Integer.parseInt(args[1]);
        int cz = Integer.parseInt(args[2]);
        Path out = Path.of(args[3]);
        String locateStruct = args.length >= 5 ? args[4] : null;

        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();

        VanillaState.seed = seed;
        Executor direct = Runnable::run;
        try (JarFile jar = findJoinedJar();
                CloseableResourceManager resources = new net.minecraft.server.packs.resources
                        .MultiPackResourceManager(PackType.SERVER_DATA, List.of(new VanillaJarPack(jar)))) {
            LayeredRegistryAccess<RegistryLayer> layers = RegistryLayer.createRegistryAccess();
            List<net.minecraft.core.Registry.PendingTags<?>> pendingTags =
                    net.minecraft.tags.TagLoader.loadTagsForExistingRegistries(
                            resources, layers.getLayer(RegistryLayer.STATIC));
            List<HolderLookup.RegistryLookup<?>> staticLookups =
                    net.minecraft.tags.TagLoader.buildUpdatedLookups(
                            layers.getAccessForLoading(RegistryLayer.WORLD), pendingTags);
            RegistryAccess.Frozen worldRegistries = net.minecraft.resources.RegistryDataLoader
                    .load(resources, staticLookups,
                            net.minecraft.resources.RegistryDataLoader.WORLD_REGISTRIES, direct)
                    .join();
            layers = layers.replaceFrom(RegistryLayer.WORLD, worldRegistries);
            List<HolderLookup.RegistryLookup<?>> dimLookups = java.util.stream.Stream
                    .concat(staticLookups.stream(), worldRegistries.listRegistries()).toList();
            RegistryAccess.Frozen dimensionRegistries = net.minecraft.resources.RegistryDataLoader
                    .load(resources, dimLookups,
                            net.minecraft.resources.RegistryDataLoader.DIMENSION_REGISTRIES, direct)
                    .join();
            layers = layers.replaceFrom(RegistryLayer.DIMENSIONS, dimensionRegistries);
            ReloadableServerRegistries.LoadResult loaded = ReloadableServerRegistries
                    .reload(layers, pendingTags, resources, direct)
                    .join();
            layers = loaded.layers();
            // 对应原版 ReloadableServerResources.updateComponentsAndStaticRegistryTags()：
            // 把数据包 tag 绑定到 BuiltInRegistries 静态注册表（高度图 / 矿物_rule_test 依赖）。
            pendingTags.forEach(net.minecraft.core.Registry.PendingTags::apply);
            RegistryAccess.Frozen access = layers.compositeAccess();
            VanillaState.access = access;
            Map<net.minecraft.resources.ResourceKey<? extends net.minecraft.core.Registry<?>>,
                    HolderLookup.RegistryLookup<?>> registryLookups = new HashMap<>();
            access.listRegistries().forEach(r -> registryLookups.put(r.key(), r));
            staticLookups.forEach(r -> registryLookups.put(r.key(), r));
            HolderLookup.Provider lookup = HolderLookup.Provider.create(registryLookups.values().stream());

            Holder<net.minecraft.world.level.levelgen.presets.WorldPreset> presetHolder = lookup
                    .lookupOrThrow(Registries.WORLD_PRESET)
                    .getOrThrow(WorldPresets.NORMAL);
            LevelStem stem = presetHolder.value().createWorldDimensions()
                    .get(LevelStem.OVERWORLD).orElseThrow();
            DimensionType dimType = stem.type().value();
            ChunkGenerator generator = stem.generator();
            if (!(generator instanceof NoiseBasedChunkGenerator)) {
                throw new IllegalStateException("normal overworld generator is not NoiseBasedChunkGenerator");
            }
            LevelHeightAccessor heightAccessor = LevelHeightAccessor.create(dimType.minY(), dimType.height());
            VanillaState.generator = generator;
            VanillaState.dimensionType = dimType;
            VanillaState.heightAccessor = heightAccessor;
            VanillaState.minY = dimType.minY();
            VanillaState.height = dimType.height();

            RandomState randomState = RandomState.createForGenerator(
                    lookup.lookupOrThrow(Registries.NOISE), seed, generator, heightAccessor);
            WorldOptions options = new WorldOptions(seed, true, false);
            PalettedContainerFactory factory = PalettedContainerFactory.create(access);

            Object levelProxy = proxy(net.minecraft.world.level.WorldGenLevel.class, (p, m, a) -> {
                if (m.getDeclaringClass() == Object.class) {
                    return switch (m.getName()) {
                        case "toString" -> "VanillaChunkDump.WorldGenLevelProxy";
                        case "hashCode" -> System.identityHashCode(p);
                        case "equals" -> p == a[0];
                        default -> defaultValue(m.getReturnType());
                    };
                }
                Object value = invokeName(m.getName(), a);
                if (value != null) {
                    return value;
                }
                if (m.isDefault()) {
                    return InvocationHandler.invokeDefault(p, m, a);
                }
                return defaultValue(m.getReturnType());
            });
            VanillaState.noopTicks = (net.minecraft.world.ticks.LevelTickAccess<Object>) proxy(
                    net.minecraft.world.ticks.LevelTickAccess.class,
                    (p, m, a) -> defaultValue(m.getReturnType()));
            VanillaState.levelData = (LevelData) proxy(LevelData.class, (p, m, a) -> {
                if (m.getName().equals("getDifficulty")) {
                    return Difficulty.NORMAL;
                }
                if (m.getName().startsWith("get")) {
                    return defaultValue(m.getReturnType());
                }
                return null;
            });

            ChunkScanAccess scanAccess = (ChunkScanAccess) proxy(ChunkScanAccess.class, (p, m, a) ->
                    m.getName().equals("scanChunk") || m.getName().equals("scanStructures")
                            ? CompletableFuture.completedFuture(null)
                            : defaultValue(m.getReturnType()));
            com.mojang.datafixers.DataFixer fixer = net.minecraft.util.datafix.DataFixers.getDataFixer();
            ChunkStructureScanner scanner = new ChunkStructureScanner(
                    scanAccess, lookup, seed, fixer, Level.OVERWORLD, Optional.empty());
            Path tempLevel = tmpDir();
            net.minecraft.world.level.storage.LevelStorageSource storageSource =
                    new net.minecraft.world.level.storage.LevelStorageSource(tempLevel, tempLevel, null, fixer);
            var storageCtor = net.minecraft.world.level.storage.LevelStorageSource.LevelStorageAccess.class
                    .getDeclaredConstructor(net.minecraft.world.level.storage.LevelStorageSource.class,
                            String.class, Path.class);
            storageCtor.setAccessible(true);
            net.minecraft.world.level.storage.LevelStorageSource.LevelStorageAccess storage =
                    storageCtor.newInstance(storageSource, "vanilla-oracle", tempLevel.resolve("world"));
            StructureTemplateManager templateManager = new StructureTemplateManager(
                    resources, storage, fixer, BuiltInRegistries.BLOCK);
            StructureCheck structureCheck = new StructureCheck(
                    scanAccess, lookup, templateManager, Level.OVERWORLD, generator, randomState,
                    heightAccessor, generator.getBiomeSource(), seed, fixer);
            StructureManager structureManager = new StructureManager(
                    (net.minecraft.world.level.LevelAccessor) levelProxy, options, structureCheck);

            DummyRegion region = allocateUnsafe(DummyRegion.class);
            NoiseBiomeResolver fallbackResolver = generator.getBiomeSource().createResolver(
                    randomState.createClimateSampler(SamplerContext.builder().build()));
            region.init(factory, heightAccessor, fallbackResolver);
            VanillaState.region = region;

            ChunkGeneratorStructureState structureState = generator.createState(
                    lookup.lookupOrThrow(Registries.STRUCTURE_SET), randomState, seed);
            structureState.ensureStructuresGenerated();

            CompoundTag targetNbt = generateChunkNbt(
                    cx, cz, generator, randomState, structureManager, structureState, templateManager,
                    lookup, factory, heightAccessor, levelProxy, region, fallbackResolver);
            Files.createDirectories(out.toAbsolutePath().getParent());
            NbtIo.write(targetNbt, out);
            System.out.println("QEXED_ORACLE_CHUNK:seed=" + seed + ",cx=" + cx + ",cz=" + cz + ",path=" + out);

            if (locateStruct != null) {
                BlockPos located = locate(generator, structureState, structureManager, templateManager,
                        structureCheck, lookup, access, locateStruct, new ChunkPos(cx, cz));
                if (located == null) {
                    System.out.println("QEXED_ORACLE_LOCATE:null");
                    return;
                }
                int lcx = SectionPos.blockToSectionCoord(located.getX());
                int lcz = SectionPos.blockToSectionCoord(located.getZ());
                System.out.println("QEXED_ORACLE_LOCATE:{\"structure\":\"" + locateStruct
                        + "\",\"x\":" + located.getX() + ",\"z\":" + located.getZ()
                        + ",\"cx\":" + lcx + ",\"cz\":" + lcz + "}");
                CompoundTag locatedNbt = generateChunkNbt(
                        lcx, lcz, generator, randomState, structureManager, structureState,
                        templateManager, lookup, factory, heightAccessor, levelProxy, region,
                        fallbackResolver);
                Path locateOut = Path.of(out.toString() + ".locate.nbt");
                NbtIo.write(locatedNbt, locateOut);
                System.out.println("QEXED_ORACLE_LOCATE_CHUNK:path=" + locateOut);
            }
        }
    }

    /** 生成中心区块及其 ±2 邻域，返回含光照的原版 26.4.1 区块 NBT。 */
    private static CompoundTag generateChunkNbt(
            int cx,
            int cz,
            ChunkGenerator generator,
            RandomState randomState,
            StructureManager structureManager,
            ChunkGeneratorStructureState structureState,
            StructureTemplateManager templateManager,
            HolderLookup.Provider lookup,
            PalettedContainerFactory factory,
            LevelHeightAccessor heightAccessor,
            Object levelProxy,
            DummyRegion region,
            NoiseBiomeResolver fallbackResolver) {
        Map<Long, ChunkAccess> chunks = VanillaState.chunks;
        chunks.clear();
        List<ChunkAccess> working = new ArrayList<>();
        for (int dx = -PADDING; dx <= PADDING; dx++) {
            for (int dz = -PADDING; dz <= PADDING; dz++) {
                ChunkPos pos = new ChunkPos(cx + dx, cz + dz);
                ProtoChunk chunk = new ProtoChunk(pos, UpgradeData.EMPTY, heightAccessor, factory, null);
                chunks.put(pos.pack(), chunk);
                working.add(chunk);
            }
        }

        // 1) 噪声生物群系（4x4x4 quart 分辨率）
        for (ChunkAccess chunk : working) {
            generator.createNoiseBiomes(randomState, Blender.empty(), (ProtoChunk) chunk, factory).join();
        }

        // 2) 生物群系上采样到方块分辨率（复制原版 makeNoiseBiomeResolver 的邻域读取）
        NoiseBiomeResolver noiseResolver = (qx, qy, qz) -> {
            ProtoChunk c = (ProtoChunk) chunks.get(ChunkPos.pack(
                    QuartPos.toSection(qx), QuartPos.toSection(qz)));
            Holder<Biome> biome = c != null && c.getNoiseBiomeChunk() != null
                    ? c.getNoiseBiomeChunk().getNoiseBiome(qx, qy, qz)
                    : null;
            return biome != null ? biome : fallbackResolver.getNoiseBiome(qx, qy, qz);
        };
        for (ChunkAccess chunk : working) {
            generator.createBiomes(noiseResolver, randomState, chunk).join();
            ((ProtoChunk) chunk).setPersistedStatus(ChunkStatus.BIOMES);
        }

        // 3) 地形 + 雕刻
        for (ChunkAccess chunk : working) {
            Set<Holder<Biome>> biomes = chunk.collectBiomesInPalette(new ObjectOpenHashSet<>());
            generator.buildTerrain(
                    chunk, Blender.empty(), randomState, structureManager, region, biomes).join();
        }
        // 对应原版 ChunkStatusTasks.lambda$buildTerrain$0：在 FEATURES 之前 prime 高度图，
        // 否则 OreFeature.anyHeightMatches(SurfaceType.OCEAN_FLOOR_WG) 恒为 false。
        for (ChunkAccess chunk : working) {
            Heightmap.primeHeightmaps(chunk, ChunkStatus.FINAL_HEIGHTMAPS);
            Heightmap.copyHeightmap(chunk, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.WORLD_SURFACE_WG);
            Heightmap.copyHeightmap(chunk, Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.OCEAN_FLOOR_WG);
        }

        // 4) 结构起始点 + 生物群系特征装饰（原版 FEATURES 阶段）
        for (ChunkAccess chunk : working) {
            generator.createStructures(lookup, structureState, structureManager,
                    chunk, templateManager, Level.OVERWORLD).join();
        }
        var regionRandomFactory = randomState.getOrCreateRandomFactory(
                Identifier.withDefaultNamespace("worldgen_region_random"));
        for (ChunkAccess chunk : working) {
            // 与 WorldGenRegion 一致：每个中心区块有独立的 worldgen_region_random 流。
            VanillaState.worldgenRegionRandom = regionRandomFactory.at(chunk.getPos().getWorldPosition());
            generator.applyBiomeDecoration(
                    (net.minecraft.world.level.WorldGenLevel) levelProxy, chunk, structureManager);
        }
        VanillaState.worldgenRegionRandom = null;

        // 5) 原版光照引擎（block_light / sky_light）
        LightChunkGetter getter = new LightChunkGetter() {
            @Override
            public LightChunk getChunkForLighting(int x, int z) {
                return (LightChunk) chunks.get(ChunkPos.pack(x, z));
            }

            @Override
            public net.minecraft.world.level.BlockGetter getLevel() {
                return (net.minecraft.world.level.BlockGetter) levelProxy;
            }
        };
        LevelLightEngine lightEngine = new LevelLightEngine(getter, true, true);
        VanillaState.lightEngine = lightEngine;
        for (ChunkAccess chunk : working) {
            chunk.initializeLightSources();
            ((ProtoChunk) chunk).setLightEngine(lightEngine);
            ChunkPos pos = chunk.getPos();
            lightEngine.setLightEnabled(pos, false);
            lightEngine.retainData(pos, false);
            LevelChunkSection[] secs = chunk.getSections();
            for (int i = 0; i < secs.length; i++) {
                if (!secs[i].hasOnlyAir()) {
                    lightEngine.updateSectionStatus(
                            SectionPos.of(pos, chunk.getSectionYFromSectionIndex(i)), false);
                }
            }
        }
        for (ChunkAccess chunk : working) {
            lightEngine.propagateLightSources(chunk.getPos());
        }
        int lightIterations = 0;
        int lightUpdates;
        do {
            lightUpdates = lightEngine.runLightUpdates();
            if (++lightIterations > 4096) {
                throw new IllegalStateException("light propagation did not converge");
            }
        } while (lightUpdates > 0 || lightEngine.hasLightWork());
        for (ChunkAccess chunk : working) {
            chunk.setLightCorrect(true);
            ((ProtoChunk) chunk).setPersistedStatus(ChunkStatus.FULL);
        }
        return writeChunkNbt(chunks.get(new ChunkPos(cx, cz).pack()), factory, lightEngine, true);
    }
}
