//! `minecraft:custom_report_details`：Configuration、Play / Clientbound、Serverbound。
//!
//! 组合：
//!   - Configuration / Clientbound：协议 767..779（1.21.0..26.4.1），tier = opaque；OPAQUE 原因：协议 767：字段 `details` 无法自动映射：container 内联结构
//!   - Configuration / Serverbound：协议 767..770（1.21.0..1.21.5），tier = opaque；OPAQUE 原因：协议 767：字段 `details` 无法自动映射：container 内联结构
//!   - Play / Clientbound：协议 767..779（1.21.0..26.4.1），tier = opaque；OPAQUE 原因：协议 767：字段 `details` 无法自动映射：container 内联结构
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::RestBuffer;

versioned! {
    // ── CustomReportDetailsConfigurationClientbound：Configuration/Clientbound（tier = opaque）──
    // OPAQUE: 未完全类型化，payload 以 RestBuffer 保留原始字节
    // 原因：协议 767：字段 `details` 无法自动映射：container 内联结构
    // 未逐字段建模的 wire 内容整体放在 payload；解码 = 读走剩余全部字节，编码 = 原样写回。
    #[packet(name = "minecraft:custom_report_details", stage = Configuration, direction = Clientbound)]
    pub struct CustomReportDetailsConfigurationClientbound {
        payload: RestBuffer,
    }

    // ── CustomReportDetailsConfigurationServerbound：Configuration/Serverbound（tier = opaque）──
    // OPAQUE: 未完全类型化，payload 以 RestBuffer 保留原始字节
    // 原因：协议 767：字段 `details` 无法自动映射：container 内联结构
    // 未逐字段建模的 wire 内容整体放在 payload；解码 = 读走剩余全部字节，编码 = 原样写回。
    #[packet(name = "minecraft:custom_report_details", stage = Configuration, direction = Serverbound)]
    pub struct CustomReportDetailsConfigurationServerbound {
        payload: RestBuffer,
    }

    // ── CustomReportDetailsPlayClientbound：Play/Clientbound（tier = opaque）──
    // OPAQUE: 未完全类型化，payload 以 RestBuffer 保留原始字节
    // 原因：协议 767：字段 `details` 无法自动映射：container 内联结构
    // 未逐字段建模的 wire 内容整体放在 payload；解码 = 读走剩余全部字节，编码 = 原样写回。
    #[packet(name = "minecraft:custom_report_details", stage = Play, direction = Clientbound)]
    pub struct CustomReportDetailsPlayClientbound {
        payload: RestBuffer,
    }
}
