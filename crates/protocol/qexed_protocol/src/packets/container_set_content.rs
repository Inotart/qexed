//! `minecraft:container_set_content`：Play / Clientbound。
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
use crate::net_md_generated::{MdSchema0009, MdSchema0010, MdSchema0011, MdSchema0012, MdSchema0013, MdSchema0014, MdSchema0015, MdSchema0016, MdSchema0017, MdSchema0018, MdSchema0019, MdSchema0020, MdSchema0021, MdSchema0022, MdSchema0023, MdSchema0024, MdSchema0025, MdSchema0026, MdSchema0027, MdSchema0028, MdSchema0029, MdSchema0030, MdSchema0031, MdSchema0032, MdSchema0033};

versioned! {
    // ── ContainerSetContent：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:container_set_content", stage = Play, direction = Clientbound)]
    pub struct ContainerSetContent {
        /// minecraft-data: `windowId`
        #[packet(version(end = "1.20.4"))]
        window_id: u8,
        #[packet(version(end = "1.7.10"))]
        items: Vec<MdDynamic<MdSchema0009>>,
        #[packet(version(start = "1.8.0", end = "1.12.2"))]
        items: Vec<MdDynamic<MdSchema0010>>,
        #[packet(version(start = "1.13.0", end = "1.13.1"))]
        items: Vec<MdDynamic<MdSchema0011>>,
        #[packet(version(start = "1.13.2", end = "1.17.0"))]
        items: Vec<MdDynamic<MdSchema0012>>,
        /// minecraft-data: `stateId`；同一 wire 槽位的另一版本段声明（原名 `state_id`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.1", end = "1.20.4"))]
        state_id_v2: VarInt,
        #[packet(version(start = "1.17.1", end = "1.20.1"))]
        items: Vec<MdDynamic<MdSchema0012>>,
        /// minecraft-data: `carriedItem`
        #[packet(version(start = "1.17.1", end = "1.20.1"))]
        carried_item: MdDynamic<MdSchema0012>,
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        items: Vec<MdDynamic<MdSchema0013>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        carried_item_v2: MdDynamic<MdSchema0013>,
        /// minecraft-data: `windowId`
        #[packet(version(start = "1.20.5"))]
        window_id: VarInt,
        /// minecraft-data: `stateId`
        #[packet(version(start = "1.20.5"))]
        state_id: VarInt,
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        items: Vec<MdDynamic<MdSchema0014>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        carried_item_v3: MdDynamic<MdSchema0015>,
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        items: Vec<MdDynamic<MdSchema0016>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        carried_item_v4: MdDynamic<MdSchema0017>,
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        items: Vec<MdDynamic<MdSchema0018>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        carried_item_v5: MdDynamic<MdSchema0019>,
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        items: Vec<MdDynamic<MdSchema0020>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        carried_item_v6: MdDynamic<MdSchema0021>,
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        items: Vec<MdDynamic<MdSchema0022>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        carried_item_v7: MdDynamic<MdSchema0023>,
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        items: Vec<MdDynamic<MdSchema0024>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        carried_item_v8: MdDynamic<MdSchema0025>,
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        items: Vec<MdDynamic<MdSchema0026>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        carried_item_v9: MdDynamic<MdSchema0027>,
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        items: Vec<MdDynamic<MdSchema0028>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        carried_item_v10: MdDynamic<MdSchema0029>,
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        items: Vec<MdDynamic<MdSchema0030>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        carried_item_v11: MdDynamic<MdSchema0031>,
        #[packet(version(start = "26.1.0"))]
        items: Vec<MdDynamic<MdSchema0032>>,
        /// minecraft-data: `carriedItem`；同一 wire 槽位的另一版本段声明（原名 `carried_item`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "26.1.0"))]
        carried_item_v12: MdDynamic<MdSchema0033>,
    }
}
