//! 26.4.1（协议 779）Play 线格式编解码辅助。
//!
//! 所有布局均依据官方映射 `joined-26.4.1.jar` 的 `STREAM_CODEC` 反编译结果，
//! 仅用于构造权威 779 基准帧；经 `qexed_translate` 自动投影到旧协议客户端。

use bytes::BytesMut;

use crate::registry::{AIR_STATE_ID, Registry};

pub const MIN_Y: i32 = -64;
pub const CHUNK_HEIGHT: i32 = 384;
pub const SECTION_COUNT: usize = (CHUNK_HEIGHT / 16) as usize;
pub const SECTION_VOLUME: usize = 4096;
pub const CHUNK_VOLUME: usize = (CHUNK_HEIGHT * 16 * 16) as usize;

pub const PACKET_BLOCK_CHANGED_ACK: &str = "minecraft:block_changed_ack";
pub const PACKET_BLOCK_UPDATE: &str = "minecraft:block_update";
pub const PACKET_CHUNK_BATCH_FINISHED: &str = "minecraft:chunk_batch_finished";
pub const PACKET_CHUNK_BATCH_START: &str = "minecraft:chunk_batch_start";
pub const PACKET_CONTAINER_SET_CONTENT: &str = "minecraft:container_set_content";
pub const PACKET_FORGET_LEVEL_CHUNK: &str = "minecraft:forget_level_chunk";
pub const PACKET_GAME_EVENT: &str = "minecraft:game_event";
pub const PACKET_KEEP_ALIVE: &str = "minecraft:keep_alive";
pub const PACKET_LEVEL_CHUNK_WITH_LIGHT: &str = "minecraft:level_chunk_with_light";
pub const PACKET_PLAYER_ABILITIES: &str = "minecraft:player_abilities";
pub const PACKET_PLAYER_INFO_UPDATE: &str = "minecraft:player_info_update";
pub const PACKET_PLAYER_POSITION: &str = "minecraft:player_position";
pub const PACKET_SET_DEFAULT_SPAWN_POSITION: &str = "minecraft:set_default_spawn_position";
pub const PACKET_SET_HEALTH: &str = "minecraft:set_health";
pub const PACKET_SET_HELD_SLOT: &str = "minecraft:set_held_slot";
pub const PACKET_SET_CHUNK_CACHE_CENTER: &str = "minecraft:set_chunk_cache_center";
pub const PACKET_SET_CHUNK_CACHE_RADIUS: &str = "minecraft:set_chunk_cache_radius";

pub const SERVERBOUND_CHUNK_BATCH_RECEIVED: i32 = 11;
pub const SERVERBOUND_KEEP_ALIVE: i32 = 28;
pub const SERVERBOUND_MOVE_PLAYER_POS: i32 = 30;
pub const SERVERBOUND_MOVE_PLAYER_POS_ROT: i32 = 31;
pub const SERVERBOUND_MOVE_PLAYER_ROT: i32 = 32;
pub const SERVERBOUND_MOVE_PLAYER_STATUS_ONLY: i32 = 33;
pub const SERVERBOUND_PLAYER_ACTION: i32 = 41;
pub const SERVERBOUND_USE_ITEM_ON: i32 = 66;

pub fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut value = value as u32;
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

pub fn read_varint(bytes: &[u8], pos: &mut usize) -> Option<i32> {
    let mut value: u32 = 0;
    for i in 0..5 {
        let b = *bytes.get(*pos)?;
        *pos += 1;
        value |= ((b & 0x7f) as u32) << (i * 7);
        if b & 0x80 == 0 {
            return Some(value as i32);
        }
    }
    None
}

pub fn write_string(out: &mut Vec<u8>, text: &str) {
    write_varint(out, text.len() as i32);
    out.extend_from_slice(text.as_bytes());
}

/// 779 `ClientboundKeepAlivePacket`：8 字节大端 long id。
pub fn keep_alive_payload(id: i64) -> Vec<u8> {
    id.to_be_bytes().to_vec()
}

