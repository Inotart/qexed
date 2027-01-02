//! 26.4.1 原版配置特征：`minecraft:template`（`sulfur_spring` /
//! `desert_well` 等内联使用）。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码：
//! - `net.minecraft.world.level.levelgen.feature.TemplateFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.TemplateFeature$TemplateEntry`
//! - `net.minecraft.util.random.WeightedList`（`Flat` / `Compact` selector）
//! - `net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplate`
//!   （`placeInWorld`、`processBlockInfos`、`getRandomPalette`）
//! - `net.minecraft.world.level.block.Rotation`（`rotate` / `getSerializedName`）
//! - `net.minecraft.world.level.levelgen.structure.templatesystem.RuleProcessor`
//!   / `ProcessorRule`
//!
//! 位置与旋转：`TemplateFeature.getRotatedOffset` 按模板尺寸的一半将模板
//! 居中到特征原点；`StructurePlaceSettings` 的旋转枢轴为 (0, 0, 0)，
//! 方块按 (y, x, z) 顺序写入，并应用 `BlockState.rotate(rotation)`。
//!
//! 限制说明：`LevelView` 无方块实体 / 结构模板实体 / 刻调度接口，因此
//! NBT 中的 `entities` 与 `block_entity_modifier`（如 `append_loot`）不执行；
//! 26.4.1 内置 `template` 特征的模板 `entities` 均为空，且 `desert_well`
//! 的规则只修改方块实体战利品，不影响方块状态。

use std::collections::HashMap;

use qexed_nbt::Tag;
use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::features::vegetation_features::{
    Rotation, StructureBlockInfo, StructureTemplate,
};
use crate::decoration::level_view::LevelView;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

#[derive(Debug, Clone)]
pub struct TemplateEntry {
    pub id: String,
    pub rotations: Vec<Rotation>,
    pub weight: i32,
}

#[derive(Debug, Clone)]
pub enum TemplateRuleTest {
    BlockMatch(String),
    MatchingBlockTag(String),
    AlwaysTrue,
}

