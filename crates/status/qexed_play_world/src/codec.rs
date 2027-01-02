//! 26.4.1（协议 779）Play 线格式编解码辅助。
//!
//! 所有布局均依据官方映射 `joined-26.4.1.jar` 的 `STREAM_CODEC` 反编译结果，
//! 仅用于构造权威 779 基准帧；经 `qexed_translate` 自动投影到旧协议客户端。

use std::sync::Arc;

use bytes::BytesMut;
use qexed_nbt::Tag;
use qexed_packet::codec::nbt::{write_named_tag, write_nbt_string as write_nbt_bytes};
use qexed_packet::net_types::{Position, VarInt, VarLong};
use qexed_packet::{PacketCodec as _, PacketReader, PacketWriter};

use crate::light::{LIGHT_SECTION_BYTES, LIGHT_SECTION_COUNT, pack_section_nibbles};
use crate::registry::{AIR_STATE_ID, Registry};

pub const MIN_Y: i32 = -64;
pub const CHUNK_HEIGHT: i32 = 384;
pub const SECTION_COUNT: usize = (CHUNK_HEIGHT / 16) as usize;
pub const SECTION_VOLUME: usize = 4096;
pub const CHUNK_VOLUME: usize = (CHUNK_HEIGHT * 16 * 16) as usize;

pub const PACKET_BLOCK_CHANGED_ACK: &str = "minecraft:block_changed_ack";
pub const PACKET_BLOCK_UPDATE: &str = "minecraft:block_update";
pub const PACKET_BLOCK_ENTITY_DATA: &str = "minecraft:block_entity_data";
pub const PACKET_CHUNK_BATCH_FINISHED: &str = "minecraft:chunk_batch_finished";
pub const PACKET_CHUNK_BATCH_START: &str = "minecraft:chunk_batch_start";
pub const PACKET_CONTAINER_SET_CONTENT: &str = "minecraft:container_set_content";
pub const PACKET_CONTAINER_SET_DATA: &str = "minecraft:container_set_data";
pub const PACKET_CONTAINER_SET_SLOT: &str = "minecraft:container_set_slot";
pub const PACKET_CUSTOM_PAYLOAD: &str = "minecraft:custom_payload";
pub const PACKET_DISCONNECT: &str = "minecraft:disconnect";
pub const PACKET_FORGET_LEVEL_CHUNK: &str = "minecraft:forget_level_chunk";
pub const PACKET_GAME_EVENT: &str = "minecraft:game_event";
pub const PACKET_KEEP_ALIVE: &str = "minecraft:keep_alive";
pub const PACKET_LEVEL_CHUNK_WITH_LIGHT: &str = "minecraft:level_chunk_with_light";
pub const PACKET_LIGHT_UPDATE: &str = "minecraft:light_update";
pub const PACKET_LEVEL_EVENT: &str = "minecraft:level_event";
pub const PACKET_SOUND: &str = "minecraft:sound";
pub const PACKET_UPDATE_ATTRIBUTES: &str = "minecraft:update_attributes";
pub const PACKET_ENTITY_EVENT: &str = "minecraft:entity_event";
pub const PACKET_PLAYER_ABILITIES: &str = "minecraft:player_abilities";
pub const PACKET_PLAYER_COMBAT_KILL: &str = "minecraft:player_combat_kill";
pub const PACKET_PLAYER_INFO_UPDATE: &str = "minecraft:player_info_update";
pub const PACKET_PLAYER_POSITION: &str = "minecraft:player_position";
pub const PACKET_RESPAWN: &str = "minecraft:respawn";
pub const PACKET_SET_CURSOR_ITEM: &str = "minecraft:set_cursor_item";
pub const PACKET_SET_ACTION_BAR_TEXT: &str = "minecraft:set_action_bar_text";
pub const PACKET_CLEAR_TITLES: &str = "minecraft:clear_titles";
pub const PACKET_SET_SUBTITLE_TEXT: &str = "minecraft:set_subtitle_text";
pub const PACKET_SET_TITLE_TEXT: &str = "minecraft:set_title_text";
pub const PACKET_SET_TITLES_ANIMATION: &str = "minecraft:set_titles_animation";
pub const PACKET_SET_DEFAULT_SPAWN_POSITION: &str = "minecraft:set_default_spawn_position";
pub const PACKET_SET_EXPERIENCE: &str = "minecraft:set_experience";
pub const PACKET_SET_HEALTH: &str = "minecraft:set_health";
pub const PACKET_SET_HELD_SLOT: &str = "minecraft:set_held_slot";
pub const PACKET_SET_TIME: &str = "minecraft:set_time";
pub const PACKET_SET_CHUNK_CACHE_CENTER: &str = "minecraft:set_chunk_cache_center";
pub const PACKET_SET_CHUNK_CACHE_RADIUS: &str = "minecraft:set_chunk_cache_radius";
pub const PACKET_SYSTEM_CHAT: &str = "minecraft:system_chat";
pub const PACKET_ADD_ENTITY: &str = "minecraft:add_entity";
pub const PACKET_BOSS_EVENT: &str = "minecraft:boss_event";
pub const PACKET_CONTAINER_CLOSE: &str = "minecraft:container_close";
pub const PACKET_OPEN_SCREEN: &str = "minecraft:open_screen";
pub const PACKET_PLAYER_INFO_REMOVE: &str = "minecraft:player_info_remove";
pub const PACKET_REMOVE_ENTITIES: &str = "minecraft:remove_entities";
pub const PACKET_SET_ENTITY_DATA: &str = "minecraft:set_entity_data";
pub const PACKET_UPDATE_MOB_EFFECT: &str = "minecraft:update_mob_effect";
pub const PACKET_REMOVE_MOB_EFFECT: &str = "minecraft:remove_mob_effect";
pub const PACKET_COMMANDS: &str = "minecraft:commands";
pub const PACKET_COMMAND_SUGGESTIONS: &str = "minecraft:command_suggestions";
pub const PACKET_INITIALIZE_BORDER: &str = "minecraft:initialize_border";
pub const PACKET_OPEN_SIGN_EDITOR: &str = "minecraft:open_sign_editor";
pub const PACKET_TELEPORT_ENTITY: &str = "minecraft:teleport_entity";
pub const PACKET_TRANSFER: &str = "minecraft:transfer";

pub const SERVERBOUND_CHANGE_GAME_MODE: i32 = 5;
pub const SERVERBOUND_ATTACK: i32 = 1;
pub const SERVERBOUND_CHAT_COMMAND: i32 = 7;
pub const SERVERBOUND_CHAT_COMMAND_SIGNED: i32 = 8;
pub const SERVERBOUND_CHAT: i32 = 9;
pub const SERVERBOUND_CHAT_ACK: i32 = 6;
pub const SERVERBOUND_CHUNK_BATCH_RECEIVED: i32 = 11;
pub const SERVERBOUND_CLIENT_COMMAND: i32 = 12;
/// 779 Play Serverbound `minecraft:command_suggestion`（命令补全请求）。
pub const SERVERBOUND_COMMAND_SUGGESTION: i32 = 15;
/// 779 Play Serverbound `minecraft:container_button_click`（附魔台选项等）。
pub const SERVERBOUND_CONTAINER_BUTTON_CLICK: i32 = 17;
pub const SERVERBOUND_CONTAINER_CLICK: i32 = 18;
pub const SERVERBOUND_CONTAINER_CLOSE: i32 = 19;
/// 779 Play Serverbound `minecraft:custom_payload` 的包 ID（1.20.2+ 为 22）。
pub const SERVERBOUND_CUSTOM_PAYLOAD: i32 = 22;
pub const SERVERBOUND_INTERACT: i32 = 26;
pub const SERVERBOUND_KEEP_ALIVE: i32 = 28;
pub const SERVERBOUND_MOVE_PLAYER_POS: i32 = 30;
pub const SERVERBOUND_MOVE_PLAYER_POS_ROT: i32 = 31;
pub const SERVERBOUND_MOVE_PLAYER_ROT: i32 = 32;
pub const SERVERBOUND_MOVE_PLAYER_STATUS_ONLY: i32 = 33;
pub const SERVERBOUND_PLAYER_ACTION: i32 = 41;
/// 779 Play Serverbound `minecraft:rename_item`（铁砧改名）。
pub const SERVERBOUND_RENAME_ITEM: i32 = 49;
/// 779 Play Serverbound `minecraft:set_beacon`（信标效果选择）。
pub const SERVERBOUND_SET_BEACON: i32 = 53;
pub const SERVERBOUND_SET_CARRIED_ITEM: i32 = 54;
pub const SERVERBOUND_SET_CREATIVE_MODE_SLOT: i32 = 57;
/// 779 Play Serverbound `minecraft:sign_update`（告示牌文本提交）。
pub const SERVERBOUND_SIGN_UPDATE: i32 = 62;
/// 779（26.4.1）Play Serverbound `minecraft:pick_item_from_block`：BlockPos(i64) + includeData(bool)。
pub const SERVERBOUND_PICK_ITEM_FROM_BLOCK: i32 = 36;
/// 779（26.4.1）Play Serverbound `minecraft:pick_item_from_entity`：entityId(VarInt) + includeData(bool)。
pub const SERVERBOUND_PICK_ITEM_FROM_ENTITY: i32 = 37;
pub const SERVERBOUND_USE_ITEM_ON: i32 = 66;
pub const SERVERBOUND_USE_ITEM: i32 = 67;

/// VarInt（LEB128）编码；委托 `qexed_packet::codec::var::VarInt`。
pub fn write_varint(out: &mut Vec<u8>, value: i32) {
    let _ = VarInt(value).serialize(&mut PacketWriter::new(out));
}

/// VarInt（LEB128）解码；委托 `qexed_packet::codec::var::VarInt`。
pub fn read_varint(bytes: &[u8], pos: &mut usize) -> Option<i32> {
    let mut rest = bytes.get(*pos..)?;
    let before = rest.len();
    let mut reader = PacketReader::new(&mut rest);
    let value = reader.deserialize::<VarInt>().ok()?;
    *pos += before - rest.len();
    Some(value.0)
}

/// VarLong（64 位 LEB128，最多 10 字节）；委托 `qexed_packet::codec::var::VarLong`。
pub fn write_varlong(out: &mut Vec<u8>, value: i64) {
    let _ = VarLong(value).serialize(&mut PacketWriter::new(out));
}

/// 协议 UTF-8 字符串（VarInt 字节长度 + 内容）；长度前缀委托 `VarInt`。
pub fn write_string(out: &mut Vec<u8>, text: &str) {
    let mut writer = PacketWriter::new(out);
    let _ = VarInt(text.len() as i32).serialize(&mut writer);
    writer.buf.put_slice(text.as_bytes());
}

/// 779 `ClientboundKeepAlivePacket`：8 字节大端 long id。
pub fn keep_alive_payload(id: i64) -> Vec<u8> {
    id.to_be_bytes().to_vec()
}

/// 779 `ClientboundPlayerInfoUpdatePacket`：
/// `ADD_PLAYER(1) | UPDATE_LISTED(8) | UPDATE_LATENCY(16)`，按官方 `Action` 序号写 1 字节固定位集。
/// `properties` 必须携带正版会话的 `textures`（含 signature），否则客户端仅显示默认 Steve/Alex 材质。
pub fn player_info_update_payload(
    uuid: &[u8; 16],
    username: &str,
    properties: &[qexed_packet::net_types::ProfileProperty],
    latency_ms: i32,
) -> Vec<u8> {
    let mut out = Vec::new();
    // FriendlyByteBuf.writeFixedBitSet(Action.values().length=8) 写 1 字节，低位为 ordinal。
    out.push((1 << 0) | (1 << 3) | (1 << 4));
    write_varint(&mut out, 1); // entries
    out.extend_from_slice(uuid);
    write_string(&mut out, username); // ADD_PLAYER: PLAYER_NAME
    write_varint(&mut out, properties.len() as i32); // ADD_PLAYER: GAME_PROFILE_PROPERTIES
    for property in properties {
        write_string(&mut out, &property.name);
        write_string(&mut out, &property.value);
        match &property.signature {
            Some(sig) => {
                out.push(1);
                write_string(&mut out, sig);
            }
            None => out.push(0),
        }
    }
    out.push(1); // UPDATE_LISTED: true
    write_varint(&mut out, latency_ms.max(0)); // UPDATE_LATENCY
    out
}

/// 无 GameProfile 属性时的 `PlayerInfoUpdate`（离线/测试玩家）。
pub fn player_info_latency_payload(uuid: &[u8; 16], username: &str, latency_ms: i32) -> Vec<u8> {
    player_info_update_payload(uuid, username, &[], latency_ms)
}

/// `BlockPos.asLong()`：`x << 38 | y << 0 | z << 12`（26+12+26 位打包）；委托 `qexed_packet` `Position::packed`。
pub fn pack_block_pos(x: i32, y: i32, z: i32) -> i64 {
    Position { x, y, z }.packed()
}

/// `BlockPos.of(long)`；委托 `qexed_packet` `Position::unpack`。
pub fn unpack_block_pos(packed: i64) -> (i32, i32, i32) {
    let position = Position::unpack(packed);
    (position.x, position.y, position.z)
}

/// 大端 i64；委托 `qexed_packet::codec::int`。
pub fn read_i64_be(bytes: &[u8], pos: &mut usize) -> Option<i64> {
    read_with(bytes, pos, i64::deserialize)
}

/// 单个字节；委托 `qexed_packet::codec::int`。
pub fn read_u8(bytes: &[u8], pos: &mut usize) -> Option<u8> {
    read_with(bytes, pos, u8::deserialize)
}

/// 大端 i16；委托 `qexed_packet::codec::int`。
pub fn read_i16_be(bytes: &[u8], pos: &mut usize) -> Option<i16> {
    read_with(bytes, pos, i16::deserialize)
}

