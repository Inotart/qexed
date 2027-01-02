//! 26.4.1 `CriterionTrigger` 分类与核心触发器求值。
//!
//! 基于官方 jar 中 `data/minecraft/advancement/*.json` 真实出现的 54 种 `trigger` 与
//! `net.minecraft.advancements.critereon.*Trigger` 字节码整理：
//! - 10 种核心触发器按 JSON 条件实际匹配；
//! - 其余 44 种明确标注 [`TriggerSupport::DataOnly`]，由宿主经
//!   `AdvancementEngine::grant_criterion` / `AdvancementEngine::trigger` 开放输入。

use std::collections::BTreeMap;

use serde_json::Value;

/// 26.4.1 原版 JSON 中真实出现的全部 54 种触发器。
pub const VANILLA_TRIGGERS: &[&str] = &[
    "minecraft:allay_drop_item_on_block",
    "minecraft:avoid_vibration",
    "minecraft:bee_nest_destroyed",
    "minecraft:bred_animals",
    "minecraft:brewed_potion",
    "minecraft:changed_dimension",
    "minecraft:channeled_lightning",
    "minecraft:construct_beacon",
    "minecraft:consume_item",
    "minecraft:crafter_recipe_crafted",
    "minecraft:cured_zombie_villager",
    "minecraft:effects_changed",
    "minecraft:enchanted_item",
    "minecraft:enter_block",
    "minecraft:entity_hurt_player",
    "minecraft:entity_killed_player",
    "minecraft:fall_after_explosion",
    "minecraft:fall_from_height",
    "minecraft:filled_bucket",
    "minecraft:fishing_rod_hooked",
    "minecraft:hero_of_the_village",
    "minecraft:impossible",
    "minecraft:inventory_changed",
    "minecraft:item_durability_changed",
    "minecraft:item_used_on_block",
    "minecraft:kill_mob_near_sculk_catalyst",
    "minecraft:killed_by_arrow",
    "minecraft:levitation",
    "minecraft:lightning_strike",
    "minecraft:location",
    "minecraft:nether_travel",
    "minecraft:placed_block",
    "minecraft:player_generates_container_loot",
    "minecraft:player_hurt_entity",
    "minecraft:player_interacted_with_entity",
    "minecraft:player_killed_entity",
    "minecraft:player_sheared_equipment",
    "minecraft:recipe_crafted",
    "minecraft:recipe_unlocked",
    "minecraft:ride_entity_in_lava",
    "minecraft:shot_crossbow",
    "minecraft:slept_in_bed",
    "minecraft:slide_down_block",
    "minecraft:spear_mobs",
    "minecraft:started_riding",
    "minecraft:summoned_entity",
    "minecraft:tame_animal",
    "minecraft:target_hit",
    "minecraft:thrown_item_picked_up_by_entity",
    "minecraft:thrown_item_picked_up_by_player",
    "minecraft:tick",
    "minecraft:used_totem",
    "minecraft:using_item",
    "minecraft:villager_trade",
];

/// 有明确 JSON/字节码依据并实现条件求值的 10 种核心触发器。
pub const SUPPORTED_TRIGGERS: &[&str] = &[
    "minecraft:inventory_changed",
    "minecraft:recipe_unlocked",
    "minecraft:placed_block",
    "minecraft:tick",
    "minecraft:player_killed_entity",
    "minecraft:consume_item",
    "minecraft:enchanted_item",
    "minecraft:location",
    "minecraft:enter_block",
    "minecraft:fishing_rod_hooked",
];

/// 旧名/常见别名 → 26.4.1 真实触发器名；26.4.1 中不存在 `broke_block`。
pub const LEGACY_ALIASES: &[(&str, &str)] = &[
    ("inventory_change", "minecraft:inventory_changed"),
    ("inventory_changed", "minecraft:inventory_changed"),
    ("enchant_item", "minecraft:enchanted_item"),
    ("enchanted_item", "minecraft:enchanted_item"),
    ("fish_caught", "minecraft:fishing_rod_hooked"),
    ("fishing_rod_hooked", "minecraft:fishing_rod_hooked"),
    ("placed_block", "minecraft:placed_block"),
    ("tick", "minecraft:tick"),
    ("player_killed_entity", "minecraft:player_killed_entity"),
    ("recipe_unlocked", "minecraft:recipe_unlocked"),
    ("consume_item", "minecraft:consume_item"),
    ("location", "minecraft:location"),
    ("enter_block", "minecraft:enter_block"),
    ("broke_block", "broke_block"),
];

/// 触发器支持级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerSupport {
    /// 按 26.4.1 JSON 条件实际求值。
    Evaluated,
    /// 仅保留元数据，由宿主事件经 `grant_criterion` / `trigger` 直接输入。
    DataOnly,
}

/// 规范化触发器名称（解析别名）。
#[must_use]
pub fn normalize_trigger(name: &str) -> String {
    LEGACY_ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or_else(|| name.to_string(), |(_, canonical)| (*canonical).to_string())
}

