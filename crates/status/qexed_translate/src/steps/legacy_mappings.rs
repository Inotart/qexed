//! 764..=777 目标协议的稠密 ID 映射缓存（一次性冷构建，热路径仅 Vec 下标）。
//!
//! 权威源为 779（26.4.1）静态注册表：778 的 `blockstates`/`items`/`entities`/
//! `blockentities` 表与 779 逐项语义一致（仅 `minecraft:` 前缀与 blockstate 属性顺序差异），
//! 779 生物群系名单由 `qexed_configuration/data/779/registries.json` 固定嵌入。
//! 沿 `DIFF_ENTRIES` 逐跳下行把 778 标识符桥接到目标协议并反查数值 ID；
//! 缺失项走确定性 fallback（方块状态→air 0、物品→0、生物群系→plains、
//! block entity→-1 丢弃、实体→目标协议 armor_stand）。每连接覆盖层在帧投影时优先于本缓存。

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::mappings_generated::{self, IDENTIFIERS, REGISTRY_TABLES};

use super::protocol_legacy::registries_doc;

#[cfg(test)]
pub(crate) const SOURCE_BLOCKSTATES: usize = 37_840;
#[cfg(test)]
pub(crate) const SOURCE_ITEMS: usize = 1_686;
#[cfg(test)]
pub(crate) const SOURCE_BLOCKENTITIES: usize = 49;
pub(crate) const SOURCE_BIOMES: usize = 68;
#[cfg(test)]
pub(crate) const SOURCE_ENTITIES: usize = 163;

/// 779 `minecraft:worldgen/biome` 注册表顺序（ID = 下标，`minecraft:plains` = 42）。
const SOURCE_BIOME_NAMES: [&str; SOURCE_BIOMES] = [
    "minecraft:badlands", "minecraft:bamboo_jungle", "minecraft:basalt_deltas", "minecraft:beach",
    "minecraft:birch_forest", "minecraft:cherry_grove", "minecraft:cold_ocean", "minecraft:crimson_forest",
    "minecraft:dappled_forest", "minecraft:dark_forest", "minecraft:deep_cold_ocean", "minecraft:deep_dark",
    "minecraft:deep_frozen_ocean", "minecraft:deep_lukewarm_ocean", "minecraft:deep_ocean", "minecraft:desert",
    "minecraft:dripstone_caves", "minecraft:end_barrens", "minecraft:end_highlands", "minecraft:end_midlands",
    "minecraft:eroded_badlands", "minecraft:flower_forest", "minecraft:forest", "minecraft:frozen_ocean",
    "minecraft:frozen_peaks", "minecraft:frozen_river", "minecraft:grove", "minecraft:ice_caves",
    "minecraft:ice_spikes", "minecraft:jagged_peaks", "minecraft:jungle", "minecraft:lukewarm_ocean",
    "minecraft:lush_caves", "minecraft:mangrove_swamp", "minecraft:meadow", "minecraft:mushroom_fields",
    "minecraft:nether_wastes", "minecraft:ocean", "minecraft:old_growth_birch_forest", "minecraft:old_growth_pine_taiga",
    "minecraft:old_growth_spruce_taiga", "minecraft:pale_garden", "minecraft:plains", "minecraft:river",
    "minecraft:savanna", "minecraft:savanna_plateau", "minecraft:small_end_islands", "minecraft:snowy_beach",
    "minecraft:snowy_plains", "minecraft:snowy_slopes", "minecraft:snowy_taiga", "minecraft:soul_sand_valley",
    "minecraft:sparse_jungle", "minecraft:stony_peaks", "minecraft:stony_shore", "minecraft:sulfur_caves",
    "minecraft:sunflower_plains", "minecraft:swamp", "minecraft:taiga", "minecraft:the_end",
    "minecraft:the_void", "minecraft:warm_ocean", "minecraft:warped_forest", "minecraft:windswept_forest",
    "minecraft:windswept_gravelly_hills", "minecraft:windswept_hills", "minecraft:windswept_savanna", "minecraft:wooded_badlands",
];

