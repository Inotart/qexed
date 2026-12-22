//! 772（1.21.7）↔ 779（26.4.1）核心增量跳，挂在相邻段 `(772, 773)`。
//!
//! 779 为权威基准：Clientbound 沿链反序降级，本跳是 779→772 的最后一段；
//! Serverbound 沿链正序升级，本跳是 772→779 的第一段。
//! 除权威快照投影（`registry_data` / `update_tags`）外，本跳覆盖
//! `select_known_packs` 版本改写、Play `login` 69 字节布局、
//! 779 独有包丢弃与 `debug_sample_subscription` 升级。

use bytes::BytesMut;
use qexed_packet_id_table::{Direction, Stage};

use crate::chain::TranslationChain;
use crate::context::TranslationContext;
use crate::error::TranslateError;
use crate::packet::TranslatedPacket;
use crate::step::ProtocolStep;

use super::wire::{
    WireCursor, write_bool, write_i32, write_i64, write_string, write_varint,
};

/// Configuration Clientbound 中 779 独有 / 772 布局不兼容、需丢弃的包。
pub const DROP_CONFIGURATION_CLIENTBOUND: &[&str] = &[
    "minecraft:post_effects",
    "minecraft:code_of_conduct",
    "minecraft:commands",
    "minecraft:transfer",
    "minecraft:show_dialog",
    "minecraft:clear_dialog",
];

/// Play Clientbound 中 779 独有的 11 个包，772 无对应 ID。
pub const DROP_PLAY_CLIENTBOUND: &[&str] = &[
    "minecraft:add_entity_motion",
    "minecraft:debug/block_value",
    "minecraft:debug/chunk_value",
    "minecraft:debug/entity_value",
    "minecraft:debug/event",
    "minecraft:add_transient_block",
    "minecraft:game_rule_values",
    "minecraft:game_test_highlight_pos",
    "minecraft:low_disk_space_warning",
    "minecraft:post_effects",
    "minecraft:swing_animation",
];

/// Play Serverbound 中 772 无法忠实升级到 779 的包。
pub const DROP_PLAY_SERVERBOUND: &[&str] = &["minecraft:swing"];

const PACK_VERSION_779: &str = "26.4.1";
const PACK_VERSION_772: &str = "1.21.7";
const DEBUG_SUBSCRIPTION_REQUEST_779: &str = "minecraft:debug_subscription_request";

/// 实现 `from_version = 772 -> to_version = 773` 的真实改写跳。
#[derive(Debug, Clone, Copy, Default)]
pub struct ProtocolStep772To773;

impl ProtocolStep772To773 {
    pub fn new() -> Self {
        Self
    }

    /// 构造一条默认 53 跳并把 `(772, 773)` 替换为真实本跳的链。
    pub fn chain() -> TranslationChain {
        let mut chain = TranslationChain::with_default_identity_chain();
        chain.replace_step(772, 773, Self::new());
        chain
    }

    /// 预留：`registry_data` 权威快照投影（772 的 22 个动态注册表 / 连续 ID / NBT 降级）。
    ///
    /// 本轮不启用；待 772 权威快照数据落盘后在此按 `ctx.mappings` 过滤注册表、
    /// 重排条目 ID 并逐条改写 NBT，当前保持 payload 透传。
    pub fn project_registry_data(
        &self,
        _packet: &mut TranslatedPacket,
        _ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        Ok(())
    }

    /// 预留：`update_tags` 权威快照投影（772 的 13 组 tags 与数值 ID 重编）。
    ///
    /// 本轮不启用；待 772 权威快照数据落盘后在此删除 772 不存在的 tag group、
    /// 逐 ID 经 `map_chain` 映射并重写 VarInt 计数，当前保持 payload 透传。
    pub fn project_update_tags(
        &self,
        _packet: &mut TranslatedPacket,
        _ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        Ok(())
    }

    fn drop_packet(packet: &mut TranslatedPacket, ctx: &mut TranslationContext) {
        packet.skip();
        ctx.stats.record_dropped();
    }

    /// `select_known_packs`：完整 VarInt/String 解析后改写 core pack 版本串。
    fn rewrite_select_known_packs(
        packet: &mut TranslatedPacket,
        from_version: &str,
        to_version: &str,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let count = reader.read_varint()?;
        if !(0..=64).contains(&count) {
            return Err(TranslateError::FrameDecode(format!(
                "select_known_packs 包数量非法: {count}"
            )));
        }
        let mut packs = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let namespace = reader.read_string()?;
            let id = reader.read_string()?;
            let version = reader.read_string()?;
            packs.push((namespace, id, version));
        }
        reader.ensure_consumed()?;

