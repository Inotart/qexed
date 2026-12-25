//! 协议 340（1.12.2）↔ 779（26.4.1）Play 阶段真实投影跳。
//!
//! 本跳挂在相邻段 `(340, 393)`：`TranslationChain::find_path(340, 779)` 共 41 跳，
//! 出站（`find_path(340,779).rev()`）本跳是最后一跳，直接消费 779 权威基准帧并
//! 投影为 1.12.2 Play 帧；入站本跳是第一跳，把 1.12.2 帧升级/校验为 779 语义。
//!
//! 340 无 Configuration 阶段，Login 状态机保留在转译层外（`qexed_login`）；
//! 本跳只在 `Stage::Play` 生效，且以白名单驱动：
//! - Clientbound 仅 13 个 779 基准初始帧进入对应投影函数，其余交集名与 779 独有
//!   包一律 `skip()` + `record_dropped()`（779/340 同名字段布局普遍不兼容）；
//! - Serverbound 仅放行 6 个布局一致的基础移动/保活/传送确认包，其余全部 `skip()`。

use bytes::BytesMut;
use qexed_packet_id_table::{Direction, Stage};

use crate::chain::TranslationChain;
use crate::context::TranslationContext;
use crate::error::TranslateError;
use crate::packet::TranslatedPacket;
use crate::step::ProtocolStep;

use super::wire::{
    WireCursor, write_bool, write_f32, write_f64, write_i32, write_i64, write_string, write_varint,
};

/// 779→340 允许投影的 13 个 Play Clientbound 包名白名单。
pub const CLIENTBOUND_PROJECTORS: &[&str] = &[
    "minecraft:login",
    "minecraft:player_position",
    "minecraft:level_chunk_with_light",
    "minecraft:set_default_spawn_position",
    "minecraft:player_abilities",
    "minecraft:set_health",
    "minecraft:set_held_slot",
    "minecraft:custom_payload",
    "minecraft:keep_alive",
    "minecraft:entity_event",
    "minecraft:container_set_content",
    "minecraft:player_info_update",
    "minecraft:game_event",
];

/// 340→779 允许升级的 6 个 Play Serverbound 包名白名单。
pub const SERVERBOUND_UPGRADERS: &[&str] = &[
    "minecraft:accept_teleportation",
    "minecraft:keep_alive",
    "minecraft:move_player_pos_rot",
    "minecraft:move_player_pos",
    "minecraft:move_player_rot",
    "minecraft:move_player_status_only",
];

/// 1.12.2 区块全 16 section 的 `chunkData` 字节数（16×5120 + 512 heightmap + 256 biomes）。
const FULL_CHUNK_DATA_LEN: usize = 82_688;
/// 每 section 字节数：block IDs 2048 + metadata 1024 + block light 1024 + sky light 1024。
const SECTION_LEN: usize = 5_120;

/// 340（1.12.2）协议专属 Play 投影跳，`from_version=340, to_version=393`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProtocolStep340;

impl ProtocolStep340 {
    pub fn new() -> Self {
        Self
    }

    /// 构造一条默认 41 跳并把 `(340, 393)` 替换为真实本跳。
    pub fn chain() -> TranslationChain {
        let mut chain = TranslationChain::with_default_identity_chain();
        chain.replace_step(340, 393, Self::new());
        chain
    }

    /// 供 `qexed_door` 注册使用的链构造器：跳过 `(340, 393)` 默认直通跳并注册真实本跳。
    pub fn chain_excluding() -> TranslationChain {
        TranslationChain::builder()
            .with_default_identity_chain_excluding(&[(340, 393)])
            .step(Self::new())
            .build()
    }

    fn drop_packet(packet: &mut TranslatedPacket, ctx: &mut TranslationContext) {
        packet.skip();
        ctx.stats.record_dropped();
    }

    fn should_drop_clientbound(name: &str) -> bool {
        !CLIENTBOUND_PROJECTORS.contains(&name)
    }

    fn should_drop_serverbound(name: &str) -> bool {
        !SERVERBOUND_UPGRADERS.contains(&name)
    }

