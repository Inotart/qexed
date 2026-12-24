import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.block.Block;
public class BlockClassNames {
    public static void main(String[] a) {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        String[] names = {"short_grass","tall_grass","fern","pink_petals","wildflowers","leaf_litter","crimson_roots","warped_roots","crimson_fungus","warped_fungus","pale_moss_carpet","moss_carpet","azalea","flowering_azalea","dandelion","allium","oak_sapling","firefly_bush","cactus","sugar_cane","mangrove_propagule","tall_dry_grass","short_dry_grass","snow","vine","glow_lichen","lily_pad","seagrass","kelp","dead_bush"};
        for (String n : names) {
            Block b = BuiltInRegistries.BLOCK.getValue(Identifier.parse("minecraft:" + n));
            System.out.println("CLS " + n + " = " + b.getClass().getName());
        }
    }
}