/// 协议 UTF-8 字符串；委托 `qexed_packet::codec::string`。
pub fn read_string(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let mut rest = bytes.get(*pos..)?;
    let before = rest.len();
    let mut reader = PacketReader::new(&mut rest);
    let value = reader.deserialize::<String>().ok()?;
    *pos += before - rest.len();
    Some(value)
}

/// 大端 f32；委托 `qexed_packet::codec::float`。
pub fn read_f32_be(bytes: &[u8], pos: &mut usize) -> Option<f32> {
    read_with(bytes, pos, f32::deserialize)
}

/// 大端 f64；委托 `qexed_packet::codec::float`。
pub fn read_f64_be(bytes: &[u8], pos: &mut usize) -> Option<f64> {
    read_with(bytes, pos, f64::deserialize)
}

/// 用 `qexed_packet::PacketCodec::deserialize` 从 `bytes[*pos..]` 读取一个值并推进 `pos`。
fn read_with<T: Default>(
    bytes: &[u8],
    pos: &mut usize,
    deserialize: fn(&mut T, &mut PacketReader<'_>) -> Result<(), qexed_packet::error::PacketError>,
) -> Option<T> {
    let mut rest = bytes.get(*pos..)?;
    let before = rest.len();
    let mut reader = PacketReader::new(&mut rest);
    let mut value = T::default();
    deserialize(&mut value, &mut reader).ok()?;
    *pos += before - rest.len();
    Some(value)
}

/// `ChunkPos.pack(x, z)`：`(x & 0xFFFFFFFF) | ((z & 0xFFFFFFFF) << 32)`。
pub fn pack_chunk_pos(cx: i32, cz: i32) -> i64 {
    ((cx as u32 as u64) | ((cz as u32 as u64) << 32)) as i64
}

pub fn unpack_chunk_pos(packed: i64) -> (i32, i32) {
    let raw = packed as u64;
    (raw as u32 as i32, (raw >> 32) as u32 as i32)
}

pub fn write_packed_longs(out: &mut Vec<u8>, entries: &[u32], bits: u32) {
    if bits == 0 {
        return;
    }
    let per_long = (64 / bits) as usize;
    let mask = (1u64 << bits) - 1;
    for start in (0..entries.len()).step_by(per_long) {
        let mut word = 0u64;
        for k in 0..per_long {
            if let Some(&value) = entries.get(start + k) {
                word |= ((value as u64) & mask) << (k * bits as usize);
            }
        }
        out.extend_from_slice(&(word as i64).to_be_bytes());
    }
}

/// 写入 `PalettedContainer`（`PalettedContainer$Data.write` 布局）。
///
/// `bits` 为线格式每条目位数；`global` 为 true 时省略调色板列表（GlobalPalette），
/// 否则写 `VarInt palette_len` + 全局 ID 列表 + 调色板索引 packed longs。
pub fn write_paletted_container(
    out: &mut Vec<u8>,
    entries: &[u32],
    bits: u8,
    global: bool,
    global_ids: &[u32],
) {
    out.push(bits);
    if bits == 0 {
        // SingleValuePalette：只写一个全局 ID，无调色板长度前缀、无 packed longs。
        write_varint(out, global_ids.first().copied().unwrap_or(0) as i32);
        return;
    }
    if global {
        write_packed_longs(out, global_ids, bits as u32);
        return;
    }
    write_varint(out, global_ids.len() as i32);
    for &id in global_ids {
        write_varint(out, id as i32);
    }
    write_packed_longs(out, entries, bits as u32);
}

/// 方块状态调色板配置（26.4.1 `Strategy$1`）：对 `ceil_log2(distinct)` 映射为
/// 0→0 位单值；1..=4→4 位 Linear；5..=8→5..8 位 HashMap；>8→Global（16 位，无调色板）。
pub fn block_palette_bits(distinct: usize) -> (u8, bool) {
    match distinct {
        0..=1 => (0, false),
        2..=16 => (4, false),
        17..=32 => (5, false),
        33..=64 => (6, false),
        65..=128 => (7, false),
        129..=256 => (8, false),
        _ => (16, true),
    }
}

/// 生物群系调色板配置（26.4.1 `Strategy$3`）：1..=4 位 Linear，5..=8 位 HashMap，
/// 均带全局 ID 调色板；仅 `ceil_log2(distinct) > 8` 时才使用 Global（存储位数为
/// `ceil_log2(globalMap.size())`，26.4.1 为 7）。
pub fn biome_palette_bits(distinct: usize) -> (u8, bool) {
    let bits = ceil_log2(distinct) as u8;
    if bits > 8 {
        (7, true)
    } else {
        (bits, false)
    }
}

pub fn ceil_log2(value: usize) -> u32 {
    if value <= 1 {
        0
    } else {
        usize::BITS - (value - 1).leading_zeros()
    }
}

pub fn chunk_index(x: i32, y: i32, z: i32) -> Option<usize> {
    if !(0..16).contains(&x) || !(0..16).contains(&z) || !(MIN_Y..MIN_Y + CHUNK_HEIGHT).contains(&y) {
        return None;
    }
    Some(((y - MIN_Y) as usize * 256) + (z as usize * 16) + x as usize)
}

pub fn block_update_payload(pos: (i32, i32, i32), state_id: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(13);
    out.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    write_varint(&mut out, state_id as i32);
    out
}

pub fn block_changed_ack_payload(sequence: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    write_varint(&mut out, sequence);
    out
}

pub fn chunk_batch_start_payload() -> Vec<u8> {
    Vec::new()
}

pub fn chunk_batch_finished_payload(batch_size: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    write_varint(&mut out, batch_size);
    out
}

/// `ClientboundSetChunkCacheCenterPacket`：VarInt chunkX + VarInt chunkZ。
pub fn set_chunk_cache_center_payload(cx: i32, cz: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(10);
    write_varint(&mut out, cx);
    write_varint(&mut out, cz);
    out
}

/// `ClientboundSetChunkCacheRadiusPacket`：VarInt radius。
pub fn set_chunk_cache_radius_payload(radius: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    write_varint(&mut out, radius);
    out
}

/// `ClientboundForgetLevelChunkPacket`：i64 BE `ChunkPos.pack()`。
pub fn forget_level_chunk_payload(cx: i32, cz: i32) -> Vec<u8> {
    pack_chunk_pos(cx, cz).to_be_bytes().to_vec()
}

pub fn player_position_payload(x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(61);
    write_varint(&mut out, 1); // teleportId
    for value in [x, y, z, 0.0, 0.0, 0.0] {
        out.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    for value in [yaw, pitch] {
        out.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    out.extend_from_slice(&0_u32.to_be_bytes()); // flags = absolute
    out
}

pub fn set_default_spawn_position_payload(x: i32, y: i32, z: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(40);
    write_string(&mut out, "minecraft:overworld");
    let packed = pack_block_pos(x, y, z);
    out.extend_from_slice(&packed.to_be_bytes());
    out.extend_from_slice(&0_u32.to_be_bytes()); // yaw
    out.extend_from_slice(&0_u32.to_be_bytes()); // pitch
    out
}

/// flags = 0x0F：invulnerable | isFlying | canFly | instabuild（创造模式）。
pub fn player_abilities_payload() -> Vec<u8> {
    player_abilities_payload_for(1)
}

/// 按 26.4.1 `GameType` 序号（0 survival / 1 creative / 2 adventure / 3 spectator）构造 abilities。
pub fn player_abilities_payload_for(game_mode: u8) -> Vec<u8> {
    let flags: u8 = match game_mode {
        // survival / adventure：无能力标志。
        0 | 2 => 0x00,
        // creative：invulnerable | isFlying | allowFlying | instabuild。
        1 => 0x0F,
        // spectator：invulnerable | isFlying | allowFlying。
        3 => 0x07,
        _ => 0x0F,
    };
    let mut out = Vec::with_capacity(9);
    out.push(flags);
    out.extend_from_slice(&0.05_f32.to_bits().to_be_bytes());
    out.extend_from_slice(&0.1_f32.to_bits().to_be_bytes());
    out
}

pub fn set_health_payload() -> Vec<u8> {
    set_health_payload_values(20.0, 20, 5.0)
}

/// `ClientboundSetHealthPacket`：f32 health + VarInt food + f32 saturation。
pub fn set_health_payload_values(health: f32, food: i32, saturation: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(9);
    out.extend_from_slice(&health.to_bits().to_be_bytes());
    write_varint(&mut out, food);
    out.extend_from_slice(&saturation.to_bits().to_be_bytes());
    out
}

/// 26.4.1 网络组件 NBT：`Component.literal(text)` 编码为无根名 TAG_String
/// （`08 + u16 BE 字节长度 + UTF-8`），与官方 `ComponentSerialization.TRUSTED_STREAM_CODEC` 一致。
/// 字面量文本组件：匿名根 `TAG_String`；委托 `qexed_packet` `Tag` 序列化。
pub fn component_literal(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(3 + text.len());
    let _ = Tag::String(Arc::from(text)).serialize(&mut PacketWriter::new(&mut out));
    out
}

/// `ClientboundSystemChatPacket`：Component NBT + overlay bool。
pub fn system_chat_payload(text: &str, overlay: bool) -> Vec<u8> {
    let mut out = component_literal(text);
    out.push(overlay as u8);
    out
}

/// `ClientboundDisconnectPacket`（26.4.1 Play）：匿名网络 NBT 文本组件。
pub fn disconnect_payload(reason: &str) -> Vec<u8> {
    component_literal(reason)
}

/// Velocity/BungeeCord 在现代协议（>= 1.13 / 393+）使用的插件消息通道名。
pub const BUNGEECORD_CHANNEL_MODERN: &str = "bungeecord:main";

/// 写 Java `DataOutput.writeUTF` 字符串（2 字节大端无符号长度 + Modified UTF-8）。
///
/// Velocity 的 `BungeeCordMessageResponder` 以 `ByteBufDataInput.readUTF()`（Java
/// `DataInput.readUTF` 语义）读取子通道与服务器名，因此必须用 Modified UTF-8：
/// NUL 编码为 `0xC0 0x80`，补充字符按 UTF-16 代理对逐 3 字节编码。
pub fn write_java_utf(out: &mut Vec<u8>, text: &str) {
    let mut encoded = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        match unit {
            0x0001..=0x007f => encoded.push(unit as u8),
            0x0000 | 0x0080..=0x07ff => {
                encoded.push(0xc0 | ((unit >> 6) & 0x1f) as u8);
                encoded.push(0x80 | (unit & 0x3f) as u8);
            }
            _ => {
                encoded.push(0xe0 | ((unit >> 12) & 0x0f) as u8);
                encoded.push(0x80 | ((unit >> 6) & 0x3f) as u8);
                encoded.push(0x80 | (unit & 0x3f) as u8);
            }
        }
    }
    let len = encoded.len().min(u16::MAX as usize);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(&encoded[..len]);
}

/// `bungeecord:main` 的 `Connect` 子通道载荷：`writeUTF("Connect") + writeUTF(serverName)`。
///
/// Velocity `BackendPlaySessionHandler` 收到后端发来的 `custom_payload` 后交给
/// `BungeeCordMessageResponder`；其在 `bungee-plugin-message-channel = true` 时解析
/// 子通道 `Connect` 并触发跨服跳转。
pub fn bungeecord_connect_payload(server: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(10 + server.len());
    write_java_utf(&mut out, "Connect");
    write_java_utf(&mut out, server);
    out
}

/// 779 `ClientboundCustomPayloadPacket`：`channel: String` + `data: RestBuffer`。
pub fn custom_payload_payload(channel: &str, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(channel.len() + 1 + data.len());
    write_string(&mut out, channel);
    out.extend_from_slice(data);
    out
}

/// 解析 779（1.8+）`custom_payload` 载荷为 `(channel, data)`。
pub fn parse_custom_payload(payload: &[u8]) -> Option<(String, &[u8])> {
    let mut pos = 0;
    let channel = read_string(payload, &mut pos)?;
    Some((channel, &payload[pos..]))
}

/// `ClientboundSetExperiencePacket`：f32 progress + VarInt level + VarInt totalExperience。
pub fn set_experience_payload(progress: f32, level: i32, total: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(10);
    out.extend_from_slice(&progress.to_bits().to_be_bytes());
    write_varint(&mut out, level);
    write_varint(&mut out, total);
    out
}

/// `ClientboundSetTimePacket`：i64 gameTime + VarInt clockUpdates。
///
/// 每条 clock 更新为 `WorldClock holder VarInt + ClockNetworkState(long totalTicks,
/// float partialTick, float rate)`；overworld clock 的注册表 ID 为 0。
pub fn set_time_payload(game_time: i64, clock: Option<(i32, i64, f32, f32)>) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    out.extend_from_slice(&game_time.to_be_bytes());
    match clock {
        Some((clock_id, total_ticks, partial_tick, rate)) => {
            write_varint(&mut out, 1);
            write_varint(&mut out, clock_id);
            write_varlong(&mut out, total_ticks);
            out.extend_from_slice(&partial_tick.to_bits().to_be_bytes());
            out.extend_from_slice(&rate.to_bits().to_be_bytes());
        }
        None => write_varint(&mut out, 0),
    }
    out
}

/// `ClientboundRespawnPacket`：CommonPlayerSpawnInfo（overworld, seaLevel 63）+ dataToKeep byte。
///
/// `dataToKeep`：`KEEP_ATTRIBUTE_MODIFIERS=1`、`KEEP_ENTITY_DATA=2`、`KEEP_ALL_DATA=3`。
pub fn respawn_payload(game_type: u8, data_to_keep: u8) -> Vec<u8> {
    respawn_payload_in(crate::dimension::OVERWORLD, game_type, data_to_keep)
}

/// 指定维度的 `ClientboundRespawnPacket`：维度类型注册表 ID 由 [`crate::dimension::type_id`]
/// 映射（overworld=0、the_nether=1、the_end=2），随后写入维度键与其余 CommonPlayerSpawnInfo 字段。
pub fn respawn_payload_in(dimension: &str, game_type: u8, data_to_keep: u8) -> Vec<u8> {
    let canonical = crate::dimension::normalize(dimension)
        .unwrap_or_else(|| dimension.trim().to_string());
    let mut out = Vec::with_capacity(24 + canonical.len());
    write_varint(&mut out, crate::dimension::type_id(&canonical));
    write_string(&mut out, &canonical);
    write_varint(&mut out, game_type as i32); // gameType
    out.push(0); // previousGameType = empty
    out.push(0); // isFlat
    out.push(0); // lastDeathLocation = empty
    write_varint(&mut out, 0); // portalCooldown
    write_varint(&mut out, 63); // seaLevel
    out.push(data_to_keep);
    out
}

/// `ClientboundPlayerCombatKillPacket`：playerId VarInt + Component NBT。
pub fn player_combat_kill_payload(player_id: i32, message: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    write_varint(&mut out, player_id);
    out.extend_from_slice(&component_literal(message));
    out
}

/// `ClientboundGameEventPacket`：event:u8 + param:f32 BE。
pub fn game_event_payload(event: u8, param: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    out.push(event);
    out.extend_from_slice(&param.to_bits().to_be_bytes());
    out
}

/// 26.4.1 `ClientboundLevelEventPacket`：type i32 + BlockPos i64 + data i32 + globalEvent bool。
pub fn level_event_payload(
    event_type: i32,
    pos: (i32, i32, i32),
    data: i32,
    global_event: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(17);
    out.extend_from_slice(&event_type.to_be_bytes());
    out.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    out.extend_from_slice(&data.to_be_bytes());
    out.push(u8::from(global_event));
    out
}

/// 779 `ClientboundSoundPacket`（26.4.1 官方字节码核对）：
/// `Holder<SoundEvent>`(VarInt 0 + Identifier String + Optional<Float> fixedRange) +
/// `SoundSource` VarInt + 3×i32(坐标×8) + volume f32 + pitch f32 + seed i64。
/// 使用 direct holder 按资源名播放，不依赖客户端注册表 ID。
pub fn sound_payload(
    sound_name: &str,
    fixed_range: Option<f32>,
    source: i32,
    position: (f64, f64, f64),
    volume: f32,
    pitch: f32,
    seed: i64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    write_varint(&mut out, 0); // Holder.Kind.DIRECT
    write_string(&mut out, sound_name);
    match fixed_range {
        Some(range) => {
            out.push(1);
            out.extend_from_slice(&range.to_bits().to_be_bytes());
        }
        None => out.push(0),
    }
    write_varint(&mut out, source);
    for coord in [position.0, position.1, position.2] {
        out.extend_from_slice(&((coord * 8.0) as i32).to_be_bytes());
    }
    out.extend_from_slice(&volume.to_bits().to_be_bytes());
    out.extend_from_slice(&pitch.to_bits().to_be_bytes());
    out.extend_from_slice(&seed.to_be_bytes());
    out
}

/// 779 `ClientboundUpdateAttributesPacket`（26.4.1 官方字节码核对）：
/// `VarInt entityId` + `VarInt count` + 每项 `AttributeSnapshot`
/// （`Attribute` = `VarInt(registry_id+1)` + `f64 base` + `VarInt modifierCount`）。
/// 26.4 attribute 注册表：`max_health=23`、`movement_speed=26`。
pub fn update_attributes_payload(entity_id: i32, entries: &[(i32, f64)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + entries.len() * 13);
    write_varint(&mut out, entity_id);
    write_varint(&mut out, entries.len() as i32);
    for &(attr_id, base) in entries {
        write_varint(&mut out, attr_id + 1); // Holder<Attribute> REGISTRY id
        out.extend_from_slice(&base.to_be_bytes());
        write_varint(&mut out, 0); // no modifiers
    }
    out
}

/// 779 `ClientboundEntityEventPacket`（26.4.1 官方字节码核对）：`i32 BE entityId` + `i8 eventId`。
/// 原版 `EntityEvent`：`START_ATTACKING=4`、`STOP_ATTACKING=5`、`DEATH=3`。
pub fn entity_event_payload(entity_id: i32, event_id: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    out.extend_from_slice(&entity_id.to_be_bytes());
    out.push(event_id);
    out
}

pub fn set_held_slot_payload(slot: u8) -> Vec<u8> {
    vec![slot]
}

/// `ItemStack.OPTIONAL_STREAM_CODEC`：空栈写 VarInt 0；
/// 非空栈写 VarInt count + VarInt itemId + VarInt addedComponents(0) + VarInt removedComponents(0)。
pub fn write_item_stack(out: &mut Vec<u8>, item_id: u32, count: i32) {
    write_item_stack_with_components(out, &crate::player::ItemStack::new(item_id, count));
}

/// 779 `DataComponentPatch` 组件 ID（对齐 `mapping-26.4.json` 的 `data_component_type`）。
pub const COMPONENT_DAMAGE: i32 = 3;
/// 26.4.1 `DataComponentType`：`custom_name` = 6（匿名 NBT 文本组件）。
pub const COMPONENT_CUSTOM_NAME: i32 = 6;
/// 26.4.1 `DataComponentType`：`item_name` = 9。
pub const COMPONENT_ITEM_NAME: i32 = 9;
pub const COMPONENT_LORE: i32 = 11;
pub const COMPONENT_ENCHANTMENTS: i32 = 13;
pub const COMPONENT_CUSTOM_MODEL_DATA: i32 = 17;
/// 26.4.1 `DataComponentType`：`potion_contents` = 54（对齐 `DataComponents.<clinit>`：
/// `POTION_CONTENTS` 是第 55 个注册项，0 起注册表 ID = 54，与 `mapping-26.4.json` 一致）。
pub const COMPONENT_POTION_CONTENTS: i32 = 54;
/// 26.4.1 `PotionContents.EMPTY` 的 `PotionContents.STREAM_CODEC` 线字节：
/// `Optional(potion)=0, Optional(customColor)=0, customEffects=0, Optional(customName)=0`。
/// 客户端 `PotionItem#getName` 会将其本地化为 `item.minecraft.potion.effect.empty`
/// （中文「不可合成的药水」）并显示 `effect.none`（「无效果」）。
pub const POTION_CONTENTS_EMPTY: [u8; 4] = [0, 0, 0, 0];
/// 26.4.1 `DataComponentType`：`entity_data` = 61（TypedEntityData<EntityType>）。
pub const COMPONENT_ENTITY_DATA: i32 = 61;
/// 26.4.1 `DataComponentType`：`block_entity_data` = 63（TypedEntityData<BlockEntityType>）。
pub const COMPONENT_BLOCK_ENTITY_DATA: i32 = 63;
/// 26.4.1 `DataComponentType`：`block_state` = 79（BlockItemStateProperties）。
pub const COMPONENT_BLOCK_STATE: i32 = 79;

/// 26.4.1 `PotionContents.STREAM_CODEC` 编码：
/// `Optional<Holder<Potion>>`（`Potion.STREAM_CODEC = ByteBufCodecs.holderRegistry(Registries.POTION)`，
/// 0 起 `minecraft:potion` ID）+ `Optional<Int>` customColor + `List<MobEffectInstance>` customEffects
/// + `Optional<String>` customName。
///
/// 仅设置 `potion` 时客户端按 `item.minecraft.potion.effect.<potion>` 解析中文显示名称
/// 并按 `Potion` 注册表条目施加药水效果；`None` 生成 `PotionContents.EMPTY`
/// （即「不可合成的药水 / 无效果」，必须避免）。
pub fn encode_potion_contents(potion: Option<&str>) -> Option<Vec<u8>> {
    let Some(potion) = potion else {
        return Some(POTION_CONTENTS_EMPTY.to_vec());
    };
    let id = crate::brewing::potion_registry_id(potion)?;
    let mut buf = Vec::with_capacity(5);
    buf.push(1);
    write_varint(&mut buf, id);
    buf.push(0); // customColor: empty
    write_varint(&mut buf, 0); // customEffects: []
    buf.push(0); // customName: empty
    Some(buf)
}

/// 跳过 26.4.1 `MobEffectInstance.STREAM_CODEC`：
/// `VarInt(effect id)` + `MobEffectInstance.Details.STREAM_CODEC`
/// （`VarInt amplifier` + `VarInt duration` + 3×bool + `Optional<Details>` 递归）。
fn skip_mob_effect_instance(bytes: &[u8], pos: &mut usize, depth: usize) -> Option<()> {
    if depth > 8 {
        return None;
    }
    let _effect_id = read_varint(bytes, pos)?;
    skip_mob_effect_details(bytes, pos, depth)
}

fn skip_mob_effect_details(bytes: &[u8], pos: &mut usize, depth: usize) -> Option<()> {
    if depth > 8 {
        return None;
    }
    let _amplifier = read_varint(bytes, pos)?;
    let _duration = read_varint(bytes, pos)?;
    for _ in 0..3 {
        let flag = *bytes.get(*pos)?;
        if flag > 1 {
            return None;
        }
        *pos += 1;
    }
    let hidden = *bytes.get(*pos)?;
    *pos += 1;
    match hidden {
        0 => Some(()),
        1 => skip_mob_effect_details(bytes, pos, depth + 1),
        _ => None,
    }
}

/// 解码 `PotionContents.STREAM_CODEC`，返回其中的 `potion` 短名。
/// `Some(Some(name))`：有效药水；`Some(None)`：`PotionContents.EMPTY`；
/// `None`：未知药水 ID 或非法字节。
pub fn decode_potion_contents(bytes: &[u8], pos: &mut usize) -> Option<Option<&'static str>> {
    let present = *bytes.get(*pos)?;
    *pos += 1;
    let potion = match present {
        0 => None,
        1 => {
            let id = read_varint(bytes, pos)?;
            Some(crate::brewing::potion_name(id)?)
        }
        _ => return None,
    };
    let has_color = *bytes.get(*pos)?;
    *pos += 1;
    if has_color == 1 {
        let _ = bytes.get(*pos..*pos + 4)?;
        *pos += 4;
    } else if has_color != 0 {
        return None;
    }
    let effects = read_varint(bytes, pos)?;
    if !(0..=256).contains(&effects) {
        return None;
    }
    for _ in 0..effects {
        skip_mob_effect_instance(bytes, pos, 0)?;
    }
    let has_name = *bytes.get(*pos)?;
    *pos += 1;
    if has_name == 1 {
        let _ = read_string(bytes, pos)?;
    } else if has_name != 0 {
        return None;
    }
    Some(potion)
}