impl TemplateRuleTest {
    fn matches(&self, data: &VanillaData, state: u32) -> bool {
        match self {
            TemplateRuleTest::BlockMatch(name) => data.blocks.name(state) == name,
            TemplateRuleTest::MatchingBlockTag(tag) => {
                data.block_tags.contains(tag, data.blocks.name(state))
            }
            TemplateRuleTest::AlwaysTrue => true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TemplateRule {
    pub input: TemplateRuleTest,
    pub location: TemplateRuleTest,
    pub output: Option<u32>,
    pub output_properties: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub enum TemplateProcessor {
    Rule { rules: Vec<TemplateRule> },
}

#[derive(Debug, Clone)]
pub struct TemplateConfig {
    pub entries: Vec<TemplateEntry>,
    /// `WeightedList.totalWeight`（所有条目权重之和）。
    pub total_weight: i32,
    pub processors: Vec<TemplateProcessor>,
    /// 与 `entries` 一一对应的已解析结构模板。
    pub templates: Vec<StructureTemplate>,
}

// ---------------------------------------------------------------------------
// JSON / NBT 解析
// ---------------------------------------------------------------------------

fn require<'a>(v: &'a Value, key: &str, ctx: &str) -> WorldResult<&'a Value> {
    v.get(key)
        .filter(|x| !x.is_null())
        .ok_or_else(|| WorldError::Data(format!("{ctx} missing {key}")))
}

fn parse_rotation(s: &str, ctx: &str) -> WorldResult<Rotation> {
    match s.strip_prefix("minecraft:").unwrap_or(s) {
        "none" => Ok(Rotation::None),
        "clockwise_90" => Ok(Rotation::Clockwise90),
        "180" | "clockwise_180" => Ok(Rotation::Clockwise180),
        "counterclockwise_90" => Ok(Rotation::CounterClockwise90),
        other => Err(WorldError::Data(format!("{ctx} unknown rotation {other}"))),
    }
}

fn parse_rule_test(v: &Value, ctx: &str) -> WorldResult<TemplateRuleTest> {
    let ty = v
        .get("predicate_type")
        .and_then(Value::as_str)
        .unwrap_or("always_true");
    match ty.strip_prefix("minecraft:").unwrap_or(ty) {
        "always_true" => Ok(TemplateRuleTest::AlwaysTrue),
        "block_match" | "block_state_match" => Ok(TemplateRuleTest::BlockMatch(
            require(v, "block", ctx)?
                .as_str()
                .ok_or_else(|| WorldError::Data(format!("{ctx} block_match invalid block")))?
                .to_string(),
        )),
        "tag_match" => Ok(TemplateRuleTest::MatchingBlockTag(
            require(v, "tag", ctx)?
                .as_str()
                .ok_or_else(|| WorldError::Data(format!("{ctx} tag_match invalid tag")))?
                .to_string(),
        )),
        _ => Ok(TemplateRuleTest::AlwaysTrue),
    }
}

fn parse_processors(
    data: &VanillaData,
    v: &Value,
    ctx: &str,
) -> WorldResult<Vec<TemplateProcessor>> {
    let list_value: &Value = if let Some(id) = v.as_str() {
        data.raw("processor_list", id)
            .ok_or_else(|| WorldError::Data(format!("{ctx} unknown processor list {id}")))?
    } else {
        v
    };
    let Some(entries) = list_value.get("processors").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for entry in entries {
        let ty = entry
            .get("processor_type")
            .and_then(Value::as_str)
            .unwrap_or("");
        if ty.strip_prefix("minecraft:").unwrap_or(ty) == "rule" {
            let mut rules = Vec::new();
            if let Some(raw_rules) = entry.get("rules").and_then(Value::as_array) {
                for r in raw_rules {
                    let input = match r.get("input_predicate") {
                        Some(p) => parse_rule_test(p, ctx)?,
                        None => TemplateRuleTest::AlwaysTrue,
                    };
                    let location = match r.get("location_predicate") {
                        Some(p) => parse_rule_test(p, ctx)?,
                        None => TemplateRuleTest::AlwaysTrue,
                    };
                    let output = match r.get("output_state") {
                        Some(p) => Some(crate::decoration::predicates::parse_state_json(data, p)?),
                        None => None,
                    };
                    let mut output_properties = Vec::new();
                    if let Some(props) = r.get("output_state_properties").and_then(Value::as_object)
                    {
                        for (k, p) in props {
                            let s = match p {
                                Value::String(s) => s.clone(),
                                Value::Bool(b) => b.to_string(),
                                Value::Number(n) => n.to_string(),
                                _ => continue,
                            };
                            output_properties.push((k.clone(), s));
                        }
                    }
                    rules.push(TemplateRule {
                        input,
                        location,
                        output,
                        output_properties,
                    });
                }
            }
            out.push(TemplateProcessor::Rule { rules });
        }
        // block_rot / protected_blocks / 其他处理器不改变方块状态（或仅操作
        // 方块实体），与 LevelView 能力范围一致，安全忽略。
    }
    Ok(out)
}

fn nbt_compound(tag: &Tag) -> Option<&HashMap<String, Tag>> {
    match tag {
        Tag::Compound(m) => Some(m),
        _ => None,
    }
}

fn nbt_list(tag: &Tag) -> Option<&[Tag]> {
    match tag {
        Tag::List(_, items) => Some(items),
        _ => None,
    }
}

fn nbt_int(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Int(v) => Some(*v),
        Tag::Short(v) => Some(*v as i32),
        Tag::Byte(v) => Some(*v as i32),
        _ => None,
    }
}

fn nbt_string(tag: &Tag) -> Option<&str> {
    match tag {
        Tag::String(s) => Some(s),
        _ => None,
    }
}

fn nbt_int_list(tag: &Tag) -> Option<Vec<i32>> {
    Some(nbt_list(tag)?.iter().filter_map(nbt_int).collect())
}

fn nbt_tag_to_prop_string(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(s) => Some(s.to_string()),
        Tag::Int(v) => Some(v.to_string()),
        Tag::Short(v) => Some(v.to_string()),
        Tag::Byte(v) => Some(if *v != 0 { "true" } else { "false" }.to_string()),
        Tag::Float(v) => Some(v.to_string()),
        Tag::Double(v) => Some(v.to_string()),
        _ => None,
    }
}

