import java.lang.reflect.*;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.network.*;
import net.minecraft.network.ProtocolInfo.Details;
import net.minecraft.network.ProtocolInfo.DetailsProvider;
import net.minecraft.network.protocol.*;

public class ProbePkt1 {
  static String[] PROTOCOL_CLASSES = {
    "net.minecraft.network.protocol.handshake.HandshakeProtocols",
    "net.minecraft.network.protocol.status.StatusProtocols",
    "net.minecraft.network.protocol.login.LoginProtocols",
    "net.minecraft.network.protocol.configuration.ConfigurationProtocols",
    "net.minecraft.network.protocol.game.GameProtocols",
  };
  static String[] TYPE_CLASSES = {
    "net.minecraft.network.protocol.handshake.HandshakePacketTypes",
    "net.minecraft.network.protocol.status.StatusPacketTypes",
    "net.minecraft.network.protocol.login.LoginPacketTypes",
    "net.minecraft.network.protocol.configuration.ConfigurationPacketTypes",
    "net.minecraft.network.protocol.common.CommonPacketTypes",
    "net.minecraft.network.protocol.cookie.CookiePacketTypes",
    "net.minecraft.network.protocol.ping.PingPacketTypes",
    "net.minecraft.network.protocol.game.GamePacketTypes",
  };

  public static void main(String[] args) throws Exception {
    long t0 = System.currentTimeMillis();
    SharedConstants.tryDetectVersion();
    System.out.println("version=" + SharedConstants.getCurrentVersion().id() + " protocol=" + SharedConstants.getProtocolVersion());
    net.minecraft.server.Bootstrap.bootStrap();
    System.out.println("bootstrap ms=" + (System.currentTimeMillis() - t0));

    // 1. enumerate all PacketType constants
    Map<PacketType<?>, String> allTypes = new LinkedHashMap<>();
    for (String cn : TYPE_CLASSES) {
      Class<?> c = Class.forName(cn);
      int n = 0;
      for (Field f : c.getDeclaredFields()) {
        if (Modifier.isStatic(f.getModifiers()) && f.getType() == PacketType.class) {
          PacketType<?> pt = (PacketType<?>) f.get(null);
          allTypes.put(pt, cn.substring(cn.lastIndexOf('.') + 1) + "." + f.getName());
          n++;
        }
      }
      System.out.println("TYPES " + cn.substring(cn.lastIndexOf('.') + 1) + "=" + n);
    }
    System.out.println("TOTAL_PACKETTYPE_FIELDS=" + allTypes.size());

    // 2. enumerate protocols / details
    Set<PacketType<?>> seenInProtocols = new HashSet<>();
    for (String cn : PROTOCOL_CLASSES) {
      Class<?> c = Class.forName(cn);
      for (Field f : c.getDeclaredFields()) {
        if (!Modifier.isStatic(f.getModifiers())) continue;
        Object v = f.get(null);
        Details d = null;
        if (v instanceof DetailsProvider dp) d = dp.details();
        else if (v instanceof ProtocolInfo<?> pi) {
          System.out.println("INFO " + cn.substring(cn.lastIndexOf('.') + 1) + "." + f.getName()
            + " phase=" + pi.id() + " flow=" + pi.flow() + " codec=" + pi.codec().getClass().getName());
          continue;
        }
        if (d == null) continue;
        final String phase = d.id().name();
        final String flow = d.flow().name();
        List<String> lines = new ArrayList<>();
        int[] ids = new int[4096]; Arrays.fill(ids, -1);
        int[] stat = new int[4]; // dupId, dupType, missingConst, count
        StringBuilder sb = new StringBuilder();
        d.listPackets((pt, id) -> {
          stat[3]++;
          if (id >= 0 && id < ids.length) { if (ids[id] != -1) stat[0]++; ids[id] = pt.hashCode(); }
          if (!seenInProtocols.add(pt)) stat[1]++;
          if (!allTypes.containsKey(pt)) stat[2]++;
          sb.append(phase).append('\t').append(flow).append('\t').append(id).append('\t')
            .append(pt.flow()).append('\t').append(pt.id()).append('\t')
            .append(allTypes.getOrDefault(pt, "NOT_IN_*PacketTypes")).append('\n');
        });
        System.out.println("PROTO " + cn.substring(cn.lastIndexOf('.') + 1) + "." + f.getName()
          + " phase=" + phase           + " flow=" + flow + " count=" + stat[3] + " dupId=" + stat[0]
          + " dupTypeAcrossProtocols=" + stat[1] + " missingFromPacketTypes=" + stat[2]
          + " codec=" + (v instanceof ProtocolInfo<?> pi2 ? pi2.codec().getClass().getSimpleName() : "unbound"));
        lines.add(sb.toString());
        java.nio.file.Files.writeString(java.nio.file.Path.of("map_" + cn.substring(cn.lastIndexOf('.') + 1) + "_" + f.getName() + ".tsv"), sb.toString());
      }
    }
    System.out.println("UNIQUE_PACKETTYPES_IN_PROTOCOLS=" + seenInProtocols.size());
    int unused = 0;
    for (PacketType<?> pt : allTypes.keySet()) if (!seenInProtocols.contains(pt)) { unused++; System.out.println("UNUSED " + allTypes.get(pt) + " " + pt); }
    System.out.println("UNUSED_PACKETTYPE_CONSTANTS=" + unused);
    System.out.println("ELAPSED_MS=" + (System.currentTimeMillis() - t0));
  }
}
