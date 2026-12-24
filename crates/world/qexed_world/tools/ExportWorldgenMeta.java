import com.mojang.datafixers.util.Pair;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Executor;
import java.util.stream.Collectors;
import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.HolderSet;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.WorldLoader;
import net.minecraft.server.packs.repository.PackRepository;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.CloseableResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.world.level.WorldDataConfiguration;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeSource;
import net.minecraft.world.level.biome.FeatureSorter;
import net.minecraft.world.level.dimension.LevelStem;
import net.minecraft.world.level.levelgen.GenerationStep;
import net.minecraft.world.level.levelgen.WorldDimensions;
import net.minecraft.world.level.levelgen.placement.PlacedFeature;
import net.minecraft.world.level.levelgen.presets.WorldPreset;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureSet;
import net.minecraft.world.level.levelgen.structure.TerrainAdjustment;

/** Exports vanilla registry iteration order and FeatureSorter results for 26.4.1. */
public final class ExportWorldgenMeta {
    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("usage: ExportWorldgenMeta <out_dir>");
        }
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Path out = Path.of(args[0]);
        Files.createDirectories(out);

        PackRepository repo = ServerPacksSource.createVanillaTrustedRepository();
        Pair<WorldDataConfiguration, CloseableResourceManager> packRes =
            new WorldLoader.PackConfig(repo, WorldDataConfiguration.DEFAULT, false, false).createResourceManager();
        try (CloseableResourceManager resources = packRes.getSecond()) {
            LayeredRegistryAccess<RegistryLayer> initialLayers = RegistryLayer.createRegistryAccess();
            List<Registry.PendingTags<?>> staticLayerTags =
                TagLoader.loadTagsForExistingRegistries(resources, initialLayers.getLayer(RegistryLayer.STATIC));
            RegistryAccess.Frozen worldLoadContext = initialLayers.getAccessForLoading(RegistryLayer.WORLD);
            List<HolderLookup.RegistryLookup<?>> worldContextRegistries =
                TagLoader.buildUpdatedLookups(worldLoadContext, staticLayerTags);
            Executor executor = Runnable::run;
            RegistryAccess.Frozen worldRegs = RegistryDataLoader
                .load(resources, worldContextRegistries, RegistryDataLoader.WORLD_REGISTRIES, executor)
                .get();

            // 1. Structure registry order + step + type + terrain adjustment + biome set/tag.
            Registry<Structure> structureRegistry = worldRegs.lookupOrThrow(Registries.STRUCTURE);
            StringBuilder sb = new StringBuilder("{\n  \"structures\": [\n");
            List<Structure> structures = structureRegistry.stream().collect(Collectors.toList());
            for (int i = 0; i < structures.size(); i++) {
                Structure s = structures.get(i);
                ResourceKey<Structure> key = structureRegistry.getResourceKey(s).orElseThrow();
                GenerationStep.Decoration step = s.step();
                String biomeSpec;
                HolderSet<Biome> biomes = s.biomes();
                if (biomes instanceof HolderSet.Named<Biome> named) {
                    biomeSpec = "{\"tag\": \"" + named.key().location().toString() + "\"}";
                } else {
                    List<String> ids = new ArrayList<>();
                    for (Holder<Biome> b : biomes) {
                        ids.add("\"" + biomeKey(b).toString() + "\"");
                    }
                    biomeSpec = "{\"values\": [" + String.join(", ", ids) + "]}";
                }
                TerrainAdjustment ta = s.terrainAdaptation();
                sb.append("    {\"id\": \"").append(key.identifier()).append("\", ")
                  .append("\"step\": ").append(step.ordinal()).append(", ")
                  .append("\"step_name\": \"").append(step.name()).append("\", ")
                  .append("\"type\": \"").append(BuiltInRegistries.STRUCTURE_TYPE.getKey(s.type())).append("\", ")
                  .append("\"terrain_adjustment\": \"").append(ta == null ? "NONE" : ta.name()).append("\", ")
                  .append("\"biomes\": ").append(biomeSpec).append("}");
                sb.append(i + 1 < structures.size() ? ",\n" : "\n");
            }
            sb.append("  ]\n}\n");
            Files.writeString(out.resolve("structures_ordered.json"), sb.toString(), StandardCharsets.UTF_8);

            // 2. Structure set lookup listElements order.
            Registry<StructureSet> ssReg = worldRegs.lookupOrThrow(Registries.STRUCTURE_SET);
            List<String> ssIds = ssReg.listElements()
                .map(h -> ssReg.getResourceKey(h.value()).orElseThrow().identifier().toString())
                .collect(Collectors.toList());
            Files.writeString(
                out.resolve("structure_sets_ordered.json"),
                "{\"structure_sets\": [" + ssIds.stream().map(id -> "\"" + id + "\"").collect(Collectors.joining(", ")) + "]}\n",
                StandardCharsets.UTF_8);

            // 3. FeatureSorter per world preset + dimension, exactly as ChunkGenerator builds it.
            Registry<WorldPreset> presetReg = worldRegs.lookupOrThrow(Registries.WORLD_PRESET);
            StringBuilder meta = new StringBuilder("{\n  \"presets\": {\n");
            List<ResourceKey<WorldPreset>> presetKeys = List.of(
                ResourceKey.create(Registries.WORLD_PRESET, Identifier.parse("minecraft:normal")),
                ResourceKey.create(Registries.WORLD_PRESET, Identifier.parse("minecraft:flat")),
                ResourceKey.create(Registries.WORLD_PRESET, Identifier.parse("minecraft:amplified")),
                ResourceKey.create(Registries.WORLD_PRESET, Identifier.parse("minecraft:large_biomes")),
                ResourceKey.create(Registries.WORLD_PRESET, Identifier.parse("minecraft:single_biome_surface"))
            );
            List<String> presetEntries = new ArrayList<>();
            for (ResourceKey<WorldPreset> pk : presetKeys) {
                WorldPreset preset = presetReg.getValue(pk);
                if (preset == null) continue;
                WorldDimensions dims = preset.createWorldDimensions();
                List<String> dimEntries = new ArrayList<>();
                for (Map.Entry<ResourceKey<LevelStem>, LevelStem> e : dims.dimensions().entrySet()) {
                    String dimName = e.getKey().identifier().toString();
                    BiomeSource bs = e.getValue().generator().getBiomeSource();
                    List<Holder<Biome>> possible = List.copyOf(bs.possibleBiomes());
                    List<FeatureSorter.StepFeatureData> steps = FeatureSorter.buildFeaturesPerStep(
                        possible, b -> b.value().getGenerationSettings().features(), true);
                    StringBuilder js = new StringBuilder("{\"possible_biomes\": [");
                    for (int i = 0; i < possible.size(); i++) {
                        js.append("\"").append(biomeKey(possible.get(i)).toString()).append("\"");
                        if (i + 1 < possible.size()) js.append(", ");
                    }
                    js.append("], \"steps\": [");
                    for (int s = 0; s < steps.size(); s++) {
                        js.append("[");
                        List<PlacedFeature> feats = steps.get(s).features();
                        for (int i = 0; i < feats.size(); i++) {
                            PlacedFeature f = feats.get(i);
                            Identifier fid = worldRegs.lookupOrThrow(Registries.PLACED_FEATURE).getKey(f);
                            js.append("{\"index\": ").append(i).append(", \"id\": \"").append(fid).append("\"}");
                            if (i + 1 < feats.size()) js.append(", ");
                        }
                        js.append("]");
                        if (s + 1 < steps.size()) js.append(", ");
                    }
                    js.append("], \"structure_sets\": [");
                    // possibleStructureSets for normal-like state: listElements filtered by hasBiomesForStructureSet
                    List<String> possSS = ssReg.listElements()
                        .filter(h -> {
                            for (StructureSet.StructureSelectionEntry entry : h.value().structures()) {
                                for (Holder<Biome> b : entry.structure().value().biomes()) {
                                    if (possible.contains(b)) return true;
                                }
                            }
                            return false;
                        })
                        .map(h -> "\"" + ssReg.getResourceKey(h.value()).orElseThrow().identifier().toString() + "\"")
                        .collect(Collectors.toList());
                    js.append(String.join(", ", possSS)).append("]}");
                    dimEntries.add("\"" + dimName + "\": " + js);
                }
                presetEntries.add("\"" + pk.identifier() + "\": {\n" + String.join(",\n", dimEntries) + "\n    }");
            }
            meta.append(String.join(",\n", presetEntries)).append("\n  }\n}\n");
            Files.writeString(out.resolve("feature_sorter.json"), meta.toString(), StandardCharsets.UTF_8);
            System.out.println("exported structures=" + structures.size() + ", presets=" + presetEntries.size());
        }
    }

    private static Identifier biomeKey(Holder<Biome> b) {
        return b.unwrapKey().map(k -> k.identifier()).orElse(Identifier.parse("minecraft:unknown"));
    }
}
