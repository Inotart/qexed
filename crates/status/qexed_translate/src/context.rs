//! 每连接上下文：版本、有状态映射槽位、有损策略与观测统计。

use std::collections::HashMap;

use qexed_packet_id_table::all_protocols;

use crate::{mappings_generated, TARGET_PROTOCOL};

/// 映射槽位的类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MappingKind {
    Block,
    Item,
    Entity,
    Registry,
    Component,
}

/// 每连接映射数据：只读静态表 + 每连接覆盖层。
///
/// - 静态表来自 [`mappings_generated`]（ViaVersion/Mappings 的 `mappings/` 数据 +
///   本地 26.1–26.4.1 官方 `--reports` 筛选结果），只读、由所有连接共享，
///   `779`（26.4.1）自动别名到 `778`（26.4）；`4/5` 无映射时返回 `None`。
/// - 覆盖层按连接持有：`insert` 写入的条目优先于静态表，供后续跳或上层注入
///   动态注册表 ID / 自定义物品组件映射。
/// - 静态表仅覆盖注册表 ID↔标识符与相邻版本标识符 diff；26.4 组件/NBT 载荷与
///   `registry_data` 完整内容仍需另建数据源。
#[derive(Debug, Clone)]
pub struct MappingData {
    protocol: i32,
    entries: HashMap<(MappingKind, i32), i32>,
}

impl Default for MappingData {
    fn default() -> Self {
        Self::for_protocol(TARGET_PROTOCOL)
    }
}

impl MappingData {
    /// 以权威语义层协议（779）构造空覆盖层。
    pub fn new() -> Self {
        Self::default()
    }

    /// 为指定协议构造映射数据（静态表查询入口为该协议）。
    pub fn for_protocol(protocol: i32) -> Self {
        Self {
            protocol,
            entries: HashMap::new(),
        }
    }

    /// 本连接的静态表入口协议号。
    pub fn protocol(&self) -> i32 {
        self.protocol
    }

    /// 更新本连接的静态表入口协议号（不影响覆盖层）。
    pub fn set_protocol(&mut self, protocol: i32) {
        self.protocol = protocol;
    }

