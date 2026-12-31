//! `minecraft:test_instance_block_status`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 770..779（1.21.5..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::AnyNbt;
use crate::net_extra::{OptionalVec3f64, Vec3i};

versioned! {
    // ── TestInstanceBlockStatus：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:test_instance_block_status", stage = Play, direction = Clientbound)]
    pub struct TestInstanceBlockStatus {
        /// 26.3 Wiki：Status（Text Component/NBT）
        status: AnyNbt,
        #[packet(version(end = "26.2.0"))]
        size: Option<Vec3i>,
        /// 26.3 Wiki：Has Size（Boolean）+ 为真时 Size X/Y/Z（3×Optional Double）；26.4.1 官方改为 Optional<Vec3i>
        #[packet(version(start = "26.3.0", end = "26.4.0"))]
        size: OptionalVec3f64,
        /// 26.4.1 官方：Optional<Vec3i>（Boolean + 3×VarInt）
        #[packet(version(start = "26.4.1"))]
        size: Option<Vec3i>,
    }
}
