import io.netty.buffer.*;
import io.netty.channel.embedded.EmbeddedChannel;
import java.security.Key;
import java.util.*;
import javax.crypto.spec.*;
import net.minecraft.SharedConstants;
import net.minecraft.network.*;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.handshake.*;
import net.minecraft.util.crypto.StreamCryptoUtils;

public class ProbePkt3 {
  static int pass = 0, fail = 0;
  static void check(String name, boolean ok, String detail) {
    if (ok) { pass++; System.out.println("PASS " + name + " " + detail); }
    else { fail++; System.out.println("FAIL " + name + " " + detail); }
  }
  static byte[] hex(String s) { return HexFormat.of().parseHex(s); }
  public static void main(String[] args) throws Exception {
    SharedConstants.tryDetectVersion();
    net.minecraft.server.Bootstrap.bootStrap();

    // 1. Varint21 frame codec
    EmbeddedChannel enc = new EmbeddedChannel(new Varint21LengthFieldPrepender());
    enc.writeOutbound(Unpooled.wrappedBuffer(hex("000102")));
    ByteBuf framed = enc.readOutbound();
    byte[] framedBytes = ByteBufUtil.getBytes(framed);
    check("FRAME_ENCODER", Arrays.equals(framedBytes, hex("03000102")), "hex=" + HexFormat.of().formatHex(framedBytes));
    EmbeddedChannel dec = new EmbeddedChannel(new Varint21FrameDecoder(null));
    dec.writeInbound(Unpooled.wrappedBuffer(framedBytes));
    ByteBuf unframed = dec.readInbound();
    check("FRAME_DECODER", unframed != null && Arrays.equals(ByteBufUtil.getBytes(unframed), hex("000102")),
      "remaining=" + (unframed == null ? -1 : unframed.readableBytes()));

    // 2. Compression codec (threshold 256)
    byte[] small = hex("00ff0102");
    EmbeddedChannel ce = new EmbeddedChannel(new CompressionEncoder(256));
    ce.writeOutbound(Unpooled.wrappedBuffer(small));
    byte[] cs = ByteBufUtil.getBytes(ce.readOutbound());
    check("COMPRESSION_ENCODER below-threshold", Arrays.equals(cs, hex("0000ff0102")), "hex=" + HexFormat.of().formatHex(cs));
    EmbeddedChannel cd = new EmbeddedChannel(new CompressionDecoder(256, true));
    cd.writeInbound(Unpooled.wrappedBuffer(cs));
    byte[] cds = ByteBufUtil.getBytes(cd.readInbound());
    check("COMPRESSION_DECODER below-threshold", Arrays.equals(cds, small), "hex=" + HexFormat.of().formatHex(cds));
    byte[] large = new byte[1024];
    Arrays.fill(large, (byte) 'A');
    EmbeddedChannel ce2 = new EmbeddedChannel(new CompressionEncoder(256));
    ce2.writeOutbound(Unpooled.wrappedBuffer(large));
    byte[] cl = ByteBufUtil.getBytes(ce2.readOutbound());
    EmbeddedChannel cd2 = new EmbeddedChannel(new CompressionDecoder(256, true));
    cd2.writeInbound(Unpooled.wrappedBuffer(cl));
    byte[] cdl = ByteBufUtil.getBytes(cd2.readInbound());
    check("COMPRESSION roundtrip above-threshold", Arrays.equals(cdl, large), "raw=" + large.length + " compressed=" + cl.length);
    System.out.println("CONSTANTS COMPRESSED_MAX=" + CompressionDecoder.MAXIMUM_COMPRESSED_LENGTH
      + " UNCOMPRESSED_MAX=" + CompressionDecoder.MAXIMUM_UNCOMPRESSED_LENGTH
      + " VARINT21_MAX_BYTES=" + Varint21LengthFieldPrepender.MAX_VARINT21_BYTES);

    // 3. Cipher (AES/CFB8/NoPadding) via StreamCryptoUtils + CipherEncoder/Decoder
    byte[] keyBytes = hex("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff");
    Key key = new SecretKeySpec(keyBytes, StreamCryptoUtils.STREAM_ALGORITHM_KEY_TYPE);
    IvParameterSpec iv = new IvParameterSpec(Arrays.copyOf(keyBytes, 16));
    javax.crypto.Cipher cEnc = StreamCryptoUtils.getCipher(javax.crypto.Cipher.ENCRYPT_MODE, key, iv);
    javax.crypto.Cipher cDec = StreamCryptoUtils.getCipher(javax.crypto.Cipher.DECRYPT_MODE, key, iv);
    EmbeddedChannel cipherEnc = new EmbeddedChannel(new CipherEncoder(cEnc));
    EmbeddedChannel cipherDec = new EmbeddedChannel(new CipherDecoder(cDec));
    byte[] plain = hex("008b06096c6f63616c686f737463dd02");
    cipherEnc.writeOutbound(Unpooled.wrappedBuffer(plain));
    byte[] ciphered = ByteBufUtil.getBytes(cipherEnc.readOutbound());
    cipherDec.writeInbound(Unpooled.wrappedBuffer(ciphered));
    byte[] deciphered = ByteBufUtil.getBytes(cipherDec.readInbound());
    check("CIPHER AES/CFB8 roundtrip", Arrays.equals(plain, deciphered) && !Arrays.equals(plain, ciphered),
      "alg=" + StreamCryptoUtils.STREAM_ALGORITHM + " len=" + ciphered.length);

    // 4. Full Netty pipeline: PacketEncoder + Varint21LengthFieldPrepender and reverse
    ProtocolInfo<ServerHandshakePacketListener> hs = HandshakeProtocols.SERVERBOUND;
    // outbound events travel tail -> head, so prepender must be added before PacketEncoder
    EmbeddedChannel out = new EmbeddedChannel(new Varint21LengthFieldPrepender(), new PacketEncoder<>(hs));
    ClientIntentionPacket pkt = new ClientIntentionPacket(779, "localhost", 25565, ClientIntent.LOGIN);
    out.writeOutbound(pkt);
    byte[] goldenFrame = hex("10008b06096c6f63616c686f737463dd02");
    byte[] wire = ByteBufUtil.getBytes(out.readOutbound());
    check("PIPELINE outbound handshake frame", Arrays.equals(wire, goldenFrame), "hex=" + HexFormat.of().formatHex(wire));
    EmbeddedChannel in = new EmbeddedChannel(new Varint21FrameDecoder(null), new PacketDecoder<>(hs));
    in.writeInbound(Unpooled.wrappedBuffer(goldenFrame));
    Packet<?> decoded = in.readInbound();
    check("PIPELINE inbound handshake frame", pkt.equals(decoded), "decoded=" + decoded);
    System.out.println("SUMMARY pass=" + pass + " fail=" + fail);
    if (fail > 0) System.exit(1);
  }
}
