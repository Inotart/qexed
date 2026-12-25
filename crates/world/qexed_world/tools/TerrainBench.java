import java.util.*;
import java.util.function.Predicate;
import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.core.IdMapper;
import net.minecraft.core.registries.Registries;
import net.minecraft.data.registries.VanillaRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.*;
import net.minecraft.world.level.biome.*;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.chunk.*;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.*;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.densityfunction.SamplerContext;
import net.minecraft.world.level.levelgen.presets.WorldPresets;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureStart;

/** 26.4.1 mapped jar. Match World.generate_chunk, not FEATURES, lighting, storage or networking. */
public final class TerrainBench {
    public static void main(String[] args) {
        long seed = Long.parseLong(args[0]);
        int warmup = Integer.parseInt(args[1]), count = Integer.parseInt(args[2]);
        int x = Integer.parseInt(args[3]), z = Integer.parseInt(args[4]);
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var registries = VanillaRegistries.createWorldLookup();
        var biomes = registries.lookupOrThrow(Registries.BIOME);
        var ids = new IdMapper<Holder<Biome>>();
        biomes.listElements().forEach(ids::add);
        var factory = new PalettedContainerFactory(Strategy.createForBlockStates(Block.BLOCK_STATE_REGISTRY),
                Blocks.AIR.defaultBlockState(), null, biomes.getOrThrow(Biomes.PLAINS),
                Strategy.createForNoiseBiomes(ids), null, Strategy.createForBiomes(ids), null);
        var generator = WorldPresets.getNormalOverworld(registries).generator();
        var height = LevelHeightAccessor.create(-64, 384);
        var state = RandomState.createForGenerator(registries.lookupOrThrow(Registries.NOISE), seed, generator, height);
        var structures = new StructureManager(null, new WorldOptions(seed, false, false), null) {
            @Override public List<StructureStart> startsForStructure(int x, int z, Predicate<Structure> filter) {
                return List.of();
            }
        };
        double[] elapsed = new double[count];
        long heights = 0;
        for (int i = -warmup; i < count; i++) {
            int cx = x + Math.floorMod(i, 16), cz = z + Math.floorDiv(i, 16);
            long start = System.nanoTime();
            var chunk = new ProtoChunk(new ChunkPos(cx, cz), UpgradeData.EMPTY, height, factory, null);
            // Standalone chunk: include the one-quart halo instead of requiring 8 precomputed neighbours.
            var ctx = SamplerContext.builder().enableCaches().build();
            var source = generator.getBiomeSource().createResolverForChunk(state.createClimateSampler(ctx),
                    cx * 4 - 1, -17, cz * 4 - 1, 6, 98, 6);
            chunk.fillBiomes(new CachedChunkBiomeResolver(chunk, source, BiomeManager.obfuscateSeed(seed)));
            chunk.setPersistedStatus(ChunkStatus.BIOMES);
            generator.buildTerrain(chunk, Blender.empty(), state, structures, null,
                    chunk.collectBiomesInPalette(new HashSet<>())).join();
            Heightmap.primeHeightmaps(chunk, ChunkStatus.FINAL_HEIGHTMAPS);
            Heightmap.copyHeightmap(chunk, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.WORLD_SURFACE_WG);
            Heightmap.copyHeightmap(chunk, Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.OCEAN_FLOOR_WG);
            if (i >= 0) {
                elapsed[i] = (System.nanoTime() - start) / 1e6;
                heights += chunk.getHeight(Heightmap.Types.WORLD_SURFACE, 0, 0);
            }
        }
        Arrays.sort(elapsed);
        double mean = Arrays.stream(elapsed).average().orElseThrow();
        System.out.printf(Locale.ROOT, "Vanilla n=%d mean=%.3fms p50=%.3fms p95=%.3fms chunks/s=%.2f heights=%d%n",
                count, mean, elapsed[count/2], elapsed[count*95/100], 1000/mean, heights);
    }
}
