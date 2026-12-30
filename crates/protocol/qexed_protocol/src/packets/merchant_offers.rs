//! `minecraft:merchant_offers`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 477..779（1.14.0..26.4.1），tier = typed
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
use crate::net_md_generated::{MdS0549, MdS0550, MdS0551, MdS0552, MdS0553, MdS0556, MdS0558, MdS0560, MdS0562, MdS0565, MdS0567, MdS0569, MdS0571, MdS0573};

versioned! {
    // ── MerchantOffers：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:merchant_offers", stage = Play, direction = Clientbound)]
    pub struct MerchantOffers {
        /// minecraft-data: `windowId`
        window_id: VarInt,
        #[packet(version(end = "1.14.3"))]
        trades: Vec<MdS0549>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(end = "1.14.3"))]
        villager_level: VarInt,
        #[packet(version(end = "1.14.3"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(end = "1.14.3"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.14.3", end = "1.14.3"))]
        can_restock_v2: bool,
        #[packet(version(start = "1.14.4", end = "1.18.2"))]
        trades: Vec<MdS0550>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.14.4", end = "1.18.2"))]
        villager_level: VarInt,
        #[packet(version(start = "1.14.4", end = "1.18.2"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.14.4", end = "1.18.2"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`
        #[packet(version(start = "1.14.4", end = "1.18.2"))]
        can_restock: bool,
        #[packet(version(start = "1.19.0", end = "1.20.1"))]
        trades: Vec<MdS0551>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.19.0", end = "1.20.1"))]
        villager_level: VarInt,
        #[packet(version(start = "1.19.0", end = "1.20.1"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.19.0", end = "1.20.1"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.0", end = "1.20.1"))]
        can_restock_v3: bool,
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        trades: Vec<MdS0552>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        villager_level: VarInt,
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.20.4"))]
        can_restock_v4: bool,
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        trades: Vec<MdS0553>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        villager_level: VarInt,
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        can_restock_v5: bool,
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        trades: Vec<MdS0556>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        villager_level: VarInt,
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        can_restock_v6: bool,
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        trades: Vec<MdS0558>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        villager_level: VarInt,
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        can_restock_v7: bool,
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        trades: Vec<MdS0560>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        villager_level: VarInt,
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        can_restock_v8: bool,
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        trades: Vec<MdS0562>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        villager_level: VarInt,
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        can_restock_v9: bool,
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        trades: Vec<MdS0565>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        villager_level: VarInt,
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        can_restock_v10: bool,
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        trades: Vec<MdS0567>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        villager_level: VarInt,
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        can_restock_v11: bool,
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        trades: Vec<MdS0569>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        villager_level: VarInt,
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        can_restock_v12: bool,
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        trades: Vec<MdS0571>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        villager_level: VarInt,
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        can_restock_v13: bool,
        #[packet(version(start = "26.1.0"))]
        trades: Vec<MdS0573>,
        /// minecraft-data: `villagerLevel`
        #[packet(version(start = "26.1.0"))]
        villager_level: VarInt,
        #[packet(version(start = "26.1.0"))]
        experience: VarInt,
        /// minecraft-data: `isRegularVillager`
        #[packet(version(start = "26.1.0"))]
        is_regular_villager: bool,
        /// minecraft-data: `canRestock`；同一 wire 槽位的另一版本段声明（原名 `can_restock`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "26.1.0"))]
        can_restock_v14: bool,
    }
}