pub(crate) struct LegacyMappings {
    pub protocol: i32,
    pub blockstates: Vec<i32>,
    pub items: Vec<i32>,
    pub biomes: Vec<i32>,
    pub blockentities: Vec<i32>,
    pub entities: Vec<i32>,
    pub entity_fallback: i32,
    pub is_fluid: Vec<bool>,
    pub plains_biome_id: i32,
    pub dimension_type_names: Vec<String>,
    /// 764..=769 PalettedContainer 的原始 long 数组带 VarInt 长度前缀。
    pub long_array_prefix: bool,
    /// 764..=769 heightmaps 为匿名 NBT CompoundTag，770+ 为 map codec。
    pub nbt_heightmaps: bool,
    /// 775+ LevelChunkSection 含 fluidCount i16 BE。
    pub fluid_count: bool,
    /// 775+ blocks GlobalPalette 16 位；764..=776 为 15 位。
    #[cfg(test)]
    pub block_global_bits: u8,
    /// 764..=768 biomes GlobalPalette 6 位；769..=777 为 7 位。
    #[cfg(test)]
    pub biome_global_bits: u8,
    /// 764/765 使用旧 `writeItem`（bool + VarInt id + u8 count + NBT）与 u8 containerId。
    pub old_item_stack: bool,
}

static CACHE: [OnceLock<LegacyMappings>; 14] = [const { OnceLock::new() }; 14];

pub(crate) fn mappings_for(protocol: i32) -> &'static LegacyMappings {
    let idx = (protocol - 764) as usize;
    CACHE[idx].get_or_init(|| LegacyMappings::build(protocol))
}

fn canonical_key<'a>(raw: &'a str, registry: &str) -> Cow<'a, str> {
    let raw = raw.strip_prefix("minecraft:").unwrap_or(raw);
    if registry != "blockstates" {
        return Cow::Borrowed(raw);
    }
    let Some((base, rest)) = raw.split_once('[') else {
        return Cow::Borrowed(raw);
    };
    let mut props: Vec<&str> = rest.trim_end_matches(']').split(',').collect();
    props.sort_unstable();
    Cow::Owned(format!("{base}[{}]", props.join(",")))
}

fn is_fluid_key(key: &str) -> bool {
    let (base, props) = key.split_once('[').unwrap_or((key, ""));
    matches!(
        base,
        "water" | "lava" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass"
    ) || props.contains("waterlogged=true")
}

/// 构造目标协议 `(标识符 → 数值 ID)` 稠密索引；同时返回每个 ID 的规范化标识符。
fn identifier_index(protocol: i32, registry: &str) -> (HashMap<String, i32>, Vec<String>) {
    let resolved = mappings_generated::resolve_protocol(protocol).unwrap_or(778);
    let Ok(pos) = REGISTRY_TABLES
        .binary_search_by(|t| (t.protocol, t.registry).cmp(&(resolved, registry)))
    else {
        return (HashMap::new(), Vec::new());
    };
    let ids = REGISTRY_TABLES[pos].ids;
    let mut by_name = HashMap::with_capacity(ids.len());
    let mut names = Vec::with_capacity(ids.len());
    for (id, &pool) in ids.iter().enumerate() {
        if pool == u32::MAX {
            names.push(String::new());
            continue;
        }
        let key = canonical_key(IDENTIFIERS[pool as usize], registry).into_owned();
        by_name.entry(key.clone()).or_insert(id as i32);
        names.push(key);
    }
    (by_name, names)
}

fn diff_one(from: i32, to: i32, registry: &str, ident: &str) -> Option<String> {
    if let Some(value) = mappings_generated::diff_entry(from, to, registry, ident) {
        return Some(value.to_string());
    }
    let (base, props) = ident.split_once('[')?;
    let value = mappings_generated::diff_entry(from, to, registry, base)?;
    // 前缀条目 `"frosted_ice["` 与普通方块名替换均沿用原属性列表；
    // 若目标表无对应属性组合，`resolve_bridged` 会退回基础方块名。
    Some(format!("{value}{props}"))
}

