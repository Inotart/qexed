//! 26.4.1 overworld 材质替换规则与 Java 字节码黄金向量对齐。
//!
//! 依据：`joined-26.4.1.jar` 的 `MaterialRule` / `MaterialCondition` / `MaterialRuleContext`
//! / `ChunkTerrainBuilder` / `MaterialSystem` / `SurfaceExtensions` 字节码，以及
//! `assets/vanilla/data/minecraft/worldgen/noise_settings/overworld.json` 的 `material_rule`。
//!
//! 黄金向量由 Java 26.4.1 探针直接调用原版 `MaterialRule.compile(ctx).tryApply(x, y, z)` 生成：
//! - 从原版 jar 加载完整 worldgen 注册表（`overworld` 材质规则与全部依赖）；
//! - `RandomState.createForTesting(noiseGetter, 12345L, settings)`；
//! - `MaterialRuleContext` 使用 `randomState.materialSystem()`、缓存 `DensitySamplerSet`、
//!   可控 `BiomeResolver`（`possibleBiomes = null`，避免 `BiomeCondition.canNeverMatch` 剪枝）；
//! - 对每组 `(biome, x, y, z, gx, gz, stoneDepthAbove, stoneDepthBelow, waterHeight)`
//!   调用 `updateXZ` / `updateY` 后取 `tryApply` 的方块名。

use std::collections::HashSet;

use qexed_world::data::VanillaData;
use qexed_world::density::{ParsedDensityFunctions, SamplerContext};
use qexed_world::material::MaterialRuntime;
use qexed_world::World;
use serde_json::Value;

const SEED: i64 = 12345;

fn full_id(id: &str) -> String {
    if id.contains(':') {
        id.to_string()
    } else {
        format!("minecraft:{id}")
    }
}

/// 递归遍历 `material_rule` 图，收集出现的规则 / 条件类型与引用的注册表条目。
fn walk_rule(
    data: &VanillaData,
    v: &Value,
    rules: &mut HashSet<String>,
    conditions: &mut HashSet<String>,
    rule_ids: &mut HashSet<String>,
    condition_ids: &mut HashSet<String>,
) {
    match v {
        Value::String(id) => {
            let id = full_id(id);
            rule_ids.insert(id.clone());
            let raw = data
                .raw("material_rule", &id)
                .unwrap_or_else(|| panic!("missing material_rule `{id}`"));
            walk_rule(data, raw, rules, conditions, rule_ids, condition_ids);
        }
        Value::Object(obj) => {
            let ty = obj
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .replace("minecraft:", "");
            rules.insert(ty.clone());
            match ty.as_str() {
                "sequence" => {
                    let arr = obj
                        .get("sequence")
                        .and_then(Value::as_array)
                        .expect("sequence.json missing sequence");
                    assert!(!arr.is_empty(), "SequenceRule requires at least 1 rule");
                    for item in arr {
                        walk_rule(data, item, rules, conditions, rule_ids, condition_ids);
                    }
                }
                "condition" => {
                    walk_condition(
                        data,
                        obj.get("if_true").expect("condition missing if_true"),
                        conditions,
                        condition_ids,
                    );
                    walk_rule(
                        data,
                        obj.get("then_run").expect("condition missing then_run"),
                        rules,
                        conditions,
                        rule_ids,
                        condition_ids,
                    );
                }
                "block" | "bandlands" | "ore_vein" => {}
                other => panic!("unexpected material rule type `{other}`"),
            }
        }
        other => panic!("bad material rule value: {other}"),
    }
}

fn walk_condition(
    data: &VanillaData,
    v: &Value,
    conditions: &mut HashSet<String>,
    condition_ids: &mut HashSet<String>,
) {
    match v {
        Value::String(id) => {
            let id = full_id(id);
            condition_ids.insert(id.clone());
            let raw = data
                .raw("material_condition", &id)
                .unwrap_or_else(|| panic!("missing material_condition `{id}`"));
            walk_condition(data, raw, conditions, condition_ids);
        }
        Value::Object(obj) => {
            let ty = obj
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .replace("minecraft:", "");
            conditions.insert(ty.clone());
            if ty == "not" {
                walk_condition(
                    data,
                    obj.get("invert").expect("not missing invert"),
                    conditions,
                    condition_ids,
                );
            }
        }
        other => panic!("bad material condition value: {other}"),
    }
}