/// 从 `assets/vanilla/data/<ns>/structure/<path>.nbt` 读取结构模板。
fn load_template(data: &VanillaData, id: &str) -> WorldResult<StructureTemplate> {
    let (ns, path) = match id.split_once(':') {
        Some((ns, path)) => (ns, path),
        None => ("minecraft", id),
    };
    let file = data
        .root
        .join("data")
        .join(ns)
        .join("structure")
        .join(format!("{path}.nbt"));
    let (_name, tag) =
        qexed_nbt::from_file(&file).map_err(|e| WorldError::Data(format!("template {id}: {e}")))?;
    let root = nbt_compound(&tag)
        .ok_or_else(|| WorldError::Data(format!("template {id}: root is not compound")))?;
    let mut size = [0i32; 3];
    if let Some(size_tag) = root.get("size")
        && let Some(vals) = nbt_int_list(size_tag)
    {
        for (i, v) in vals.into_iter().take(3).enumerate() {
            size[i] = v;
        }
    }
    let blocks: Vec<&HashMap<String, Tag>> = root
        .get("blocks")
        .and_then(nbt_list)
        .map(|items| items.iter().filter_map(nbt_compound).collect())
        .unwrap_or_default();
    let mut palette_lists: Vec<Vec<&HashMap<String, Tag>>> = Vec::new();
    if let Some(palettes) = root.get("palettes").and_then(nbt_list) {
        for p in palettes {
            if let Some(list) = nbt_list(p) {
                palette_lists.push(list.iter().filter_map(nbt_compound).collect());
            }
        }
    } else if let Some(palette) = root.get("palette").and_then(nbt_list) {
        palette_lists.push(palette.iter().filter_map(nbt_compound).collect());
    }
    let air = data.blocks.default_state("minecraft:air").unwrap_or(0);
    let mut palettes = Vec::with_capacity(palette_lists.len());
    for palette in palette_lists {
        let mut states = Vec::with_capacity(palette.len());
        for entry in palette {
            let name = entry
                .get("Name")
                .or_else(|| entry.get("id"))
                .and_then(nbt_string)
                .ok_or_else(|| {
                    WorldError::Data(format!("template {id}: palette entry missing id"))
                })?;
            let mut props: Vec<(String, String)> = Vec::new();
            if let Some(properties) = entry
                .get("Properties")
                .or_else(|| entry.get("properties"))
                .and_then(nbt_compound)
            {
                for (k, v) in properties {
                    if let Some(s) = nbt_tag_to_prop_string(v) {
                        props.push((k.clone(), s));
                    }
                }
            }
            let prop_refs: Vec<(&str, &str)> = props
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            states.push(data.blocks.state(name, &prop_refs).unwrap_or(air));
        }
        let mut infos = Vec::with_capacity(blocks.len());
        for block in &blocks {
            let pos_vals = block.get("pos").and_then(nbt_int_list).unwrap_or_default();
            let pos = [
                *pos_vals.first().unwrap_or(&0),
                *pos_vals.get(1).unwrap_or(&0),
                *pos_vals.get(2).unwrap_or(&0),
            ];
            let state_index = block.get("state").and_then(nbt_int).unwrap_or(0);
            let state = states
                .get(state_index.max(0) as usize)
                .copied()
                .unwrap_or(air);
            infos.push(StructureBlockInfo { pos, state });
        }
        // StructureTemplate.buildInfoList: 按 (y, x, z) 排序。
        infos.sort_by_key(|b| (b.pos[1], b.pos[0], b.pos[2]));
        palettes.push(infos);
    }
    Ok(StructureTemplate { size, palettes })
}