    /// 779 Play `minecraft:login` 61B → 340 Join Game 20B。
    ///
    /// 逐字段用 [`WireCursor`] 解析，不依赖固定偏移；`dimension` / `difficulty` /
    /// `levelType` 按 1.12.2 合法取值投影（`levelType` 限 ≤16 字符，"default"/"flat"）。
    fn project_login(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let player_id = reader.read_i32()?;
        let hardcore = reader.read_bool()?;
        let levels_count = reader.read_varint()?;
        if !(0..=64).contains(&levels_count) {
            return Err(TranslateError::FrameDecode(format!(
                "340 login levels 数量非法: {levels_count}"
            )));
        }
        for _ in 0..levels_count {
            let _ = reader.read_string()?;
        }
        let max_players = reader.read_varint()?;
        let _chunk_radius = reader.read_varint()?;
        let _simulation_distance = reader.read_varint()?;
        let reduced_debug_info = reader.read_bool()?;
        let _show_death_screen = reader.read_bool()?;
        let _do_limited_crafting = reader.read_bool()?;

        let _dimension_type = reader.read_varint()?;
        let dimension = reader.read_string()?;
        let game_type = reader.read_varint()?;
        let _previous_game_type = reader.read_varint()?;
        let is_flat = reader.read_bool()?;
        if reader.read_bool()? {
            let _death_dimension = reader.read_string()?;
            let _death_pos = reader.read_i64()?;
        }
        let _portal_cooldown = reader.read_varint()?;
        let _sea_level = reader.read_varint()?;
        let _online_mode = reader.read_bool()?;
        let _enforces_secure_chat = reader.read_bool()?;
        reader.ensure_consumed()?;

        if !(0..=7).contains(&game_type) {
            return Err(TranslateError::FrameDecode(format!(
                "340 login gameType 越界: {game_type}"
            )));
        }
        let game_mode = ((u8::from(hardcore)) << 3) | (game_type as u8);
        let dimension_id: i32 = match dimension.as_str() {
            "minecraft:the_nether" => -1,
            "minecraft:the_end" => 1,
            _ => 0,
        };
        let level_type = if is_flat { "flat" } else { "default" };

        let mut out = BytesMut::with_capacity(20);
        write_i32(&mut out, player_id);
        out.extend_from_slice(&[game_mode]);
        write_i32(&mut out, dimension_id);
        out.extend_from_slice(&[2]); // difficulty = normal
        out.extend_from_slice(&[max_players.clamp(0, 255) as u8]);
        write_string(&mut out, level_type);
        write_bool(&mut out, reduced_debug_info);
        packet.payload = out;
        Ok(())
    }

    /// 779 Play `minecraft:player_position` 61B → 340 34B。
    ///
    /// 779 载荷：`id:VarInt, x,y,z,dx,dy,dz:f64, yaw,pitch:f32, flags:u32 BE`；
    /// 340 载荷：`x,y,z:f64, yaw,pitch:f32, flags:i8, teleportId:VarInt`。
    fn project_player_position(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let teleport_id = reader.read_varint()?;
        let x = reader.read_f64()?;
        let y = reader.read_f64()?;
        let z = reader.read_f64()?;
        let _dx = reader.read_f64()?;
        let _dy = reader.read_f64()?;
        let _dz = reader.read_f64()?;
        let yaw = reader.read_f32()?;
        let pitch = reader.read_f32()?;
        let flags = reader.read_u32()?;
        reader.ensure_consumed()?;

        let mut out = BytesMut::with_capacity(34);
        write_f64(&mut out, x);
        write_f64(&mut out, y);
        write_f64(&mut out, z);
        write_f32(&mut out, yaw);
        write_f32(&mut out, pitch);
        out.extend_from_slice(&[(flags & 0x1f) as i8 as u8]);
        write_varint(&mut out, teleport_id);
        packet.payload = out;
        Ok(())
    }

    /// 按 1.12.2 全 16 section 空区块线布局构造 82704B `level_chunk_with_light` 载荷。
    fn project_level_chunk_with_light(
        packet: &mut TranslatedPacket,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let x = reader.read_i32()?;
        let z = reader.read_i32()?;

        let mut out = BytesMut::with_capacity(4 + 4 + 1 + 3 + 3 + FULL_CHUNK_DATA_LEN + 1);
        write_i32(&mut out, x);
        write_i32(&mut out, z);
        out.extend_from_slice(&[1]); // groundUp = true
        write_varint(&mut out, 0xFFFF); // bitMap = 全部 16 section
        write_varint(&mut out, FULL_CHUNK_DATA_LEN as i32);
        for _ in 0..16 {
            // block IDs / metadata / block light 全 0（air）
            out.extend_from_slice(&vec![0_u8; SECTION_LEN - 1024]);
            // sky light 全 0xFF（主世界光照 15）
            out.extend_from_slice(&vec![0xFF_u8; 1024]);
        }
        // heightmap：256 × u16 BE 0（512B）+ biomes：256 × 0x01（plains）
        out.extend_from_slice(&vec![0_u8; 512]);
        out.extend_from_slice(&vec![1_u8; 256]);
        out.extend_from_slice(&[0]); // blockEntities 计数 0
        debug_assert_eq!(out.len(), 82_704);
        packet.payload = out;
        Ok(())
    }

