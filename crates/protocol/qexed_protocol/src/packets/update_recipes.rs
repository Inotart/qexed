//! `minecraft:update_recipes`：Play / Clientbound。
//!
//! 组合：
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
use crate::net_md_generated::{MdP0917, MdP0924, MdP0931, MdP0936, MdP0940, MdP0944, MdP0951, MdP0957, MdP0960, MdP0970, MdP0974, MdP0999, MdS1024, MdS1025, MdS1026, MdS1027, MdS1028, MdS1029, MdS1030, MdS1031, MdS1032};

versioned! {
    // ── UpdateRecipes：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:update_recipes", stage = Play, direction = Clientbound)]
    pub struct UpdateRecipes {
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.13.1"))]
        body_v2: MdP0917,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.2", end = "1.13.2"))]
        body_v3: MdP0924,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）
        #[packet(version(start = "1.14.0", end = "1.15.2"))]
        body: MdP0931,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.16.0", end = "1.16.1"))]
        body_v4: MdP0936,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.16.2", end = "1.16.5"))]
        body_v5: MdP0940,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0", end = "1.19.2"))]
        body_v6: MdP0936,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.19.3"))]
        body_v7: MdP0944,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.4", end = "1.19.4"))]
        body_v8: MdP0951,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.0", end = "1.20.1"))]
        body_v9: MdP0957,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.20.2"))]
        body_v10: MdP0960,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.3", end = "1.20.4"))]
        body_v11: MdP0970,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        body_v12: MdP0974,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        body_v13: MdP0999,
        #[packet(version(start = "1.21.2"))]
        recipes: Vec<MdS1024>,
        /// minecraft-data: `stoneCutterRecipes`；同一 wire 槽位的另一版本段声明（原名 `stone_cutter_recipes`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        stone_cutter_recipes_v2: Vec<MdS1025>,
        /// minecraft-data: `stoneCutterRecipes`；同一 wire 槽位的另一版本段声明（原名 `stone_cutter_recipes`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        stone_cutter_recipes_v3: Vec<MdS1026>,
        /// minecraft-data: `stoneCutterRecipes`；同一 wire 槽位的另一版本段声明（原名 `stone_cutter_recipes`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        stone_cutter_recipes_v4: Vec<MdS1027>,
        /// minecraft-data: `stoneCutterRecipes`；同一 wire 槽位的另一版本段声明（原名 `stone_cutter_recipes`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        stone_cutter_recipes_v5: Vec<MdS1028>,
        /// minecraft-data: `stoneCutterRecipes`；同一 wire 槽位的另一版本段声明（原名 `stone_cutter_recipes`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        stone_cutter_recipes_v6: Vec<MdS1029>,
        /// minecraft-data: `stoneCutterRecipes`；同一 wire 槽位的另一版本段声明（原名 `stone_cutter_recipes`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        stone_cutter_recipes_v7: Vec<MdS1030>,
        /// minecraft-data: `stoneCutterRecipes`；同一 wire 槽位的另一版本段声明（原名 `stone_cutter_recipes`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        stone_cutter_recipes_v8: Vec<MdS1031>,
        /// minecraft-data: `stoneCutterRecipes`
        #[packet(version(start = "26.1.0"))]
        stone_cutter_recipes: Vec<MdS1032>,
    }
}
