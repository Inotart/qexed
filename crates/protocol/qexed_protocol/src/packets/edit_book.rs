//! `minecraft:edit_book`：Play / Serverbound。
//!
//! 组合：
//!   - Play / Serverbound：协议 393..779（1.13.0..26.4.1），tier = typed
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
use crate::net_md_generated::{MdSchema0011, MdSchema0012};

versioned! {
    // ── EditBook：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:edit_book", stage = Play, direction = Serverbound)]
    pub struct EditBook {
        /// 同一 wire 槽位的另一版本段声明（原名 `new_book`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.13.1"))]
        new_book_v2: MdDynamic<MdSchema0011>,
        /// 同一 wire 槽位的另一版本段声明（原名 `signing`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.13.1"))]
        signing_v2: bool,
        /// 同一 wire 槽位的另一版本段声明（原名 `hand`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.1", end = "1.13.1"))]
        hand_v2: VarInt,
        #[packet(version(start = "1.13.2", end = "1.17.0"))]
        new_book: MdDynamic<MdSchema0012>,
        #[packet(version(start = "1.13.2", end = "1.17.0"))]
        signing: bool,
        #[packet(version(start = "1.13.2"))]
        hand: VarInt,
        #[packet(version(start = "1.17.1"))]
        pages: Vec<String>,
        #[packet(version(start = "1.17.1"))]
        title: Option<String>,
    }
}