/// 读取 26.4.1 匿名 NBT 组件（`Tag::serialize` 格式，单字节 `0x0A` 根 compound）。
fn read_component_nbt(bytes: &[u8], pos: &mut usize) -> Option<Tag> {
    let mut rest = bytes.get(*pos..)?;
    if rest.is_empty() {
        return None;
    }
    let before = rest.len();
    let mut reader = PacketReader::new(&mut rest);
    let tag = reader.deserialize::<Tag>().ok()?;
    *pos += before - rest.len();
    Some(tag)
}

/// 从 26.4.1 网络文本组件 NBT（匿名 `Tag::String` 字面量或 `Tag::Compound{"text": ...}`）提取纯文本。
fn component_nbt_text(tag: Tag) -> Option<String> {
    match tag {
        Tag::String(text) => Some(text.to_string()),
        Tag::Compound(map) => match map.get("text") {
            Some(Tag::String(text)) => Some(text.to_string()),
            _ => None,
        },
        _ => None,
    }
}

/// 读取带 779 `DataComponentPatch` 的 `ItemStack.OPTIONAL_STREAM_CODEC`。
/// 解码 qexed 关心的组件（尤其 `potion_contents` = 54）；遇到未知组件返回 `None`
/// 以免错位消费后续字节。供 `ServerboundSetCreativeModeSlotPacket` 等入站帧保留药水组件。
pub fn read_item_stack_with_components(
    bytes: &[u8],
    pos: &mut usize,
) -> Option<crate::player::ItemStack> {
    let count = read_varint(bytes, pos)?;
    if count <= 0 {
        return Some(crate::player::ItemStack::empty());
    }
    let item_id = read_varint(bytes, pos)?;
    if item_id < 0 {
        return None;
    }
    let mut stack = crate::player::ItemStack::new(item_id as u32, count);
    let added = read_varint(bytes, pos)?;
    let removed = read_varint(bytes, pos)?;
    if !(0..=4096).contains(&added) || !(0..=4096).contains(&removed) {
        return None;
    }
    for _ in 0..added {
        let component_id = read_varint(bytes, pos)?;
        match component_id {
            COMPONENT_DAMAGE => stack.damage = Some(read_varint(bytes, pos)?),
            COMPONENT_CUSTOM_NAME | COMPONENT_ITEM_NAME => {
                let text = component_nbt_text(read_component_nbt(bytes, pos)?)?;
                if component_id == COMPONENT_ITEM_NAME {
                    stack.name = text;
                }
            }
            COMPONENT_LORE => {
                let lines = read_varint(bytes, pos)?;
                if !(0..=256).contains(&lines) {
                    return None;
                }
                for _ in 0..lines {
                    stack
                        .lore
                        .push(component_nbt_text(read_component_nbt(bytes, pos)?)?);
                }
            }
            COMPONENT_ENCHANTMENTS => {
                let entries = read_varint(bytes, pos)?;
                if !(0..=256).contains(&entries) {
                    return None;
                }
                for _ in 0..entries {
                    let id = read_varint(bytes, pos)?;
                    let level = read_varint(bytes, pos)?;
                    let name = crate::enchantment::REGISTRY_ORDER.get(id as usize).copied()?;
                    stack.enchantments.push(qexed_plugin_api::ItemEnchantment {
                        id: format!("minecraft:{name}"),
                        level,
                    });
                }
            }
            COMPONENT_CUSTOM_MODEL_DATA => {
                let flags = read_varint(bytes, pos)?;
                if flags == 1 {
                    let count = read_varint(bytes, pos)?;
                    if !(0..=64).contains(&count) {
                        return None;
                    }
                    for _ in 0..count {
                        let raw = bytes.get(*pos..*pos + 4)?;
                        *pos += 4;
                        if stack.custom_model_data.is_none() {
                            stack.custom_model_data = Some(f32::from_be_bytes(raw.try_into().ok()?) as i32);
                        }
                    }
                } else if flags != 0 {
                    return None;
                }
            }
            COMPONENT_POTION_CONTENTS => {
                stack.potion = decode_potion_contents(bytes, pos)?.map(str::to_string);
            }
            COMPONENT_ENTITY_DATA | COMPONENT_BLOCK_ENTITY_DATA => {
                let type_id = read_varint(bytes, pos)?;
                let nbt = read_component_nbt(bytes, pos)?;
                if component_id == COMPONENT_ENTITY_DATA {
                    let type_name = crate::registry::Registry::get()
                        .entity_type_name(type_id)
                        .unwrap_or_default()
                        .to_string();
                    stack.entity_data = Some(crate::player::EntityDataComponent {
                        type_id,
                        type_name,
                        nbt,
                    });
                } else {
                    stack.block_entity_data = Some(crate::player::BlockEntityDataComponent {
                        type_id,
                        type_name: String::new(),
                        nbt,
                    });
                }
            }
            COMPONENT_BLOCK_STATE => {
                let props = read_varint(bytes, pos)?;
                if !(0..=256).contains(&props) {
                    return None;
                }
                for _ in 0..props {
                    let key = read_string(bytes, pos)?;
                    let value = read_string(bytes, pos)?;
                    stack.block_state.push((key, value));
                }
            }
            _ => return None,
        }
    }
    for _ in 0..removed {
        let component_id = read_varint(bytes, pos)?;
        match component_id {
            COMPONENT_DAMAGE => stack.damage = None,
            COMPONENT_ITEM_NAME => stack.name.clear(),
            COMPONENT_LORE => stack.lore.clear(),
            COMPONENT_ENCHANTMENTS => stack.enchantments.clear(),
            COMPONENT_CUSTOM_MODEL_DATA => stack.custom_model_data = None,
            COMPONENT_POTION_CONTENTS => stack.potion = None,
            COMPONENT_ENTITY_DATA => stack.entity_data = None,
            COMPONENT_BLOCK_ENTITY_DATA => stack.block_entity_data = None,
            COMPONENT_BLOCK_STATE => stack.block_state.clear(),
            _ => return None,
        }
    }
    Some(stack)
}

