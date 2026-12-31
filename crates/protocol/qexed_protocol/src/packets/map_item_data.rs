//! `minecraft:map_item_data`：Play / Clientbound。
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
use crate::net_extra::ShortByteArray;
use crate::net_md_generated::{MdP0537, MdP0541, MdP0542, MdP0544, MdP0545, MdP0547};

versioned! {
    // ── MapItemData：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:map_item_data", stage = Play, direction = Clientbound)]
    pub struct MapItemData {
        /// minecraft-data: `itemDamage`
        #[packet(version(end = "1.7.10"))]
        item_damage: VarInt,
        #[packet(version(end = "1.7.10"))]
        data: ShortByteArray,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.8.0", end = "1.8.9"))]
        body_v2: MdP0537,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.9.0", end = "1.12.2"))]
        body_v3: MdP0541,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.0", end = "1.13.2"))]
        body_v4: MdP0542,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.14.0", end = "1.16.5"))]
        body_v5: MdP0544,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0", end = "1.20.2"))]
        body_v6: MdP0545,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）
        #[packet(version(start = "1.20.3"))]
        body: MdP0547,
    }
}