/// `TemplateFeature.CODEC` / `WeightedList.codec(TemplateEntry.CODEC)`。
///
/// `templates` 为加权列表，每项形如
/// `{"data": {"id": "minecraft:spring/sulfur_spring_small_1", "rotations": [...]}, "weight": 1}`；
/// `rotations` 省略时默认四种旋转，`weight` 省略时默认 1。
pub fn parse_template(data: &VanillaData, config: &Value) -> WorldResult<TemplateConfig> {
    let ctx = "template";
    let entries_v = require(config, "templates", ctx)?
        .as_array()
        .ok_or_else(|| WorldError::Data(format!("{ctx} templates must be an array")))?;
    let mut entries = Vec::with_capacity(entries_v.len());
    let mut templates = Vec::with_capacity(entries_v.len());
    let mut total_weight = 0i32;
    for item in entries_v {
        let data_v = item.get("data").unwrap_or(item);
        let id = require(data_v, "id", ctx)?
            .as_str()
            .ok_or_else(|| WorldError::Data(format!("{ctx} template id must be a string")))?
            .to_string();
        let rotations = match data_v.get("rotations").and_then(Value::as_array) {
            Some(arr) => {
                let mut r = Vec::with_capacity(arr.len());
                for v in arr {
                    let s = v.as_str().ok_or_else(|| {
                        WorldError::Data(format!("{ctx} rotation must be a string"))
                    })?;
                    r.push(parse_rotation(s, ctx)?);
                }
                if r.is_empty() {
                    return Err(WorldError::Data(format!("{ctx} rotations cannot be empty")));
                }
                r
            }
            None => vec![
                Rotation::None,
                Rotation::Clockwise90,
                Rotation::Clockwise180,
                Rotation::CounterClockwise90,
            ],
        };
        let weight = match item.get("weight") {
            Some(w) => w
                .as_i64()
                .ok_or_else(|| WorldError::Data(format!("{ctx} weight must be an integer")))?
                as i32,
            None => 1,
        };
        if weight < 0 {
            return Err(WorldError::Data(format!("{ctx} negative weight {weight}")));
        }
        total_weight = total_weight.saturating_add(weight);
        entries.push(TemplateEntry {
            id: id.clone(),
            rotations,
            weight,
        });
        templates.push(load_template(data, &id)?);
    }
    let processors = match config.get("processors").filter(|v| !v.is_null()) {
        Some(v) => parse_processors(data, v, ctx)?,
        None => Vec::new(),
    };
    Ok(TemplateConfig {
        entries,
        total_weight,
        processors,
        templates,
    })
}

// ---------------------------------------------------------------------------
// 旋转与放置
// ---------------------------------------------------------------------------

fn rotate_offset(x: i32, y: i32, z: i32, rotation: Rotation) -> (i32, i32, i32) {
    match rotation {
        Rotation::None => (x, y, z),
        Rotation::Clockwise90 => (-z, y, x),
        Rotation::Clockwise180 => (-x, y, -z),
        Rotation::CounterClockwise90 => (z, y, -x),
    }
}

/// `TemplateFeature.getRotatedOffset`：
/// `rotation.rotate(axis.getNegative()).getUnitVec3i().multiply(size.get(axis) / 2)`。
fn rotated_centered_offset(size: [i32; 3], rotation: Rotation) -> (i32, i32, i32) {
    let ox = rotate_offset(-1, 0, 0, rotation);
    let oz = rotate_offset(0, 0, -1, rotation);
    (
        ox.0 * (size[0] / 2) + oz.0 * (size[2] / 2),
        ox.1 * (size[0] / 2) + oz.1 * (size[2] / 2),
        ox.2 * (size[0] / 2) + oz.2 * (size[2] / 2),
    )
}

fn rotate_facing(dir: &str, rotation: Rotation) -> &str {
    match (rotation, dir) {
        (Rotation::Clockwise90, "north") => "east",
        (Rotation::Clockwise90, "east") => "south",
        (Rotation::Clockwise90, "south") => "west",
        (Rotation::Clockwise90, "west") => "north",
        (Rotation::Clockwise180, "north") => "south",
        (Rotation::Clockwise180, "south") => "north",
        (Rotation::Clockwise180, "east") => "west",
        (Rotation::Clockwise180, "west") => "east",
        (Rotation::CounterClockwise90, "north") => "west",
        (Rotation::CounterClockwise90, "west") => "south",
        (Rotation::CounterClockwise90, "south") => "east",
        (Rotation::CounterClockwise90, "east") => "north",
        (_, other) => other,
    }
}

