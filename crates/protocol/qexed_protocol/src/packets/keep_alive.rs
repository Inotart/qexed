//! `minecraft:keep_alive`：Configuration、Play / Clientbound、Serverbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!   - Play / Serverbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!   - Configuration / Clientbound：协议 764..779（1.20.2..26.4.1），tier = typed
//!   - Configuration / Serverbound：协议 764..779（1.20.2..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::VarInt;

versioned! {
    // ── KeepAlive：Play/Clientbound + Play/Serverbound + Configuration/Clientbound + Configuration/Serverbound（tier = typed）──
    #[packet(name = "minecraft:keep_alive", stage = [Configuration, Play], direction = [Clientbound, Serverbound])]
    pub struct KeepAlive {
        /// minecraft-data 1.7：`keepAliveId: i32`
        #[packet(Clientbound, Play, version(end = "1.7.10"))]
        id: i32,
        /// minecraft-data 1.8..1.12.1：`keepAliveId: varint`
        #[packet(Clientbound, Play, version(start = "1.8.0", end = "1.12.1"))]
        id: VarInt,
        /// minecraft-data 1.12.2+：`keepAliveId: i64`
        #[packet(Clientbound, Play, version(start = "1.12.2"))]
        id: i64,
        /// minecraft-data 1.7：`keepAliveId: i32`
        #[packet(Serverbound, Play, version(end = "1.7.10"))]
        id: i32,
        /// minecraft-data 1.8..1.12.1：`keepAliveId: varint`
        #[packet(Serverbound, Play, version(start = "1.8.0", end = "1.12.1"))]
        id: VarInt,
        /// minecraft-data 1.12.2+：`keepAliveId: i64`
        #[packet(Serverbound, Play, version(start = "1.12.2"))]
        id: i64,
        /// minecraft-data 1.12.2+：`keepAliveId: i64`
        #[packet(Clientbound, Configuration)]
        id: i64,
        /// minecraft-data 1.12.2+：`keepAliveId: i64`
        #[packet(Serverbound, Configuration)]
        id: i64,
    }
}
