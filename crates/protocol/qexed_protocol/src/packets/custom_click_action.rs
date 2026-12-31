//! `minecraft:custom_click_action`：Configuration、Play / Serverbound。
//!
//! 组合：
//!   - Configuration / Serverbound：协议 771..779（1.21.6..26.4.1），tier = typed
//!   - Play / Serverbound：协议 771..779（1.21.6..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::{AnyNbt, LengthPrefixed, OptionalNbt};

versioned! {
    // ── CustomClickActionConfigurationServerbound：Configuration/Serverbound（tier = typed）──
    #[packet(name = "minecraft:custom_click_action", stage = Configuration, direction = Serverbound)]
    pub struct CustomClickActionConfigurationServerbound {
        /// 26.3 Wiki / 26.4.1 官方：Identifier
        id: String,
        #[packet(version(end = "26.2.0"))]
        nbt: Option<AnyNbt>,
        /// 26.3 Wiki / 26.4.1 官方 ByteBufCodecs.optionalTagCodec().lengthPrefixed(65536)：VarInt 长度 + NBT（空为 TAG_END）；md 的 Option<AnyNbt> 多出 bool 前缀
        #[packet(version(start = "26.3.0"))]
        payload: LengthPrefixed<OptionalNbt, 65536>,
    }

    // ── CustomClickActionPlayServerbound：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:custom_click_action", stage = Play, direction = Serverbound)]
    pub struct CustomClickActionPlayServerbound {
        /// 26.3 Wiki / 26.4.1 官方：Identifier
        id: String,
        #[packet(version(end = "26.2.0"))]
        nbt: Option<AnyNbt>,
        /// 26.3 Wiki / 26.4.1 官方 ByteBufCodecs.optionalTagCodec().lengthPrefixed(65536)：VarInt 长度 + NBT（空为 TAG_END）
        #[packet(version(start = "26.3.0"))]
        payload: LengthPrefixed<OptionalNbt, 65536>,
    }
}
