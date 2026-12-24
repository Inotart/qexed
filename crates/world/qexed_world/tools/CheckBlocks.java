import java.nio.file.*; import java.io.*; import java.util.zip.*;
import net.minecraft.nbt.*; import net.minecraft.server.Bootstrap;
public class CheckBlocks {
  public static void main(String[] a) throws Exception {
    net.minecraft.SharedConstants.tryDetectVersion(); Bootstrap.bootStrap();
    for (int i = 0; i < 6; i++) {
      Path p = Files.list(Path.of(a[0])).filter(x -> x.toString().endsWith(".nbt.z")).skip(i).findFirst().get();
      try (var dis = new DataInputStream(new InflaterInputStream(Files.newInputStream(p)))) {
        CompoundTag c = (CompoundTag) NbtIo.readUnnamedTag(dis, NbtAccounter.create(0x2000000L));
        System.out.println(p.getFileName() + " keys: " + new java.util.TreeSet<>(c.keySet()));
        if (c.contains("structures")) System.out.println("  structures: " + c.getCompoundOrEmpty("structures"));
        if (c.contains("Structures")) System.out.println("  Structures: " + c.getCompoundOrEmpty("Structures"));
      }
    }
  }
}