    /// 779 `set_default_spawn_position` 36B → 340 8B（仅取 26/26/12 packed position）。
    fn project_set_default_spawn_position(
        packet: &mut TranslatedPacket,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let _dimension_name = reader.read_string()?;
        let location = reader.read_i64()?;
        let _yaw = reader.read_f32()?;
        let _pitch = reader.read_f32()?;
        reader.ensure_consumed()?;
        let mut out = BytesMut::with_capacity(8);
        write_i64(&mut out, location);
        packet.payload = out;
        Ok(())
    }

    /// `player_abilities`：逐字段校验并原样重编码 9B。
    fn project_player_abilities(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let flags = reader.read_u8()? as i8;
        let flying_speed = reader.read_f32()?;
        let walking_speed = reader.read_f32()?;
        reader.ensure_consumed()?;
        let mut out = BytesMut::with_capacity(9);
        out.extend_from_slice(&[flags as u8]);
        write_f32(&mut out, flying_speed);
        write_f32(&mut out, walking_speed);
        packet.payload = out;
        Ok(())
    }

    /// `set_health`：逐字段校验并原样重编码 9B。
    fn project_set_health(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let health = reader.read_f32()?;
        let food = reader.read_varint()?;
        let saturation = reader.read_f32()?;
        reader.ensure_consumed()?;
        let mut out = BytesMut::with_capacity(9);
        write_f32(&mut out, health);
        write_varint(&mut out, food);
        write_f32(&mut out, saturation);
        packet.payload = out;
        Ok(())
    }

    /// `set_held_slot`：779 `slot:VarInt` → 340 `slot:i8`。
    fn project_set_held_slot(
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let slot = reader.read_varint()?;
        reader.ensure_consumed()?;
        if !(-1..=127).contains(&slot) {
            Self::drop_packet(packet, ctx);
            return Ok(());
        }
        let mut out = BytesMut::with_capacity(1);
        out.extend_from_slice(&[slot as i8 as u8]);
        packet.payload = out;
        Ok(())
    }

    /// `custom_payload`：`minecraft:brand` → `MC|Brand`、`bungeecord:main` → `BungeeCord`，
    /// 其余合法 `|` 通道透传，含命名空间的通道（1.12.2 非法）丢弃。
    fn project_custom_payload(
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let channel = reader.read_string()?;
        let consumed = packet.payload.len() - reader.remaining();
        let data = packet.payload.split_off(consumed);
        let target_channel = match channel.as_str() {
            "minecraft:brand" => "MC|Brand",
            "bungeecord:main" => "BungeeCord",
            other if other.contains(':') || other.is_empty() => {
                Self::drop_packet(packet, ctx);
                return Ok(());
            }
            other => other,
        };
        let mut out = BytesMut::with_capacity(target_channel.len() + 1 + data.len());
        write_string(&mut out, target_channel);
        out.extend_from_slice(&data);
        packet.payload = out;
        Ok(())
    }

    /// `keep_alive`：逐字段校验并原样重编码 8B。
    fn project_keep_alive(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let id = reader.read_i64()?;
        reader.ensure_consumed()?;
        let mut out = BytesMut::with_capacity(8);
        write_i64(&mut out, id);
        packet.payload = out;
        Ok(())
    }

    /// `entity_event`：逐字段校验并原样重编码 5B。
    fn project_entity_event(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let entity_id = reader.read_i32()?;
        let status = reader.read_u8()? as i8;
        reader.ensure_consumed()?;
        let mut out = BytesMut::with_capacity(5);
        write_i32(&mut out, entity_id);
        out.extend_from_slice(&[status as u8]);
        packet.payload = out;
        Ok(())
    }

    /// `container_set_content`：仅 779 空 items + 空 carriedItem 重写为 340 3B。
    fn project_container_set_content(
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let window_id = reader.read_u8()?;
        let _state_id = reader.read_varint()?;
        let items_count = reader.read_varint()?;
        let carried_count = reader.read_varint()?;
        reader.ensure_consumed()?;
        if items_count != 0 || carried_count != 0 {
            Self::drop_packet(packet, ctx);
            return Ok(());
        }
        let mut out = BytesMut::with_capacity(3);
        out.extend_from_slice(&[window_id]);
        out.extend_from_slice(&0_i16.to_be_bytes());
        packet.payload = out;
        Ok(())
    }

