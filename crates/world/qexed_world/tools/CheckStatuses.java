import java.nio.file.*; import java.io.*; import java.util.*; import java.util.zip.*;
import net.minecraft.nbt.*; import net.minecraft.server.Bootstrap;
public class CheckStatuses {
  public static void main(String[] a) throws Exception {
    net.minecraft.SharedConstants.tryDetectVersion(); Bootstrap.bootStrap();
    for (String dim : List.of("overworld", "the_nether", "the_end")) {
      Path dir = Path.of(a[0], "dimensions", "minecraft", dim, "region");
      List<String> fulls = new ArrayList<>();
      if (!Files.isDirectory(dir)) continue;
      try (var stream = Files.list(dir)) {
        for (Path f : stream.filter(p -> p.toString().endsWith(".mca")).sorted().toList()) {
          try (RandomAccessFile raf = new RandomAccessFile(f.toFile(), "r")) {
            for (int i = 0; i < 1024; i++) {
              raf.seek(i * 4L);
              int off = (raf.readUnsignedByte() << 16) | (raf.readUnsignedByte() << 8) | raf.readUnsignedByte();
              if (off == 0) continue;
              raf.seek(off * 4096L);
              int len = raf.readInt(); int comp = raf.readUnsignedByte();
              byte[] b = new byte[len - 1]; raf.readFully(b);
              InputStream is = comp == 2 ? new InflaterInputStream(new ByteArrayInputStream(b)) : new GZIPInputStream(new ByteArrayInputStream(b));
              try (DataInputStream dis = new DataInputStream(is)) {
                CompoundTag c = (CompoundTag) NbtIo.readUnnamedTag(dis, NbtAccounter.create(0x2000000L));
                String s = c.getStringOr("status", "");
                if (s.equals("minecraft:full")) {
                  int palMax = 0;
                  for (Tag t : c.getListOrEmpty("sections")) {
                    if (t instanceof CompoundTag sc) palMax = Math.max(palMax, sc.getCompoundOrEmpty("block_states").getListOrEmpty("palette").size());
                  }
                  fulls.add("(" + c.getIntOr("xPos", -999) + "," + c.getIntOr("zPos", -999) + ":p" + palMax + ")");
                }
              }
            }
          }
        }
      }
      System.out.println(dim + " full(" + fulls.size() + "): " + String.join(" ", fulls.subList(0, Math.min(60, fulls.size()))));
    }
  }
}
