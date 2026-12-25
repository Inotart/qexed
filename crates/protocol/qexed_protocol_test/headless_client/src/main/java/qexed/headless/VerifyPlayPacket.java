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
import net.minecraft.network.protocol.game.ClientboundContainerSetSlotPacket;
import net.minecraft.network.protocol.game.ClientboundForgetLevelChunkPacket;
import net.minecraft.network.protocol.game.ClientboundGameEventPacket;
import net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerAbilitiesPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerCombatKillPacket;
import net.minecraft.network.protocol.game.ClientboundPlayerPositionPacket;
import net.minecraft.network.protocol.game.ClientboundSetChunkCacheCenterPacket;
import net.minecraft.network.protocol.game.ClientboundSetChunkCacheRadiusPacket;
import net.minecraft.network.protocol.game.ClientboundSetCursorItemPacket;
import net.minecraft.network.protocol.game.ClientboundSetDefaultSpawnPositionPacket;
import net.minecraft.network.protocol.game.ClientboundSetExperiencePacket;
import net.minecraft.network.protocol.game.ClientboundSetHealthPacket;
import net.minecraft.network.protocol.game.ClientboundSetHeldSlotPacket;
import net.minecraft.network.protocol.game.ClientboundSystemChatPacket;
import net.minecraft.server.Bootstrap;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Map;

/**
 * 用 26.4.1 官方映射 codec 逐字节校验 qexed_play_world 生成的 779 基准帧。
 * 用法：VerifyPlayPacket <packet-name> <binary-file> 或 VerifyPlayPacket <dir>
 * 目录模式扫描 `<packet-name>__<seq>.bin` 文件并逐个校验。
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
        put(codecs, "forget_level_chunk", ClientboundForgetLevelChunkPacket.STREAM_CODEC);
        put(codecs, "game_event", ClientboundGameEventPacket.STREAM_CODEC);
        put(codecs, "player_abilities", ClientboundPlayerAbilitiesPacket.STREAM_CODEC);
        put(codecs, "player_position", ClientboundPlayerPositionPacket.STREAM_CODEC);
        put(codecs, "set_chunk_cache_center", ClientboundSetChunkCacheCenterPacket.STREAM_CODEC);
        put(codecs, "set_chunk_cache_radius", ClientboundSetChunkCacheRadiusPacket.STREAM_CODEC);
        put(codecs, "set_default_spawn_position", ClientboundSetDefaultSpawnPositionPacket.STREAM_CODEC);
        put(codecs, "set_health", ClientboundSetHealthPacket.STREAM_CODEC);
        put(codecs, "set_held_slot", ClientboundSetHeldSlotPacket.STREAM_CODEC);
        put(codecs, "container_set_slot", ClientboundContainerSetSlotPacket.STREAM_CODEC);
        put(codecs, "set_cursor_item", ClientboundSetCursorItemPacket.STREAM_CODEC);
        put(codecs, "set_experience", ClientboundSetExperiencePacket.STREAM_CODEC);
        put(codecs, "system_chat", ClientboundSystemChatPacket.STREAM_CODEC);
        put(codecs, "player_combat_kill", ClientboundPlayerCombatKillPacket.STREAM_CODEC);
        return codecs;
    }

    @SuppressWarnings("unchecked")
    private static void put(Map<String, StreamCodec<RegistryFriendlyByteBuf, ?>> map,
                            String name, StreamCodec<?, ?> codec) {
        map.put(name, (StreamCodec<RegistryFriendlyByteBuf, ?>) codec);
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        // 离线无数据包环境下为内嵌物品 Holder 绑定空组件映射，使 ItemStack.OPTIONAL_STREAM_CODEC 可解码。
        for (Holder.Reference<?> ref : BuiltInRegistries.ITEM.holders()) {
            ref.bindComponents(DataComponentMap.EMPTY);
        }
        if (args.length == 1) {
            Path dir = Path.of(args[0]);
            if (!Files.isDirectory(dir)) {
                throw new IllegalArgumentException("not a directory: " + dir);
            }
            int verified = 0;
            Map<String, StreamCodec<RegistryFriendlyByteBuf, ?>> codecs = codecs();
            try (var stream = Files.list(dir)) {
                for (Path file : stream.filter(p -> p.toString().endsWith(".bin")).sorted().toList()) {
                    String stem = file.getFileName().toString().replace(".bin", "");
                    String name = stem.split("__")[0];
                    if (!codecs.containsKey(name)) {
                        continue;
                    }
                    verifyOne(name, file);
                    verified++;
                }
            }
            System.out.println("VERIFIED_ALL:" + verified);
            return;
        }
        if (args.length != 2) {
            throw new IllegalArgumentException("usage: VerifyPlayPacket <packet-name> <binary-file> | <dir>");
        }
        verifyOne(args[0], Path.of(args[1]));
    }

    private static void verifyOne(String name, Path file) throws Exception {
        StreamCodec<RegistryFriendlyByteBuf, ?> codec = codecs().get(name);
        if (codec == null) {
            throw new IllegalArgumentException("unknown packet: " + name);
        }
        byte[] bytes = Files.readAllBytes(file);
        ByteBuf raw = Unpooled.wrappedBuffer(bytes);
        RegistryFriendlyByteBuf buf = new RegistryFriendlyByteBuf(
                raw, RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY));
        Object packet = codec.decode(buf);
        if (buf.readableBytes() != 0) {
            throw new IllegalStateException("trailing bytes: " + buf.readableBytes());
        }
        System.out.println("VERIFIED:" + name + ":" + bytes.length + "B:" + packet);
    }
}