/// 解析 779 `ServerboundSetCreativeModeSlotPacket`（`i16 BE slot` + 带 `DataComponentPatch`
/// 的 `ItemStack.OPTIONAL_STREAM_CODEC`）。
///
/// `world/combat.rs::handle_set_creative_mode_slot_for` 应调用本函数保留创造模式药水组件；
/// 旧实现只读取 `count`/`item_id` 并忽略组件补丁，随后回填无组件栈，导致客户端把
/// 所有创造药水显示为 `PotionContents.EMPTY`（「不可合成的药水 / 无效果」）。
pub fn read_set_creative_mode_slot_payload(
    payload: &[u8],
) -> Option<(i16, crate::player::ItemStack)> {
    let mut pos = 0;
    let slot = read_i16_be(payload, &mut pos)?;
    let stack = read_item_stack_with_components(payload, &mut pos)?;
    if pos != payload.len() {
        return None;
    }
    Some((slot, stack))
}

/// 26.4.1 `minecraft:enchantment` 注册表 ID（43 项内置附魔按资源名排序加载）。
pub fn enchantment_registry_id(id: &str) -> i32 {
    crate::enchantment::enchantment_registry_id(id).unwrap_or(0)
}

/// 按组件 ID 升序写 779 `DataComponentPatch`：added_count + removed_count + 各组件条目。
pub fn write_item_components(out: &mut Vec<u8>, stack: &crate::player::ItemStack) {
    let mut entries: Vec<(i32, Vec<u8>)> = Vec::new();
    if let Some(damage) = stack.damage.filter(|v| *v >= 0) {
        let mut buf = Vec::new();
        write_varint(&mut buf, damage);
        entries.push((COMPONENT_DAMAGE, buf));
    }
    let name = stack.name.trim();
    if !name.is_empty() {
        entries.push((COMPONENT_ITEM_NAME, component_from_display_name(name)));
    }
    if !stack.lore.is_empty() {
        let mut buf = Vec::new();
        write_varint(&mut buf, stack.lore.len() as i32);
        for line in &stack.lore {
            buf.extend_from_slice(&component_from_display_name(line.trim()));
        }
        entries.push((COMPONENT_LORE, buf));
    }
    if !stack.enchantments.is_empty() {
        let mut buf = Vec::new();
        write_varint(&mut buf, stack.enchantments.len() as i32);
        for enchantment in &stack.enchantments {
            write_varint(&mut buf, enchantment_registry_id(&enchantment.id));
            write_varint(&mut buf, enchantment.level.max(1));
        }
        entries.push((COMPONENT_ENCHANTMENTS, buf));
    }
    if let Some(custom_model_data) = stack.custom_model_data {
        // 26.4.1 `CustomModelData` 为结构化 ItemCustomModelData：flags=1 表示携带 floats 列表。
        let mut buf = Vec::new();
        write_varint(&mut buf, 1);
        write_varint(&mut buf, 1);
        buf.extend_from_slice(&(custom_model_data as f32).to_bits().to_be_bytes());
        entries.push((COMPONENT_CUSTOM_MODEL_DATA, buf));
    }
    if let Some(potion) = &stack.potion
        && let Some(buf) = encode_potion_contents(Some(potion))
    {
        entries.push((COMPONENT_POTION_CONTENTS, buf));
    }
    if let Some(entity_data) = &stack.entity_data {
        // TypedEntityData.streamCodec(EntityType.STREAM_CODEC)：
        // VarInt entityTypeRegistryId + anonymous NBT compound（不含根名/id）。
        let mut buf = Vec::new();
        write_varint(&mut buf, entity_data.type_id);
        write_component_nbt(&mut buf, &entity_data.nbt);
        entries.push((COMPONENT_ENTITY_DATA, buf));
    }
    if let Some(block_entity_data) = &stack.block_entity_data {
        // TypedEntityData.streamCodec(ByteBufCodecs.registry(BLOCK_ENTITY_TYPE))：
        // VarInt blockEntityTypeRegistryId + anonymous NBT compound。
        let mut buf = Vec::new();
        write_varint(&mut buf, block_entity_data.type_id);
        write_component_nbt(&mut buf, &block_entity_data.nbt);
        entries.push((COMPONENT_BLOCK_ENTITY_DATA, buf));
    }
    if !stack.block_state.is_empty() {
        // BlockItemStateProperties.STREAM_CODEC：map<String,String>（VarInt count + key/value）。
        let mut buf = Vec::new();
        let mut props: Vec<&(String, String)> = stack.block_state.iter().collect();
        props.sort_by(|a, b| a.0.cmp(&b.0));
        write_varint(&mut buf, props.len() as i32);
        for (key, value) in props {
            write_string(&mut buf, key);
            write_string(&mut buf, value);
        }
        entries.push((COMPONENT_BLOCK_STATE, buf));
    }
    entries.sort_by_key(|(id, _)| *id);
    write_varint(out, entries.len() as i32);
    write_varint(out, 0);
    for (id, payload) in entries {
        write_varint(out, id);
        out.extend_from_slice(&payload);
    }
}

/// 写 26.4.1 网络匿名 NBT 根 compound：单字节 TAG_Compound + 字段 + TAG_End。
/// `Tag::serialize` 对根 compound 不写根名字，正好对应 `ByteBufCodecs.COMPOUND_TAG`。
fn write_component_nbt(out: &mut Vec<u8>, tag: &Tag) {
    let _ = tag.serialize(&mut PacketWriter::new(out));
}

/// 带数据组件补丁的 `ItemStack.OPTIONAL_STREAM_CODEC`。
pub fn write_item_stack_with_components(out: &mut Vec<u8>, stack: &crate::player::ItemStack) {
    if stack.is_empty() {
        write_varint(out, 0);
        return;
    }
    write_varint(out, stack.count);
    write_varint(out, stack.item as i32);
    write_item_components(out, stack);
}

/// 读取简单 `ItemStack.OPTIONAL_STREAM_CODEC`（无组件补丁）；组件非空时返回 `None`。
pub fn read_item_stack(bytes: &[u8], pos: &mut usize) -> Option<(u32, i32)> {
    let count = read_varint(bytes, pos)?;
    if count <= 0 {
        return Some((0, 0));
    }
    let item_id = read_varint(bytes, pos)?;
    let added = read_varint(bytes, pos)?;
    let removed = read_varint(bytes, pos)?;
    if added != 0 || removed != 0 || item_id < 0 {
        return None;
    }
    Some((item_id as u32, count))
}

/// `ClientboundContainerSetContentPacket`：任意窗口 ID 与 46/39 槽列表。
pub fn container_set_content_window_payload(
    window_id: i32,
    state_id: i32,
    slots: &[crate::player::ItemStack],
    carried: &crate::player::ItemStack,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + slots.len() * 4);
    write_varint(&mut out, window_id);
    write_varint(&mut out, state_id);
    write_varint(&mut out, slots.len() as i32);
    for stack in slots {
        write_item_stack_with_components(&mut out, stack);
    }
    write_item_stack_with_components(&mut out, carried);
    out
}

/// `ClientboundContainerSetContentPacket`：按官方 `InventoryMenu` 46 槽顺序编码
/// （0 合成结果、1..4 合成格、5..8 护甲、9..35 主背包、36..44 快捷栏、45 副手）。
/// 入参 `slots` 为 36 格玩家背包（0..8 快捷栏、9..35 主背包）。
pub fn container_set_content_payload(slots: &[crate::player::ItemStack]) -> Vec<u8> {
    let empty = crate::player::ItemStack::empty();
    let mut menu: Vec<crate::player::ItemStack> = vec![empty.clone(); 46];
    for i in 0..27 {
        menu[9 + i] = slots.get(9 + i).cloned().unwrap_or_else(|| empty.clone());
    }
    for i in 0..9 {
        menu[36 + i] = slots.get(i).cloned().unwrap_or_else(|| empty.clone());
    }
    container_set_content_window_payload(0, 0, &menu, &empty)
}

/// `ClientboundContainerSetSlotPacket`：containerId VarInt + stateId VarInt + slot i16 BE + ItemStack。
pub fn container_set_slot_payload(slot: i16, stack: &crate::player::ItemStack) -> Vec<u8> {
    let mut out = Vec::with_capacity(12);
    write_varint(&mut out, 0);
    write_varint(&mut out, 0);
    out.extend_from_slice(&slot.to_be_bytes());
    write_item_stack_with_components(&mut out, stack);
    out
}

/// `ClientboundSetCursorItemPacket`：ItemStack OPTIONAL。
pub fn set_cursor_item_payload(stack: &crate::player::ItemStack) -> Vec<u8> {
    let mut out = Vec::with_capacity(8);
    write_item_stack_with_components(&mut out, stack);
    out
}

/// 26.4.1 `InventoryMenu` 槽位 → 玩家背包索引（0..35）；非玩家背包槽返回 `None`。
pub fn menu_slot_to_inventory(slot: i16) -> Option<usize> {
    match slot {
        9..=35 => Some(slot as usize),
        36..=44 => Some((slot - 36) as usize),
        _ => None,
    }
}

/// 玩家背包索引（0..35）→ `InventoryMenu` 槽位。
pub fn inventory_to_menu_slot(index: usize) -> i16 {
    if index < 9 {
        36 + index as i16
    } else {
        index as i16
    }
}

/// 写 26.4.1 `ByteBufCodecs.BIT_SET`：`BitSet.toByteArray()` 小端字节数组，
/// 由 `VarInt(字节长度)` 前缀包裹（空 BitSet 仅写 `VarInt(0)`）。
fn write_light_bitset(out: &mut Vec<u8>, bits: &[bool; LIGHT_SECTION_COUNT]) {
    let len = bits
        .iter()
        .rposition(|&bit| bit)
        .map_or(0, |last| last / 8 + 1);
    write_varint(out, len as i32);
    let mut bytes = vec![0u8; len];
    for (index, &bit) in bits.iter().enumerate() {
        if bit {
            bytes[index / 8] |= 1 << (index % 8);
        }
    }
    out.extend_from_slice(&bytes);
}

/// 将 24 个世界 section（每个 4096 个 u8 等级）打包为协议 nibble 数组。
fn pack_light_section(levels: &[u8], section: usize) -> Vec<u8> {
    let start = section * 4096;
    let end = start + 4096;
    let mut packed = Vec::with_capacity(LIGHT_SECTION_BYTES);
    pack_section_nibbles(&levels[start..end], &mut packed);
    packed
}

