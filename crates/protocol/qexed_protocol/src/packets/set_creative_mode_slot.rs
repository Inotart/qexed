//! `minecraft:set_creative_mode_slot`：Play / Serverbound。
//!
//! 组合：
//!   - Play / Serverbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use crate::net_extra::MdDynamic;
use crate::net_md_generated::{MdN0143_slot, MdN0146_slot, MdN0149_slot, MdN0152_slot, MdN0785_untrustedslot, MdSchema0013, MdSchema0387, MdSchema0388, MdSchema0389, MdSchema0390};

versioned! {
    // ── SetCreativeModeSlot：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:set_creative_mode_slot", stage = Play, direction = Serverbound)]
    pub struct SetCreativeModeSlot {
        slot: i16,
        #[packet(version(end = "1.7.10"))]
        item: Box<MdN0143_slot>,
        #[packet(version(start = "1.8.0", end = "1.12.2"))]
        item: Box<MdN0146_slot>,
        #[packet(version(start = "1.13.0", end = "1.13.1"))]
        item: Box<MdN0149_slot>,
        #[packet(version(start = "1.13.2", end = "1.20.1"))]
        item: Box<MdN0152_slot>,
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        item: MdDynamic<MdSchema0013>,
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        item: MdDynamic<MdSchema0387>,
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        item: MdDynamic<MdSchema0388>,
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        item: MdDynamic<MdSchema0389>,
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        item: MdDynamic<MdSchema0390>,
        #[packet(version(start = "1.21.5"))]
        item: Box<MdN0785_untrustedslot>,
    }
}
