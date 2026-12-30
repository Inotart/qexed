//! `minecraft:commands`：Configuration、Play / Clientbound。
//!
//! 组合：
//!   - Configuration / Clientbound：协议 778..779（26.4.0..26.4.1），tier = typed
//!   - Play / Clientbound：协议 393..779（1.13.0..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::VarInt;
use crate::net_md_generated::{MdN0019_command_node, MdN0040_command_node, MdN0061_command_node, MdN0081_command_node, MdN0101_command_node, MdN0122_command_node, MdP0018};

versioned! {
    // ── CommandsConfigurationClientbound：Configuration/Clientbound（tier = typed）──
    #[packet(name = "minecraft:commands", stage = Configuration, direction = Clientbound)]
    pub struct CommandsConfigurationClientbound {
        /// 26.4 新包（config/cb）：节点结构沿用 777 Wiki / md 26.1 command_node（**推导**；26.4 节点参数编码差异未逐项建模）
        body: MdP0018,
    }

    // ── CommandsPlayClientbound：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:commands", stage = Play, direction = Clientbound)]
    pub struct CommandsPlayClientbound {
        #[packet(version(end = "1.18.2"))]
        nodes: Vec<Box<MdN0040_command_node>>,
        /// minecraft-data: `rootIndex`
        #[packet(version(end = "1.18.2"))]
        root_index: VarInt,
        #[packet(version(start = "1.19.0", end = "1.19.2"))]
        nodes: Vec<Box<MdN0061_command_node>>,
        /// minecraft-data: `rootIndex`
        #[packet(version(start = "1.19.0", end = "1.19.2"))]
        root_index: VarInt,
        #[packet(version(start = "1.19.3", end = "1.19.3"))]
        nodes: Vec<Box<MdN0081_command_node>>,
        /// minecraft-data: `rootIndex`
        #[packet(version(start = "1.19.3", end = "1.19.3"))]
        root_index: VarInt,
        #[packet(version(start = "1.19.4", end = "1.21.4"))]
        nodes: Vec<Box<MdN0101_command_node>>,
        /// minecraft-data: `rootIndex`
        #[packet(version(start = "1.19.4", end = "1.21.4"))]
        root_index: VarInt,
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        nodes: Vec<Box<MdN0122_command_node>>,
        /// minecraft-data: `rootIndex`
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        root_index: VarInt,
        #[packet(version(start = "1.21.6"))]
        nodes: Vec<Box<MdN0019_command_node>>,
        /// minecraft-data: `rootIndex`
        #[packet(version(start = "1.21.6"))]
        root_index: VarInt,
    }
}