/// 单条标识符沿 778 → `target` 相邻 diff 链下行。
fn bridge_identifier(registry: &str, target: i32, ident: &str) -> String {
    let mut current = ident.to_string();
    let mut cursor = 778;
    while cursor > target {
        if let Some(next) = diff_one(cursor, cursor - 1, registry, &current) {
            current = next;
        }
        cursor -= 1;
    }
    current
}

/// 把源标识符映射到目标表 ID；先查目标规范化全名，再退回去掉属性后的基础方块名。
fn resolve_bridged(
    registry: &str,
    target: i32,
    target_index: &HashMap<String, i32>,
    ident: &str,
) -> Option<i32> {
    let bridged = bridge_identifier(registry, target, ident);
    let key = canonical_key(&bridged, registry);
    if let Some(&id) = target_index.get(key.as_ref()) {
        return Some(id);
    }
    if let Some((base, _)) = bridged.split_once('[') {
        let base_key = canonical_key(base, registry);
        if let Some(&id) = target_index.get(base_key.as_ref()) {
            return Some(id);
        }
    }
    None
}

#[cfg(test)]
fn source_index(registry: &str) -> &'static HashMap<String, i32> {
    match registry {
        "blockstates" => {
            static BS: OnceLock<HashMap<String, i32>> = OnceLock::new();
            BS.get_or_init(|| identifier_index(778, "blockstates").0)
        }
        "items" => {
            static IT: OnceLock<HashMap<String, i32>> = OnceLock::new();
            IT.get_or_init(|| identifier_index(778, "items").0)
        }
        "blockentities" => {
            static BE: OnceLock<HashMap<String, i32>> = OnceLock::new();
            BE.get_or_init(|| identifier_index(778, "blockentities").0)
        }
        "entities" => {
            static EN: OnceLock<HashMap<String, i32>> = OnceLock::new();
            EN.get_or_init(|| identifier_index(778, "entities").0)
        }
        _ => {
            static EMPTY: OnceLock<HashMap<String, i32>> = OnceLock::new();
            EMPTY.get_or_init(HashMap::new)
        }
    }
}

fn source_names(registry: &str) -> &'static [String] {
    match registry {
        "blockstates" => {
            static BS: OnceLock<Vec<String>> = OnceLock::new();
            BS.get_or_init(|| identifier_index(778, "blockstates").1)
        }
        "items" => {
            static IT: OnceLock<Vec<String>> = OnceLock::new();
            IT.get_or_init(|| identifier_index(778, "items").1)
        }
        "blockentities" => {
            static BE: OnceLock<Vec<String>> = OnceLock::new();
            BE.get_or_init(|| identifier_index(778, "blockentities").1)
        }
        "entities" => {
            static EN: OnceLock<Vec<String>> = OnceLock::new();
            EN.get_or_init(|| identifier_index(778, "entities").1)
        }
        _ => &[],
    }
}

fn build_simple_vec(
    registry: &str,
    target: i32,
    target_index: &HashMap<String, i32>,
    fallback: i32,
) -> Vec<i32> {
    let names = source_names(registry);
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        if name.is_empty() {
            out.push(fallback);
        } else {
            out.push(
                resolve_bridged(registry, target, target_index, name).unwrap_or(fallback),
            );
        }
    }
    out
}

fn registry_entry_names(doc: &serde_json::Value, key: &str) -> Vec<String> {
    doc["registries"]
        .get(key)
        .and_then(serde_json::Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|item| {
                    let name = item.as_array()?.first()?.as_str()?;
                    Some(name.strip_prefix("minecraft:").unwrap_or(name).to_string())
                })
                .collect()
        })
        .unwrap_or_default()
}