/// `MaterialRules.bootstrapRules` / `bootstrapConditions` 注册的 26.4.1 类型。
const JAVA_RULE_TYPES: &[&str] = &["block", "bandlands", "sequence", "condition", "ore_vein"];
const JAVA_CONDITION_TYPES: &[&str] = &[
    "biome",
    "noise_threshold",
    "vertical_gradient",
    "y_above",
    "water",
    "temperature",
    "steep",
    "not",
    "hole",
    "above_preliminary_surface",
    "stone_depth",
];

#[test]
fn overworld_material_rule_covers_java_registry_types() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let settings = data
        .raw("noise_settings", "minecraft:overworld")
        .expect("overworld noise settings");
    assert_eq!(settings["material_rule"], "minecraft:overworld");
    assert_eq!(data.count("material_rule"), 44);
    assert_eq!(data.count("material_condition"), 8);

    let mut rules = HashSet::new();
    let mut conditions = HashSet::new();
    let mut rule_ids = HashSet::new();
    let mut condition_ids = HashSet::new();
    walk_rule(
        &data,
        &settings["material_rule"],
        &mut rules,
        &mut conditions,
        &mut rule_ids,
        &mut condition_ids,
    );

    for &ty in JAVA_RULE_TYPES {
        assert!(rules.contains(ty), "overworld rule graph lacks rule type `{ty}`");
    }
    // `temperature` 在 26.4.1 注册但未被原版数据包规则引用；其余 10 种条件必须全部覆盖。
    for &ty in JAVA_CONDITION_TYPES {
        if ty == "temperature" {
            continue;
        }
        assert!(
            conditions.contains(ty),
            "overworld rule graph lacks condition type `{ty}`"
        );
    }
    assert_eq!(rules.len(), JAVA_RULE_TYPES.len());
    assert_eq!(conditions.len(), JAVA_CONDITION_TYPES.len() - 1);

    // 遍历真实 overworld.json 引用的每一条规则，确保解析与编译全链路无 Unsupported。
    let parsed = ParsedDensityFunctions::load(&data).expect("parse density functions");
    for id in data.ids("material_rule") {
        qexed_world::material::load_rule(&data, &parsed, id)
            .unwrap_or_else(|e| panic!("load_rule({id}) failed: {e}"));
    }
    // `under_ceiling` 仅在下界规则使用；遍历所有维度根规则后，8 条具名条件全部覆盖。
    for root in [
        "minecraft:overworld",
        "minecraft:overworld_caves",
        "minecraft:overworld_floating_islands",
        "minecraft:nether",
        "minecraft:end",
        "minecraft:bedrock_floor",
        "minecraft:bedrock_roof",
    ] {
        walk_rule(
            &data,
            &Value::String(root.to_string()),
            &mut rules,
            &mut conditions,
            &mut rule_ids,
            &mut condition_ids,
        );
    }
    assert_eq!(condition_ids.len(), data.count("material_condition"));
    assert_eq!(rule_ids.len(), data.count("material_rule"));
}

/// 26.4.1 材质规则引用的全部方块状态（含 stone/deepslate/granite/tuff/calcite 等）
/// 必须在 `block_states.json` 中解析成功。
#[test]
fn material_rule_block_states_all_resolve() {
    fn visit(data: &VanillaData, v: &Value, count: &mut usize) {
        match v {
            Value::Object(obj) => {
                for key in ["result_state", "ore_block", "raw_ore_block", "filler_block"] {
                    if let Some(s) = obj.get(key).and_then(Value::as_str) {
                        let state = data
                            .blocks
                            .state_from_string(s)
                            .unwrap_or_else(|| panic!("missing material block state `{s}`"));
                        assert_eq!(data.blocks.name(state), s.split('[').next().unwrap());
                        *count += 1;
                    }
                }
                for val in obj.values() {
                    visit(data, val, count);
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    visit(data, item, count);
                }
            }
            _ => {}
        }
    }
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let mut count = 0;
    for id in data.ids("material_rule") {
        visit(&data, data.raw("material_rule", id).unwrap(), &mut count);
    }
    assert!(count >= 100, "only {count} material rule block states checked");
}

#[derive(Debug, Clone, Copy)]
struct Case {
    biome: &'static str,
    x: i32,
    y: i32,
    z: i32,
    gx: i32,
    gz: i32,
    stone_above: i32,
    stone_below: i32,
    water_height: i32,
    min_surface: i32,
    expected: &'static str,
}

macro_rules! case {
    ($biome:literal, $x:literal, $y:literal, $z:literal, $gx:literal, $gz:literal,
     $above:literal, $below:literal, $water:expr, $min_surf:literal, $expected:literal) => {
        Case {
            biome: $biome,
            x: $x,
            y: $y,
            z: $z,
            gx: $gx,
            gz: $gz,
            stone_above: $above,
            stone_below: $below,
            water_height: $water,
            min_surface: $min_surf,
            expected: $expected,
        }
    };
}

