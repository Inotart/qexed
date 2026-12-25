package qexed.headless;

import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.core.IdMap;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.Mth;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.Strategy;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Iterator;

/**
 * 用 26.4.1 官方映射的 `LevelChunkSection.read` 逐节解码 `qexed_play_world` 生成的
 * `level_chunk_with_light` 帧，捕获真实客户端才会触发的调色板/生物群系 ID 错误。
 * 用法：VerifyChunkSection <dir>
 */
public final class VerifyChunkSection {
    private static final int BIOME_COUNT = 68;

    private static final Holder<Biome> DUMMY_BIOME = Holder.direct((Biome) null);

    private record BiomeIdMap() implements IdMap<Holder<Biome>> {
        @Override
        public int getId(Holder<Biome> value) {
            return 0;
        }

        @Override
        public Holder<Biome> byId(int id) {
            return id >= 0 && id < BIOME_COUNT ? DUMMY_BIOME : null;
        }

        @Override
        public int size() {
            return BIOME_COUNT;
        }

        @Override
        public Iterator<Holder<Biome>> iterator() {
            return java.util.Collections.emptyIterator();
        }
    }

    public static PalettedContainerFactory factory() {
        return new PalettedContainerFactory(
                Strategy.createForBlockStates(Block.BLOCK_STATE_REGISTRY),
                Blocks.AIR.defaultBlockState(),
                null,
                DUMMY_BIOME,
                Strategy.createForNoiseBiomes(new BiomeIdMap()),
                null,
                Strategy.createForBiomes(new BiomeIdMap()),
                null);
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        int blockStates = Block.BLOCK_STATE_REGISTRY.size();
        System.out.println("REGISTRY block_states=" + blockStates
                + " global_bits=" + Mth.ceillog2(blockStates) + " biomes=" + BIOME_COUNT);
        PalettedContainerFactory factory = factory();
        Path dir = Path.of(args[0]);
        int verified = 0;
        try (var stream = Files.list(dir)) {
            for (Path file : stream.filter(p -> p.toString().contains("level_chunk_with_light") && p.toString().endsWith(".bin")).sorted().toList()) {
                byte[] bytes = Files.readAllBytes(file);
                ByteBuf raw = Unpooled.wrappedBuffer(bytes);
                RegistryFriendlyByteBuf buf = new RegistryFriendlyByteBuf(
                        raw, RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY));
                @SuppressWarnings("unchecked")
                StreamCodec<RegistryFriendlyByteBuf, ClientboundLevelChunkWithLightPacket> codec =
                        (StreamCodec<RegistryFriendlyByteBuf, ClientboundLevelChunkWithLightPacket>)
                                (StreamCodec<?, ?>) ClientboundLevelChunkWithLightPacket.STREAM_CODEC;
                ClientboundLevelChunkWithLightPacket packet = codec.decode(buf);
                if (buf.readableBytes() != 0) {
                    throw new IllegalStateException(file.getFileName() + ": trailing bytes " + buf.readableBytes());
                }
                FriendlyByteBuf chunkBuf = packet.chunkData().getReadBuffer();
                int sections = 0;
                while (chunkBuf.isReadable()) {
                    new LevelChunkSection(factory).read(chunkBuf);
                    sections++;
                }
                System.out.println("SECTIONS_VERIFIED:" + file.getFileName() + ":x=" + packet.x()
                        + ",z=" + packet.z() + ":sections=" + sections);
                verified++;
            }
        }
        System.out.println("VERIFIED_ALL_SECTIONS:" + verified);
    }
}