/// 779 `ClientboundPlayerInfoUpdatePacket`：
/// `ADD_PLAYER(1) | UPDATE_LISTED(8) | UPDATE_LATENCY(16)`，按官方 `Action` 序号写 1 字节固定位集。
/// 用于把 keepalive 往返 RTT 回写给客户端，使 F3 / Tab 列表显示真实 ping。
pub fn player_info_latency_payload(uuid: &[u8; 16], username: &str, latency_ms: i32) -> Vec<u8> {
    let mut out = Vec::new();
    // FriendlyByteBuf.writeFixedBitSet(Action.values().length=8) 写 1 字节，低位为 ordinal。
    out.push((1 << 0) | (1 << 3) | (1 << 4));
    write_varint(&mut out, 1); // entries
    out.extend_from_slice(uuid);
    write_string(&mut out, username); // ADD_PLAYER: PLAYER_NAME
    write_varint(&mut out, 0); // ADD_PLAYER: GAME_PROFILE_PROPERTIES（空）
    out.push(1); // UPDATE_LISTED: true
    write_varint(&mut out, latency_ms.max(0)); // UPDATE_LATENCY
    out
}

/// `BlockPos.asLong()`：`x << 38 | y << 0 | z << 12`（26+12+26 位打包）。
pub fn pack_block_pos(x: i32, y: i32, z: i32) -> i64 {
    let px = (x as u64) & ((1u64 << 26) - 1);
    let py = (y as u64) & ((1u64 << 12) - 1);
    let pz = (z as u64) & ((1u64 << 26) - 1);
    ((px << 38) | (pz << 12) | py) as i64
}

pub fn unpack_block_pos(packed: i64) -> (i32, i32, i32) {
    let raw = packed as u64;
    let x = ((raw >> 38) & ((1u64 << 26) - 1)) as i64;
    let y = (raw & ((1u64 << 12) - 1)) as i64;
    let z = ((raw >> 12) & ((1u64 << 26) - 1)) as i64;
    let sign_extend = |v: i64, bits: u32| -> i32 {
        let shift = 64 - bits;
        ((v << shift) >> shift) as i32
    };
    (sign_extend(x, 26), sign_extend(y, 12), sign_extend(z, 26))
}

pub fn read_i64_be(bytes: &[u8], pos: &mut usize) -> Option<i64> {
    let slice = bytes.get(*pos..*pos + 8)?;
    *pos += 8;
    Some(i64::from_be_bytes(slice.try_into().ok()?))
}

pub fn read_u8(bytes: &[u8], pos: &mut usize) -> Option<u8> {
    let b = *bytes.get(*pos)?;
    *pos += 1;
    Some(b)
}

pub fn read_f32_be(bytes: &[u8], pos: &mut usize) -> Option<f32> {
    let slice = bytes.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(f32::from_bits(u32::from_be_bytes(slice.try_into().ok()?)))
}

pub fn read_f64_be(bytes: &[u8], pos: &mut usize) -> Option<f64> {
    let slice = bytes.get(*pos..*pos + 8)?;
    *pos += 8;
    Some(f64::from_bits(u64::from_be_bytes(slice.try_into().ok()?)))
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
    let mut out = Vec::with_capacity(9);
    out.push(0x0F);
    out.extend_from_slice(&0.05_f32.to_bits().to_be_bytes());
    out.extend_from_slice(&0.1_f32.to_bits().to_be_bytes());
    out
}

pub fn set_health_payload() -> Vec<u8> {
    let mut out = Vec::with_capacity(9);
    out.extend_from_slice(&20.0_f32.to_bits().to_be_bytes());
    write_varint(&mut out, 20);
    out.extend_from_slice(&5.0_f32.to_bits().to_be_bytes());
    out
}

/// `ClientboundGameEventPacket`：event:u8 + param:f32 BE。
pub fn game_event_payload(event: u8, param: f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    out.push(event);
    out.extend_from_slice(&param.to_bits().to_be_bytes());
    out
}

pub fn set_held_slot_payload(slot: u8) -> Vec<u8> {
    vec![slot]
}

/// `ItemStack.OPTIONAL_STREAM_CODEC`：空栈写 VarInt 0；
/// 非空栈写 VarInt count + VarInt itemId + VarInt addedComponents(0) + VarInt removedComponents(0)。
fn write_item_stack(out: &mut Vec<u8>, item_id: u32, count: i32) {
    if item_id == 0 || count <= 0 {
        write_varint(out, 0);
        return;
    }
    write_varint(out, count);
    write_varint(out, item_id as i32);
    write_varint(out, 0);
    write_varint(out, 0);
}