/// `ClientboundLightUpdatePacketData` 的 26 段完整编码（区块初次下发）。
///
/// 段顺序对齐 `LevelLightEngine`：索引 0 为世界下方 padding（空），
/// 1..=24 对应 `MIN_Y..MIN_Y+384` 的 24 个世界 section，25 为世界上方 padding（天空光 15）。
fn write_full_light_data(out: &mut Vec<u8>, sky_levels: &[u8], block_levels: &[u8]) {
    let mut sky_present = [false; LIGHT_SECTION_COUNT];
    let mut block_present = [false; LIGHT_SECTION_COUNT];
    let mut sky_empty = [false; LIGHT_SECTION_COUNT];
    let mut block_empty = [false; LIGHT_SECTION_COUNT];
    let mut sky_arrays: Vec<Vec<u8>> = Vec::new();
    let mut block_arrays: Vec<Vec<u8>> = Vec::new();

    sky_empty[0] = true;
    block_empty[0] = true;
    for section in 0..SECTION_COUNT {
        let light_index = section + 1;
        let sky = pack_light_section(sky_levels, section);
        if sky.iter().all(|&byte| byte == 0) {
            sky_empty[light_index] = true;
        } else {
            sky_present[light_index] = true;
            sky_arrays.push(sky);
        }
        let block = pack_light_section(block_levels, section);
        if block.iter().all(|&byte| byte == 0) {
            block_empty[light_index] = true;
        } else {
            block_present[light_index] = true;
            block_arrays.push(block);
        }
    }
    let top = LIGHT_SECTION_COUNT - 1;
    sky_present[top] = true;
    sky_arrays.push(vec![0xff; LIGHT_SECTION_BYTES]);
    block_empty[top] = true;

    write_light_bitset(out, &sky_present);
    write_light_bitset(out, &block_present);
    write_light_bitset(out, &sky_empty);
    write_light_bitset(out, &block_empty);
    write_varint(out, sky_arrays.len() as i32);
    for array in &sky_arrays {
        write_varint(out, array.len() as i32);
        out.extend_from_slice(array);
    }
    write_varint(out, block_arrays.len() as i32);
    for array in &block_arrays {
        write_varint(out, array.len() as i32);
        out.extend_from_slice(array);
    }
}

/// `ClientboundLightUpdatePacketData` 的增量编码：仅写变化 section。
fn write_delta_light_data(
    out: &mut Vec<u8>,
    sky_levels: &[u8],
    block_levels: &[u8],
    changed_sky: &[bool; SECTION_COUNT],
    changed_block: &[bool; SECTION_COUNT],
) {
    let mut sky_present = [false; LIGHT_SECTION_COUNT];
    let mut block_present = [false; LIGHT_SECTION_COUNT];
    let mut sky_empty = [false; LIGHT_SECTION_COUNT];
    let mut block_empty = [false; LIGHT_SECTION_COUNT];
    let mut sky_arrays: Vec<Vec<u8>> = Vec::new();
    let mut block_arrays: Vec<Vec<u8>> = Vec::new();

    for (section, &changed) in changed_sky.iter().enumerate() {
        if !changed {
            continue;
        }
        let light_index = section + 1;
        let sky = pack_light_section(sky_levels, section);
        if sky.iter().all(|&byte| byte == 0) {
            sky_empty[light_index] = true;
        } else {
            sky_present[light_index] = true;
            sky_arrays.push(sky);
        }
    }
    for (section, &changed) in changed_block.iter().enumerate() {
        if !changed {
            continue;
        }
        let light_index = section + 1;
        let block = pack_light_section(block_levels, section);
        if block.iter().all(|&byte| byte == 0) {
            block_empty[light_index] = true;
        } else {
            block_present[light_index] = true;
            block_arrays.push(block);
        }
    }

    write_light_bitset(out, &sky_present);
    write_light_bitset(out, &block_present);
    write_light_bitset(out, &sky_empty);
    write_light_bitset(out, &block_empty);
    write_varint(out, sky_arrays.len() as i32);
    for array in &sky_arrays {
        write_varint(out, array.len() as i32);
        out.extend_from_slice(array);
    }
    write_varint(out, block_arrays.len() as i32);
    for array in &block_arrays {
        write_varint(out, array.len() as i32);
        out.extend_from_slice(array);
    }
}

/// `ClientboundLightUpdatePacket`（779 Play Clientbound，包 ID 50）：
/// `chunkX VarInt + chunkZ VarInt + ClientboundLightUpdatePacketData`。
/// 26.4.1 该包已无 `trustEdges` 字段（`ClientboundLevelChunkWithLightPacket` 同样无）。
pub fn light_update_payload(
    chunk_x: i32,
    chunk_z: i32,
    sky_levels: &[u8],
    block_levels: &[u8],
    changed_sky: &[bool; SECTION_COUNT],
    changed_block: &[bool; SECTION_COUNT],
) -> Option<Vec<u8>> {
    if !changed_sky.iter().any(|&changed| changed)
        && !changed_block.iter().any(|&changed| changed)
    {
        return None;
    }
    let count = changed_sky.iter().filter(|&&changed| changed).count()
        + changed_block.iter().filter(|&&changed| changed).count();
    let mut out = Vec::with_capacity(32 + count * LIGHT_SECTION_BYTES);
    write_varint(&mut out, chunk_x);
    write_varint(&mut out, chunk_z);
    write_delta_light_data(
        &mut out,
        sky_levels,
        block_levels,
        changed_sky,
        changed_block,
    );
    Some(out)
}

/// `ClientboundLevelChunkWithLightPacket` 有效负载。
pub struct ChunkPacketInput<'a> {
    pub chunk_x: i32,
    pub chunk_z: i32,
    /// 长度 `CHUNK_VOLUME`，索引 `(y - MIN_Y) * 256 + z * 16 + x`。
    pub blocks: &'a [u32],
    /// 长度 `CHUNK_VOLUME`，值为 26.4.1 官方生物群系注册表 ID。
    pub biomes: &'a [u32],
    /// 4 个发往客户端的高度图（WORLD_SURFACE / MOTION_BLOCKING /
    /// MOTION_BLOCKING_NO_LEAVES 的顺序任意），每项 36 个 i64（9 bits × 256）。
    pub heightmaps: &'a [(usize, &'a [i64])],
    /// 用于统计每 section 的 `fluidCount`（旧版由 `has_fluid` 计算，不能恒为 0）。
    pub registry: &'a Registry,
    /// 该区块的方块实体（`blockEntitiesData` 段；空切片时保持 `0` 计数，与原版零回归）。
    pub block_entities: &'a [crate::block_entities::BlockEntity],
}

pub fn level_chunk_with_light_payload(input: &ChunkPacketInput<'_>) -> Vec<u8> {
    let light = crate::light::compute_chunk_light(input.blocks);
    level_chunk_with_light_payload_with_light(input, &light.sky, &light.block)
}

/// 使用调用方缓存的光照等级数组（未打包 u8，索引同 `blocks`）编码区块包。
pub fn level_chunk_with_light_payload_with_light(
    input: &ChunkPacketInput<'_>,
    sky_levels: &[u8],
    block_levels: &[u8],
) -> Vec<u8> {
    let mut chunk_data = Vec::new();

    // heightmaps: map<Heightmap.Types, long[]>（VarInt count + VarInt ordinal + long[]）
    write_varint(&mut chunk_data, input.heightmaps.len() as i32);
    for &(ordinal, longs) in input.heightmaps {
        write_varint(&mut chunk_data, ordinal as i32);
        write_varint(&mut chunk_data, longs.len() as i32);
        for &word in longs {
            chunk_data.extend_from_slice(&word.to_be_bytes());
        }
    }

    // sections buffer
    let mut sections_buf = Vec::new();
    for sy in 0..SECTION_COUNT {
        let base = sy * SECTION_VOLUME;
        let block_slice = &input.blocks[base..base + SECTION_VOLUME];
        let biome_slice = &input.biomes[base..base + SECTION_VOLUME];

        let mut distinct_blocks: Vec<u32> = Vec::new();
        let mut block_idx = vec![0u32; SECTION_VOLUME];
        let mut non_air = 0u16;
        let mut fluid_count = 0u16;
        for (i, &state) in block_slice.iter().enumerate() {
            if state != AIR_STATE_ID as u32 {
                non_air += 1;
            }
            if input.registry.is_fluid(state) {
                fluid_count += 1;
            }
            let idx = match distinct_blocks.iter().position(|&v| v == state) {
                Some(idx) => idx as u32,
                None => {
                    let idx = distinct_blocks.len() as u32;
                    distinct_blocks.push(state);
                    idx
                }
            };
            block_idx[i] = idx;
        }
        let (block_bits, block_global) = block_palette_bits(distinct_blocks.len());
        let block_entries = if block_global {
            block_slice
        } else {
            &block_idx
        };

        let mut distinct_biomes: Vec<u32> = Vec::new();
        let mut biome_idx = vec![0u32; SECTION_VOLUME];
        for (i, &biome) in biome_slice.iter().enumerate() {
            let idx = match distinct_biomes.iter().position(|&v| v == biome) {
                Some(idx) => idx as u32,
                None => {
                    let idx = distinct_biomes.len() as u32;
                    distinct_biomes.push(biome);
                    idx
                }
            };
            biome_idx[i] = idx;
        }
        let (biome_bits, biome_global) = biome_palette_bits(distinct_biomes.len());
        let biome_entries = if biome_global {
            biome_slice
        } else {
            &biome_idx
        };

        // LevelChunkSection.write
        sections_buf.extend_from_slice(&non_air.to_be_bytes()); // nonEmptyBlockCount
        sections_buf.extend_from_slice(&fluid_count.to_be_bytes()); // fluidCount
        write_paletted_container(
            &mut sections_buf,
            block_entries,
            block_bits,
            block_global,
            &distinct_blocks,
        );
        write_paletted_container(
            &mut sections_buf,
            biome_entries,
            biome_bits,
            biome_global,
            &distinct_biomes,
        );
    }
    write_varint(&mut chunk_data, sections_buf.len() as i32);
    chunk_data.extend_from_slice(&sections_buf);
    chunk_data.extend_from_slice(&crate::block_entities::block_entities_chunk_payload(
        input.block_entities,
    ));

    let mut out = Vec::with_capacity(
        8 + chunk_data.len() + 64 + 2 * SECTION_COUNT * (2 + LIGHT_SECTION_BYTES),
    );
    out.extend_from_slice(&input.chunk_x.to_be_bytes());
    out.extend_from_slice(&input.chunk_z.to_be_bytes());
    out.extend_from_slice(&chunk_data);
    write_full_light_data(&mut out, sky_levels, block_levels);
    out
}

/// 读取 779 入站帧的 `VarInt(id)` 与剩余载荷。
pub fn split_inbound(frame: &BytesMut) -> Option<(i32, &[u8])> {
    let mut pos = 0;
    let id = read_varint(frame, &mut pos)?;
    Some((id, &frame[pos..]))
}

// ── 26.4.1 菜单 / 实体 / BossBar / 跨服 载荷（均以官方 STREAM_CODEC 探针为基准）──

/// NBT 字符串（u16 大端长度 + UTF-8 字节）；委托 `qexed_packet::codec::nbt`。
fn write_nbt_string(out: &mut Vec<u8>, text: &str) {
    let _ = write_nbt_bytes(out, text.as_bytes());
}

/// 命名字符串标签（类型 + 名 + 值）；委托 `qexed_packet::codec::nbt::write_named_tag`。
fn write_nbt_tag_string(out: &mut Vec<u8>, name: &str, value: &str) {
    let _ = write_named_tag(out, name, &Tag::String(Arc::from(value)));
}

/// 命名字节标签（类型 + 名 + 值）；委托 `qexed_packet::codec::nbt::write_named_tag`。
fn write_nbt_tag_byte(out: &mut Vec<u8>, name: &str, value: bool) {
    let _ = write_named_tag(out, name, &Tag::Byte(i8::from(value)));
}

/// 把 JSON 文本组件（插件 `display_name`，如 `{"text":"入口","color":"gold","bold":true}`）
/// 转为 26.4.1 网络组件 NBT；非 JSON 文本按字面量 TAG_String 编码（同 `Component.literal`）。
pub fn component_from_display_name(text: &str) -> Vec<u8> {
    let trimmed = text.trim();
    if !trimmed.starts_with('{') && !trimmed.starts_with('[') {
        return component_literal(text);
    }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return component_literal(text);
    };
    match value {
        serde_json::Value::String(s) => component_literal(&s),
        serde_json::Value::Object(_) => {
            let mut out = Vec::new();
            write_component_compound(&mut out, &value);
            out
        }
        serde_json::Value::Array(items) => {
            let mut out = Vec::new();
            out.push(0x0a); // 根复合标签：extra = [...]
            out.push(0x09);
            write_nbt_string(&mut out, "extra");
            out.push(0x0a);
            out.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for item in &items {
                write_component_compound_body(&mut out, item);
            }
            out.push(0x00);
            out
        }
        _ => component_literal(text),
    }
}

fn write_component_compound(out: &mut Vec<u8>, value: &serde_json::Value) {
    out.push(0x0a);
    write_component_compound_body(out, value);
    out.push(0x00);
}

fn write_component_compound_body(out: &mut Vec<u8>, value: &serde_json::Value) {
    let serde_json::Value::Object(map) = value else {
        write_nbt_tag_string(out, "text", &json_scalar_text(value));
        return;
    };
    for key in [
        "color",
        "text",
        "translate",
        "bold",
        "italic",
        "underlined",
        "strikethrough",
        "obfuscated",
    ] {
        let Some(field) = map.get(key) else {
            continue;
        };
        match key {
            "bold" | "italic" | "underlined" | "strikethrough" | "obfuscated" => {
                if let Some(flag) = field.as_bool() {
                    write_nbt_tag_byte(out, key, flag);
                }
            }
            _ => {
                if let Some(text) = field.as_str() {
                    write_nbt_tag_string(out, key, text);
                } else if field.is_number() || field.is_boolean() {
                    write_nbt_tag_string(out, key, &json_scalar_text(field));
                }
            }
        }
    }
    if let Some(serde_json::Value::Array(extra)) = map.get("extra")
        && !extra.is_empty() {
            out.push(0x09);
            write_nbt_string(out, "extra");
            out.push(0x0a);
            out.extend_from_slice(&(extra.len() as i32).to_be_bytes());
            for item in extra {
                write_component_compound_body(out, item);
            }
        }
}

