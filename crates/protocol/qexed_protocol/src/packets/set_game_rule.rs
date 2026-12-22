//! `minecraft:set_game_rule`：Play / Serverbound。
//!
//! 组合：
//!   - Play / Serverbound：协议 775..779（26.1.0..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet_macros::versioned;
use crate::net_extra::{GameRule, GameRuleById, GameRuleByKey};

versioned! {
    // ── SetGameRule：Play/Serverbound（tier = typed）──
    #[packet(name = "minecraft:set_game_rule", stage = Play, direction = Serverbound)]
    pub struct SetGameRule {
        #[packet(version(end = "26.3.0"))]
        entries: Vec<GameRule>,
        /// 26.4：VarInt 计数 + 每项 {rule_key: String, value: String}。依据：ViaVersion Protocol26_4To26_4_1 :44-62 的 registerServerbound 读新客户端(26.4.1) VAR_INT rule_id、写旧服务端(26.4) STRING rule_key（GameRules26_4_1.idToKey 把 26.4.1 的注册表 id 换回 26.4 的字符串键）；26.1 md 的 {name, value} 与 26.4 同形，26.1→26.4 无需该包 handler。NeoForge 26.4 javadoc Entry(Holder<GameRule<?>> gameRule, String value)
        #[packet(version(start = "26.4.0", end = "26.4.0"))]
        entries: Vec<GameRuleByKey>,
        /// 26.4.1：VarInt 计数 + 每项 {rule_id: VarInt, value: String}。依据：ViaVersion Protocol26_4To26_4_1 :44-62 的 registerServerbound 读自新客户端(26.4.1) 的 VAR_INT rule_id + STRING value，再写成旧服务端(26.4) 的 STRING rule_key + STRING value；NeoForge 26.4/26.4.1 javadoc Entry(Holder<GameRule<?>> gameRule, String value)
        #[packet(version(start = "26.4.1"))]
        entries: Vec<GameRuleById>,
    }
}
