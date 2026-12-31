//! `minecraft:recipe_book_add`：Play / Clientbound。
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
use crate::net_md_generated::{MdS0698, MdS0708, MdS0717, MdS0726, MdS0735, MdS0744, MdS0753, MdS0762};

versioned! {
    // ── RecipeBookAdd：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:recipe_book_add", stage = Play, direction = Clientbound)]
    pub struct RecipeBookAdd {
        #[packet(version(end = "1.21.3"))]
        entries: Vec<MdS0698>,
        #[packet(version(end = "1.21.3"))]
        replace: bool,
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        entries: Vec<MdS0708>,
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        replace: bool,
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        entries: Vec<MdS0717>,
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        replace: bool,
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        entries: Vec<MdS0726>,
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        replace: bool,
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        entries: Vec<MdS0735>,
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        replace: bool,
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        entries: Vec<MdS0744>,
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        replace: bool,
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        entries: Vec<MdS0753>,
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        replace: bool,
        #[packet(version(start = "26.1.0"))]
        entries: Vec<MdS0762>,
        #[packet(version(start = "26.1.0"))]
        replace: bool,
    }
}