fn json_scalar_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// 26.4.1 `SynchedEntityData.DataValue` 序列化器 ID（`EntityDataSerializers.bootstrap()` 注册顺序）。
/// 26.4.1 注册顺序：BYTE=0、INT=1、LONG=2、FLOAT=3、STRING=4、COMPONENT=5、
/// OPTIONAL_COMPONENT=6、ITEM_STACK=7、BOOLEAN=8、ROTATIONS=9、BLOCK_POS=10、
/// OPTIONAL_BLOCK_POS=11、DIRECTION=12、OPTIONAL_LIVING_ENTITY_REFERENCE=13、
/// BLOCK_STATE=14、OPTIONAL_BLOCK_STATE=15、PARTICLE=16 …
pub const ENTITY_DATA_BYTE: i32 = 0;
pub const ENTITY_DATA_INT: i32 = 1;
pub const ENTITY_DATA_LONG: i32 = 2;
pub const ENTITY_DATA_FLOAT: i32 = 3;
pub const ENTITY_DATA_STRING: i32 = 4;
pub const ENTITY_DATA_COMPONENT: i32 = 5;
pub const ENTITY_DATA_OPTIONAL_COMPONENT: i32 = 6;
pub const ENTITY_DATA_ITEM_STACK: i32 = 7;
pub const ENTITY_DATA_BOOLEAN: i32 = 8;

/// `ENTITY_DATA_INT` 序列化器值编码：`ByteBufCodecs.VAR_INT`（LEB128 VarInt，不是 4 字节定长 BE）。
/// 若误写定长 BE，客户端会只读首字节并把剩余字节误解析为后续 `DataValue`
/// （经验球 amount=5 的 `00 00 00 05` 会被解析成 index=0 `DATA_SHARED_FLAGS_ID=0x05` 着火）。
pub fn entity_data_int_value(value: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    write_varint(&mut out, value);
    out
}

/// `ClientboundSetEntityDataPacket`：entityId VarInt + 若干 `(index u8, serializer VarInt, value)` + 0xff。
pub fn set_entity_data_payload(entity_id: i32, values: &[(u8, i32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8);
    write_varint(&mut out, entity_id);
    for (index, serializer, value) in values {
        out.push(*index);
        write_varint(&mut out, *serializer);
        out.extend_from_slice(value);
    }
    out.push(0xff);
    out
}

/// 实体自定义名称（index=2 OPTIONAL_COMPONENT）+ 可见（index=3 BOOLEAN）+ 终止符。
pub fn entity_custom_name_payload(entity_id: i32, display_name: &str) -> Vec<u8> {
    let mut optional = Vec::with_capacity(1 + display_name.len() + 8);
    optional.push(0x01); // Optional.present
    optional.extend_from_slice(&component_from_display_name(display_name));
    set_entity_data_payload(
        entity_id,
        &[
            (2, ENTITY_DATA_OPTIONAL_COMPONENT, optional),
            (3, ENTITY_DATA_BOOLEAN, vec![0x01]),
        ],
    )
}

/// 生物生命值（LivingEntity `DATA_HEALTH_ID` index=9，FLOAT serializer）+ 终止符。
pub fn entity_health_payload(entity_id: i32, health: f32) -> Vec<u8> {
    set_entity_data_payload(
        entity_id,
        &[(9, ENTITY_DATA_FLOAT, health.to_bits().to_be_bytes().to_vec())],
    )
}

/// 掉落物实体物品栈（ItemEntity `DATA_ITEM` index=8，ITEM_STACK serializer）。
pub fn entity_item_payload(entity_id: i32, stack: &crate::player::ItemStack) -> Vec<u8> {
    let mut buf = Vec::new();
    write_item_stack_with_components(&mut buf, stack);
    set_entity_data_payload(entity_id, &[(8, ENTITY_DATA_ITEM_STACK, buf)])
}

/// `Mth.packDegrees`：`(int)(deg * 256 / 360)` 取低 8 位。
pub fn pack_degrees(degrees: f32) -> u8 {
    (degrees * 256.0 / 360.0) as i32 as u8
}

/// `ClientboundAddEntityPacket`（26.4.1）：
/// id VarInt + uuid 16 + type VarInt + x/y/z 3×f64 + movement LP Vec3(0 单字节) +
/// xRot u8 + yRot u8 + yHeadRot u8 + data VarInt。
#[allow(clippy::too_many_arguments)]
pub fn add_entity_payload(
    entity_id: i32,
    uuid: &[u8; 16],
    type_id: i32,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    head_yaw: f32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    write_varint(&mut out, entity_id);
    out.extend_from_slice(uuid);
    write_varint(&mut out, type_id);
    out.extend_from_slice(&x.to_bits().to_be_bytes());
    out.extend_from_slice(&y.to_bits().to_be_bytes());
    out.extend_from_slice(&z.to_bits().to_be_bytes());
    out.push(0x00); // movement Vec3(0,0,0) 的 LP_STREAM_CODEC（单字节回退）
    out.push(pack_degrees(pitch));
    out.push(pack_degrees(yaw));
    out.push(pack_degrees(head_yaw));
    write_varint(&mut out, 0); // data
    out
}

/// `ClientboundCommandSuggestionsPacket`（1.20.3+）：
/// transactionId VarInt + start VarInt + length VarInt + matches `SuggestionMatchNbt` 列表
/// （match_text String + tooltip Option<AnyNbt>，这里不附 tooltip）。
pub fn command_suggestions_payload(
    transaction_id: i32,
    start: i32,
    length: i32,
    matches: &[String],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + matches.len() * 16);
    write_varint(&mut out, transaction_id);
    write_varint(&mut out, start);
    write_varint(&mut out, length);
    write_varint(&mut out, matches.len() as i32);
    for entry in matches {
        write_string(&mut out, entry);
        out.push(0);
    }
    out
}

/// `ClientboundInitializeBorderPacket`：中心/旧新尺寸/插值刻/最大尺寸/警告。
pub fn initialize_border_payload(
    center_x: f64,
    center_z: f64,
    old_size: f64,
    new_size: f64,
    lerp_time: i64,
    absolute_max_size: i32,
    warning_blocks: i32,
    warning_time: i32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    out.extend_from_slice(&center_x.to_bits().to_be_bytes());
    out.extend_from_slice(&center_z.to_bits().to_be_bytes());
    out.extend_from_slice(&old_size.to_bits().to_be_bytes());
    out.extend_from_slice(&new_size.to_bits().to_be_bytes());
    write_varlong(&mut out, lerp_time);
    write_varint(&mut out, absolute_max_size);
    write_varint(&mut out, warning_blocks);
    write_varint(&mut out, warning_time);
    out
}

/// `ClientboundOpenSignEditorPacket`：BlockPos + SignTextSlot（0 背面 / 1 正面 VarInt）。
pub fn open_sign_editor_payload(pos: (i32, i32, i32), front: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(12);
    out.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
    write_varint(&mut out, if front { 1 } else { 0 });
    out
}

/// `ClientboundRemoveEntitiesPacket`：VarInt count + 每个 entityId VarInt。
pub fn remove_entities_payload(entity_ids: &[i32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + entity_ids.len() * 2);
    write_varint(&mut out, entity_ids.len() as i32);
    for &id in entity_ids {
        write_varint(&mut out, id);
    }
    out
}

/// `ClientboundTeleportEntityPacket`（26.4.1）：
/// entityId VarInt + PositionMoveRotation(3×f64 pos + 3×f64 delta + f32 yRot + f32 xRot) +
/// Relative 位集 int32 BE(0) + onGround bool。
#[allow(clippy::too_many_arguments)]
pub fn teleport_entity_payload(
    entity_id: i32,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    on_ground: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(62);
    write_varint(&mut out, entity_id);
    for value in [x, y, z, 0.0, 0.0, 0.0] {
        out.extend_from_slice(&value.to_bits().to_be_bytes());
    }
    out.extend_from_slice(&yaw.to_bits().to_be_bytes());
    out.extend_from_slice(&pitch.to_bits().to_be_bytes());
    out.extend_from_slice(&0_u32.to_be_bytes()); // Relative.SET_STREAM_CODEC(空集)
    out.push(u8::from(on_ground));
    out
}

/// 字符串键 → 稳定的 16 字节 UUID（两个 FNV-1a 64 位哈希）。
pub fn stable_uuid_bytes(key: &str) -> [u8; 16] {
    fn fnv1a(seed: u64, bytes: &[u8]) -> u64 {
        let mut hash = seed;
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }
    let high = fnv1a(0xcbf2_9ce4_8422_2325, key.as_bytes());
    let low = fnv1a(0x8422_2325_cbf2_9ce4, key.as_bytes());
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&high.to_be_bytes());
    out[8..].copy_from_slice(&low.to_be_bytes());
    out
}

/// BossBar 颜色名称 → 26.4.1 `BossBarColor` 序号
/// （PINK, BLUE, RED, GREEN, YELLOW, PURPLE, WHITE）。
pub fn boss_bar_color_id(color: &str) -> i32 {
    match color.trim().to_ascii_lowercase().as_str() {
        "pink" => 0,
        "blue" => 1,
        "green" => 3,
        "yellow" => 4,
        "purple" => 5,
        "white" => 6,
        _ => 2, // red 为 v4 默认
    }
}

/// BossBar 样式名称 → `BossBarOverlay` 序号（PROGRESS, NOTCHED_6, NOTCHED_10, NOTCHED_12, NOTCHED_20）。
pub fn boss_bar_overlay_id(overlay: &str) -> i32 {
    match overlay.trim().to_ascii_lowercase().as_str() {
        "notched_6" => 1,
        "notched_10" => 2,
        "notched_12" => 3,
        "notched_20" => 4,
        _ => 0, // progress
    }
}

/// `ClientboundBossEventPacket` ADD：uuid + action VarInt(0) + title Component +
/// progress f32 BE + color VarInt + overlay VarInt + flags u8(0)。
pub fn boss_event_add_payload(
    uuid: &[u8; 16],
    title: &str,
    progress: f32,
    color: &str,
    overlay: &str,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(40);
    out.extend_from_slice(uuid);
    write_varint(&mut out, 0); // ADD
    out.extend_from_slice(&component_literal(title));
    out.extend_from_slice(&progress.clamp(0.0, 1.0).to_bits().to_be_bytes());
    write_varint(&mut out, boss_bar_color_id(color));
    write_varint(&mut out, boss_bar_overlay_id(overlay));
    out.push(0); // flags: darken=false, play_boss_music=false, create_world_fog=false
    out
}

/// `ClientboundBossEventPacket` REMOVE：uuid + action VarInt(1)。
pub fn boss_event_remove_payload(uuid: &[u8; 16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(17);
    out.extend_from_slice(uuid);
    write_varint(&mut out, 1); // REMOVE
    out
}

/// `ClientboundPlayerInfoRemovePacket`：VarInt count + N×16B UUID。
pub fn player_info_remove_payload(uuids: &[[u8; 16]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + uuids.len() * 16);
    write_varint(&mut out, uuids.len() as i32);
    for uuid in uuids {
        out.extend_from_slice(uuid);
    }
    out
}

/// `ClientboundTransferPacket`：host String + port VarInt（1.20.5+ 跨服重定向）。
pub fn transfer_payload(host: &str, port: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(host.len() + 8);
    write_string(&mut out, host);
    write_varint(&mut out, i32::from(port));
    out
}

/// 动作栏文本 `ClientboundSetActionBarTextPacket`：Component NBT。
pub fn set_action_bar_text_payload(text: &str) -> Vec<u8> {
    component_from_display_name(text)
}

/// `ClientboundUpdateMobEffectPacket`（26.4.1）：entityId VarInt + effect VarInt +
/// amplifier VarInt + duration VarInt + flags u8（0x01 ambient / 0x02 particles / 0x04 icon）。
pub fn update_mob_effect_payload(
    entity_id: i32,
    effect_id: u32,
    amplifier: i32,
    duration: i32,
    flags: u8,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    write_varint(&mut out, entity_id);
    write_varint(&mut out, effect_id as i32);
    write_varint(&mut out, amplifier);
    write_varint(&mut out, duration);
    out.push(flags);
    out
}

/// `ClientboundRemoveMobEffectPacket`（26.4.1）：entityId VarInt + effect VarInt。
pub fn remove_mob_effect_payload(entity_id: i32, effect_id: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(8);
    write_varint(&mut out, entity_id);
    write_varint(&mut out, effect_id as i32);
    out
}

/// `ClientboundSetTitleTextPacket`：Component NBT。
pub fn set_title_text_payload(text: &str) -> Vec<u8> {
    component_from_display_name(text)
}

/// `ClientboundSetSubtitleTextPacket`：Component NBT。
pub fn set_subtitle_text_payload(text: &str) -> Vec<u8> {
    component_from_display_name(text)
}

/// `ClientboundSetTitlesAnimationPacket`：fadeIn VarInt + stay VarInt + fadeOut VarInt。
pub fn set_titles_animation_payload(fade_in: i32, stay: i32, fade_out: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(12);
    write_varint(&mut out, fade_in.max(0));
    write_varint(&mut out, stay.max(0));
    write_varint(&mut out, fade_out.max(0));
    out
}

/// `ClientboundClearTitlesPacket`：reset bool。
pub fn clear_titles_payload(reset: bool) -> Vec<u8> {
    vec![u8::from(reset)]
}

/// `ClientboundOpenScreenPacket`：window_id VarInt + menu_type VarInt + title Component。
pub fn open_screen_payload(window_id: i32, menu_type: i32, title: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(10 + title.len());
    write_varint(&mut out, window_id);
    write_varint(&mut out, menu_type);
    out.extend_from_slice(&component_literal(title));
    out
}

/// `ClientboundContainerClosePacket`：window_id VarInt。
pub fn container_close_payload(window_id: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    write_varint(&mut out, window_id);
    out
}

/// 菜单槽位物品：带 `qexed_menu_item` CustomData、可选 ItemName 与 Lore 组件补丁。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuItemStack {
    pub item_id: u32,
    pub count: i32,
    pub custom_id: String,
    pub name: String,
    pub lore: Vec<String>,
}

