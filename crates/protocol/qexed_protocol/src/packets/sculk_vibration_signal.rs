//! `minecraft:sculk_vibration_signal`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 755..758（1.17.0..1.18.2），tier = opaque；OPAQUE 原因：协议 755：字段 `destination` 无法自动映射：switch 分支结构
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 本包在 776..779（26.2–26.4.1）不存在或布局与 775 相同（无 ViaVersion 记录的 wire 变化）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::RestBuffer;

versioned! {
    // ── SculkVibrationSignal：Play/Clientbound（tier = opaque）──
    // OPAQUE: 未完全类型化，payload 以 RestBuffer 保留原始字节
    // 原因：协议 755：字段 `destination` 无法自动映射：switch 分支结构
    // 未逐字段建模的 wire 内容整体放在 payload；解码 = 读走剩余全部字节，编码 = 原样写回。
    #[packet(name = "minecraft:sculk_vibration_signal", stage = Play, direction = Clientbound)]
    pub struct SculkVibrationSignal {
        payload: RestBuffer,
    }
}
