//! `minecraft:commands`：Configuration、Play / Clientbound。
//!
//! 组合：
//!   - Configuration / Clientbound：协议 778..779（26.4.0..26.4.1），tier = opaque；OPAQUE 原因：协议 778：26.4 新包（config/cb）：与 play commands 同一 command_node 结构（且 26.4 改了参数类型与 suggestionType 编码），无法自动映射；协议 778 补丁：26.4 新包（config/cb）：与 play commands 同一 command_node 结构（且 26.4 改了参数类型与 suggestionType 编码），无法自动映射
//!   - Play / Clientbound：协议 393..779（1.13.0..26.4.1），tier = opaque；OPAQUE 原因：协议 393：字段 `nodes` 无法自动映射：container 内联结构；协议 778 补丁：26.4（ViaVersion Protocol26_3To26_4 :118-170）改参数类型编码（time flags/minimum、vec2/vec3 auto_center、loot_* 等 VarInt context、brigadier:string 改 stringType、suggestionType 改 VarInt 注册表 id）；command_node 联合体在 26.1 已判 OPAQUE，整个组合以 payload 承载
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
    // ── CommandsConfigurationClientbound：Configuration/Clientbound（tier = opaque）──
    // OPAQUE: 未完全类型化，payload 以 RestBuffer 保留原始字节
    // 原因：协议 778：26.4 新包（config/cb）：与 play commands 同一 command_node 结构（且 26.4 改了参数类型与 suggestionType 编码），无法自动映射；协议 778 补丁：26.4 新包（config/cb）：与 play commands 同一 command_node 结构（且 26.4 改了参数类型与 suggestionType 编码），无法自动映射
    // 未逐字段建模的 wire 内容整体放在 payload；解码 = 读走剩余全部字节，编码 = 原样写回。
    #[packet(name = "minecraft:commands", stage = Configuration, direction = Clientbound)]
    pub struct CommandsConfigurationClientbound {
        payload: RestBuffer,
    }

    // ── CommandsPlayClientbound：Play/Clientbound（tier = opaque）──
    // OPAQUE: 未完全类型化，payload 以 RestBuffer 保留原始字节
    // 原因：协议 393：字段 `nodes` 无法自动映射：container 内联结构；协议 778 补丁：26.4（ViaVersion Protocol26_3To26_4 :118-170）改参数类型编码（time flags/minimum、vec2/vec3 auto_center、loot_* 等 VarInt context、brigadier:string 改 stringType、suggestionType 改 VarInt 注册表 id）；command_node 联合体在 26.1 已判 OPAQUE，整个组合以 payload 承载
    // 未逐字段建模的 wire 内容整体放在 payload；解码 = 读走剩余全部字节，编码 = 原样写回。
    #[packet(name = "minecraft:commands", stage = Play, direction = Clientbound)]
    pub struct CommandsPlayClientbound {
        payload: RestBuffer,
    }
}
