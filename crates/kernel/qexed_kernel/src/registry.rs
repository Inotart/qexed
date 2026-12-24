//! 命名空间键注册表：只追加 [`RawId`]、冻结与不可变快照。
//!
//! 自定义注册表（方块/物品/实体等）在解析期追加条目并分配稠密 `RawId`；
//! 运行期热路径按 `RawId` 直接索引，不做字符串查表；热重载只允许追加，
//! 删除/重编号需重启或断开客户端重同步（见设计文档 4.6/7）。

use std::collections::HashMap;
use std::sync::Arc;

/// 稠密数值 ID（0 起连续分配，只追加）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RawId(pub u32);

impl RawId {
    /// 构造。
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// 原始数值。
    pub const fn as_u32(self) -> u32 {
        self.0
    }

    /// 稠密下标。
    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// 注册表错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    #[error("duplicate registry key: {0}")]
    DuplicateKey(String),
    #[error("invalid registry key: {0}")]
    InvalidKey(String),
    #[error("registry is frozen")]
    Frozen,
}

/// 只追加的命名空间注册表。
#[derive(Debug, Clone)]
pub struct Registry<T> {
    entries: Vec<T>,
    keys: Vec<String>,
    by_key: HashMap<String, RawId>,
    frozen: bool,
    generation: u64,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Registry<T> {
    /// 创建空注册表。
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            keys: Vec::new(),
            by_key: HashMap::new(),
            frozen: false,
            generation: 0,
        }
    }

    /// 追加注册条目并分配下一个 [`RawId`]。
    ///
    /// 重复键、空键或冻结状态返回错误且不修改注册表。
    pub fn register(
        &mut self,
        key: impl Into<String>,
        value: T,
    ) -> Result<RawId, RegistryError> {
        if self.frozen {
            return Err(RegistryError::Frozen);
        }
        let key = key.into();
        if key.trim().is_empty() {
            return Err(RegistryError::InvalidKey(key));
        }
        if self.by_key.contains_key(&key) {
            return Err(RegistryError::DuplicateKey(key));
        }
        let id = RawId(self.entries.len() as u32);
        self.entries.push(value);
        self.keys.push(key.clone());
        self.by_key.insert(key, id);
        self.generation += 1;
        Ok(id)
    }

    /// 按 [`RawId`] 取条目。
    #[inline]
    pub fn get(&self, id: RawId) -> Option<&T> {
        self.entries.get(id.index())
    }

    /// 按 [`RawId`] 可变取条目。
    #[inline]
    pub fn get_mut(&mut self, id: RawId) -> Option<&mut T> {
        self.entries.get_mut(id.index())
    }

    /// 按命名空间键取 [`RawId`]。
    pub fn raw_id(&self, key: &str) -> Option<RawId> {
        self.by_key.get(key).copied()
    }

    /// 按 [`RawId`] 取键。
    pub fn key(&self, id: RawId) -> Option<&str> {
        self.keys.get(id.index()).map(String::as_str)
    }

    /// 条目数量。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 条目迭代器（`RawId`, key, value）。
    pub fn iter(&self) -> impl Iterator<Item = (RawId, &str, &T)> {
        self.entries
            .iter()
            .enumerate()
            .map(move |(index, value)| (RawId(index as u32), self.keys[index].as_str(), value))
    }

    /// 冻结注册表（冻结后禁止追加；用于 tick 热路径只读访问）。
    pub fn freeze(&mut self) {
        self.frozen = true;
    }

    /// 解冻注册表（仅解析/重载期使用）。
    pub fn unfreeze(&mut self) {
        self.frozen = false;
    }

    /// 是否已冻结。
    pub fn is_frozen(&self) -> bool {
        self.frozen
    }

    /// 结构代际（每次成功追加递增）。
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// 生成不可变快照（供并行 tick 只读访问与热重载代际切换）。
    pub fn snapshot(&self) -> RegistrySnapshot<T>
    where
        T: Clone,
    {
        RegistrySnapshot {
            entries: Arc::from(self.entries.clone()),
            keys: Arc::from(self.keys.clone()),
            by_key: Arc::new(self.by_key.clone()),
            generation: self.generation,
        }
    }
}

/// 注册表不可变快照（克隆共享同一份底层数据）。
#[derive(Debug, Clone)]
pub struct RegistrySnapshot<T> {
    entries: Arc<[T]>,
    keys: Arc<[String]>,
    by_key: Arc<HashMap<String, RawId>>,
    generation: u64,
}

impl<T> RegistrySnapshot<T> {
    /// 按 [`RawId`] 取条目。
    #[inline]
    pub fn get(&self, id: RawId) -> Option<&T> {
        self.entries.get(id.index())
    }

    /// 按命名空间键取 [`RawId`]。
    pub fn raw_id(&self, key: &str) -> Option<RawId> {
        self.by_key.get(key).copied()
    }

    /// 按 [`RawId`] 取键。
    pub fn key(&self, id: RawId) -> Option<&str> {
        self.keys.get(id.index()).map(String::as_str)
    }

    /// 全部条目切片。
    pub fn entries(&self) -> &[T] {
        &self.entries
    }

    /// 条目数量。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 快照对应的注册表代际。
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_only_raw_ids_and_snapshot() {
        let mut registry: Registry<String> = Registry::new();
        let stone = registry.register("minecraft:stone", "stone".into()).unwrap();
        let dirt = registry.register("minecraft:dirt", "dirt".into()).unwrap();
        assert_eq!(stone, RawId(0));
        assert_eq!(dirt, RawId(1));
        assert_eq!(registry.get(stone).map(String::as_str), Some("stone"));
        assert_eq!(registry.raw_id("minecraft:dirt"), Some(dirt));
        assert_eq!(registry.key(dirt), Some("minecraft:dirt"));
        assert_eq!(registry.generation(), 2);
        assert!(matches!(
            registry.register("minecraft:stone", "again".into()),
            Err(RegistryError::DuplicateKey(_))
        ));
        assert_eq!(registry.len(), 2);

        let snapshot = registry.snapshot();
        registry.freeze();
        assert!(matches!(
            registry.register("minecraft:sand", "sand".into()),
            Err(RegistryError::Frozen)
        ));
        assert_eq!(snapshot.get(dirt).map(String::as_str), Some("dirt"));
        assert_eq!(snapshot.raw_id("minecraft:stone"), Some(stone));
        assert_eq!(snapshot.len(), 2);
        assert_eq!(snapshot.generation(), 2);
        assert_eq!(snapshot.entries().len(), 2);
    }
}