const NO_WATER: i32 = i32::MIN;

/// 原版 26.4.1 Java 探针黄金向量（seed=12345，overworld material_rule）。
/// 覆盖基岩 / 深板岩渐变 / 铜矿脉（花岗岩填充）/ 铁矿脉（凝灰岩填充）/
/// 冰洞与硫磺洞 3D 噪声带（方解石 / 磷灰石 / 硫磺）/ 地表生物群系与粘土带。
const GOLDEN: &[Case] = &[
    // bedrock_floor + vertical_gradient(minecraft:deepslate, 0..=8) + stone fallback
    case!("minecraft:plains", 100, -64, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:bedrock"),
    case!("minecraft:plains", 100, -60, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:deepslate"),
    case!("minecraft:plains", 100, -2, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:deepslate"),
    case!("minecraft:plains", 100, 0, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:deepslate"),
    case!("minecraft:plains", 100, 1, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:deepslate"),
    case!("minecraft:plains", 100, 2, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:deepslate"),
    case!("minecraft:plains", 100, 4, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:stone"),
    case!("minecraft:plains", 100, 6, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:stone"),
    case!("minecraft:plains", 100, 7, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:stone"),
    case!("minecraft:plains", 100, 8, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:stone"),
    case!("minecraft:plains", 100, 20, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:stone"),
    case!("minecraft:plains", 100, 40, 0, 0, 0, 1, 1, NO_WATER, 47, "minecraft:stone"),
    case!("minecraft:plains", 101, 3, -7, 0, 0, 1, 1, NO_WATER, 80, "minecraft:stone"),
    case!("minecraft:plains", -50, 5, 300, 0, 0, 1, 1, NO_WATER, 25, "minecraft:stone"),
    // ore_vein: copper/granite (y in [0, 50)) + iron/tuff (y in [-60, -8))
    case!("minecraft:plains", 72, 20, 13, 0, 0, 1, 1, NO_WATER, 27, "minecraft:stone"),
    case!("minecraft:plains", 72, 22, 13, 0, 0, 1, 1, NO_WATER, 27, "minecraft:stone"),
    case!("minecraft:plains", 72, 4, 13, 0, 0, 1, 1, NO_WATER, 27, "minecraft:deepslate"),
    case!("minecraft:plains", 72, -20, 13, 0, 0, 1, 1, NO_WATER, 27, "minecraft:deepslate"),
    case!("minecraft:plains", 72, -64, 13, 0, 0, 1, 1, NO_WATER, 27, "minecraft:bedrock"),
    case!("minecraft:plains", 72, -64, 16, 0, 0, 1, 1, NO_WATER, 27, "minecraft:bedrock"),
    case!("minecraft:plains", 72, -20, 28, 0, 0, 1, 1, NO_WATER, 27, "minecraft:tuff"),
    case!("minecraft:plains", 72, -20, 31, 0, 0, 1, 1, NO_WATER, 27, "minecraft:deepslate_iron_ore"),
    case!("minecraft:plains", 72, -20, 40, 0, 0, 1, 1, NO_WATER, 28, "minecraft:tuff"),
    case!("minecraft:plains", 72, 4, 328, 0, 0, 1, 1, NO_WATER, 27, "minecraft:copper_ore"),
    case!("minecraft:plains", 75, -20, 43, 0, 0, 1, 1, NO_WATER, 27, "minecraft:deepslate_iron_ore"),
    case!("minecraft:plains", 78, 4, 334, 0, 0, 1, 1, NO_WATER, 27, "minecraft:granite"),
    case!("minecraft:plains", 201, -10, 172, 0, 0, 1, 1, NO_WATER, 26, "minecraft:raw_iron_block"),
    case!("minecraft:plains", 246, 26, 496, 0, 0, 1, 1, NO_WATER, 27, "minecraft:granite"),
    case!("minecraft:plains", 255, 20, 520, 0, 0, 1, 1, NO_WATER, 25, "minecraft:copper_ore"),
    case!("minecraft:plains", 312, 4, 52, 0, 0, 1, 1, NO_WATER, 86, "minecraft:raw_copper_block"),
    case!("minecraft:plains", 663, -30, 265, 0, 0, 1, 1, NO_WATER, 28, "minecraft:raw_iron_block"),
    case!("minecraft:ice_caves", 786, 48, 468, 0, 0, 1, 1, NO_WATER, 49, "minecraft:raw_copper_block"),
    // 3D noise_threshold cave bands (ice_cave_gradient / sulfur_cave_gradient)
    case!("minecraft:ice_caves", 300, -20, 300, 0, 0, 1, 1, NO_WATER, 60, "minecraft:packed_ice"),
    case!("minecraft:ice_caves", 300, 55, 300, 0, 0, 1, 1, NO_WATER, 60, "minecraft:packed_ice"),
    case!("minecraft:ice_caves", 300, 59, 300, 0, 0, 1, 1, NO_WATER, 60, "minecraft:calcite"),
    case!("minecraft:ice_caves", 300, 61, 300, 0, 0, 1, 1, NO_WATER, 60, "minecraft:calcite"),
    case!("minecraft:sulfur_caves", 400, -20, 400, 0, 0, 1, 1, NO_WATER, 43, "minecraft:sulfur"),
    case!("minecraft:sulfur_caves", 400, 4, 400, 0, 0, 1, 1, NO_WATER, 43, "minecraft:sulfur"),
    case!("minecraft:sulfur_caves", 400, -30, 400, 0, 0, 1, 1, NO_WATER, 43, "minecraft:cinnabar"),
    case!("minecraft:sulfur_caves", 400, 120, 400, 0, 0, 1, 1, NO_WATER, 43, "minecraft:cinnabar"),
    // above_preliminary_surface / stone_depth / water / steep / bandlands
    case!("minecraft:plains", 100, 47, 0, 0, 0, 1, 10, NO_WATER, 47, "minecraft:grass_block"),
    case!("minecraft:plains", 100, 47, 0, 0, 0, 2, 10, NO_WATER, 47, "minecraft:dirt"),
    case!("minecraft:plains", 100, 47, 0, 0, 0, 1, 10, 70, 47, "minecraft:gravel"),
    case!("minecraft:plains", 100, 47, 0, 0, 0, 1, 10, 48, 47, "minecraft:grass_block"),
    case!("minecraft:stony_peaks", 200, 31, 200, -5, 0, 1, 10, NO_WATER, 31, "minecraft:stone"),
    case!("minecraft:stony_peaks", 200, 31, 200, 0, 0, 1, 10, NO_WATER, 31, "minecraft:stone"),
    case!("minecraft:dripstone_caves", 260, 69, 260, 0, 0, 1, 10, NO_WATER, 69, "minecraft:stone"),
    case!("minecraft:badlands", 500, 91, 500, 0, 0, 1, 10, NO_WATER, 91, "minecraft:terracotta"),
    case!("minecraft:badlands", 500, 100, 500, 0, 0, 1, 10, NO_WATER, 91, "minecraft:light_gray_terracotta"),
    case!("minecraft:badlands", 500, 111, 500, 0, 0, 1, 10, NO_WATER, 91, "minecraft:yellow_terracotta"),
];

#[test]
fn overworld_material_rule_matches_java_golden_vectors() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let parsed = ParsedDensityFunctions::load(&data).expect("parse density functions");
    let world = World::new(&data, &parsed, SEED, "minecraft:normal", "minecraft:overworld")
        .expect("create overworld");
    // 原版 `MaterialSystem.getSurfaceDepth(500, 500)` / `getBand(500, 91, 500)` 黄金值。
    assert_eq!(world.system.get_surface_depth(500, 500), 3);
    assert_eq!(
        world.data.blocks.name(world.system.get_band(500, 91, 500)),
        "minecraft:terracotta"
    );

    for c in GOLDEN {
        let mut ctx = SamplerContext::new();
        let biome_id = world.system.biome_numeric_id(c.biome);
        let mut rt = MaterialRuntime::new(
            &world.system,
            &mut ctx,
            c.x,
            c.z,
            c.gx,
            c.gz,
            c.biome,
            biome_id,
        );
        assert_eq!(
            rt.get_min_surface_level(),
            c.min_surface,
            "minSurfaceLevel mismatch at ({}, {}, {}) biome={}",
            c.x,
            c.y,
            c.z,
            c.biome
        );
        rt.update_y(c.stone_above, c.stone_below, c.water_height, c.y);
        let state = world.rule.try_apply(&mut rt);
        let actual = state.map(|id| world.data.blocks.name(id)).unwrap_or("NONE");
        assert_eq!(
            actual, c.expected,
            "biome={} pos=({},{},{}) g=({},{}) above={} below={} water={}",
            c.biome, c.x, c.y, c.z, c.gx, c.gz, c.stone_above, c.stone_below, c.water_height
        );
    }
}
