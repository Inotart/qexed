package qexed.headless;

import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.game.ClientboundBlockChangedAckPacket;
import net.minecraft.network.protocol.game.ClientboundBlockUpdatePacket;
import net.minecraft.network.protocol.game.ClientboundChunkBatchFinishedPacket;
import net.minecraft.network.protocol.game.ClientboundChunkBatchStartPacket;
import net.minecraft.network.protocol.game.ClientboundContainerSetContentPacket;
import net.minecraft.network.protocol.game.ClientboundGameEventPacket;
import net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerAbilitiesPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerPositionPacket;
import net.minecraft.network.protocol.game.ClientboundSetDefaultSpawnPositionPacket;
import net.minecraft.network.protocol.game.ClientboundSetHealthPacket;
import net.minecraft.network.protocol.game.ClientboundSetHeldSlotPacket;
import net.minecraft.server.Bootstrap;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Map;

/**
 * 用 26.4.1 官方映射 codec 逐字节校验 qexed_play_world 生成的 779 基准帧。
 * 用法：VerifyPlayPacket <packet-name> <binary-file>
 */
public final class VerifyPlayPacket {
    private static Map<String, StreamCodec<RegistryFriendlyByteBuf, ?>> codecs() {
        Map<String, StreamCodec<RegistryFriendlyByteBuf, ?>> codecs = new HashMap<>();
        put(codecs, "level_chunk_with_light", ClientboundLevelChunkWithLightPacket.STREAM_CODEC);
        put(codecs, "block_update", ClientboundBlockUpdatePacket.STREAM_CODEC);
        put(codecs, "block_changed_ack", ClientboundBlockChangedAckPacket.STREAM_CODEC);
        put(codecs, "chunk_batch_start", ClientboundChunkBatchStartPacket.STREAM_CODEC);
        put(codecs, "chunk_batch_finished", ClientboundChunkBatchFinishedPacket.STREAM_CODEC);
        put(codecs, "container_set_content", ClientboundContainerSetContentPacket.STREAM_CODEC);
        put(codecs, "game_event", ClientboundGameEventPacket.STREAM_CODEC);
        put(codecs, "player_abilities", ClientboundPlayerAbilitiesPacket.STREAM_CODEC);
        put(codecs, "player_position", ClientboundPlayerPositionPacket.STREAM_CODEC);
        put(codecs, "set_default_spawn_position", ClientboundSetDefaultSpawnPositionPacket.STREAM_CODEC);
        put(codecs, "set_health", ClientboundSetHealthPacket.STREAM_CODEC);
        put(codecs, "set_held_slot", ClientboundSetHeldSlotPacket.STREAM_CODEC);
        return codecs;
    }

    @SuppressWarnings("unchecked")
    private static void put(Map<String, StreamCodec<RegistryFriendlyByteBuf, ?>> map,
                            String name, StreamCodec<?, ?> codec) {
        map.put(name, (StreamCodec<RegistryFriendlyByteBuf, ?>) codec);
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 2) {
            throw new IllegalArgumentException("usage: VerifyPlayPacket <packet-name> <binary-file>");
        }
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        // 离线无数据包环境下为内嵌物品 Holder 绑定空组件映射，使 ItemStack.OPTIONAL_STREAM_CODEC 可解码。
        for (Holder.Reference<?> ref : BuiltInRegistries.ITEM.holders()) {
            ref.bindComponents(DataComponentMap.EMPTY);
        }
        StreamCodec<RegistryFriendlyByteBuf, ?> codec = codecs().get(args[0]);
        if (codec == null) {
            throw new IllegalArgumentException("unknown packet: " + args[0]);
        }
        byte[] bytes = Files.readAllBytes(Path.of(args[1]));
        ByteBuf raw = Unpooled.wrappedBuffer(bytes);
        RegistryFriendlyByteBuf buf = new RegistryFriendlyByteBuf(
                raw, RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY));
        Object packet = codec.decode(buf);
        if (buf.readableBytes() != 0) {
            throw new IllegalStateException("trailing bytes: " + buf.readableBytes());
        }
        System.out.println("VERIFIED:" + args[0] + ":" + bytes.length + "B:" + packet);
    }
}