/// 触发器支持级别。
#[must_use]
pub fn trigger_support(trigger: &str) -> TriggerSupport {
    let canonical = normalize_trigger(trigger);
    if SUPPORTED_TRIGGERS.contains(&canonical.as_str()) || canonical == "broke_block" {
        TriggerSupport::Evaluated
    } else {
        TriggerSupport::DataOnly
    }
}

/// 标签查询接口（由宿主注入，默认空实现）。
pub trait TagLookup: Send + Sync {
    /// `item` 是否属于 `tag`（`#minecraft:...`）。
    fn item_in_tag(&self, _item: &str, _tag: &str) -> bool {
        false
    }
    /// `block` 是否属于 `tag`。
    fn block_in_tag(&self, _block: &str, _tag: &str) -> bool {
        false
    }
    /// `entity` 是否属于 `tag`。
    fn entity_in_tag(&self, _entity: &str, _tag: &str) -> bool {
        false
    }
}

/// 默认空标签表。
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyTagLookup;

impl TagLookup for EmptyTagLookup {}

/// 宿主事件输入，覆盖核心触发器与 `DataOnly` 自定义触发。
#[derive(Debug, Clone, PartialEq)]
pub enum GameEvent {
    /// `minecraft:tick`
    Tick,
    /// `minecraft:inventory_changed`；`items` 为当前物品 ID 列表（可重复），`counts` 为数量。
    InventoryChanged { items: Vec<String>, counts: BTreeMap<String, i32> },
    /// `minecraft:placed_block`
    PlacedBlock { block: String, item: Option<String>, dimension: String, biome: String },
    /// 26.4.1 无 `broke_block` 原版触发器；宿主可以通过此事件驱动自定义/DataOnly 条件。
    BrokeBlock { block: String, item: Option<String> },
    /// `minecraft:player_killed_entity`
    PlayerKilledEntity { entity: String, killing_blow: Option<String> },
    /// `minecraft:recipe_unlocked`
    RecipeUnlocked { recipe: String },
    /// `minecraft:fishing_rod_hooked`
    FishingRodHooked { item: String },
    /// `minecraft:consume_item`
    ConsumeItem { item: String },
    /// `minecraft:enchanted_item`
    EnchantedItem { item: String },
    /// `minecraft:location`
    Location { biome: String, dimension: String, x: f64, y: f64, z: f64 },
    /// `minecraft:enter_block`
    EnterBlock { block: String },
    /// `DataOnly` 触发器 / 插件自定义触发器的原始载荷。
    Custom { trigger: String, payload: Value },
}

