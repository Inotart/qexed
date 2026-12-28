//! `minecraft:respawn`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::{AnyNbt, OptionalVarInt, VarInt};
use crate::net_extra::GlobalPos;

versioned! {
    // ── Respawn：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:respawn", stage = Play, direction = Clientbound)]
    pub struct Respawn {
        /// 1.7.2..1.15.2 `dimension: i32`
        #[packet(version(end = "1.15.2"))]
        dimension_id: i32,
        /// 1.7.2..1.13.2 `difficulty: u8`
        #[packet(version(end = "1.13.2"))]
        difficulty: u8,
        /// 1.16.0/1.16.1 `dimension: string`
        #[packet(version(start = "1.16.0", end = "1.16.1"))]
        dimension_legacy_name: String,
        /// 1.16.2..1.18.2 `dimension: nbt`（维度类型 NBT）
        #[packet(version(start = "1.16.2", end = "1.18.2"))]
        dimension_nbt: AnyNbt,
        /// 1.19..1.20.4 `dimension: string`
        #[packet(version(start = "1.19.0", end = "1.20.4"))]
        dimension_legacy_string: String,
        /// 1.16..1.20.4 `worldName: string`
        #[packet(version(start = "1.16.0", end = "1.20.4"))]
        world_name_old: String,
        /// 1.15..1.20.4 `hashedSeed: i64`
        #[packet(version(start = "1.15.0", end = "1.20.4"))]
        hashed_seed_old: i64,
        /// 1.7.2..1.19.0 `gamemode: u8`
        #[packet(version(end = "1.19.0"))]
        game_mode: u8,
        /// 1.19.1..1.20.4 `gamemode: i8`
        #[packet(version(start = "1.19.1", end = "1.20.4"))]
        game_mode_signed: i8,
        /// 1.7.2..1.15.2 `levelType: string`
        #[packet(version(end = "1.15.2"))]
        level_type: String,
        /// 1.16..1.20.4 `previousGamemode: u8`
        #[packet(version(start = "1.16.0", end = "1.20.4"))]
        previous_gamemode: u8,
        /// 1.20.5+ CommonPlayerSpawnInfo `dimensionType`（注册表 ID，VarInt）
        #[packet(version(start = "1.20.5"))]
        dimension_type: VarInt,
        /// 1.20.5+ CommonPlayerSpawnInfo `dimension`（String）
        #[packet(version(start = "1.20.5"))]
        dimension: String,
        /// 1.20.5..26.3 `hashedSeed`/`seed: i64`（26.4 移除）
        #[packet(version(start = "1.20.5", end = "26.3.0"))]
        spawn_hashed_seed: i64,
        /// 1.20.5+ `GameType`（VarInt）
        #[packet(version(start = "1.20.5"))]
        game_type: VarInt,
        /// 1.20.5..26.2 `previousGameType` 单字节
        #[packet(version(start = "1.20.5", end = "26.2.0"))]
        previous_game_type_byte: u8,
        /// 26.3+ `Optional<GameType>`（OPTIONAL_VAR_INT：None→0，Some(v)→v+1）
        #[packet(version(start = "26.3.0"))]
        previous_game_type: OptionalVarInt,
        /// 1.16..26.3 `isDebug: bool`（26.4 移除）
        #[packet(version(start = "1.16.0", end = "26.3.0"))]
        is_debug: bool,
        /// 1.16+ `isFlat: bool`
        #[packet(version(start = "1.16.0"))]
        is_flat: bool,
        /// 1.16..1.20.1 `copyMetadata: bool`（位于 lastDeathLocation 之前）
        #[packet(version(start = "1.16.0", end = "1.20.1"))]
        copy_metadata_early: bool,
        /// 1.19+ `death` / `lastDeathLocation`：Option<GlobalPos>
        #[packet(version(start = "1.19.0"))]
        last_death_location: Option<GlobalPos>,
        /// 1.20+ `portalCooldown: VarInt`
        #[packet(version(start = "1.20.0"))]
        portal_cooldown: VarInt,
        /// 1.20.2..1.20.4 `copyMetadata: bool`（挪到 portalCooldown 之后）
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        copy_metadata_764: bool,
        /// 1.21.2+ `seaLevel: VarInt`
        #[packet(version(start = "1.21.2"))]
        sea_level: VarInt,
        /// 1.20.5+ `copyMetadata`/`dataToKeep: u8`（1.20.5 起为位掩码 u8；26.4.1 golden dataToKeep=3）
        #[packet(version(start = "1.20.5"))]
        data_to_keep: u8,
    }
}