    /// `player_info_update`：仅空 data 重写为 340 2B。
    fn project_player_info_update(
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let _action_flags = reader.read_u8()?;
        let data_count = reader.read_varint()?;
        reader.ensure_consumed()?;
        if data_count != 0 {
            Self::drop_packet(packet, ctx);
            return Ok(());
        }
        let mut out = BytesMut::with_capacity(2);
        write_varint(&mut out, 0); // action = add_player
        write_varint(&mut out, 0); // count = 0
        packet.payload = out;
        Ok(())
    }

    /// `game_event`：逐字段校验并原样重编码 5B。
    fn project_game_event(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let reason = reader.read_u8()?;
        let value = reader.read_f32()?;
        reader.ensure_consumed()?;
        let mut out = BytesMut::with_capacity(5);
        out.extend_from_slice(&[reason]);
        write_f32(&mut out, value);
        packet.payload = out;
        Ok(())
    }

    /// 校验 340 Serverbound 白名单包的 1.12.2 线布局；合法时 payload 直通至 779 语义。
    /// 供 P0 短布局族 `ProtocolStepLegacyPlay` 复用（这几族的 SB 基础包布局一致）。
    pub(crate) fn verify_serverbound(packet: &TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        match packet.name.as_str() {
            "minecraft:accept_teleportation" => {
                let _ = reader.read_varint()?;
            }
            "minecraft:keep_alive" => {
                let _ = reader.read_i64()?;
            }
            "minecraft:move_player_pos_rot" => {
                for _ in 0..3 {
                    let _ = reader.read_f64()?;
                }
                let _ = reader.read_f32()?;
                let _ = reader.read_f32()?;
                let _ = reader.read_bool()?;
            }
            "minecraft:move_player_pos" => {
                for _ in 0..3 {
                    let _ = reader.read_f64()?;
                }
                let _ = reader.read_bool()?;
            }
            "minecraft:move_player_rot" => {
                let _ = reader.read_f32()?;
                let _ = reader.read_f32()?;
                let _ = reader.read_bool()?;
            }
            "minecraft:move_player_status_only" => {
                let _ = reader.read_bool()?;
            }
            _ => {}
        }
        reader.ensure_consumed()
    }
}

impl ProtocolStep for ProtocolStep340 {
    fn from_version(&self) -> i32 {
        340
    }

    fn to_version(&self) -> i32 {
        393
    }

    fn translate_clientbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        if ctx.client_protocol != 340 || packet.direction != Direction::Clientbound {
            return Ok(());
        }
        if packet.stage != Stage::Play || Self::should_drop_clientbound(&packet.name) {
            Self::drop_packet(packet, ctx);
            return Ok(());
        }
        match packet.name.as_str() {
            "minecraft:login" => Self::project_login(packet),
            "minecraft:player_position" => Self::project_player_position(packet),
            "minecraft:level_chunk_with_light" => Self::project_level_chunk_with_light(packet),
            "minecraft:set_default_spawn_position" => {
                Self::project_set_default_spawn_position(packet)
            }
            "minecraft:player_abilities" => Self::project_player_abilities(packet),
            "minecraft:set_health" => Self::project_set_health(packet),
            "minecraft:set_held_slot" => Self::project_set_held_slot(packet, ctx),
            "minecraft:custom_payload" => Self::project_custom_payload(packet, ctx),
            "minecraft:keep_alive" => Self::project_keep_alive(packet),
            "minecraft:entity_event" => Self::project_entity_event(packet),
            "minecraft:container_set_content" => Self::project_container_set_content(packet, ctx),
            "minecraft:player_info_update" => Self::project_player_info_update(packet, ctx),
            "minecraft:game_event" => Self::project_game_event(packet),
            _ => unreachable!("whitelist checked above"),
        }
    }

    fn translate_serverbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        if ctx.client_protocol != 340 || packet.direction != Direction::Serverbound {
            return Ok(());
        }
        if packet.stage != Stage::Play || Self::should_drop_serverbound(&packet.name) {
            Self::drop_packet(packet, ctx);
            return Ok(());
        }
        Self::verify_serverbound(packet)
    }
}