    /// 当前协议可用的注册表名称（779 已解析为 778）。
    pub fn registries(&self) -> &'static [&'static str] {
        mappings_generated::registries_for_protocol(self.protocol)
    }

    /// 静态查询：协议号 + 注册表 + 数值 ID -> 标识符。
    pub fn identifier_for_id(
        &self,
        protocol: i32,
        registry: &str,
        id: i32,
    ) -> Option<&'static str> {
        mappings_generated::id_to_identifier(protocol, registry, id)
    }

    /// 静态查询：协议号 + 注册表 + 标识符 -> 数值 ID。
    pub fn id_for_identifier(
        &self,
        protocol: i32,
        registry: &str,
        identifier: &str,
    ) -> Option<i32> {
        mappings_generated::identifier_to_id(protocol, registry, identifier)
    }

    /// 将 `protocol` 下 `registry` 的数值 `id` 映射到本连接目标协议下的数值 ID。
    /// 连接覆盖层优先；随后走只读静态表（标识符桥接）。
    pub fn lookup_id(&self, protocol: i32, registry: &str, id: i32) -> Option<i32> {
        if let Some(override_id) = self.get(kind_for_registry(registry), id) {
            return Some(override_id);
        }
        let from = mappings_generated::resolve_protocol(protocol)?;
        let to = mappings_generated::resolve_protocol(self.protocol).unwrap_or(from);
        let identifier = mappings_generated::id_to_identifier(from, registry, id)?;
        if from == to {
            return Some(id);
        }
        mappings_generated::identifier_to_id(to, registry, identifier)
    }

    /// 查询稀疏旧版数值表中的单个键（如 1.8/1.12 的旧版 block/item 数值键）。
    pub fn extra_entry(
        &self,
        protocol: i32,
        registry: &str,
        key: &str,
    ) -> Option<&'static str> {
        mappings_generated::extra_entry(protocol, registry, key)
    }

    /// 查询相邻版本标识符 diff；`""`（显式不可映射）与结构化条目返回 `None`。
    pub fn diff(
        &self,
        from_protocol: i32,
        to_protocol: i32,
        registry: &str,
        from_identifier: &str,
    ) -> Option<&'static str> {
        mappings_generated::diff_entry(
            from_protocol,
            to_protocol,
            registry,
            from_identifier,
        )
    }

    /// 查询结构化 diff（blockstate 规则 / tags / materials / custom_model_data）的紧凑 JSON。
    pub fn diff_structured(
        &self,
        from_protocol: i32,
        to_protocol: i32,
        registry: &str,
        from_identifier: &str,
    ) -> Option<&'static str> {
        mappings_generated::diff_structured_json(
            from_protocol,
            to_protocol,
            registry,
            from_identifier,
        )
    }

    /// 先按标识符 diff 桥接，再在目标协议静态表中反查数值 ID。
    pub fn map_by_identifier(
        &self,
        from_protocol: i32,
        to_protocol: i32,
        registry: &str,
        id: i32,
    ) -> Option<i32> {
        let from = mappings_generated::resolve_protocol(from_protocol)?;
        let to = mappings_generated::resolve_protocol(to_protocol)?;
        let identifier = mappings_generated::id_to_identifier(from, registry, id)?;
        let mapped = mappings_generated::diff_entry(from, to, registry, identifier)
            .unwrap_or(identifier);
        mappings_generated::identifier_to_id(to, registry, mapped)
    }

    /// 沿相邻版本 diff 链逐跳桥接标识符，把 `from_protocol` 下 `registry` 的数值 `id`
    /// 映射到 `to_protocol` 下的数值 ID（支持 779→772 跨 7 跳下行与反向升级）。
    ///
    /// 连接覆盖层优先；任一跳中标识符被移除或正向 diff 标记为显式不可映射时返回 `None`。
    pub fn map_chain(&self, from: i32, to: i32, registry: &str, id: i32) -> Option<i32> {
        if let Some(override_id) = self.get(kind_for_registry(registry), id) {
            return Some(override_id);
        }
        let from = mappings_generated::resolve_protocol(from)?;
        let to = mappings_generated::resolve_protocol(to)?;
        let mut identifier = mappings_generated::id_to_identifier(from, registry, id)?;
        if from == to {
            return Some(id);
        }

        let protocols = all_protocols();
        let from_pos = protocols.iter().position(|&p| p as i32 == from)?;
        let to_pos = protocols.iter().position(|&p| p as i32 == to)?;
        let step: isize = if from_pos < to_pos { 1 } else { -1 };
        let mut cursor = from_pos as isize;
        let end = to_pos as isize;

        while cursor != end {
            let cur = protocols[cursor as usize] as i32;
            let next = protocols[(cursor + step) as usize] as i32;
            identifier = mappings_generated::diff_entry(cur, next, registry, identifier)
                .or_else(|| reverse_diff_entry(next, cur, registry, identifier))
                .unwrap_or(identifier);
            if mappings_generated::identifier_to_id(next, registry, identifier).is_none() {
                return None;
            }
            cursor += step;
        }

        mappings_generated::identifier_to_id(to, registry, identifier)
    }

    /// 写入一条连接态覆盖映射，返回被覆盖的旧值。
    pub fn insert(&mut self, kind: MappingKind, from_id: i32, to_id: i32) -> Option<i32> {
        self.entries.insert((kind, from_id), to_id)
    }

    /// 读取一条连接态覆盖映射（不回退静态表）。
    pub fn get(&self, kind: MappingKind, from_id: i32) -> Option<i32> {
        self.entries.get(&(kind, from_id)).copied()
    }

    pub fn insert_block(&mut self, from: i32, to: i32) -> Option<i32> {
        self.insert(MappingKind::Block, from, to)
    }
    pub fn get_block(&self, from: i32) -> Option<i32> {
        self.get(MappingKind::Block, from)
    }

    pub fn insert_item(&mut self, from: i32, to: i32) -> Option<i32> {
        self.insert(MappingKind::Item, from, to)
    }
    pub fn get_item(&self, from: i32) -> Option<i32> {
        self.get(MappingKind::Item, from)
    }

    pub fn insert_entity(&mut self, from: i32, to: i32) -> Option<i32> {
        self.insert(MappingKind::Entity, from, to)
    }
    pub fn get_entity(&self, from: i32) -> Option<i32> {
        self.get(MappingKind::Entity, from)
    }

    pub fn insert_registry(&mut self, from: i32, to: i32) -> Option<i32> {
        self.insert(MappingKind::Registry, from, to)
    }
    pub fn get_registry(&self, from: i32) -> Option<i32> {
        self.get(MappingKind::Registry, from)
    }

    pub fn insert_component(&mut self, from: i32, to: i32) -> Option<i32> {
        self.insert(MappingKind::Component, from, to)
    }
    pub fn get_component(&self, from: i32) -> Option<i32> {
        self.get(MappingKind::Component, from)
    }

    /// 连接态覆盖层条目数，供观测。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// 在相邻向下 diff（`from_protocol -> to_protocol`）中按目标标识符反查源标识符。
fn reverse_diff_entry(
    from_protocol: i32,
    to_protocol: i32,
    registry: &str,
    to_identifier: &str,
) -> Option<&'static str> {
    let start = mappings_generated::DIFF_ENTRIES.partition_point(|e| {
        (e.from_protocol, e.to_protocol, e.registry) < (from_protocol, to_protocol, registry)
    });
    mappings_generated::DIFF_ENTRIES[start..]
        .iter()
        .take_while(|e| {
            (e.from_protocol, e.to_protocol, e.registry)
                == (from_protocol, to_protocol, registry)
        })
        .find(|e| e.to_value == to_identifier)
        .map(|e| e.from_identifier)
}

