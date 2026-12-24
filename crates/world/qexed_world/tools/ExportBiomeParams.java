import com.mojang.datafixers.util.Pair;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import net.minecraft.SharedConstants;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.Climate;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterList;

/** Exports the bootstrap-generated 26.4.1 multi-noise biome parameter lists. */
public final class ExportBiomeParams {
    private ExportBiomeParams() {}

    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("usage: ExportBiomeParams <output-directory>");
        }
        SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        Path outDir = Path.of(args[0]);
        Files.createDirectories(outDir);

        Map<MultiNoiseBiomeSourceParameterList.Preset, Climate.ParameterList<ResourceKey<Biome>>> presets =
            MultiNoiseBiomeSourceParameterList.knownPresets();
        for (MultiNoiseBiomeSourceParameterList.Preset preset : List.of(
                MultiNoiseBiomeSourceParameterList.Preset.OVERWORLD,
                MultiNoiseBiomeSourceParameterList.Preset.NETHER)) {
            Climate.ParameterList<ResourceKey<Biome>> parameters = presets.get(preset);
            if (parameters == null) {
                throw new IllegalStateException("missing bootstrap preset " + preset.id());
            }
            StringBuilder json = new StringBuilder("{\n  \"biomes\": [\n");
            List<Pair<Climate.ParameterPoint, ResourceKey<Biome>>> values = parameters.values();
            for (int i = 0; i < values.size(); i++) {
                Pair<Climate.ParameterPoint, ResourceKey<Biome>> entry = values.get(i);
                Climate.ParameterPoint p = entry.getFirst();
                json.append("    {\"parameters\": {\n");
                json.append("      \"temperature\": ").append(range(p.temperature())).append(",\n");
                json.append("      \"humidity\": ").append(range(p.humidity())).append(",\n");
                json.append("      \"continentalness\": ").append(range(p.continentalness())).append(",\n");
                json.append("      \"erosion\": ").append(range(p.erosion())).append(",\n");
                json.append("      \"depth\": ").append(range(p.depth())).append(",\n");
                json.append("      \"weirdness\": ").append(range(p.weirdness())).append(",\n");
                json.append("      \"offset\": ")
                    .append(String.format(Locale.ROOT, "%.9f", Climate.unquantizeCoord(p.offset())))
                    .append("\n    }, \"biome\": \"")
                    .append(entry.getSecond().identifier())
                    .append("\"}");
                if (i + 1 < values.size()) json.append(',');
                json.append('\n');
            }
            json.append("  ]\n}\n");
            String file = preset.id().getPath() + "_biomes.json";
            Path output = outDir.resolve(file);
            Files.writeString(output, json, StandardCharsets.UTF_8);
            System.out.println("wrote " + output + " entries=" + values.size());
        }
    }

    private static String range(Climate.Parameter p) {
        return "[" + String.format(Locale.ROOT, "%.9f", Climate.unquantizeCoord(p.min()))
            + ", " + String.format(Locale.ROOT, "%.9f", Climate.unquantizeCoord(p.max())) + "]";
    }
}
