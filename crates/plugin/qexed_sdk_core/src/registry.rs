//! Core SDK 注册表写 API：按能力清单校验命名空间键，只追加 [`RawId`]。
//!
//! 运行期热路径按 [`RawId`] 直接索引 [`Registry::get`] / [`RegistrySnapshot::get`]，
//! 不做字符串/哈希查找；删除/重编号需重启或断开客户端重同步（设计文档 §7）。

use qexed_kernel::{PluginId, RawId, Registry, RegistryError, RegistrySnapshot};

/// 注册表种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegistryKind {
    /// 方块。
    Block,
    /// 物品。
    Item,
    /// 实体。
    Entity,
    /// 方块实体。
    BlockEntity,
}

impl RegistryKind {
    /// 全部种类。
    pub const ALL: [RegistryKind; 4] = [
        RegistryKind::Block,
        RegistryKind::Item,
        RegistryKind::Entity,
        RegistryKind::BlockEntity,
    ];
}

/// 注册表条目元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryEntry {
    /// 命名空间键（如 `qexed:redstone_optimizer`）。
    pub key: String,
    /// 所属种类。
    pub kind: RegistryKind,
    /// 注册该条目的插件（原版条目为 `None`）。
    pub plugin: Option<PluginId>,
}

/// 全部核心注册表（方块/物品/实体/方块实体）。
#[derive(Debug, Default, Clone)]
pub struct RegistryHub {
    blocks: Registry<RegistryEntry>,
    items: Registry<RegistryEntry>,
    entities: Registry<RegistryEntry>,
    block_entities: Registry<RegistryEntry>,
}

impl RegistryHub {
    /// 创建空注册表集合。
    pub fn new() -> Self {
        Self::default()
    }

    /// 只读访问指定种类注册表。
    pub fn registry(&self, kind: RegistryKind) -> &Registry<RegistryEntry> {
        match kind {
            RegistryKind::Block => &self.blocks,
            RegistryKind::Item => &self.items,
            RegistryKind::Entity => &self.entities,
            RegistryKind::BlockEntity => &self.block_entities,
        }
    }

    /// 可变访问指定种类注册表。
    pub fn registry_mut(&mut self, kind: RegistryKind) -> &mut Registry<RegistryEntry> {
        match kind {
            RegistryKind::Block => &mut self.blocks,
            RegistryKind::Item => &mut self.items,
            RegistryKind::Entity => &mut self.entities,
            RegistryKind::BlockEntity => &mut self.block_entities,
        }
    }

    /// 追加条目并分配稠密 [`RawId`]。
    pub fn register(
        &mut self,
        kind: RegistryKind,
        key: impl Into<String>,
        plugin: Option<PluginId>,
    ) -> Result<RawId, RegistryError> {
        let key = key.into();
        let entry = RegistryEntry {
            key: key.clone(),
            kind,
            plugin,
        };
        self.registry_mut(kind).register(key, entry)
    }

    /// 按命名空间键查 [`RawId`]（解析/冷路径使用）。
    pub fn raw_id(&self, kind: RegistryKind, key: &str) -> Option<RawId> {
        self.registry(kind).raw_id(key)
    }

    /// 按 [`RawId`] 取条目（热路径使用）。
    #[inline]
    pub fn get(&self, kind: RegistryKind, id: RawId) -> Option<&RegistryEntry> {
        self.registry(kind).get(id)
    }

    /// 指定种类条目数量。
    pub fn len(&self, kind: RegistryKind) -> usize {
        self.registry(kind).len()
    }

    /// 全部种类条目总数。
    pub fn total_len(&self) -> usize {
        RegistryKind::ALL
            .iter()
            .map(|kind| self.len(*kind))
            .sum()
    }

    /// 指定种类是否为空。
    pub fn is_empty(&self, kind: RegistryKind) -> bool {
        self.registry(kind).is_empty()
    }

    /// 冻结全部注册表（进入 tick 热路径只读阶段）。
    pub fn freeze_all(&mut self) {
        for kind in RegistryKind::ALL {
            self.registry_mut(kind).freeze();
        }
    }

    /// 全部注册表是否已冻结。
    pub fn all_frozen(&self) -> bool {
        RegistryKind::ALL
            .iter()
            .all(|kind| self.registry(*kind).is_frozen())
    }

    /// 指定种类不可变快照。
    pub fn snapshot(&self, kind: RegistryKind) -> RegistrySnapshot<RegistryEntry> {
        self.registry(kind).snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_raw_ids_and_freeze_per_kind() {
        let mut hub = RegistryHub::new();
        let block = hub
            .register(
                RegistryKind::Block,
                "qexed:redstone_optimizer",
                Some(PluginId::new("qexed.bench.redstone")),
            )
            .unwrap();
        let item = hub
            .register(RegistryKind::Item, "qexed:redstone_signal", None)
            .unwrap();
        assert_eq!(block, RawId(0));
        assert_eq!(item, RawId(0));
        assert_eq!(
            hub.get(RegistryKind::Block, block).unwrap().key,
            "qexed:redstone_optimizer"
        );
        assert_eq!(hub.raw_id(RegistryKind::Item, "qexed:redstone_signal"), Some(item));
        assert_eq!(hub.len(RegistryKind::Block), 1);
        assert_eq!(hub.total_len(), 2);

        hub.freeze_all();
        assert!(hub.all_frozen());
        assert!(matches!(
            hub.register(RegistryKind::Block, "qexed:late", None),
            Err(RegistryError::Frozen)
        ));
        let snapshot = hub.snapshot(RegistryKind::Block);
        assert_eq!(snapshot.get(block).unwrap().key, "qexed:redstone_optimizer");
    }
}
