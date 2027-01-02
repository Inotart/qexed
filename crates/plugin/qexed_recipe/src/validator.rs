//! 物品 ID 校验与标签成员查询。
//!
//! 物品权威表来自协议 779 `Registry`（`qexed_play_world/data/779/items.tsv`），
//! 在编译期以 `include_str!` 内嵌为只读查询表；标签成员来自
//! `assets/vanilla/minecraft/tags/item/`（由 `build.rs` 递归展开嵌套标签后生成静态表），
//! 并支持运行期按插件顶替/回滚。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{OnceLock, RwLock};

use crate::model::{RecipeError, TagMatcher, normalize_item};

/// 编译期内嵌的 779 物品注册表 `id\tminecraft:name\tblock_state_id`。
const ITEMS_TSV: &str = include_str!("../../../status/qexed_play_world/data/779/items.tsv");

/// 779 `Registry` 物品 ID 校验器（严格拒绝不在 `items.tsv` 中的物品 ID）。
/// 与 `qexed_play_world::Registry` 共享同一数据源 `data/779/items.tsv`。
#[derive(Debug, Default, Clone, Copy)]
pub struct ItemValidator;

/// `Registry`（`data/779/items.tsv`）加载器的语义别名。
pub type Registry = ItemValidator;

impl ItemValidator {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    fn table() -> &'static BTreeMap<String, u32> {
        static TABLE: OnceLock<BTreeMap<String, u32>> = OnceLock::new();
        TABLE.get_or_init(|| {
            let mut map = BTreeMap::new();
            for line in ITEMS_TSV.lines() {
                if line.trim().is_empty() || line.starts_with('#') {
                    continue;
                }
                let mut cols = line.split('\t');
                if let (Some(id), Some(name)) = (cols.next(), cols.next())
                    && let Ok(id) = id.parse::<u32>()
                {
                    map.insert(normalize_item(name).to_string(), id);
                }
            }
            map
        })
    }

    #[must_use]
    pub fn len(&self) -> usize {
        Self::table().len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        Self::table().is_empty()
    }

    #[must_use]
    pub fn item_id(&self, name: &str) -> Option<u32> {
        let name = normalize_item(name);
        Self::table().get(name).copied()
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.item_id(name).is_some()
    }

    /// 返回只读的 `items.tsv` 物品表（`minecraft:name` → 协议 779 物品 ID）。
    #[must_use]
    pub fn entries(&self) -> &'static BTreeMap<String, u32> {
        Self::table()
    }

    /// 校验精确物品 ID；返回 [`RecipeError::UnknownItem`] 指明非法 ID。
    pub fn validate(&self, name: &str) -> Result<(), RecipeError> {
        if self.contains(name) {
            Ok(())
        } else {
            Err(RecipeError::UnknownItem(name.to_string()))
        }
    }
}

#[derive(Debug, Clone)]
struct TagClaim {
    owner: String,
    priority: i32,
    seq: u64,
    items: BTreeSet<String>,
}

#[derive(Debug, Default)]
struct TagOverlay {
    claims: BTreeMap<String, Vec<TagClaim>>,
    next_seq: u64,
}

/// 静态 26.4.1 标签 + 运行期插件标签顶替（按 `plugin_id` 回滚）。
#[derive(Debug)]
pub struct TagIndex {
    static_tags: BTreeMap<String, BTreeSet<String>>,
    overlay: RwLock<TagOverlay>,
}

impl Default for TagIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl TagIndex {
    #[must_use]
    pub fn new() -> Self {
        let mut static_tags = BTreeMap::new();
        for &(tag, items) in crate::vanilla::VANILLA_TAGS {
            static_tags.insert(
                tag.to_string(),
                items
                    .iter()
                    .map(|item| normalize_item(item).to_string())
                    .collect(),
            );
        }
        Self {
            static_tags,
            overlay: RwLock::new(TagOverlay::default()),
        }
    }

    #[must_use]
    pub fn static_tag_count(&self) -> usize {
        self.static_tags.len()
    }

    /// 注册/覆盖标签成员（同插件重复注册替换原条目；多插件按 `(priority, seq)` 决定胜负）。
    pub fn register_tag(
        &self,
        owner: impl Into<String>,
        tag: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
        priority: i32,
    ) {
        let owner = owner.into();
        let raw_tag = tag.into();
        let tag = raw_tag.trim_start_matches('#');
        let tag = crate::model::ResourceLocation::parse(tag)
            .map(|id| id.as_str())
            .unwrap_or_else(|_| tag.to_string());
        let items: BTreeSet<String> = items
            .into_iter()
            .map(|item| normalize_item(&item.into()).to_string())
            .collect();
        let mut guard = self.overlay.write().unwrap_or_else(|err| err.into_inner());
        guard.next_seq += 1;
        let seq = guard.next_seq;
        let claims = guard.claims.entry(tag).or_default();
        claims.retain(|claim| claim.owner != owner);
        claims.push(TagClaim {
            owner,
            priority,
            seq,
            items,
        });
    }

    /// 注销某插件对指定标签的声明；传 `None` 则注销该插件全部标签声明。
    pub fn remove_tag(&self, owner: &str, tag: Option<&str>) -> bool {
        let mut guard = self.overlay.write().unwrap_or_else(|err| err.into_inner());
        let mut removed = false;
        if let Some(tag) = tag {
            if let Some(claims) = guard.claims.get_mut(tag.trim_start_matches('#')) {
                let before = claims.len();
                claims.retain(|claim| claim.owner != owner);
                removed |= claims.len() != before;
                if claims.is_empty() {
                    guard.claims.remove(tag.trim_start_matches('#'));
                }
            }
        } else {
            for claims in guard.claims.values_mut() {
                let before = claims.len();
                claims.retain(|claim| claim.owner != owner);
                removed |= claims.len() != before;
            }
            guard.claims.retain(|_, claims| !claims.is_empty());
        }
        removed
    }

    fn active_claim(claims: &[TagClaim]) -> Option<&TagClaim> {
        claims.iter().max_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then_with(|| a.seq.cmp(&b.seq))
        })
    }

    #[must_use]
    pub fn tag_items(&self, tag: &str) -> Vec<String> {
        let tag = tag.trim_start_matches('#');
        let guard = self.overlay.read().unwrap_or_else(|err| err.into_inner());
        if let Some(claim) = guard.claims.get(tag).and_then(|claims| Self::active_claim(claims)) {
            return claim.items.iter().cloned().collect();
        }
        drop(guard);
        self.static_tags
            .get(tag)
            .map(|items| items.iter().cloned().collect())
            .unwrap_or_default()
    }
}

impl TagMatcher for TagIndex {
    fn contains(&self, tag: &str, item: &str) -> bool {
        let tag = tag.trim_start_matches('#');
        let item = normalize_item(item);
        let guard = self.overlay.read().unwrap_or_else(|err| err.into_inner());
        if let Some(claim) = guard.claims.get(tag).and_then(|claims| Self::active_claim(claims)) {
            return claim.items.contains(item);
        }
        drop(guard);
        self.static_tags
            .get(tag)
            .is_some_and(|items| items.contains(item))
    }
}