/// `ClientboundContainerSetContentPacket` 构造玩家 36 格主背包内容。
pub fn container_set_content_payload(slots: &[(u32, i32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + slots.len() * 4);
    write_varint(&mut out, 0); // containerId = inventory
    write_varint(&mut out, 0); // stateId
    write_varint(&mut out, slots.len() as i32);
    for &(item_id, count) in slots {
        write_item_stack(&mut out, item_id, count);
    }
    write_item_stack(&mut out, 0, 0); // carriedItem = empty
    out
}

/// 默认背包填充：全部 36 格提供 `minecraft:stone`（26.4.1 物品 ID 1），
/// 使玩家无需额外同步快捷栏切换即可放置方块。
pub fn default_inventory(registry: &Registry) -> Vec<(u32, i32)> {
    let stone = registry.item_id("minecraft:stone").unwrap_or(1);
    vec![(stone, 64); 36]
}

/// 26.4.1 `ClientboundLightUpdatePacketData`：静态日光（sky=15, block=0）。
///
/// 参考旧版 `qexed::world::light::light_for_mode(WorldLightMode::Static)`：
/// 24 个 section（384/16）的天空光全部 15、方块光全部 0；若发送全空光数据，
/// 客户端 `ClientLevel.queueLightUpdate` 不会填充天空光，地形在画面中呈暗蓝色/全黑。
/// 26.4.1 的 `ByteBufCodecs.BIT_SET` 使用 `BitSet.toByteArray()` + `writeByteArray`
/// （小端字节数组），与旧版 `Vec<u64>` 的 `writeLongArray` 不同，需按 779 线格式编码。
fn static_light_data() -> Vec<u8> {
    const LIGHT_ARRAY_BYTES: usize = 2048;
    // BitSet(0..24).toByteArray() = [0xFF, 0xFF, 0xFF]
    let full_mask = [0xff_u8; (SECTION_COUNT + 7) / 8];
    let mut out = Vec::with_capacity(8 + SECTION_COUNT * (1 + LIGHT_ARRAY_BYTES));
    write_varint(&mut out, full_mask.len() as i32); // skyYMask
    out.extend_from_slice(&full_mask);
    write_varint(&mut out, 0); // blockYMask
    write_varint(&mut out, 0); // emptySkyYMask
    write_varint(&mut out, full_mask.len() as i32); // emptyBlockYMask
    out.extend_from_slice(&full_mask);
    write_varint(&mut out, SECTION_COUNT as i32); // skyUpdates
    for _ in 0..SECTION_COUNT {
        write_varint(&mut out, LIGHT_ARRAY_BYTES as i32);
        out.extend_from_slice(&[0xff_u8; LIGHT_ARRAY_BYTES]);
    }
    write_varint(&mut out, 0); // blockUpdates
    out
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
}

pub fn level_chunk_with_light_payload(input: &ChunkPacketInput<'_>) -> Vec<u8> {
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
    write_varint(&mut chunk_data, 0); // blockEntitiesData count

    let mut out = Vec::with_capacity(8 + chunk_data.len() + 6);
    out.extend_from_slice(&input.chunk_x.to_be_bytes());
    out.extend_from_slice(&input.chunk_z.to_be_bytes());
    out.extend_from_slice(&chunk_data);
    out.extend_from_slice(&static_light_data());
    out
}

/// 读取 779 入站帧的 `VarInt(id)` 与剩余载荷。
pub fn split_inbound(frame: &BytesMut) -> Option<(i32, &[u8])> {
    let mut pos = 0;
    let id = read_varint(frame, &mut pos)?;
    Some((id, &frame[pos..]))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(out.len(), 1 + 1 + 3 * 1 + 256 * 8);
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
    fn static_light_data_matches_26_4_1_bit_set_and_sky_arrays() {
        let data = static_light_data();
        let mut pos = 0;
        // 4 个 BitSet 使用 BitSet.toByteArray() + writeByteArray（24 位 = 3 字节）。
        assert_eq!(read_varint(&data, &mut pos), Some(3));
        assert_eq!(&data[pos..pos + 3], &[0xff, 0xff, 0xff]);
        pos += 3;
        assert_eq!(read_varint(&data, &mut pos), Some(0)); // blockYMask
        assert_eq!(read_varint(&data, &mut pos), Some(0)); // emptySkyYMask
        assert_eq!(read_varint(&data, &mut pos), Some(3)); // emptyBlockYMask
        assert_eq!(&data[pos..pos + 3], &[0xff, 0xff, 0xff]);
        pos += 3;
        assert_eq!(read_varint(&data, &mut pos), Some(SECTION_COUNT as i32));
        for _ in 0..SECTION_COUNT {
            assert_eq!(read_varint(&data, &mut pos), Some(2048));
            assert!(data[pos..pos + 2048].iter().all(|&b| b == 0xff));
            pos += 2048;
        }
        assert_eq!(read_varint(&data, &mut pos), Some(0)); // blockUpdates
        assert_eq!(pos, data.len());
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
}
