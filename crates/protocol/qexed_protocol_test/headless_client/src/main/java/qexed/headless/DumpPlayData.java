package qexed.headless;

import java.io.BufferedWriter;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;

import net.minecraft.SharedConstants;
import net.minecraft.core.IdMapper;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.Item;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.levelgen.Heightmap;

/**
 * 从官方映射的 26.4.1 原版客户端 jar 导出 Play 区块/交互所需的权威注册表 ID 表。
 * 输出目录由 argv[0] 指定，生成 block_states.tsv / items.tsv / biomes.tsv / heightmap_types.tsv。
 * 仅用于离线生成静态数据，不参与运行时反射。
 */
public final class DumpPlayData {
    private static String stateString(BlockState state) {
        String name = BuiltInRegistries.BLOCK.getKey(state.getBlock()).toString();
        List<String> props = new ArrayList<>();
        state.getValues().forEach(v -> props.add(v.property().getName() + "=" + v.valueName()));
        if (props.isEmpty()) {
            return name;
        }
        props.sort(Comparator.naturalOrder());
        return name + "[" + String.join(",", props) + "]";
    }

    private static void writeLines(Path out, List<String> lines) throws IOException {
        try (BufferedWriter w = Files.newBufferedWriter(out, StandardCharsets.UTF_8)) {
            for (String line : lines) {
                w.write(line);
                w.newLine();
            }
        }
        System.out.println("QEXED_DUMP:" + out.getFileName() + ":" + lines.size());
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("usage: DumpPlayData <out-dir>");
        }
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();

        Path dir = Path.of(args[0]);
        Files.createDirectories(dir);

        IdMapper<BlockState> states = Block.BLOCK_STATE_REGISTRY;
        List<String> blockLines = new ArrayList<>(states.size());
        for (int id = 0; id < states.size(); id++) {
            BlockState state = states.byId(id);
            if (state == null) {
                continue;
            }
            blockLines.add(id + "\t" + stateString(state));
        }
        writeLines(dir.resolve("block_states.tsv"), blockLines);

        List<String> itemLines = new ArrayList<>();
        for (int id = 0; id < BuiltInRegistries.ITEM.size(); id++) {
            Item item = BuiltInRegistries.ITEM.byId(id);
            if (item == null) {
                continue;
            }
            int blockStateId = -1;
            if (item instanceof BlockItem bi) {
                blockStateId = states.getId(bi.getBlock().defaultBlockState());
            }
            itemLines.add(id + "\t" + BuiltInRegistries.ITEM.getKey(item) + "\t" + blockStateId);
        }
        writeLines(dir.resolve("items.tsv"), itemLines);

        // 生物群系为动态注册表，ID 顺序取 779 官方配置快照 registries.json。
        // 此处只导出静态方块状态/物品/高度图类型。

        List<String> heightmapLines = new ArrayList<>();
        Heightmap.Types[] types = Heightmap.Types.values();
        for (int i = 0; i < types.length; i++) {
            heightmapLines.add(i + "\t" + types[i].name() + "\t" + (types[i].sendToClient() ? 1 : 0));
        }
        writeLines(dir.resolve("heightmap_types.tsv"), heightmapLines);
    }
}
