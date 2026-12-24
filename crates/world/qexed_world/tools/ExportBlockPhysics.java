import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.material.Fluids;

/** Exports per-blockstate physics flags from vanilla BlockState methods. */
public final class ExportBlockPhysics {
    private static final Direction[] DIRS = {
        Direction.DOWN, Direction.UP, Direction.NORTH, Direction.SOUTH, Direction.WEST, Direction.EAST
    };

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        Path out = Path.of(args[0]);
        Files.createDirectories(out.getParent());

        BlockGetter dummyLevel = new BlockGetter() {
            @Override public net.minecraft.world.level.block.entity.BlockEntity getBlockEntity(BlockPos pos) { return null; }
            @Override public BlockState getBlockState(BlockPos pos) { return net.minecraft.world.level.block.Blocks.AIR.defaultBlockState(); }
            @Override public FluidState getFluidState(BlockPos pos) { return Fluids.EMPTY.defaultFluidState(); }
            @Override public int getMinY() { return -64; }
            @Override public int getHeight() { return 384; }
        };

        int maxId = 0;
        for (Block b : BuiltInRegistries.BLOCK) {
            for (BlockState st : b.getStateDefinition().getPossibleStates()) {
                maxId = Math.max(maxId, Block.BLOCK_STATE_REGISTRY.getId(st));
            }
        }
        int[] flags = new int[maxId + 1];
        BlockPos pos = new BlockPos(0, 64, 0);
        for (Block b : BuiltInRegistries.BLOCK) {
            for (BlockState st : b.getStateDefinition().getPossibleStates()) {
                int id = Block.BLOCK_STATE_REGISTRY.getId(st);
                int f = 0;
                if (st.isSolid()) f |= 1;
                if (st.canBeReplaced()) f |= 2;
                if (!st.getFluidState().isEmpty()) f |= 4;
                if (st.isAir()) f |= 8;
                if (st.isCollisionShapeFullBlock(dummyLevel, pos)) f |= 16;
                if (!st.getCollisionShape(dummyLevel, pos).isEmpty()) f |= (1 << 11);
                for (int d = 0; d < DIRS.length; d++) {
                    if (st.isFaceSturdy(dummyLevel, pos, DIRS[d])) f |= (1 << (5 + d));
                }
                flags[id] = f;
            }
        }
        StringBuilder sb = new StringBuilder("{\n  \"flags\": [");
        for (int i = 0; i < flags.length; i++) {
            if (i > 0) sb.append(',');
            sb.append(flags[i]);
        }
        sb.append("]\n}\n");
        Files.writeString(out, sb.toString(), StandardCharsets.UTF_8);
        System.out.println("exported block physics flags for " + flags.length + " states -> " + out);
    }
}