fn string_or_array(value: &Value) -> Vec<&str> {
    match value {
        Value::String(s) => vec![s.as_str()],
        Value::Array(arr) => arr.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn matches_id(actual: &str, expected: &str, tags: &dyn TagLookup, kind: &str) -> bool {
    if let Some(tag) = expected.strip_prefix('#') {
        match kind {
            "item" => tags.item_in_tag(actual, tag),
            "block" => tags.block_in_tag(actual, tag),
            "entity" => tags.entity_in_tag(actual, tag),
            _ => false,
        }
    } else {
        actual == expected
    }
}

fn matches_any_id(actual: &str, expected: &Value, tags: &dyn TagLookup, kind: &str) -> bool {
    string_or_array(expected)
        .iter()
        .any(|candidate| matches_id(actual, candidate, tags, kind))
}

fn matches_count(value: Option<&Value>, count: i32) -> bool {
    let Some(v) = value else { return true };
    let Some(obj) = v.as_object() else { return false };
    if let Some(min) = obj.get("min").and_then(Value::as_i64)
        && i64::from(count) < min
    {
        return false;
    }
    if let Some(max) = obj.get("max").and_then(Value::as_i64)
        && i64::from(count) > max
    {
        return false;
    }
    true
}

/// 匹配 `ItemPredicate`（`items` / `count`；未知 `predicates` 保守拒绝）。
fn matches_item_predicate(pred: &Value, item: &str, count: i32, tags: &dyn TagLookup) -> bool {
    let Some(obj) = pred.as_object() else { return false };
    if obj.contains_key("predicates") || obj.contains_key("components") {
        return false;
    }
    if let Some(expected) = obj.get("items")
        && !matches_any_id(item, expected, tags, "item")
    {
        return false;
    }
    matches_count(obj.get("count"), count)
}

/// 从 `EntityPropertiesPredicate` 中提取 `minecraft:entity_type` 判据（简单形式）。
fn matches_entity_type(pred: &Value, entity: &str, tags: &dyn TagLookup) -> bool {
    let Some(obj) = pred.as_object() else { return false };
    match obj.get("type").and_then(Value::as_str) {
        Some("minecraft:entity_properties") => {}
        _ => return false,
    }
    let inner = obj.get("predicate").and_then(Value::as_object);
    let Some(entity_type) = inner.and_then(|p| p.get("minecraft:entity_type")) else {
        return true;
    };
    matches_any_id(entity, entity_type, tags, "entity")
}

fn matches_location_predicate(pred: &Value, biome: &str, dimension: &str, tags: &dyn TagLookup) -> bool {
    let Some(obj) = pred.as_object() else { return false };
    if let Some(biomes) = obj.get("minecraft:location").and_then(|v| v.get("biomes"))
        && !matches_any_id(biome, biomes, tags, "biome")
    {
        return false;
    }
    if let Some(dims) = obj.get("minecraft:location").and_then(|v| v.get("dimension"))
        && !matches_any_id(dimension, dims, tags, "dimension")
    {
        return false;
    }
    true
}

/// 判断一条 `Criterion` 的条件是否被宿主事件满足。
///
/// `trigger` 为 26.4.1 真实触发器名（或 `LEGACY_ALIASES` 别名）；`conditions` 为原始 JSON。
#[must_use]
pub fn matches_criterion(
    trigger: &str,
    conditions: Option<&Value>,
    event: &GameEvent,
    tags: &dyn TagLookup,
) -> bool {
    let canonical = normalize_trigger(trigger);
    let cond = conditions.filter(|v| !v.is_null());
    match (canonical.as_str(), event) {
        ("minecraft:tick", GameEvent::Tick) => cond.is_none(),
        ("minecraft:enchanted_item", GameEvent::EnchantedItem { .. }) => cond.is_none(),
        ("minecraft:recipe_unlocked", GameEvent::RecipeUnlocked { recipe }) => {
            let Some(obj) = cond.and_then(Value::as_object) else { return false };
            obj.get("recipes").is_some_and(|r| matches_any_id(recipe, r, tags, "item"))
        }
        ("minecraft:inventory_changed", GameEvent::InventoryChanged { items, counts }) => {
            let Some(obj) = cond.and_then(Value::as_object) else { return false };
            let Some(preds) = obj.get("items").and_then(Value::as_array) else { return false };
            preds.iter().all(|pred| {
                items.iter().any(|item| {
                    matches_item_predicate(pred, item, counts.get(item).copied().unwrap_or(1), tags)
                })
            })
        }
        ("minecraft:placed_block", GameEvent::PlacedBlock { block, item, dimension, biome }) => {
            let Some(obj) = cond.and_then(Value::as_object) else { return false };
            if let Some(blocks) = obj.get("block")
                && !matches_any_id(block, blocks, tags, "block")
            {
                return false;
            }
            if let Some(expected) = obj.get("item") {
                let Some(actual) = item.as_deref() else { return false };
                if !matches_item_predicate(expected, actual, 1, tags) {
                    return false;
                }
            }
            if let Some(loc) = obj.get("location")
                && !matches_location_predicate(loc, biome, dimension, tags)
            {
                return false;
            }
            true
        }
        ("minecraft:player_killed_entity", GameEvent::PlayerKilledEntity { entity, .. }) => {
            cond.is_none()
                || cond.is_some_and(|obj| {
                    obj.get("entity")
                        .is_some_and(|pred| matches_entity_type(pred, entity, tags))
                })
        }
        ("minecraft:consume_item", GameEvent::ConsumeItem { item }) => {
            let Some(obj) = cond.and_then(Value::as_object) else { return false };
            obj.get("item")
                .is_some_and(|pred| matches_item_predicate(pred, item, 1, tags))
        }
        ("minecraft:fishing_rod_hooked", GameEvent::FishingRodHooked { item }) => {
            let Some(obj) = cond.and_then(Value::as_object) else { return false };
            obj.get("item")
                .is_some_and(|pred| matches_item_predicate(pred, item, 1, tags))
        }
        ("minecraft:enter_block", GameEvent::EnterBlock { block }) => {
            let Some(obj) = cond.and_then(Value::as_object) else { return false };
            obj.get("blocks")
                .is_some_and(|blocks| matches_any_id(block, blocks, tags, "block"))
        }
        ("minecraft:location", GameEvent::Location { biome, dimension, .. }) => {
            let Some(obj) = cond.and_then(Value::as_object) else { return false };
            obj.get("player")
                .is_some_and(|pred| matches_location_predicate(pred, biome, dimension, tags))
        }
        ("broke_block", GameEvent::BrokeBlock { block, item }) => {
            let Some(obj) = cond.and_then(Value::as_object) else { return cond.is_none() };
            if let Some(blocks) = obj.get("blocks")
                && !matches_any_id(block, blocks, tags, "block")
            {
                return false;
            }
            if let Some(expected) = obj.get("item") {
                let Some(actual) = item.as_deref() else { return false };
                if !matches_item_predicate(expected, actual, 1, tags) {
                    return false;
                }
            }
            true
        }
        ("minecraft:custom", GameEvent::Custom { trigger: custom, .. }) => Some(canonical.as_str()) == Some(custom.as_str()),
        _ => false,
    }
}