impl MenuItemStack {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.item_id == 0 || self.count <= 0
    }
}

/// 写 `ItemStack.OPTIONAL_STREAM_CODEC`（组件补丁按 ID 升序：custom_data=0、item_name=9、lore=11）。
pub fn write_menu_item_stack(out: &mut Vec<u8>, stack: &MenuItemStack) {
    if stack.is_empty() {
        write_varint(out, 0);
        return;
    }
    write_varint(out, stack.count);
    write_varint(out, stack.item_id as i32);
    let mut components = Vec::new();
    let mut count = 0i32;
    if !stack.custom_id.trim().is_empty() {
        components.push(0x00); // CustomData 组件 ID 0
        components.push(0x0a); // TAG_Compound（26.4.1 writeAnyTag 单字节标签类型）
        write_nbt_tag_string(&mut components, "qexed_menu_item", stack.custom_id.trim());
        components.push(0x00); // TAG_End
        count += 1;
    }
    let name = stack.name.trim();
    if !name.is_empty() {
        components.push(0x09); // ItemName 组件 ID 9
        components.extend_from_slice(&component_literal(name));
        count += 1;
    }
    if !stack.lore.is_empty() {
        components.push(0x0b); // Lore 组件 ID 11
        write_varint(&mut components, stack.lore.len() as i32);
        for line in &stack.lore {
            components.extend_from_slice(&component_literal(line));
        }
        count += 1;
    }
    // DataComponentPatch：present_count VarInt + removed_count VarInt + 各组件条目。
    write_varint(out, count);
    write_varint(out, 0);
    out.extend_from_slice(&components);
}

/// 通用窗口 `ClientboundContainerSetContentPacket`：window_id + state_id + VarInt count + 槽位栈 + carried。
pub fn container_set_content_menu_payload(
    window_id: i32,
    state_id: i32,
    slots: &[MenuItemStack],
    carried: &MenuItemStack,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + slots.len() * 16);
    write_varint(&mut out, window_id);
    write_varint(&mut out, state_id);
    write_varint(&mut out, slots.len() as i32);
    for slot in slots {
        write_menu_item_stack(&mut out, slot);
    }
    write_menu_item_stack(&mut out, carried);
    out
}

