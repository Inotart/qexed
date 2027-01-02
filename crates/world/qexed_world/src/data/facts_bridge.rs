//! 只读桥接：`qexed_item` / `qexed_entity` 静态事实库与 `qexed_world` 数据包事实。
//!
//! 与 [`super::qexed_bridge`]（F2 `qexed_block` <-> F3 `BlockStates`）同构：
//! 世界生成本身不消费物品/实体模拟逻辑，本模块仅提供 O(1) 权威事实查询和
//! 一致性校验，确保 26.4.1 数据包中的物品/实体引用与 779 注册表零漂移。
//!
//! 当前 `qexed_world` 的生成路径只写入方块状态；结构模板 NBT 中的 `entities`
//! 与 `block_entity_modifier`（战利品/刷怪箱实体 ID、画/展示框/物品堆）按
//! 原版生成语义不执行，故这些事实由本桥接对外提供查询，而非改写生成算法。

use std::collections::BTreeSet;

use qexed_entity::{ENTITY_COUNT, EntityTypeFacts};
use qexed_item::{ITEM_COUNT, ItemFacts, ItemKind, facts};

use crate::data::VanillaData;

/// `qexed_item::facts()`：物品默认组件、最大堆叠、食物、稀有度等权威事实。
#[inline]
pub const fn item_facts() -> ItemFacts {
    facts()
}

/// 按注册表键（`minecraft:...` 或短名）解析物品类型。
#[inline]
pub fn item_kind(key: &str) -> Option<ItemKind> {
    ItemKind::from_name(key)
}

/// 方块状态 id -> 该方块对应的物品类型（经 `qexed_block` 映射 +
/// `qexed_item` 注册表确认），用于方块掉落/物品形式的权威查询。
#[inline]
pub fn block_item_kind(state_id: u32) -> Option<ItemKind> {
    let kind = qexed_block::generated::registry::kind_of(state_id);
    let item_id = qexed_block::behavior::interactions::item_id_for_block_kind(kind)?;
    ItemKind::from_id(u16::try_from(item_id).ok()?)
}

/// 按注册表键解析实体类型事实（网络 ID、分类、尺寸、默认属性等）。
#[inline]
pub fn entity_facts(key: &str) -> Option<EntityTypeFacts> {
    EntityTypeFacts::from_name(key)
}

/// 结构模板中可承载/出现的实体类型键（画、展示框、掉落物品堆、方块展示等）。
///
/// `qexed_world` 当前不执行模板实体放置；此处由 `qexed_entity` 提供权威事实入口。
pub const STRUCTURE_ENTITY_KEYS: &[&str] = &[
    "minecraft:painting",
    "minecraft:item_frame",
    "minecraft:glow_item_frame",
    "minecraft:item_display",
    "minecraft:block_display",
    "minecraft:text_display",
    "minecraft:item",
];

/// 数据包 `attributes -> "minecraft:gameplay/natural_mob_spawns" -> argument
/// -> spawns_by_category -> <category>[].type` 中引用的全部实体类型键。
pub fn biome_spawn_entity_keys(data: &VanillaData) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for biome in data.ids("biome") {
        let Some(raw) = data.raw("biome", biome) else {
            continue;
        };
        let Some(spawns) = raw.pointer(
            "/attributes/minecraft:gameplay~1natural_mob_spawns/argument/spawns_by_category",
        ) else {
            continue;
        };
        let Some(by_category) = spawns.as_object() else {
            continue;
        };
        for entries in by_category.values() {
            let Some(list) = entries.as_array() else {
                continue;
            };
            for entry in list {
                if let Some(ty) = entry.get("type").and_then(serde_json::Value::as_str) {
                    out.insert(ty.to_string());
                }
            }
        }
    }
    out
}

/// 校验生物群系刷怪实体键与 `qexed_entity`、方块物品映射与 `qexed_item` 的一致性。
///
/// 返回所有漂移项（空 `Vec` 表示完全对齐）；不改变任何生成结果。
pub fn verify_alignment(data: &VanillaData) -> Vec<String> {
    let mut diffs = Vec::new();

    for key in biome_spawn_entity_keys(data) {
        match entity_facts(&key) {
            Some(f) => {
                if usize::from(f.id()) >= ENTITY_COUNT {
                    diffs.push(format!("entity `{key}` id {} >= ENTITY_COUNT", f.id()));
                }
            }
            None => diffs.push(format!(
                "biome spawn entity `{key}` missing from qexed_entity"
            )),
        }
    }

    for key in STRUCTURE_ENTITY_KEYS {
        if entity_facts(key).is_none() {
            diffs.push(format!(
                "structure entity `{key}` missing from qexed_entity"
            ));
        }
    }

    for block_id in 0..qexed_block::BLOCK_COUNT {
        let first_state = qexed_block::generated::BLOCK_FIRST_STATE[block_id];
        let kind = qexed_block::generated::registry::kind_of(first_state);
        if let Some(item_id) = qexed_block::behavior::interactions::item_id_for_block_kind(kind) {
            match u16::try_from(item_id).ok().and_then(ItemKind::from_id) {
                Some(item) => {
                    if usize::from(item.to_id()) >= ITEM_COUNT {
                        diffs.push(format!("block `{kind:?}` item id {item_id} >= ITEM_COUNT"));
                    }
                }
                None => diffs.push(format!(
                    "block `{kind:?}` item id {item_id} missing from qexed_item"
                )),
            }
        }
    }

    diffs
}
