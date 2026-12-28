//! `minecraft:login`：Play / Clientbound。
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
    // ── Login：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:login", stage = Play, direction = Clientbound)]
    pub struct Login {
        /// 1.7.2..26.4.1：minecraft-data `entityId: i32`；26.x `ClientboundLoginPacket.playerId`
        player_id: i32,
        /// minecraft-data `isHardcore`（1.16.2+）；26.x `hardcore`
        #[packet(version(start = "1.16.2"))]
        hardcore: bool,
        /// minecraft-data `gameMode: u8`（1.7.2..1.20.1）
        #[packet(version(end = "1.20.1"))]
        game_mode: u8,
        /// minecraft-data `previousGameMode: u8`（1.16.0..1.16.5）
        #[packet(version(start = "1.16.0", end = "1.16.5"))]
        previous_game_mode_u8: u8,
        /// minecraft-data `previousGameMode: i8`（1.17..1.20.1，-1 表示无）
        #[packet(version(start = "1.17.0", end = "1.20.1"))]
        previous_game_mode: i8,
        /// 1.16..26.1 `worldNames` / 1.20.2+ `levels`（VarInt 计数 + String）；26.4.1 golden 1 项 `minecraft:overworld`
        #[packet(version(start = "1.16.0"))]
        levels: Vec<String>,
        /// minecraft-data `dimension: i8`（1.7.2..1.9.1）
        #[packet(version(end = "1.9.1"))]
        dimension_id_i8: i8,
        /// minecraft-data `dimension: i32`（1.9.2..1.15.2）
        #[packet(version(start = "1.9.2", end = "1.15.2"))]
        dimension_id_i32: i32,
        /// minecraft-data `difficulty: u8`（1.7.2..1.13.2）
        #[packet(version(end = "1.13.2"))]
        difficulty: u8,
        /// minecraft-data `dimensionCodec: nbt`（1.16..1.20.1；网络 NBT 根复合标签，AnyNbt）
        #[packet(version(start = "1.16.0", end = "1.20.1"))]
        dimension_codec: AnyNbt,
        /// minecraft-data `dimension: string`（1.16.0/1.16.1）
        #[packet(version(start = "1.16.0", end = "1.16.1"))]
        dimension_legacy_name: String,
        /// minecraft-data `dimension: nbt`（1.16.2..1.18.2 维度类型 NBT）
        #[packet(version(start = "1.16.2", end = "1.18.2"))]
        dimension_nbt: AnyNbt,
        /// minecraft-data `worldType: string`（1.19..1.20.1；1.18.2 前该位置为 dimension nbt）
        #[packet(version(start = "1.19.0", end = "1.20.1"))]
        world_type_old: String,
        /// minecraft-data `worldName: string`（1.16..1.20.1）
        #[packet(version(start = "1.16.0", end = "1.20.1"))]
        world_name_old: String,
        /// minecraft-data `hashedSeed: i64`（1.15..1.20.1）
        #[packet(version(start = "1.15.0", end = "1.20.1"))]
        hashed_seed_old: i64,
        /// minecraft-data `maxPlayers: u8`（1.7.2..1.16.1）
        #[packet(version(end = "1.16.1"))]
        max_players_u8: u8,
        /// minecraft-data `maxPlayers: varint`（1.16.2..1.20.1）
        #[packet(version(start = "1.16.2", end = "1.20.1"))]
        max_players_legacy: VarInt,
        /// minecraft-data `levelType: string`（1.7.2..1.15.2）
        #[packet(version(end = "1.15.2"))]
        level_type: String,
        /// minecraft-data `viewDistance: varint`（1.14..1.20.1）
        #[packet(version(start = "1.14.0", end = "1.20.1"))]
        chunk_radius_old: VarInt,
        /// 1.20.2+ `maxPlayers`（VarInt）；26.x javadoc maxPlayers
        #[packet(version(start = "1.20.2"))]
        max_players: VarInt,
        /// 1.20.2+ `viewDistance` / 26.x `chunkRadius`（VarInt）
        #[packet(version(start = "1.20.2"))]
        chunk_radius: VarInt,
        /// minecraft-data `simulationDistance: varint`（1.18+）
        #[packet(version(start = "1.18.0"))]
        simulation_distance: VarInt,
        /// minecraft-data `reducedDebugInfo: bool`（1.8+）
        #[packet(version(start = "1.8.0"))]
        reduced_debug_info: bool,
        /// 1.15..26.1 `enableRespawnScreen` / 26.x `showDeathScreen`
        #[packet(version(start = "1.15.0"))]
        show_death_screen: bool,
        /// minecraft-data `doLimitedCrafting: bool`（1.20.2+）
        #[packet(version(start = "1.20.2"))]
        do_limited_crafting: bool,
        /// 1.20.2..1.20.4 平铺布局 `worldType: string`（维度类型 ResourceLocation）
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        world_type: String,
        /// 1.20.2..1.20.4 平铺布局 `worldName: string`
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        world_name: String,
        /// 1.20.5+ CommonPlayerSpawnInfo `dimensionType`（Holder 注册表 ID，VarInt）
        #[packet(version(start = "1.20.5"))]
        dimension_type: VarInt,
        /// 1.20.5+ CommonPlayerSpawnInfo `dimension`（ResourceKey 维度名，String）
        #[packet(version(start = "1.20.5"))]
        dimension: String,
        /// 1.20.2..26.3 `hashedSeed` / `seed: i64`（26.4 移除；见 protocol_legacy LoginLayout.seed_and_debug）
        #[packet(version(start = "1.20.2", end = "26.3.0"))]
        spawn_hashed_seed: i64,
        /// 1.20.2+ `GameType`（VarInt；1.20.2..1.20.4 平铺布局字段名 gameMode；26.4.1 golden gameType=1）
        #[packet(version(start = "1.20.2"))]
        game_type: VarInt,
        /// 1.20.2..1.20.4 平铺布局 `previousGameMode: i8`（-1 表示无）
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        previous_game_mode_764: i8,
        /// 1.20.5..26.2 `previousGamemode` / `previousGameType` 单字节（26.3 改 Optional<GameType>）
        #[packet(version(start = "1.20.5", end = "26.2.0"))]
        previous_game_type_byte: u8,
        /// 26.3+ `Optional<GameType>`（OPTIONAL_VAR_INT：None→0，Some(v)→v+1；26.4.1 golden 0=空）
        #[packet(version(start = "26.3.0"))]
        previous_game_type: OptionalVarInt,
        /// 1.16..26.3 `isDebug: bool`（26.2/26.3 保留，26.4 移除；见 LoginLayout.seed_and_debug）
        #[packet(version(start = "1.16.0", end = "26.3.0"))]
        is_debug: bool,
        /// 1.16+ `isFlat: bool`
        #[packet(version(start = "1.16.0"))]
        is_flat: bool,
        /// 1.19+ `death` / `lastDeathLocation`：Optional<GlobalPos>（bool + dimensionName String + Position）
        #[packet(version(start = "1.19.0"))]
        last_death_location: Option<GlobalPos>,
        /// 1.20+ `portalCooldown`（VarInt）
        #[packet(version(start = "1.20.0"))]
        portal_cooldown: VarInt,
        /// 1.21.2+ `seaLevel: VarInt`（26.4.1 golden 63）
        #[packet(version(start = "1.21.2"))]
        sea_level: VarInt,
        /// 26.2+ `onlineMode: bool`（ViaVersion 26_1→26_2 / protocol_legacy；26.4.1 golden 1）
        #[packet(version(start = "26.2.0"))]
        online_mode: bool,
        /// 1.20.5+ `enforcesSecureChat: bool`（1.20.2..1.20.4 平铺布局无该字段）
        #[packet(version(start = "1.20.5"))]
        enforces_secure_chat: bool,
    }
}