impl LegacyMappings {
    fn build(protocol: i32) -> Self {
        let (bs_index, _bs_names) = identifier_index(protocol, "blockstates");
        let (item_index, _) = identifier_index(protocol, "items");
        let (be_index, _) = identifier_index(protocol, "blockentities");
        let (entity_index, _) = identifier_index(protocol, "entities");
        let entity_fallback = entity_index.get("armor_stand").copied().unwrap_or(0);
        let blockstates = build_simple_vec("blockstates", protocol, &bs_index, 0);
        let items = build_simple_vec("items", protocol, &item_index, 0);
        let blockentities = build_simple_vec("blockentities", protocol, &be_index, -1);
        let entities = build_simple_vec("entities", protocol, &entity_index, entity_fallback);
        // 流体判定基于权威源 779（=778 语义）方块状态表，不能按目标协议的 ID 下标索引。
        let is_fluid = source_names("blockstates")
            .iter()
            .map(|name| is_fluid_key(name))
            .collect();

        let target_biomes = registry_entry_names(registries_doc(protocol), "minecraft:worldgen/biome");
        let mut biome_index: HashMap<String, i32> = HashMap::with_capacity(target_biomes.len());
        for (id, name) in target_biomes.iter().enumerate() {
            biome_index.entry(name.clone()).or_insert(id as i32);
        }
        let plains_biome_id = biome_index.get("plains").copied().unwrap_or(0);
        let biomes = SOURCE_BIOME_NAMES
            .iter()
            .map(|name| {
                let key = name.strip_prefix("minecraft:").unwrap_or(name);
                biome_index.get(key).copied().unwrap_or(plains_biome_id)
            })
            .collect();

        let dimension_type_names =
            registry_entry_names(registries_doc(protocol), "minecraft:dimension_type");

        Self {
            protocol,
            blockstates,
            items,
            biomes,
            blockentities,
            entities,
            entity_fallback,
            is_fluid,
            plains_biome_id,
            dimension_type_names,
            long_array_prefix: protocol <= 769,
            nbt_heightmaps: protocol <= 769,
            fluid_count: protocol >= 775,
            #[cfg(test)]
            block_global_bits: if protocol <= 776 { 15 } else { 16 },
            #[cfg(test)]
            biome_global_bits: if protocol <= 768 { 6 } else { 7 },
            old_item_stack: protocol <= 765,
        }
    }

    #[inline]
    pub(crate) fn blockstate(&self, id: i32) -> i32 {
        self.blockstates.get(id as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub(crate) fn item(&self, id: i32) -> i32 {
        self.items.get(id as usize).copied().unwrap_or(0)
    }

    #[inline]
    pub(crate) fn biome(&self, id: i32) -> i32 {
        self.biomes.get(id as usize).copied().unwrap_or(self.plains_biome_id)
    }

    #[inline]
    pub(crate) fn blockentity(&self, id: i32) -> i32 {
        self.blockentities.get(id as usize).copied().unwrap_or(-1)
    }

    #[inline]
    pub(crate) fn entity(&self, id: i32) -> i32 {
        self.entities
            .get(id as usize)
            .copied()
            .unwrap_or(self.entity_fallback)
    }

    #[inline]
    pub(crate) fn fluid(&self, id: i32) -> bool {
        self.is_fluid.get(id as usize).copied().unwrap_or(false)
    }
}

/// 校验静态源表规模与映射链自洽（单测入口）。
#[cfg(test)]
pub(crate) fn assert_source_table_sizes() {
    assert_eq!(source_names("blockstates").len(), SOURCE_BLOCKSTATES);
    assert_eq!(source_names("items").len(), SOURCE_ITEMS);
    assert_eq!(source_names("blockentities").len(), SOURCE_BLOCKENTITIES);
    assert_eq!(source_names("entities").len(), SOURCE_ENTITIES);
    assert!(source_index("blockstates").contains_key("air"));
    assert!(source_index("blockstates").contains_key("stone"));
}
