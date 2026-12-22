//! `minecraft:cookie_response`：Configuration、Login、Play / Serverbound。
//!
//! 组合：
//!   - Configuration / Serverbound：协议 766..779（1.20.5..26.4.1），tier = typed
//!   - Login / Serverbound：协议 766..779（1.20.5..26.4.1），tier = typed
//!   - Play / Serverbound：协议 766..779（1.20.5..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::ByteArray;

versioned! {
    // ── CookieResponseConfigurationServerbound：Configuration/Serverbound（tier = typed）──
    #[packet(name = "minecraft:cookie_response", stage = Configuration, direction = Serverbound)]
    pub struct CookieResponseConfigurationServerbound {
        key: String,
        value: Option<ByteArray>,
    }

    // ── CookieResponseLoginServerbound：Login/Serverbound（tier = typed）──
    #[packet(name = "minecraft:cookie_response", stage = Login, direction = Serverbound)]
    pub struct CookieResponseLoginServerbound {
        key: String,
        value: Option<ByteArray>,
    }

    // ── CookieResponsePlayServerbound：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:cookie_response", stage = Play, direction = Serverbound)]
    pub struct CookieResponsePlayServerbound {
        key: String,
        value: Option<ByteArray>,
    }
}