/// 任意窗口 `ClientboundContainerSetSlotPacket`：window_id + state_id + slot i16 BE + ItemStack。
pub fn container_set_slot_payload_for(
    window_id: i32,
    state_id: i32,
    slot: i16,
    stack: &MenuItemStack,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    write_varint(&mut out, window_id);
    write_varint(&mut out, state_id);
    out.extend_from_slice(&slot.to_be_bytes());
    write_menu_item_stack(&mut out, stack);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::ItemStack;

    #[test]
    fn level_event_payload_matches_official_26_4_1_layout() {
        assert_eq!(
            hex(&level_event_payload(1001, (0, 0, 0), 0, true)),
            "000003e900000000000000000000000001"
        );
        let pos = (1, 64, -3);
        let payload = level_event_payload(1002, pos, 7, false);
        let mut expected = Vec::new();
        expected.extend_from_slice(&1002_i32.to_be_bytes());
        expected.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
        expected.extend_from_slice(&7_i32.to_be_bytes());
        expected.push(0);
        assert_eq!(payload, expected);
        assert_eq!(payload.len(), 17);
    }

    #[test]
    fn entity_data_serializer_ids_and_indices_match_26_4_1() {
        // 官方 EntityDataSerializers.bootstrap() 注册序号。
        assert_eq!(
            (
                ENTITY_DATA_BYTE,
                ENTITY_DATA_INT,
                ENTITY_DATA_LONG,
                ENTITY_DATA_FLOAT,
                ENTITY_DATA_STRING,
                ENTITY_DATA_COMPONENT,
                ENTITY_DATA_OPTIONAL_COMPONENT,
                ENTITY_DATA_ITEM_STACK,
                ENTITY_DATA_BOOLEAN
            ),
            (0, 1, 2, 3, 4, 5, 6, 7, 8)
        );
        // LivingEntity.DATA_HEALTH_ID = 8 + 1 = 9，FLOAT serializer = 3。
        assert_eq!(
            hex(&entity_health_payload(42, 20.0)),
            "2a090341a00000ff"
        );
        // ItemEntity.DATA_ITEM = 8（Entity 8 个字段 0..7），ITEM_STACK serializer = 7；空栈写 count=0。
        assert_eq!(hex(&entity_item_payload(42, &ItemStack::empty())), "2a080700ff");
    }

    #[test]
    fn block_pos_roundtrip_matches_vanilla_packing() {
        for (x, y, z) in [
            (0, 0, 0),
            (1, 64, -3),
            (-30_000_000, -2048, 29_999_999),
            (8, 70, 8),
        ] {
            assert_eq!(unpack_block_pos(pack_block_pos(x, y, z)), (x, y, z));
        }
        // 26.4.1 官方 BlockPos.PACKED_* 常量：(x << 38) | (z << 12) | y
        assert_eq!(pack_block_pos(1, 2, 3), (1i64 << 38) | (3i64 << 12) | 2);
    }

    #[test]
    fn paletted_container_zero_bits_has_single_entry_and_no_longs() {
        let mut out = Vec::new();
        write_paletted_container(&mut out, &[0u32; 4096], 0, false, &[1]);
        // SingleValuePalette：bits=0 后直接写全局 ID，无调色板长度与 packed longs。
        assert_eq!(out, vec![0, 1]);
    }

    #[test]
    fn paletted_container_four_bits_has_256_longs() {
        let mut out = Vec::new();
        write_paletted_container(&mut out, &[2u32; 4096], 4, false, &[1, 2, 3]);
        assert_eq!(out[0], 4);
        assert_eq!(out[1], 3); // palette size
        assert_eq!(out.len(), 1 + 1 + 3 + 256 * 8);
    }

    #[test]
    fn palette_bits_follow_26_4_1_strategy() {
        assert_eq!(block_palette_bits(1), (0, false));
        assert_eq!(block_palette_bits(4), (4, false));
        assert_eq!(block_palette_bits(8), (4, false));
        assert_eq!(block_palette_bits(16), (4, false));
        assert_eq!(block_palette_bits(17), (5, false));
        assert_eq!(block_palette_bits(257), (16, true));
        assert_eq!(biome_palette_bits(1), (0, false));
        assert_eq!(biome_palette_bits(3), (2, false));
        assert_eq!(biome_palette_bits(4), (2, false));
        assert_eq!(biome_palette_bits(68), (7, false));
        assert_eq!(biome_palette_bits(257), (7, true));
    }

    #[test]
    fn light_data_matches_26_4_1_bit_set_and_empty_section_rules() {
        let sky = vec![0u8; CHUNK_VOLUME];
        let block = vec![0u8; CHUNK_VOLUME];
        let mut data = Vec::new();
        write_full_light_data(&mut data, &sky, &block);
        let mut pos = 0;
        // 26 个光照段：0 下 padding、1..=24 世界、25 上 padding。
        // 天空光仅上 padding 非空（全 15）。
        assert_eq!(read_varint(&data, &mut pos), Some(4));
        assert_eq!(&data[pos..pos + 4], &[0x00, 0x00, 0x00, 0x02]);
        pos += 4;
        assert_eq!(read_varint(&data, &mut pos), Some(0)); // blockPresentMask
        // emptySky = bit0..24；emptyBlock = bit0..25。
        assert_eq!(read_varint(&data, &mut pos), Some(4));
        assert_eq!(&data[pos..pos + 4], &[0xff, 0xff, 0xff, 0x01]);
        pos += 4;
        assert_eq!(read_varint(&data, &mut pos), Some(4));
        assert_eq!(&data[pos..pos + 4], &[0xff, 0xff, 0xff, 0x03]);
        pos += 4;
        assert_eq!(read_varint(&data, &mut pos), Some(1)); // skyUpdates
        assert_eq!(read_varint(&data, &mut pos), Some(2048));
        assert!(data[pos..pos + 2048].iter().all(|&b| b == 0xff));
        pos += 2048;
        assert_eq!(read_varint(&data, &mut pos), Some(0)); // blockUpdates
        assert_eq!(pos, data.len());
    }

    #[test]
    fn real_light_data_encodes_nonzero_sections_and_delta_masks() {
        let mut sky = vec![0u8; CHUNK_VOLUME];
        let mut block = vec![0u8; CHUNK_VOLUME];
        // 顶层 section（section 23）天空光 15；中层一个方块光 14。
        for value in &mut sky[23 * 4096..24 * 4096] {
            *value = 15;
        }
        block[10 * 4096 + 2790] = 14;
        let mut data = Vec::new();
        write_full_light_data(&mut data, &sky, &block);
        let mut pos = 0;
        assert_eq!(read_varint(&data, &mut pos), Some(4));
        assert_eq!(&data[pos..pos + 4], &[0x00, 0x00, 0x00, 0x03]); // bits 24,25
        pos += 4;
        assert_eq!(read_varint(&data, &mut pos), Some(2));
        assert_eq!(&data[pos..pos + 2], &[0x00, 0x08]); // bit 11
        pos += 2;
        // emptySky bits 0..23（bottom padding + sections 0..22）
        let len = read_varint(&data, &mut pos).unwrap() as usize;
        assert_eq!(len, 3);
        assert_eq!(&data[pos..pos + len], &[0xff, 0xff, 0xff]);
        pos += len;
        // emptyBlock 除 bit11 外全部 26 位
        let len = read_varint(&data, &mut pos).unwrap() as usize;
        assert_eq!(len, 4);
        assert_eq!(&data[pos..pos + len], &[0xff, 0xf7, 0xff, 0x03]);
        pos += len;
        assert_eq!(read_varint(&data, &mut pos), Some(2)); // sky arrays: section23 + top padding
        assert_eq!(read_varint(&data, &mut pos), Some(2048));
        assert!(data[pos..pos + 2048].iter().all(|&b| b == 0xff));
        pos += 2048;
        assert_eq!(read_varint(&data, &mut pos), Some(2048));
        assert!(data[pos..pos + 2048].iter().all(|&b| b == 0xff));
        pos += 2048;
        assert_eq!(read_varint(&data, &mut pos), Some(1)); // block arrays
        assert_eq!(read_varint(&data, &mut pos), Some(2048));
        assert_eq!(data[pos..pos + 2048].iter().filter(|&&b| b != 0).count(), 1);
        pos += 2048;
        assert_eq!(pos, data.len());

        let changed_sky = [false; SECTION_COUNT];
        let mut changed_block = [false; SECTION_COUNT];
        assert!(light_update_payload(1, -2, &sky, &block, &changed_sky, &changed_block).is_none());
        changed_block[10] = true;
        block[10 * 4096 + 2790] = 0;
        let delta = light_update_payload(2, -3, &sky, &block, &changed_sky, &changed_block)
            .expect("delta payload");
        let mut p = 0;
        assert_eq!(read_varint(&delta, &mut p), Some(2));
        assert_eq!(read_varint(&delta, &mut p), Some(-3));
        assert_eq!(read_varint(&delta, &mut p), Some(0)); // skyPresent
        assert_eq!(read_varint(&delta, &mut p), Some(0)); // blockPresent
        // emptySky 无；emptyBlock bit11
        assert_eq!(read_varint(&delta, &mut p), Some(0));
        assert_eq!(read_varint(&delta, &mut p), Some(2));
        assert_eq!(&delta[p..p + 2], &[0x00, 0x08]);
        p += 2;
        assert_eq!(read_varint(&delta, &mut p), Some(0));
        assert_eq!(read_varint(&delta, &mut p), Some(0));
        assert_eq!(p, delta.len());
    }

    #[test]
    fn new_779_payloads_match_official_codec_samples() {
        let hex = |b: &[u8]| b.iter().map(|v| format!("{v:02x}")).collect::<String>();
        assert_eq!(hex(&system_chat_payload("hi", false)), "080002686900");
        assert_eq!(
            hex(&set_time_payload(1000, Some((0, 1000, 0.25, 1.0)))),
            "00000000000003e80100e8073e8000003f800000"
        );
        assert_eq!(hex(&set_experience_payload(0.5, 3, 100)), "3f0000000364");
        assert_eq!(
            hex(&container_set_slot_payload(36, &ItemStack::new(1, 5))),
            "0000002405010000"
        );
        assert_eq!(hex(&set_cursor_item_payload(&ItemStack::new(1, 5))), "05010000");
        assert_eq!(
            hex(&player_combat_kill_payload(1, "died")),
            "0108000464696564"
        );
        assert_eq!(
            hex(&respawn_payload(0, 3)),
            "00136d696e6563726166743a6f766572776f726c6400000000003f03"
        );
    }

    #[test]
    fn container_content_maps_36_inventory_slots_to_46_menu_slots() {
        let mut inv = vec![ItemStack::empty(); 36];
        inv[0] = ItemStack::new(1, 64); // hotbar 0 -> menu slot 36
        inv[9] = ItemStack::new(2, 7); // main 0 -> menu slot 9
        let payload = container_set_content_payload(&inv);
        let mut pos = 0;
        assert_eq!(read_varint(&payload, &mut pos), Some(0));
        assert_eq!(read_varint(&payload, &mut pos), Some(0));
        assert_eq!(read_varint(&payload, &mut pos), Some(46));
        let mut stacks = Vec::new();
        for _ in 0..46 {
            stacks.push(read_item_stack(&payload, &mut pos).unwrap());
        }
        assert_eq!(stacks[0], (0, 0));
        assert_eq!(stacks[9], (2, 7));
        assert_eq!(stacks[36], (1, 64));
        assert_eq!(stacks[45], (0, 0));
        assert_eq!(read_item_stack(&payload, &mut pos).unwrap(), (0, 0));
    }

    #[test]
    fn item_stack_component_patch_encodes_779_extensions() {
        use qexed_plugin_api::ItemEnchantment;
        let mut stack = ItemStack::new(3, 2);
        stack.name = "万魂幡".into();
        stack.lore = vec!["第一行".into(), "第二行".into()];
        stack.enchantments = vec![ItemEnchantment {
            id: "minecraft:sharpness".into(),
            level: 5,
        }];
        stack.custom_model_data = Some(1234);
        stack.damage = Some(7);
        let bytes = set_cursor_item_payload(&stack);
        let mut pos = 0;
        assert_eq!(read_varint(&bytes, &mut pos), Some(2));
        assert_eq!(read_varint(&bytes, &mut pos), Some(3));
        assert_eq!(read_varint(&bytes, &mut pos), Some(5)); // 5 个组件
        assert_eq!(read_varint(&bytes, &mut pos), Some(0)); // 0 个移除
        let mut ids = Vec::new();
        for _ in 0..5 {
            let id = read_varint(&bytes, &mut pos).unwrap();
            ids.push(id);
            match id {
                COMPONENT_DAMAGE => assert_eq!(read_varint(&bytes, &mut pos), Some(7)),
                COMPONENT_ITEM_NAME => {
                    assert_eq!(&bytes[pos..pos + 2], &component_from_display_name("万魂幡")[..2]);
                    pos += component_from_display_name("万魂幡").len();
                }
                COMPONENT_LORE => {
                    assert_eq!(read_varint(&bytes, &mut pos), Some(2));
                    for line in ["第一行", "第二行"] {
                        let encoded = component_from_display_name(line);
                        assert_eq!(&bytes[pos..pos + encoded.len()], &encoded[..]);
                        pos += encoded.len();
                    }
                }
                COMPONENT_ENCHANTMENTS => {
                    assert_eq!(read_varint(&bytes, &mut pos), Some(1));
                    assert_eq!(read_varint(&bytes, &mut pos), Some(33)); // 26.4.1 sharpness registry id
                    assert_eq!(read_varint(&bytes, &mut pos), Some(5));
                }
                COMPONENT_CUSTOM_MODEL_DATA => {
                    assert_eq!(read_varint(&bytes, &mut pos), Some(1)); // flags = floats
                    assert_eq!(read_varint(&bytes, &mut pos), Some(1)); // 1 float
                    assert_eq!(read_f32_be(&bytes, &mut pos), Some(1234.0));
                }
                other => panic!("unexpected component id {other}"),
            }
        }
        assert_eq!(ids, vec![3, 9, 11, 13, 17]);
        assert_eq!(pos, bytes.len());
        assert_eq!(
            read_item_stack(&bytes, &mut 0),
            None,
            "带组件补丁的栈不能被简单读取器解析"
        );
        let mut cursor = 0;
        assert_eq!(
            read_item_stack_with_components(&bytes, &mut cursor),
            Some(stack),
            "完整 DataComponentPatch 解码必须与编码前一致"
        );
        assert_eq!(cursor, bytes.len());
    }

    #[test]
    fn potion_contents_codec_matches_26_4_1_stream_codec() {
        assert_eq!(COMPONENT_POTION_CONTENTS, 54);
        // PotionContents.EMPTY = 无 potion、无颜色、无自定义效果、无自定义名称
        assert_eq!(POTION_CONTENTS_EMPTY, [0, 0, 0, 0]);
        assert_eq!(encode_potion_contents(None), Some(POTION_CONTENTS_EMPTY.to_vec()));
        let mut cursor = 0;
        assert_eq!(decode_potion_contents(&POTION_CONTENTS_EMPTY, &mut cursor), Some(None));
        assert_eq!(cursor, 4);

        for (name, id) in [
            ("water", 0),
            ("night_vision", 4),
            ("swiftness", 13),
            ("healing", 24),
            ("long_freezing", 47),
        ] {
            let bytes = encode_potion_contents(Some(name)).unwrap();
            assert_eq!(bytes, {
                let mut expected = vec![1];
                write_varint(&mut expected, id);
                expected.extend_from_slice(&[0, 0, 0]);
                expected
            });
            let mut cursor = 0;
            assert_eq!(decode_potion_contents(&bytes, &mut cursor), Some(Some(name)));
            assert_eq!(cursor, bytes.len());
        }
        assert_eq!(encode_potion_contents(Some("not_a_potion")), None);
    }

    #[test]
    fn title_and_action_bar_payloads_match_779_codec() {
        assert_eq!(set_title_text_payload("Big"), component_literal("Big"));
        assert_eq!(set_subtitle_text_payload("Small"), component_literal("Small"));
        assert_eq!(set_action_bar_text_payload("Bar"), component_literal("Bar"));
        assert_eq!(
            set_titles_animation_payload(10, 70, 20),
            vec![10, 70, 20]
        );
        assert_eq!(clear_titles_payload(true), vec![1]);
        assert_eq!(clear_titles_payload(false), vec![0]);
    }

    #[test]
    fn menu_slot_mapping_roundtrips() {
        for i in 0..36 {
            assert_eq!(menu_slot_to_inventory(inventory_to_menu_slot(i)), Some(i));
        }
        assert_eq!(menu_slot_to_inventory(0), None);
        assert_eq!(menu_slot_to_inventory(45), None);
    }

    #[test]
    fn chunk_pos_pack_matches_vanilla_and_roundtrips() {
        assert_eq!(pack_chunk_pos(1, -3), 1 | ((-3i32 as u32 as u64) << 32) as i64);
        for (cx, cz) in [(0, 0), (1, -3), (-17, 42), (i32::MIN, i32::MAX)] {
            assert_eq!(unpack_chunk_pos(pack_chunk_pos(cx, cz)), (cx, cz));
        }
        assert_eq!(set_chunk_cache_center_payload(2, -1), vec![2, 255, 255, 255, 255, 15]);
        assert_eq!(set_chunk_cache_radius_payload(4), vec![4]);
        assert_eq!(forget_level_chunk_payload(1, -3), pack_chunk_pos(1, -3).to_be_bytes());
    }

    #[test]
    fn bungeecord_connect_payload_matches_java_write_utf_and_channel_frame() {
        // Java DataOutput.writeUTF("Connect") + writeUTF("lobby")
        assert_eq!(
            bungeecord_connect_payload("lobby"),
            vec![
                0x00, 0x07, b'C', b'o', b'n', b'n', b'e', b'c', b't', 0x00, 0x05, b'l', b'o',
                b'b', b'b', b'y',
            ]
        );
        // Modified UTF-8：NUL -> C0 80；BMP 非 ASCII 3 字节；补充字符 UTF-16 代理对 6 字节。
        let mut out = Vec::new();
        write_java_utf(&mut out, "\0é😀");
        assert_eq!(
            out,
            vec![
                0x00, 0x0a, 0xc0, 0x80, 0xc3, 0xa9, 0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80,
            ]
        );
        // 空串保持 2 字节零长度。
        let mut empty = Vec::new();
        write_java_utf(&mut empty, "");
        assert_eq!(empty, vec![0x00, 0x00]);

        // 779 ClientboundCustomPayloadPacket：channel:String + RestBuffer(data)
        let data = bungeecord_connect_payload("lobby");
        let payload = custom_payload_payload(BUNGEECORD_CHANNEL_MODERN, &data);
        let (channel, rest) = parse_custom_payload(&payload).unwrap();
        assert_eq!(channel, "bungeecord:main");
        assert_eq!(rest, data.as_slice());
        assert_eq!(payload[0], BUNGEECORD_CHANNEL_MODERN.len() as u8); // 15 单字节 VarInt
        assert_eq!(&payload[1..16], BUNGEECORD_CHANNEL_MODERN.as_bytes());
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|v| format!("{v:02x}")).collect()
    }

    #[test]
    fn menu_and_entity_payloads_match_official_26_4_1_codec_probes() {
        // Probe3/6: OpenScreen(window 2, generic_9x1, Component.literal("Xiangqi"))
        assert_eq!(
            hex(&open_screen_payload(2, 0, "Xiangqi")),
            "02000800075869616e677169"
        );
        assert_eq!(hex(&container_close_payload(2)), "02");
        // Probe3: ContainerSetSlot(-1, 0, -1, EMPTY)
        assert_eq!(
            hex(&container_set_slot_payload_for(-1, 0, -1, &MenuItemStack::empty())),
            "ffffffff0f00ffff00"
        );
        // Probe6 stack_all: CustomData(qexed_menu_item=minecraft:paper) + ItemName("Hello") + Lore(["L1"])
        let named = MenuItemStack {
            item_id: 1169,
            count: 1,
            custom_id: "minecraft:paper".to_string(),
            name: "Hello".to_string(),
            lore: vec!["L1".to_string()],
        };
        let mut stack = Vec::new();
        write_menu_item_stack(&mut stack, &named);
        assert_eq!(
            hex(&stack),
            "0191090300000a08000f71657865645f6d656e755f6974656d000f6d696e6563726166743a7061706572000908000548656c6c6f0b010800024c31"
        );
        // Probe: ContainerSetContent(window 2, state 0, 9 slots 首槽 named、其余空、carried 空)
        let mut slots = vec![MenuItemStack::empty(); 9];
        slots[0] = named.clone();
        let content = container_set_content_menu_payload(2, 0, &slots, &MenuItemStack::empty());
        let mut expected = String::from("020009");
        expected.push_str(&hex(&stack));
        for _ in 1..9 {
            expected.push_str("00");
        }
        expected.push_str("00");
        assert_eq!(hex(&content), expected);

        // Probe3: SetEntityData(42, custom_name "NpcName" present, visible true)
        assert_eq!(
            hex(&entity_custom_name_payload(42, "NpcName")),
            "2a0206010800074e70634e616d65030801ff"
        );
        // Probe7: 带样式的组件（color=gold, bold=true）
        assert_eq!(
            hex(&component_from_display_name(
                r#"{"text":"Gold","color":"gold","bold":true}"#
            )),
            "0a080005636f6c6f720004676f6c64080004746578740004476f6c64010004626f6c640100"
        );
        // Probe7: SetEntityData 带 Compound 组件
        assert_eq!(
            hex(&entity_custom_name_payload(
                42,
                r#"{"text":"Gold","color":"gold","bold":true}"#
            )),
            "2a0206010a080005636f6c6f720004676f6c64080004746578740004476f6c64010004626f6c640100030801ff"
        );

        // Probe3: AddEntity(42, uuid, 1.5, 64.0, 2.5, xRot=180, yRot=0, villager, data 0, headYaw=180)
        let uuid: [u8; 16] = [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ];
        assert_eq!(
            hex(&add_entity_payload(42, &uuid, 145, 1.5, 64.0, 2.5, 0.0, 180.0, 180.0)),
            "2a00112233445566778899aabbccddeeff91013ff8000000000000405000000000000040040000000000000080008000"
        );
        // Probe6: yaw=180, headYaw=180
        assert_eq!(
            hex(&add_entity_payload(
                42,
                &[0u8; 16],
                145,
                1.5,
                64.0,
                2.5,
                180.0,
                0.0,
                180.0
            )),
            "2a0000000000000000000000000000000091013ff8000000000000405000000000000040040000000000000000808000"
        );
        // Probe3/7: RemoveEntities / TeleportEntity / BossBar / PlayerInfoRemove
        assert_eq!(hex(&remove_entities_payload(&[42])), "012a");
        assert_eq!(
            hex(&teleport_entity_payload(42, 1.5, 64.0, 2.5, 0.0, 0.0, true)),
            "2a3ff80000000000004050000000000000400400000000000000000000000000000000000000000000000000000000000000000000000000000000000001"
        );
        // Probe3 teleport with yRot=90 xRot=10 (对所有接口参数做一次换算校验)
        assert_eq!(
            hex(&teleport_entity_payload(42, 1.5, 65.0, 2.5, 90.0, 10.0, true)),
            "2a3ff80000000000004050400000000000400400000000000000000000000000000000000000000000000000000000000042b40000412000000000000001"
        );
        assert_eq!(
            hex(&boss_event_add_payload(&uuid, "Boss", 1.0, "red", "notched_10")),
            "00112233445566778899aabbccddeeff00080004426f73733f800000020200"
        );
        assert_eq!(
            hex(&boss_event_add_payload(&[0u8; 16], "Boss", 1.0, "red", "progress")),
            "0000000000000000000000000000000000080004426f73733f800000020000"
        );
        assert_eq!(
            hex(&boss_event_remove_payload(&uuid)),
            "00112233445566778899aabbccddeeff01"
        );
        assert_eq!(
            hex(&player_info_remove_payload(&[uuid])),
            "0100112233445566778899aabbccddeeff"
        );
        assert_eq!(hex(&set_action_bar_text_payload("bar")), "080003626172");
        assert_eq!(
            hex(&transfer_payload("127.0.0.1", 25566)),
            "093132372e302e302e31dec701"
        );
    }
}
