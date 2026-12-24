import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.block.Block;
import java.io.PrintWriter;

public class DumpBlockClasses {
    public static void main(String[] a) throws Exception {
        net.minecraft.SharedConstants.tryDetectVersion();
        net.minecraft.server.Bootstrap.bootStrap();
        String out = a[0];
        StringBuilder sb = new StringBuilder("{\n");
        boolean first = true;
        for (Identifier id : BuiltInRegistries.BLOCK.keySet()) {
            Block b = BuiltInRegistries.BLOCK.getValue(id);
            String cls = b.getClass().getName();
            if (!first) sb.append(",\n");
            first = false;
            sb.append("  \"").append(id).append("\": \"").append(cls).append("\"");
        }
        sb.append("\n}\n");
        try (PrintWriter pw = new PrintWriter(out, "UTF-8")) { pw.print(sb); }
    }
}