/// `BlockState.rotate(rotation)` 对结构模板常见方向属性的近似实现。
fn rotate_block_state(data: &VanillaData, state: u32, rotation: Rotation) -> u32 {
    if rotation == Rotation::None {
        return state;
    }
    let mut out = state;
    if let Some(axis) = data.blocks.prop_str(state, "axis")
        && matches!(
            rotation,
            Rotation::Clockwise90 | Rotation::CounterClockwise90
        )
    {
        let rotated = match axis {
            "x" => "z",
            "z" => "x",
            other => other,
        };
        if rotated != axis {
            out = data.blocks.with_property(out, "axis", rotated);
        }
    }
    if let Some(facing) = data.blocks.prop_str(state, "facing") {
        let rotated = rotate_facing(facing, rotation);
        if rotated != facing {
            out = data.blocks.with_property(out, "facing", rotated);
        }
    }
    if let Some(rot_s) = data.blocks.prop_str(state, "rotation")
        && let Ok(rot) = rot_s.parse::<i32>()
    {
        let add = match rotation {
            Rotation::Clockwise90 => 4,
            Rotation::Clockwise180 => 8,
            Rotation::CounterClockwise90 => 12,
            Rotation::None => 0,
        };
        let new_rot = (rot + add).rem_euclid(16);
        if new_rot != rot {
            out = data
                .blocks
                .with_property(out, "rotation", &new_rot.to_string());
        }
    }
    out
}

/// `WeightedList.getRandomOrThrow`（`Compact` selector 的累加权重语义）。
fn pick_entry(cfg: &TemplateConfig, random: &mut WorldgenRandom) -> Option<usize> {
    if cfg.total_weight <= 0 {
        return None;
    }
    let mut remaining = random.next_int_bound(cfg.total_weight);
    for (i, entry) in cfg.entries.iter().enumerate() {
        remaining -= entry.weight;
        if remaining < 0 {
            return Some(i);
        }
    }
    cfg.entries.len().checked_sub(1)
}

fn apply_processors(
    level: &dyn LevelView,
    world_pos: (i32, i32, i32),
    mut state: u32,
    processors: &[TemplateProcessor],
) -> u32 {
    let data = level.data();
    for processor in processors {
        let TemplateProcessor::Rule { rules } = processor;
        for rule in rules {
            if !rule.input.matches(data, state) {
                continue;
            }
            let loc_state = level.get_block(world_pos.0, world_pos.1, world_pos.2);
            if !rule.location.matches(data, loc_state) {
                continue;
            }
            if let Some(output) = rule.output {
                state = output;
            }
            for (k, v) in &rule.output_properties {
                state = data.blocks.with_property(state, k, v);
            }
            break;
        }
    }
    state
}

/// `TemplateFeature#place`（26.4.1 字节码）。
pub fn place_template(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &TemplateConfig,
) -> bool {
    let Some(idx) = pick_entry(cfg, random) else {
        return false;
    };
    let entry = &cfg.entries[idx];
    let template = &cfg.templates[idx];
    let rotation = entry.rotations[random.next_int_bound(entry.rotations.len() as i32) as usize];

    if template.palettes.is_empty()
        || template.size[0] < 1
        || template.size[1] < 1
        || template.size[2] < 1
    {
        return false;
    }
    // StructurePlaceSettings.getRandomPalette：消费一次 nextInt(palettes.size())。
    let palette =
        &template.palettes[random.next_int_bound(template.palettes.len() as i32) as usize];

    let centered = rotated_centered_offset(template.size, rotation);
    let anchor = (pos.0 + centered.0, pos.1 + centered.1, pos.2 + centered.2);
    let a = rotate_offset(0, 0, 0, rotation);
    let b = rotate_offset(
        template.size[0] - 1,
        template.size[1] - 1,
        template.size[2] - 1,
        rotation,
    );
    let min = (
        anchor.0 + a.0.min(b.0),
        anchor.1 + a.1.min(b.1),
        anchor.2 + a.2.min(b.2),
    );
    let max = (
        anchor.0 + a.0.max(b.0),
        anchor.1 + a.1.max(b.1),
        anchor.2 + a.2.max(b.2),
    );

    for inf in palette {
        let rel = rotate_offset(inf.pos[0], inf.pos[1], inf.pos[2], rotation);
        let world = (anchor.0 + rel.0, anchor.1 + rel.1, anchor.2 + rel.2);
        if world.0 < min.0
            || world.0 > max.0
            || world.1 < min.1
            || world.1 > max.1
            || world.2 < min.2
            || world.2 > max.2
        {
            continue;
        }
        let state = apply_processors(level, world, inf.state, &cfg.processors);
        let state = rotate_block_state(level.data(), state, rotation);
        level.set_block(world.0, world.1, world.2, state);
    }
    true
}
