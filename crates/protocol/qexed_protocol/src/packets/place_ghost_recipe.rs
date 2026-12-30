//! `minecraft:place_ghost_recipe`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 338..779（1.12.1..26.4.1），tier = typed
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
use crate::net_md_generated::{MdN0587_recipedisplay, MdN0594_recipedisplay, MdN0601_recipedisplay, MdN0608_recipedisplay, MdN0615_recipedisplay, MdN0622_recipedisplay, MdN0629_recipedisplay, MdN0636_recipedisplay};

versioned! {
    // ── PlaceGhostRecipe：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:place_ghost_recipe", stage = Play, direction = Clientbound)]
    pub struct PlaceGhostRecipe {
        /// minecraft-data: `windowId`
        #[packet(version(end = "1.20.4"))]
        window_id: i8,
        /// 同一 wire 槽位的另一版本段声明（原名 `recipe`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.12.2"))]
        recipe_v2: VarInt,
        #[packet(version(start = "1.13.0", end = "1.20.4"))]
        recipe: String,
        /// minecraft-data: `windowId`
        #[packet(version(start = "1.20.5"))]
        window_id: VarInt,
        /// 同一 wire 槽位的另一版本段声明（原名 `recipe`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.1"))]
        recipe_v3: String,
        /// minecraft-data: `recipeDisplay`；同一 wire 槽位的另一版本段声明（原名 `recipe_display`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        recipe_display_v2: Box<MdN0587_recipedisplay>,
        /// minecraft-data: `recipeDisplay`；同一 wire 槽位的另一版本段声明（原名 `recipe_display`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        recipe_display_v3: Box<MdN0594_recipedisplay>,
        /// minecraft-data: `recipeDisplay`；同一 wire 槽位的另一版本段声明（原名 `recipe_display`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        recipe_display_v4: Box<MdN0601_recipedisplay>,
        /// minecraft-data: `recipeDisplay`；同一 wire 槽位的另一版本段声明（原名 `recipe_display`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        recipe_display_v5: Box<MdN0608_recipedisplay>,
        /// minecraft-data: `recipeDisplay`；同一 wire 槽位的另一版本段声明（原名 `recipe_display`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        recipe_display_v6: Box<MdN0615_recipedisplay>,
        /// minecraft-data: `recipeDisplay`；同一 wire 槽位的另一版本段声明（原名 `recipe_display`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        recipe_display_v7: Box<MdN0622_recipedisplay>,
        /// minecraft-data: `recipeDisplay`；同一 wire 槽位的另一版本段声明（原名 `recipe_display`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        recipe_display_v8: Box<MdN0629_recipedisplay>,
        /// minecraft-data: `recipeDisplay`
        #[packet(version(start = "26.1.0"))]
        recipe_display: Box<MdN0636_recipedisplay>,
    }
}
