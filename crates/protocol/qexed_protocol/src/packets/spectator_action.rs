//! `minecraft:spectator_action`：Play / Serverbound。
//!
//! 组合：
//!   - Play / Serverbound：协议 776..779（26.2.0..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use qexed_packet::net_types::OptionalVarInt;

versioned! {
    // ── SpectatorAction：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:spectator_action", stage = Play, direction = Serverbound)]
    pub struct SpectatorAction {
        /// 26.2 改名 spectate_entity→spectator_action，字段由 int 改为 OptionalInt spectateEntityId：NeoForge 26.2 javadoc ServerboundSpectatorActionPacket(OptionalInt spectateEntityId)（26.3/26.4 同）；26.2 ByteBufCodecs 中唯一的 OptionalInt codec 为 OPTIONAL_VAR_INT；mcproto-network protocol 777(26.3) 实现 SpectatorAction.entity_id 文档「0 = 未指向实体，否则目标 entityId + 1」→ qexed OptionalVarInt（None→0，Some(v)→v+1）。注：ViaVersion 26_1→26_2 / 26_2→26_3 / 26_3→26_4 均无 spectator 重写 handler（该包在 VV 26.x 中整体未做重写），故以官方反编译 javadoc + 独立协议实现为准，不以 VV 缺 handler 推断未变；26.1 旧包 spectate_entity 为裸 entityId VarInt
        spectate_entity_id: OptionalVarInt,
    }
}
