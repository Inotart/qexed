//! `minecraft:container_set_slot`：Play / Clientbound。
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
use qexed_packet::net_types::VarInt;
use crate::net_extra::MdDynamic;
use crate::net_md_generated::{MdN0143_slot, MdN0146_slot, MdN0149_slot, MdN0152_slot, MdSchema0013, MdSchema0034, MdSchema0035, MdSchema0036, MdSchema0037, MdSchema0038, MdSchema0039, MdSchema0040, MdSchema0041, MdSchema0042, MdSchema0043};

versioned! {
    // ── ContainerSetSlot：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:container_set_slot", stage = Play, direction = Clientbound)]
    pub struct ContainerSetSlot {
        /// minecraft-data: `windowId`
        #[packet(version(end = "1.20.4"))]
        window_id: i8,
        #[packet(version(end = "1.17.0"))]
        slot: i16,
        #[packet(version(end = "1.7.10"))]
        item: Box<MdN0143_slot>,
        #[packet(version(start = "1.8.0", end = "1.12.2"))]
        item: Box<MdN0146_slot>,
        #[packet(version(start = "1.13.0", end = "1.13.1"))]
        item: Box<MdN0149_slot>,
        #[packet(version(start = "1.13.2", end = "1.17.0"))]
        item: Box<MdN0152_slot>,
        /// minecraft-data: `stateId`；同一 wire 槽位的另一版本段声明（原名 `state_id`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.1", end = "1.20.4"))]
        state_id_v2: VarInt,
        #[packet(version(start = "1.17.1", end = "1.20.4"))]
        slot: i16,
        #[packet(version(start = "1.17.1", end = "1.20.1"))]
        item: Box<MdN0152_slot>,
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        item: MdDynamic<MdSchema0013>,
        /// minecraft-data: `windowId`
        #[packet(version(start = "1.20.5"))]
        window_id: VarInt,
        /// minecraft-data: `stateId`
        #[packet(version(start = "1.20.5"))]
        state_id: VarInt,
        #[packet(version(start = "1.20.5"))]
        slot: i16,
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        item: MdDynamic<MdSchema0034>,
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        item: MdDynamic<MdSchema0035>,
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        item: MdDynamic<MdSchema0036>,
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        item: MdDynamic<MdSchema0037>,
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        item: MdDynamic<MdSchema0038>,
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        item: MdDynamic<MdSchema0039>,
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        item: MdDynamic<MdSchema0040>,
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        item: MdDynamic<MdSchema0041>,
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        item: MdDynamic<MdSchema0042>,
        #[packet(version(start = "26.1.0"))]
        item: MdDynamic<MdSchema0043>,
    }
}
