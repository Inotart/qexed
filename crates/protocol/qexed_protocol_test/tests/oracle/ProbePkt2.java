import io.netty.buffer.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import net.minecraft.SharedConstants;
import net.minecraft.core.*;
import net.minecraft.core.registries.*;
import net.minecraft.network.*;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.chat.Component;
import net.minecraft.network.protocol.*;
import net.minecraft.network.protocol.common.*;
import net.minecraft.network.protocol.configuration.*;
import net.minecraft.network.protocol.game.*;
import net.minecraft.network.protocol.handshake.*;
import net.minecraft.network.protocol.login.*;
import net.minecraft.network.protocol.status.*;
import net.minecraft.resources.*;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.storage.LevelData;

public class ProbePkt2 {
  static int pass = 0, fail = 0;
  static RegistryAccess.Frozen access;

  static void check(String label, boolean ok, String detail) {
    if (ok) { pass++; System.out.println("PASS " + label + " " + detail); }
    else { fail++; System.out.println("FAIL " + label + " " + detail); }
  }

  // Full protocol-level roundtrip: packet ID + payload via ProtocolInfo.codec()
  static <T extends PacketListener> void roundtrip(String label, ProtocolInfo<T> info, Packet<?> p) {
    StreamCodec<ByteBuf, Packet<? super T>> codec = info.codec();
    ByteBuf buf = Unpooled.buffer();
    codec.encode(buf, (Packet<? super T>) p);
    byte[] bytes = ByteBufUtil.getBytes(buf);
    Packet<? super T> decoded = codec.decode(buf);
    boolean rem = buf.readableBytes() == 0;
    boolean type = decoded != null && decoded.type().equals(p.type());
    ByteBuf re = Unpooled.buffer();
    codec.encode(re, decoded);
    boolean bytesEqual = Arrays.equals(bytes, ByteBufUtil.getBytes(re));
    boolean equals = p.equals(decoded);
    boolean isRecord = p.getClass().isRecord();
    check(label, rem && type && bytesEqual && (!isRecord || equals),
      "id=" + idOf(info, p.type()) + " bytes=" + bytes.length + " rem=" + buf.readableBytes()
      + " typeOk=" + type + " byteExact=" + bytesEqual + " equals=" + equals + " record=" + isRecord
      + " hex=" + HexFormat.of().formatHex(bytes));
  }

  static int idOf(ProtocolInfo<?> info, PacketType<?> pt) {
    int[] r = { -1 };
    info.codec();
    // Details via templates below not available here; use map from file if needed
    return r[0];
  }

  // Payload-only roundtrip via STREAM_CODEC, to check which ByteBuf type is required
  static <B extends ByteBuf, P extends Packet<?>> void codecRoundtrip(String label, StreamCodec<B, P> codec,
      java.util.function.Function<ByteBuf, B> wrap, P p) {
    B buf = wrap.apply(Unpooled.buffer());
    codec.encode(buf, p);
    byte[] bytes = ByteBufUtil.getBytes(buf);
    P decoded = codec.decode(buf);
    B re = wrap.apply(Unpooled.buffer());
    codec.encode(re, decoded);
    boolean ok = buf.readableBytes() == 0 && Arrays.equals(bytes, ByteBufUtil.getBytes(re))
      && (!p.getClass().isRecord() || p.equals(decoded));
    check(label, ok, "bytes=" + bytes.length + " rem=" + buf.readableBytes()
      + " equals=" + p.equals(decoded) + " hex=" + HexFormat.of().formatHex(bytes));
  }