/// 将注册表名称映射到覆盖层槽位类别。
fn kind_for_registry(registry: &str) -> MappingKind {
    match registry {
        "blocks" | "blockstates" => MappingKind::Block,
        "items" => MappingKind::Item,
        "entities" | "entity_type" => MappingKind::Entity,
        "data_component_type" | "component" => MappingKind::Component,
        _ => MappingKind::Registry,
    }
}

/// 有损行为。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossBehavior {
    /// 尽量保留语义（默认）。
    KeepBestEffort,
    /// 用近似值替代，计入 `packets_approximated`。
    Approximate,
    /// 拒绝该包，返回 `TranslateError::RejectedByPolicy`。
    Reject,
    /// 跳过该帧：网络层返回 `Ok(None)`，写侧不发送、读侧继续解析下一帧。
    Drop,
}

/// 有损策略查询键：按包名或按字段类别。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum LossKey {
    Packet(String),
    Field(String),
}

/// 有损策略表：默认 `KeepBestEffort`，并支持显式 Reject 列表入口。
#[derive(Debug, Clone)]
pub struct LossPolicy {
    default_behavior: LossBehavior,
    overrides: HashMap<LossKey, LossBehavior>,
}

impl Default for LossPolicy {
    fn default() -> Self {
        Self {
            default_behavior: LossBehavior::KeepBestEffort,
            overrides: HashMap::new(),
        }
    }
}

impl LossPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_default_behavior(mut self, behavior: LossBehavior) -> Self {
        self.default_behavior = behavior;
        self
    }

    pub fn set(mut self, key: LossKey, behavior: LossBehavior) -> Self {
        self.overrides.insert(key, behavior);
        self
    }

    /// 显式 Reject 列表入口（按包名）。
    pub fn reject_packets<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for name in names {
            self.overrides
                .insert(LossKey::Packet(name.into()), LossBehavior::Reject);
        }
        self
    }

    /// 显式 Reject 列表入口（单个包名）。
    pub fn reject_packet(self, name: impl Into<String>) -> Self {
        self.reject_packets(std::iter::once(name))
    }

    /// 显式 Drop 列表入口（按包名）；命中时跳过该帧而不报策略错误。
    pub fn drop_packets<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for name in names {
            self.overrides
                .insert(LossKey::Packet(name.into()), LossBehavior::Drop);
        }
        self
    }

    /// 显式 Drop 列表入口（单个包名）。
    pub fn drop_packet(self, name: impl Into<String>) -> Self {
        self.drop_packets(std::iter::once(name))
    }

    /// 按包名查询策略。
    pub fn behavior_for_packet(&self, name: &str) -> LossBehavior {
        self.overrides
            .get(&LossKey::Packet(name.to_string()))
            .copied()
            .unwrap_or(self.default_behavior)
    }

    /// 按字段类别查询策略。
    pub fn behavior_for_field(&self, category: &str) -> LossBehavior {
        self.overrides
            .get(&LossKey::Field(category.to_string()))
            .copied()
            .unwrap_or(self.default_behavior)
    }
}

/// 观测统计。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TranslationStats {
    pub packets_translated: u64,
    pub packets_degraded: u64,
    pub packets_approximated: u64,
    pub packets_rejected: u64,
    pub packets_dropped: u64,
}

impl TranslationStats {
    pub fn record_translated(&mut self) {
        self.packets_translated += 1;
    }
    pub fn record_degraded(&mut self) {
        self.packets_degraded += 1;
    }
    pub fn record_approximated(&mut self) {
        self.packets_approximated += 1;
    }
    pub fn record_rejected(&mut self) {
        self.packets_rejected += 1;
    }
    pub fn record_dropped(&mut self) {
        self.packets_dropped += 1;
    }
}

/// 单连接的转译上下文。
#[derive(Debug, Clone)]
pub struct TranslationContext {
    /// 客户端声明的协议号（如 764）。
    pub client_protocol: i32,
    /// 权威语义层协议号，恒为 [`TARGET_PROTOCOL`]。
    pub target_protocol: i32,
    /// 有状态映射槽位，每连接一份。
    pub mappings: MappingData,
    /// 有损策略表。
    pub loss_policy: LossPolicy,
    /// 观测统计。
    pub stats: TranslationStats,
}

impl TranslationContext {
    pub fn new(client_protocol: i32) -> Self {
        Self {
            client_protocol,
            target_protocol: TARGET_PROTOCOL,
            mappings: MappingData::for_protocol(client_protocol),
            loss_policy: LossPolicy::new(),
            stats: TranslationStats::default(),
        }
    }
}
