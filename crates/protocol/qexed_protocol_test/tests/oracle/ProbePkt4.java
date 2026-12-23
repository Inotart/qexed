import io.netty.buffer.*;
import java.lang.reflect.*;
import java.util.*;
import java.util.function.Function;
import net.minecraft.SharedConstants;
import net.minecraft.core.*;
import net.minecraft.core.registries.*;
import net.minecraft.network.*;
import net.minecraft.network.ProtocolInfo.Details;
import net.minecraft.network.ProtocolInfo.DetailsProvider;
import net.minecraft.network.codec.IdDispatchCodec;
import net.minecraft.network.protocol.*;
import net.minecraft.network.protocol.configuration.*;
import net.minecraft.network.protocol.game.*;
import net.minecraft.network.protocol.handshake.*;
import net.minecraft.network.protocol.login.*;
import net.minecraft.network.protocol.status.*;

public class ProbePkt4 {
  static Field byIdF, toIdF, entryTypeF, entryCodecF;
  static {
    try {
      byIdF = IdDispatchCodec.class.getDeclaredField("byId"); byIdF.setAccessible(true);
      toIdF = IdDispatchCodec.class.getDeclaredField("toId"); toIdF.setAccessible(true);
      Class<?> entry = Class.forName("net.minecraft.network.codec.IdDispatchCodec$Entry");
      entryTypeF = entry.getDeclaredField("type"); entryTypeF.setAccessible(true);
      entryCodecF = entry.getDeclaredField("serializer"); entryCodecF.setAccessible(true);
    } catch (Exception e) { throw new RuntimeException(e); }
  }
  static Object[] getDetails(ProtocolInfo<?> info) {
    return new Object[] { info.id(), info.flow(), info.codec() };
  }
  @SuppressWarnings({"unchecked","rawtypes"})
  static void audit(String label, DetailsProvider template, Function<ByteBuf, ByteBuf> wrap, Object context) throws Exception {
    Details d = template.details();
    ProtocolInfo<?> info = context == null
      ? ((SimpleUnboundProtocol) template).bind(wrap)
      : ((UnboundProtocol) template).bind(wrap, context);
    IdDispatchCodec idc = (IdDispatchCodec) info.codec();
    List<?> byId = (List<?>) byIdF.get(idc);
    @SuppressWarnings("unchecked")
    it.unimi.dsi.fastutil.objects.Object2IntMap<Object> toId =
      (it.unimi.dsi.fastutil.objects.Object2IntMap<Object>) toIdF.get(idc);
    Map<Integer, PacketType<?>> fromDetails = new LinkedHashMap<>();
    int[] mismatch = new int[5]; // count, idOrder, typeMismatch, flowMismatch, toIdMismatch
    d.listPackets((pt, id) -> {
      fromDetails.put(id, pt);
      if (pt.flow() != d.flow()) mismatch[3]++;
    });
    int n = fromDetails.size();
    for (int i = 0; i < byId.size(); i++) {
      Object e = byId.get(i);
      PacketType<?> pt = (PacketType<?>) entryTypeF.get(e);
      Object ser = entryCodecF.get(e);
      if (ser == null) mismatch[4]++;
      if (!Objects.equals(fromDetails.get(i), pt)) mismatch[1]++;
      if (toId.getInt(pt) != i) mismatch[2]++;
    }
    boolean ok = byId.size() == n && fromDetails.size() == n && mismatch[1] == 0 && mismatch[2] == 0
      && mismatch[3] == 0 && mismatch[4] == 0 && d.id() == info.id() && d.flow() == info.flow();
    System.out.println((ok ? "PASS " : "FAIL ") + label + " phase=" + d.id() + " flow=" + d.flow()
      + " count=" + n + " byId=" + byId.size() + " idOrderMismatch=" + mismatch[1]
      + " toIdMismatch=" + mismatch[2] + " flowMismatch=" + mismatch[3] + " nullCodecs=" + mismatch[4]
      + " contiguous=" + (fromDetails.keySet().stream().mapToInt(Integer::intValue).max().orElse(-1) == n - 1));
    if (!ok) System.exit(1);
  }

  @SuppressWarnings("unchecked")
  public static void main(String[] args) throws Exception {
    SharedConstants.tryDetectVersion();
    net.minecraft.server.Bootstrap.bootStrap();
    RegistryAccess.Frozen access = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
    Function<ByteBuf, ByteBuf> id = b -> b;
    Function<ByteBuf, ByteBuf> friendly = FriendlyByteBuf::new;
    Function<ByteBuf, ByteBuf> reg = b -> new RegistryFriendlyByteBuf(b, access);
    GameProtocols.Context ctx = new GameProtocols.Context() {
      public boolean hasInfiniteMaterials() { return true; }
      public boolean canUseCommandBlocks() { return true; }
    };
    audit("HandshakeProtocols.SERVERBOUND_TEMPLATE", HandshakeProtocols.SERVERBOUND_TEMPLATE, friendly, null);
    audit("StatusProtocols.SERVERBOUND_TEMPLATE", StatusProtocols.SERVERBOUND_TEMPLATE, id, null);
    audit("StatusProtocols.CLIENTBOUND_TEMPLATE", StatusProtocols.CLIENTBOUND_TEMPLATE, friendly, null);
    audit("LoginProtocols.SERVERBOUND_TEMPLATE", LoginProtocols.SERVERBOUND_TEMPLATE, friendly, null);
    audit("LoginProtocols.CLIENTBOUND_TEMPLATE", LoginProtocols.CLIENTBOUND_TEMPLATE, friendly, null);
    audit("ConfigurationProtocols.SERVERBOUND_TEMPLATE", ConfigurationProtocols.SERVERBOUND_TEMPLATE, friendly, null);
    audit("ConfigurationProtocols.CLIENTBOUND_TEMPLATE", ConfigurationProtocols.CLIENTBOUND_TEMPLATE, friendly, null);
    audit("GameProtocols.SERVERBOUND_TEMPLATE", GameProtocols.SERVERBOUND_TEMPLATE, reg, ctx);
    audit("GameProtocols.CLIENTBOUND_TEMPLATE", GameProtocols.CLIENTBOUND_TEMPLATE, reg, null);

    // unknown packet id behavior
    IdDispatchCodec hs = (IdDispatchCodec) HandshakeProtocols.SERVERBOUND.codec();
    boolean threw = false;
    try { hs.decode(Unpooled.wrappedBuffer(new byte[] { 99 })); }
    catch (Exception e) { threw = e.getClass().getSimpleName().equals("DecoderException") && e.getMessage().contains("unknown packet id"); }
    System.out.println((threw ? "PASS " : "FAIL ") + "UNKNOWN_ID decode throws DecoderException");
    if (!threw) System.exit(1);
  }
}