  @SuppressWarnings("unchecked")
  public static void main(String[] args) throws Exception {
    long t0 = System.currentTimeMillis();
    SharedConstants.tryDetectVersion();
    net.minecraft.server.Bootstrap.bootStrap();
    access = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
    System.out.println("BOOTSTRAP_MS=" + (System.currentTimeMillis() - t0) + " registries=" + access.listRegistryKeys().count());

    ProtocolInfo<ServerHandshakePacketListener> hsSb = HandshakeProtocols.SERVERBOUND_TEMPLATE.bind(FriendlyByteBuf::new);
    ProtocolInfo<ServerStatusPacketListener> stSb = StatusProtocols.SERVERBOUND_TEMPLATE.bind(b -> b);
    ProtocolInfo<ClientStatusPacketListener> stCb = StatusProtocols.CLIENTBOUND_TEMPLATE.bind(FriendlyByteBuf::new);
    ProtocolInfo<ServerLoginPacketListener> lgSb = LoginProtocols.SERVERBOUND_TEMPLATE.bind(FriendlyByteBuf::new);
    ProtocolInfo<ClientLoginPacketListener> lgCb = LoginProtocols.CLIENTBOUND_TEMPLATE.bind(FriendlyByteBuf::new);
    ProtocolInfo<ServerConfigurationPacketListener> cfSb = ConfigurationProtocols.SERVERBOUND_TEMPLATE.bind(FriendlyByteBuf::new);
    ProtocolInfo<ClientConfigurationPacketListener> cfCb = ConfigurationProtocols.CLIENTBOUND_TEMPLATE.bind(FriendlyByteBuf::new);
    GameProtocols.Context ctx = new GameProtocols.Context() {
      public boolean hasInfiniteMaterials() { return true; }
      public boolean canUseCommandBlocks() { return true; }
    };
    ProtocolInfo<ServerGamePacketListener> gmSb = GameProtocols.SERVERBOUND_TEMPLATE.bind(
      b -> new RegistryFriendlyByteBuf(b, access), ctx);
    ProtocolInfo<ClientGamePacketListener> gmCb = GameProtocols.CLIENTBOUND_TEMPLATE.bind(
      b -> new RegistryFriendlyByteBuf(b, access));

    // --- handshake ---
    ClientIntentionPacket intention = new ClientIntentionPacket(779, "localhost", 25565, ClientIntent.LOGIN);
    roundtrip("HANDSHAKE/SB ClientIntentionPacket", hsSb, intention);
    codecRoundtrip("STREAM_CODEC ClientIntentionPacket (FriendlyByteBuf)", ClientIntentionPacket.STREAM_CODEC, FriendlyByteBuf::new, intention);

    // --- status ---
    roundtrip("STATUS/SB ServerboundStatusRequestPacket", stSb, ServerboundStatusRequestPacket.INSTANCE);
    ServerStatus status = new ServerStatus(Component.literal("Qexed"), Optional.of(new ServerStatus.Players(0, 20, List.of())),
      Optional.of(new ServerStatus.Version("26.4.1", 779)), Optional.empty(), false, Optional.empty());
    roundtrip("STATUS/CB ClientboundStatusResponsePacket", stCb, new ClientboundStatusResponsePacket(status));

    // --- login ---
    UUID uuid = UUID.fromString("12345678-1234-5678-9abc-def012345678");
    ServerboundHelloPacket hello = new ServerboundHelloPacket("Steve", uuid);
    roundtrip("LOGIN/SB ServerboundHelloPacket", lgSb, hello);
    codecRoundtrip("STREAM_CODEC ServerboundHelloPacket (FriendlyByteBuf)", ServerboundHelloPacket.STREAM_CODEC, FriendlyByteBuf::new, hello);
    roundtrip("LOGIN/CB ClientboundSetupCompressionPacket", lgCb, new ClientboundSetupCompressionPacket(256));

    // --- configuration ---
    roundtrip("CONFIG/CB ClientboundFinishConfigurationPacket", cfCb, ClientboundFinishConfigurationPacket.INSTANCE);
    roundtrip("CONFIG/SB ServerboundFinishConfigurationPacket", cfSb, ServerboundFinishConfigurationPacket.INSTANCE);
    ClientboundRegistryDataPacket regData = new ClientboundRegistryDataPacket(Registries.DAMAGE_TYPE, List.of());
    roundtrip("CONFIG/CB ClientboundRegistryDataPacket", cfCb, regData);
    codecRoundtrip("STREAM_CODEC ClientboundRegistryDataPacket (FriendlyByteBuf)", ClientboundRegistryDataPacket.STREAM_CODEC, FriendlyByteBuf::new, regData);

    // --- common (shared in config + play) ---
    roundtrip("CONFIG/CB ClientboundKeepAlivePacket", cfCb, new ClientboundKeepAlivePacket(123456789L));
    roundtrip("CONFIG/SB ServerboundKeepAlivePacket", cfSb, new ServerboundKeepAlivePacket(-42L));
    roundtrip("PLAY/CB ClientboundKeepAlivePacket (common)", gmCb, new ClientboundKeepAlivePacket(987654321L));
    roundtrip("PLAY/SB ServerboundKeepAlivePacket (common)", gmSb, new ServerboundKeepAlivePacket(-99L));

    // --- play clientbound (FriendlyByteBuf) ---
    var spawn = new ClientboundSetDefaultSpawnPositionPacket(LevelData.RespawnData.DEFAULT);
    roundtrip("PLAY/CB ClientboundSetDefaultSpawnPositionPacket", gmCb, spawn);
    codecRoundtrip("STREAM_CODEC ClientboundSetDefaultSpawnPositionPacket (FriendlyByteBuf)",
      ClientboundSetDefaultSpawnPositionPacket.STREAM_CODEC, FriendlyByteBuf::new, spawn);
    roundtrip("PLAY/CB ClientboundSetHealthPacket", gmCb, new ClientboundSetHealthPacket(20.0f, 19, 0.5f));

    // --- play clientbound (RegistryFriendlyByteBuf) ---
    var sysChat = new ClientboundSystemChatPacket(Component.literal("hello qexed"), false);
    roundtrip("PLAY/CB ClientboundSystemChatPacket", gmCb, sysChat);
    codecRoundtrip("STREAM_CODEC ClientboundSystemChatPacket (RegistryFriendlyByteBuf)",
      ClientboundSystemChatPacket.STREAM_CODEC, b -> new RegistryFriendlyByteBuf(b, access), sysChat);
    var setTime = new ClientboundSetTimePacket(6000L, Map.of());
    roundtrip("PLAY/CB ClientboundSetTimePacket", gmCb, setTime);
    roundtrip("PLAY/CB ClientboundUpdateTagsPacket (empty)", gmCb, new ClientboundUpdateTagsPacket(Map.of()));

    // --- play serverbound (FriendlyByteBuf) ---
    roundtrip("PLAY/SB ServerboundSetCarriedItemPacket", gmSb, new ServerboundSetCarriedItemPacket(3));
    codecRoundtrip("STREAM_CODEC ServerboundSetCarriedItemPacket (FriendlyByteBuf)",
      ServerboundSetCarriedItemPacket.STREAM_CODEC, FriendlyByteBuf::new, new ServerboundSetCarriedItemPacket(3));

    // --- play serverbound (RegistryFriendlyByteBuf + Context modifier) ---
    var creative = new ServerboundSetCreativeModeSlotPacket((short) 5, ItemStack.EMPTY);
    roundtrip("PLAY/SB ServerboundSetCreativeModeSlotPacket (ctx=true)", gmSb, creative);
    codecRoundtrip("STREAM_CODEC ServerboundSetCreativeModeSlotPacket (RegistryFriendlyByteBuf)",
      ServerboundSetCreativeModeSlotPacket.STREAM_CODEC, b -> new RegistryFriendlyByteBuf(b, access), creative);
    ProtocolInfo<ServerGamePacketListener> gmSbNoCreative = GameProtocols.SERVERBOUND_TEMPLATE.bind(
      b -> new RegistryFriendlyByteBuf(b, access), new GameProtocols.Context() {
        public boolean hasInfiniteMaterials() { return false; }
        public boolean canUseCommandBlocks() { return false; }
      });
    boolean skipped = false;
    try { gmSbNoCreative.codec().encode(Unpooled.buffer(), creative); }
    catch (SkipPacketEncoderException e) { skipped = "Not in creative mode".equals(e.getMessage()); }
    check("CTX_GATE ServerboundSetCreativeModeSlotPacket (ctx=false)", skipped, "SkipPacketEncoderException");

    // --- golden vectors (hand-built raw bytes -> decode -> encode -> byte equality) ---
    // handshake: packet id 0 + varint 779 (0x8B 0x06) + "localhost" (0x09 + ascii) + port 25565 (0x63 0xDD) + intention LOGIN (varint 2)
    byte[] goldenHandshake = hex("008b06096c6f63616c686f737463dd02");
    ByteBuf gh = Unpooled.wrappedBuffer(goldenHandshake);
    Packet<?> decHs = hsSb.codec().decode(gh);
    ByteBuf reHs = Unpooled.buffer(); hsSb.codec().encode(reHs, (Packet) decHs);
    check("GOLDEN HANDSHAKE/SB", decHs.equals(intention) && gh.readableBytes() == 0
      && Arrays.equals(goldenHandshake, ByteBufUtil.getBytes(reHs)),
      "decoded=" + decHs + " equals=" + decHs.equals(intention) + " rem=" + gh.readableBytes()
      + " byteExact=" + Arrays.equals(goldenHandshake, ByteBufUtil.getBytes(reHs)));

    // login serverbound hello: id 0 + varint 5 "Steve" + UUID
    byte[] goldenHello = hex("0005537465766512345678123456789abcdef012345678");
    ByteBuf ghe = Unpooled.wrappedBuffer(goldenHello);
    Packet<?> decHe = lgSb.codec().decode(ghe);
    ByteBuf reHe = Unpooled.buffer(); lgSb.codec().encode(reHe, (Packet) decHe);
    check("GOLDEN LOGIN/SB Hello", decHe.equals(hello) && ghe.readableBytes() == 0
      && Arrays.equals(goldenHello, ByteBufUtil.getBytes(reHe)),
      "decoded=" + decHe + " byteExact=" + Arrays.equals(goldenHello, ByteBufUtil.getBytes(reHe)));

    // login clientbound setup compression: id 3 + varint 256 (0x80 0x02)
    byte[] goldenCompression = hex("038002");
    ByteBuf gc = Unpooled.wrappedBuffer(goldenCompression);
    Packet<?> decC = lgCb.codec().decode(gc);
    ByteBuf reC = Unpooled.buffer(); lgCb.codec().encode(reC, (Packet) decC);
    check("GOLDEN LOGIN/CB SetupCompression", decC.equals(new ClientboundSetupCompressionPacket(256))
      && gc.readableBytes() == 0 && Arrays.equals(goldenCompression, ByteBufUtil.getBytes(reC)),
      "decoded=" + decC + " byteExact=" + Arrays.equals(goldenCompression, ByteBufUtil.getBytes(reC)));

    // status serverbound request: id 0
    byte[] goldenStatus = hex("00");
    ByteBuf gs = Unpooled.wrappedBuffer(goldenStatus);
    Packet<?> decS = stSb.codec().decode(gs);
    ByteBuf reS = Unpooled.buffer(); stSb.codec().encode(reS, (Packet) decS);
    check("GOLDEN STATUS/SB Request", decS == ServerboundStatusRequestPacket.INSTANCE
      && gs.readableBytes() == 0 && Arrays.equals(goldenStatus, ByteBufUtil.getBytes(reS)),
      "decoded=" + decS + " byteExact=" + Arrays.equals(goldenStatus, ByteBufUtil.getBytes(reS)));

    System.out.println("SUMMARY pass=" + pass + " fail=" + fail + " elapsed_ms=" + (System.currentTimeMillis() - t0));
    if (fail > 0) System.exit(1);
  }

  static byte[] hex(String s) { return HexFormat.of().parseHex(s); }
}