        let mut out = BytesMut::with_capacity(packet.payload.len());
        write_varint(&mut out, count);
        for (namespace, id, version) in packs {
            let version = if version == from_version {
                to_version.to_string()
            } else {
                version
            };
            write_string(&mut out, &namespace);
            write_string(&mut out, &id);
            write_string(&mut out, &version);
        }
        packet.payload = out;
        Ok(())
    }

    /// Play `minecraft:login`：779 61 字节布局 → 772 69 字节布局。
    ///
    /// 779 在 `dimension` 之后无 `seed`、`previousGameType` 为 Optional<GameType>、
    /// `isDebug` 缺失、尾部多一个 `onlineMode`；772 需插入 `seed: i64 BE(8B)` 与
    /// `isDebug: bool(1B)`、`previousGameType` 改非 Optional u8、删 `onlineMode`，
    /// 保留 `enforcesSecureChat`。
    fn rewrite_login_779_to_772(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let player_id = reader.read_i32()?;
        let hardcore = reader.read_bool()?;
        let levels_count = reader.read_varint()?;
        if !(0..=64).contains(&levels_count) {
            return Err(TranslateError::FrameDecode(format!(
                "login levels 数量非法: {levels_count}"
            )));
        }
        let mut levels = Vec::with_capacity(levels_count as usize);
        for _ in 0..levels_count {
            levels.push(reader.read_string()?);
        }
        let max_players = reader.read_varint()?;
        let chunk_radius = reader.read_varint()?;
        let simulation_distance = reader.read_varint()?;
        let reduced_debug_info = reader.read_bool()?;
        let show_death_screen = reader.read_bool()?;
        let do_limited_crafting = reader.read_bool()?;

        let dimension_type = reader.read_varint()?;
        let dimension = reader.read_string()?;
        let game_type = reader.read_varint()?;
        // 779: Optional<GameType>（VarInt，0 = 空）；772: 非 Optional GameType u8。
        let previous_game_type = reader.read_varint()?;
        if !(0..=255).contains(&previous_game_type) {
            return Err(TranslateError::FrameDecode(format!(
                "login previousGameType 越界: {previous_game_type}"
            )));
        }
        let is_flat = reader.read_bool()?;
        let has_last_death = reader.read_bool()?;
        let last_death = if has_last_death {
            Some((reader.read_string()?, reader.read_i64()?))
        } else {
            None
        };
        let portal_cooldown = reader.read_varint()?;
        let sea_level = reader.read_varint()?;
        let _online_mode = reader.read_bool()?; // 779 独有，772 无此字段
        let enforces_secure_chat = reader.read_bool()?; // 772 保留
        reader.ensure_consumed()?;

        let mut out = BytesMut::with_capacity(packet.payload.len() + 9);
        write_i32(&mut out, player_id);
        write_bool(&mut out, hardcore);
        write_varint(&mut out, levels_count);
        for level in &levels {
            write_string(&mut out, level);
        }
        write_varint(&mut out, max_players);
        write_varint(&mut out, chunk_radius);
        write_varint(&mut out, simulation_distance);
        write_bool(&mut out, reduced_debug_info);
        write_bool(&mut out, show_death_screen);
        write_bool(&mut out, do_limited_crafting);
        write_varint(&mut out, dimension_type);
        write_string(&mut out, &dimension);
        write_i64(&mut out, 0); // 772 独有 seed
        write_varint(&mut out, game_type);
        out.extend_from_slice(&[previous_game_type as u8]);
        write_bool(&mut out, false); // 772 独有 isDebug
        write_bool(&mut out, is_flat);
        write_bool(&mut out, last_death.is_some());
        if let Some((death_dimension, death_pos)) = last_death {
            write_string(&mut out, &death_dimension);
            write_i64(&mut out, death_pos);
        }
        write_varint(&mut out, portal_cooldown);
        write_varint(&mut out, sea_level);
        write_bool(&mut out, enforces_secure_chat);
        packet.payload = out;
        Ok(())
    }

    /// 772 `debug_sample_subscription` → 779 `debug_subscription_request`：
    /// 改名并写 `VarInt(count=1)` 前缀，枚举值优先经 `map_chain` 桥接。
    fn rewrite_debug_sample_subscription(
        packet: &mut TranslatedPacket,
        ctx: &TranslationContext,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let subscription_type = reader.read_varint()?;
        reader.ensure_consumed()?;
        let mapped = ctx
            .mappings
            .map_chain(772, 779, "debug_subscription", subscription_type)
            .unwrap_or(subscription_type);
        let mut out = BytesMut::with_capacity(2);
        write_varint(&mut out, 1);
        write_varint(&mut out, mapped);
        packet.payload = out;
        packet.name = DEBUG_SUBSCRIPTION_REQUEST_779.to_string();
        Ok(())
    }
}

impl ProtocolStep for ProtocolStep772To773 {
    fn from_version(&self) -> i32 {
        772
    }

    fn to_version(&self) -> i32 {
        773
    }

    fn translate_clientbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        // 本跳只负责 772 客户端；764..771 的 772 段布局不兼容，保持透传。
        if ctx.client_protocol != 772 || packet.direction != Direction::Clientbound {
            return Ok(());
        }
        let name = packet.name.as_str();
        match (packet.stage, name) {
            (Stage::Configuration, name)
                if DROP_CONFIGURATION_CLIENTBOUND.contains(&name) =>
            {
                Self::drop_packet(packet, ctx);
                Ok(())
            }
            (Stage::Play, name) if DROP_PLAY_CLIENTBOUND.contains(&name) => {
                Self::drop_packet(packet, ctx);
                Ok(())
            }
            (Stage::Configuration, "minecraft:select_known_packs") => {
                Self::rewrite_select_known_packs(packet, PACK_VERSION_779, PACK_VERSION_772)
            }
            (Stage::Play, "minecraft:login") => Self::rewrite_login_779_to_772(packet),
            _ => Ok(()),
        }
    }

    fn translate_serverbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        if ctx.client_protocol != 772 || packet.direction != Direction::Serverbound {
            return Ok(());
        }
        let name = packet.name.as_str();
        match (packet.stage, name) {
            (Stage::Play, name) if DROP_PLAY_SERVERBOUND.contains(&name) => {
                Self::drop_packet(packet, ctx);
                Ok(())
            }
            (Stage::Configuration, "minecraft:select_known_packs") => {
                Self::rewrite_select_known_packs(packet, PACK_VERSION_772, PACK_VERSION_779)
            }
            (Stage::Play, "minecraft:debug_sample_subscription") => {
                Self::rewrite_debug_sample_subscription(packet, ctx)
            }
            _ => Ok(()),
        }
    }
}
