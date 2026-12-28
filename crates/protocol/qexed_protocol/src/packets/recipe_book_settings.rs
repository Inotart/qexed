//! `minecraft:recipe_book_settings`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 768..779（1.21.2..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use crate::net_extra::RecipeBookSetting;

versioned! {
    // ── RecipeBookSettings：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:recipe_book_settings", stage = Play, direction = Clientbound)]
    pub struct RecipeBookSettings {
        /// minecraft-data: `craftingGuiOpen`
        #[packet(version(end = "1.21.5"))]
        crafting_gui_open: bool,
        /// minecraft-data: `craftingFilteringCraftable`
        #[packet(version(end = "1.21.5"))]
        crafting_filtering_craftable: bool,
        /// minecraft-data: `smeltingGuiOpen`
        #[packet(version(end = "1.21.5"))]
        smelting_gui_open: bool,
        /// minecraft-data: `smeltingFilteringCraftable`
        #[packet(version(end = "1.21.5"))]
        smelting_filtering_craftable: bool,
        /// minecraft-data: `blastGuiOpen`
        #[packet(version(end = "1.21.5"))]
        blast_gui_open: bool,
        /// minecraft-data: `blastFilteringCraftable`
        #[packet(version(end = "1.21.5"))]
        blast_filtering_craftable: bool,
        /// minecraft-data: `smokerGuiOpen`
        #[packet(version(end = "1.21.5"))]
        smoker_gui_open: bool,
        /// minecraft-data: `smokerFilteringCraftable`
        #[packet(version(end = "1.21.5"))]
        smoker_filtering_craftable: bool,
        #[packet(version(start = "1.21.6"))]
        crafting: RecipeBookSetting,
        #[packet(version(start = "1.21.6"))]
        furnace: RecipeBookSetting,
        #[packet(version(start = "1.21.6"))]
        blast: RecipeBookSetting,
        #[packet(version(start = "1.21.6"))]
        smoker: RecipeBookSetting,
    }
}
