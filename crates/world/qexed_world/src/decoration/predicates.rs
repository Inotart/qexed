//! `BlockPredicate` (17 types), `RuleTest` (10 types) and block `canSurvive`
//! survival rules ported from vanilla 26.4.1.

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::{HeightmapType, LevelView, fluid_is_source, fluid_matches_tag};
use crate::decoration::providers::VerticalAnchor;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

#[derive(Debug, Clone)]
pub enum HolderSet {
    Tag(String),
    Values(Vec<String>),
}

impl HolderSet {
    pub fn from_json(v: &Value) -> WorldResult<Self> {
        match v {
            Value::String(s) => {
                if let Some(tag) = s.strip_prefix('#') {
                    Ok(HolderSet::Tag(tag.to_string()))
                } else {
                    Ok(HolderSet::Values(vec![s.clone()]))
                }
            }
            Value::Array(arr) => {
                let mut out = Vec::with_capacity(arr.len());
                for e in arr {
                    match e {
                        Value::String(s) => out.push(s.clone()),
                        Value::Object(o) => {
                            if let Some(id) = o.get("id").and_then(Value::as_str) {
                                out.push(id.to_string());
                            }
                        }
                        _ => {}
                    }
                }
                Ok(HolderSet::Values(out))
            }
            Value::Object(o) => {
                if let Some(id) = o.get("id").and_then(Value::as_str) {
                    Ok(HolderSet::Values(vec![id.to_string()]))
                } else {
                    Err(WorldError::Data(format!("invalid HolderSet: {v}")))
                }
            }
            _ => Err(WorldError::Data(format!("invalid HolderSet: {v}"))),
        }
    }

    pub fn contains(&self, id: &str) -> bool {
        self.direct_contains(id)
    }

    pub fn matches(&self, id: &str, tags: &crate::data::Tags) -> bool {
        match self {
            HolderSet::Tag(t) => tags.tags_of(id).is_some_and(|set| set.contains(t.as_str())),
            HolderSet::Values(v) => v.iter().any(|x| x == id),
        }
    }
}

pub fn parse_offset(v: Option<&Value>) -> [i32; 3] {
    let Some(v) = v else {
        return [0, 0, 0];
    };
    if let Some(arr) = v.as_array() {
        let g = |i: usize| arr.get(i).and_then(Value::as_i64).unwrap_or(0) as i32;
        return [g(0), g(1), g(2)];
    }
    if let Some(o) = v.as_object() {
        let g = |k: &str| o.get(k).and_then(Value::as_i64).unwrap_or(0) as i32;
        return [g("x"), g("y"), g("z")];
    }
    [0, 0, 0]
}

pub fn parse_direction(s: &str) -> usize {
    match s {
        "down" => 0,
        "up" => 1,
        "north" => 2,
        "south" => 3,
        "west" => 4,
        "east" => 5,
        _ => 1,
    }
}

pub const DIR_OFFSETS: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

/// `StatePropertiesPredicate.ValueMatcher` on a `FluidState`: either an exact
/// property value (`"true"`, `"1"`) or a ranged matcher (`{"min": ..., "max": ...}`).
#[derive(Debug, Clone)]
pub enum FluidStateMatcher {
    Exact(String),
    Range {
        min: Option<String>,
        max: Option<String>,
    },
}

impl FluidStateMatcher {
    fn from_json(v: &Value) -> Option<Self> {
        match v {
            Value::String(s) => Some(Self::Exact(s.clone())),
            Value::Bool(b) => Some(Self::Exact(b.to_string())),
            Value::Number(n) => Some(Self::Exact(n.to_string())),
            Value::Object(o) => {
                let str_val = |k: &str| {
                    o.get(k).and_then(|v| match v {
                        Value::String(s) => Some(s.clone()),
                        Value::Bool(b) => Some(b.to_string()),
                        Value::Number(n) => Some(n.to_string()),
                        _ => None,
                    })
                };
                let min = str_val("min");
                let max = str_val("max");
                (min.is_some() || max.is_some()).then_some(Self::Range { min, max })
            }
            _ => None,
        }
    }

    fn matches(&self, actual: &str) -> bool {
        match self {
            Self::Exact(expected) => actual == expected,
            Self::Range { min, max } => {
                let min_ok = min.as_ref().is_none_or(|min| {
                    match (actual.parse::<f64>(), min.parse::<f64>()) {
                        (Ok(a), Ok(b)) => a >= b,
                        _ => actual >= min.as_str(),
                    }
                });
                let max_ok = max.as_ref().is_none_or(|max| {
                    match (actual.parse::<f64>(), max.parse::<f64>()) {
                        (Ok(a), Ok(b)) => a <= b,
                        _ => actual <= max.as_str(),
                    }
                });
                min_ok && max_ok
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum BlockPredicate {
    MatchingBlocks {
        offset: [i32; 3],
        blocks: HolderSet,
    },
    MatchingBlockTag {
        offset: [i32; 3],
        tag: String,
    },
    MatchingFluids {
        offset: [i32; 3],
        fluids: HolderSet,
        /// `StatePropertiesPredicate` on the fluid state: `(key, value)` pairs.
        state_props: Vec<(String, FluidStateMatcher)>,
    },
    MatchingBiomes {
        biomes: HolderSet,
    },
    HasSturdyFace {
        offset: [i32; 3],
        direction: usize,
    },
    Solid {
        offset: [i32; 3],
    },
    Replaceable {
        offset: [i32; 3],
    },
    WouldSurvive {
        offset: [i32; 3],
        state: u32,
    },
    InsideWorldBounds {
        offset: [i32; 3],
    },
    AnyOf(Vec<BlockPredicate>),
    AllOf(Vec<BlockPredicate>),
    Not(Box<BlockPredicate>),
    True,
    Unobstructed {
        offset: [i32; 3],
    },
    HeightRange {
        min: VerticalAnchor,
        max: VerticalAnchor,
    },
    VolumeMatch {
        min: [i32; 3],
        max: [i32; 3],
        match_pred: Box<BlockPredicate>,
    },
    BelowHeightmap {
        heightmap: HeightmapType,
    },
}

/// Parses a `BlockState.CODEC` JSON value (string `"minecraft:stone"` or
/// object `{"id": ..., "properties": {...}}`, also tolerant of legacy
/// `Name`/`Properties` casing).
pub fn parse_state_json(data: &VanillaData, v: &Value) -> WorldResult<u32> {
    match v {
        Value::String(s) => data
            .blocks
            .state_from_string(s)
            .ok_or_else(|| WorldError::Data(format!("unknown block state `{s}`"))),
        Value::Object(o) => {
            let name = o
                .get("id")
                .or_else(|| o.get("Name"))
                .and_then(Value::as_str)
                .ok_or_else(|| WorldError::Data(format!("block state missing id: {v}")))?;
            let mut props: Vec<(&str, &str)> = Vec::new();
            if let Some(p) = o
                .get("properties")
                .or_else(|| o.get("Properties"))
                .and_then(Value::as_object)
            {
                for (k, val) in p {
                    match val {
                        Value::String(s) => props.push((k.as_str(), s.as_str())),
                        Value::Bool(b) => {
                            props.push((k.as_str(), if *b { "true" } else { "false" }))
                        }
                        Value::Number(n) => {
                            // Numeric property values need owned strings; handled below.
                            let s = n.to_string();
                            let leaked: &'static str = Box::leak(s.into_boxed_str());
                            props.push((k.as_str(), leaked));
                        }
                        _ => {}
                    }
                }
            }
            data.blocks
                .state(name, &props)
                .ok_or_else(|| WorldError::Data(format!("unknown block state `{name}`")))
        }
        _ => Err(WorldError::Data(format!("invalid block state: {v}"))),
    }
}

impl BlockPredicate {
    pub fn from_json(data: &VanillaData, v: &Value) -> WorldResult<Self> {
        let ty = v
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| WorldError::Data(format!("block predicate missing type: {v}")))?;
        let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
        let offset = parse_offset(v.get("offset"));
        match short {
            "matching_blocks" => Ok(BlockPredicate::MatchingBlocks {
                offset,
                blocks: HolderSet::from_json(v.get("blocks").unwrap_or(&Value::Null))?,
            }),
            "matching_block_tag" => Ok(BlockPredicate::MatchingBlockTag {
                offset,
                // `TagKey.codec` uses a plain identifier (`minecraft:air`),
                // while `HolderSet` tag entries use `#minecraft:...`; accept both.
                tag: v
                    .get("tag")
                    .and_then(Value::as_str)
                    .ok_or_else(|| WorldError::Data("matching_block_tag missing tag".into()))?
                    .trim_start_matches('#')
                    .to_string(),
            }),
            "matching_fluids" => {
                let mut state_props = Vec::new();
                if let Some(sp) = v.get("state").and_then(Value::as_object) {
                    for (k, val) in sp {
                        if let Some(matcher) = FluidStateMatcher::from_json(val) {
                            state_props.push((k.clone(), matcher));
                        }
                    }
                }
                Ok(BlockPredicate::MatchingFluids {
                    offset,
                    fluids: HolderSet::from_json(v.get("fluids").unwrap_or(&Value::Null))?,
                    state_props,
                })
            }
            "matching_biomes" => Ok(BlockPredicate::MatchingBiomes {
                biomes: HolderSet::from_json(v.get("biomes").unwrap_or(&Value::Null))?,
            }),
            "has_sturdy_face" => Ok(BlockPredicate::HasSturdyFace {
                offset,
                direction: parse_direction(
                    v.get("direction").and_then(Value::as_str).unwrap_or("up"),
                ),
            }),
            "solid" => Ok(BlockPredicate::Solid { offset }),
            "replaceable" => Ok(BlockPredicate::Replaceable { offset }),
            "would_survive" => Ok(BlockPredicate::WouldSurvive {
                offset,
                state: parse_state_json(data, v.get("state").unwrap_or(&Value::Null))?,
            }),
            "inside_world_bounds" => Ok(BlockPredicate::InsideWorldBounds { offset }),
            "any_of" => {
                let mut out = Vec::new();
                for p in v
                    .get("predicates")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                {
                    out.push(BlockPredicate::from_json(data, p)?);
                }
                Ok(BlockPredicate::AnyOf(out))
            }
            "all_of" => {
                let mut out = Vec::new();
                for p in v
                    .get("predicates")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                {
                    out.push(BlockPredicate::from_json(data, p)?);
                }
                Ok(BlockPredicate::AllOf(out))
            }
            "not" => Ok(BlockPredicate::Not(Box::new(BlockPredicate::from_json(
                data,
                v.get("predicate").unwrap_or(&Value::Null),
            )?))),
            "true" => Ok(BlockPredicate::True),
            "unobstructed" => Ok(BlockPredicate::Unobstructed { offset }),
            "height_range" => Ok(BlockPredicate::HeightRange {
                min: VerticalAnchor::from_json(v.get("min_inclusive").unwrap_or(&Value::Null))?,
                max: VerticalAnchor::from_json(v.get("max_inclusive").unwrap_or(&Value::Null))?,
            }),
            "volume_match" => Ok(BlockPredicate::VolumeMatch {
                min: parse_offset(v.get("min")),
                max: parse_offset(v.get("max")),
                match_pred: Box::new(BlockPredicate::from_json(
                    data,
                    v.get("match").unwrap_or(&Value::Null),
                )?),
            }),
            "below_heightmap" => Ok(BlockPredicate::BelowHeightmap {
                heightmap: HeightmapType::from_str(
                    v.get("heightmap")
                        .and_then(Value::as_str)
                        .unwrap_or("WORLD_SURFACE"),
                ),
            }),
            other => Err(WorldError::Unsupported(format!("BlockPredicate {other}"))),
        }
    }

    pub fn test(&self, level: &dyn LevelView, x: i32, y: i32, z: i32) -> bool {
        let data = level.data();
        match self {
            BlockPredicate::MatchingBlocks { offset, blocks } => {
                let s = level.get_block(x + offset[0], y + offset[1], z + offset[2]);
                blocks.matches(data.blocks.name(s), &data.block_tags)
            }
            BlockPredicate::MatchingBlockTag { offset, tag } => {
                let s = level.get_block(x + offset[0], y + offset[1], z + offset[2]);
                data.block_tags
                    .tags_of(data.blocks.name(s))
                    .is_some_and(|tags| tags.contains(tag.as_str()))
            }
            BlockPredicate::MatchingFluids {
                offset,
                fluids,
                state_props,
            } => {
                let s = level.get_block(x + offset[0], y + offset[1], z + offset[2]);
                let fluid_id = crate::decoration::level_view::fluid_id_of_state(data, s);
                // `fluid_id_of_state` returns the short registry id (`water`,
                // `lava`, `empty`) while JSON `HolderSet::Values` entries are
                // namespaced (`minecraft:water`). Accept either form without
                // allocating a `format!("minecraft:{fluid_id}")` String on each test.
                let qualified = match fluid_id {
                    "water" => "minecraft:water",
                    "lava" => "minecraft:lava",
                    "empty" => "minecraft:empty",
                    _ => "",
                };
                let matches_id = |id: &str| match fluids {
                    HolderSet::Tag(t) => data
                        .fluid_tags
                        .tags_of(id)
                        .is_some_and(|tags| tags.contains(t.as_str())),
                    HolderSet::Values(v) => v.iter().any(|x| x == id),
                };
                if !matches_id(fluid_id) && !matches_id(qualified) {
                    return false;
                }
                for (k, matcher) in state_props {
                    let ok = match k.as_str() {
                        "source" => fluid_is_source(data, s) == (matcher.matches("true")),
                        "level" => {
                            let lvl = crate::decoration::level_view::fluid_level_of_state(data, s);
                            const LEVELS: [&str; 9] = ["0", "1", "2", "3", "4", "5", "6", "7", "8"];
                            if (0..=8).contains(&lvl) {
                                matcher.matches(LEVELS[lvl as usize])
                            } else {
                                matcher.matches(&lvl.to_string())
                            }
                        }
                        _ => true,
                    };
                    if !ok {
                        return false;
                    }
                }
                true
            }
            BlockPredicate::MatchingBiomes { biomes } => {
                let b = level.biome_at(x, y, z);
                biomes.matches(&b, &data.biome_tags)
            }
            BlockPredicate::HasSturdyFace { offset, direction } => {
                let s = level.get_block(x + offset[0], y + offset[1], z + offset[2]);
                data.blocks.is_face_sturdy(s, *direction)
            }
            BlockPredicate::Solid { offset } => {
                let s = level.get_block(x + offset[0], y + offset[1], z + offset[2]);
                data.blocks.is_solid(s)
            }
            BlockPredicate::Replaceable { offset } => {
                let s = level.get_block(x + offset[0], y + offset[1], z + offset[2]);
                data.blocks.can_be_replaced(s)
            }
            BlockPredicate::WouldSurvive { offset, state } => can_survive(
                data,
                *state,
                level,
                x + offset[0],
                y + offset[1],
                z + offset[2],
            ),
            BlockPredicate::InsideWorldBounds { offset } => {
                level.is_inside_build_height(y + offset[1])
            }
            BlockPredicate::AnyOf(list) => list.iter().any(|p| p.test(level, x, y, z)),
            BlockPredicate::AllOf(list) => list.iter().all(|p| p.test(level, x, y, z)),
            BlockPredicate::Not(p) => !p.test(level, x, y, z),
            BlockPredicate::True => true,
            BlockPredicate::Unobstructed { .. } => true,
            BlockPredicate::HeightRange { min, max } => {
                let min_y = level.anchor_min_y_resolved();
                let height = level.anchor_height_resolved();
                let sea = level.sea_level();
                let lo = min.resolve(min_y, height, sea);
                let hi = max.resolve(min_y, height, sea);
                y >= lo && y <= hi
            }
            BlockPredicate::VolumeMatch {
                min,
                max,
                match_pred,
            } => {
                for ox in min[0]..=max[0] {
                    for oz in min[2]..=max[2] {
                        for oy in min[1]..=max[1] {
                            if !match_pred.test(level, x + ox, y + oy, z + oz) {
                                return false;
                            }
                        }
                    }
                }
                true
            }
            BlockPredicate::BelowHeightmap { heightmap } => y < level.get_height(*heightmap, x, z),
        }
    }
}

#[derive(Debug, Clone)]
pub enum RuleTest {
    AllOf(Vec<RuleTest>),
    AnyOf(Vec<RuleTest>),
    AlwaysTrue,
    BlockMatch(String),
    BlockStateMatch(u32),
    HeightMatch { min: i32, max: i32 },
    Not(Box<RuleTest>),
    RandomBlockMatch { block: String, probability: f32 },
    RandomBlockStateMatch { state: u32, probability: f32 },
    TagMatch(Vec<String>),
}

impl RuleTest {
    pub fn from_json(data: &VanillaData, v: &Value) -> WorldResult<Self> {
        let ty = v
            .get("predicate_type")
            .and_then(Value::as_str)
            .ok_or_else(|| WorldError::Data(format!("rule test missing predicate_type: {v}")))?;
        let short = ty.strip_prefix("minecraft:").unwrap_or(ty);
        match short {
            "all_of" => {
                let mut out = Vec::new();
                for r in v
                    .get("rules")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                {
                    out.push(RuleTest::from_json(data, r)?);
                }
                Ok(RuleTest::AllOf(out))
            }
            "any_of" => {
                let mut out = Vec::new();
                for r in v
                    .get("rules")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                {
                    out.push(RuleTest::from_json(data, r)?);
                }
                Ok(RuleTest::AnyOf(out))
            }
            "always_true" => Ok(RuleTest::AlwaysTrue),
            "block_match" => Ok(RuleTest::BlockMatch(
                v.get("block")
                    .and_then(Value::as_str)
                    .unwrap_or("minecraft:air")
                    .to_string(),
            )),
            "blockstate_match" => Ok(RuleTest::BlockStateMatch(parse_state_json(
                data,
                v.get("block_state").unwrap_or(&Value::Null),
            )?)),
            "height_match" => Ok(RuleTest::HeightMatch {
                min: v
                    .get("min_inclusive")
                    .and_then(Value::as_i64)
                    .unwrap_or(i32::MIN as i64) as i32,
                max: v
                    .get("max_inclusive")
                    .and_then(Value::as_i64)
                    .unwrap_or(i32::MAX as i64) as i32,
            }),
            "not" => Ok(RuleTest::Not(Box::new(RuleTest::from_json(
                data,
                v.get("rule").unwrap_or(&Value::Null),
            )?))),
            "random_block_match" => Ok(RuleTest::RandomBlockMatch {
                block: v
                    .get("block")
                    .and_then(Value::as_str)
                    .unwrap_or("minecraft:air")
                    .to_string(),
                probability: v.get("probability").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            }),
            "random_blockstate_match" => Ok(RuleTest::RandomBlockStateMatch {
                state: parse_state_json(data, v.get("block_state").unwrap_or(&Value::Null))?,
                probability: v.get("probability").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            }),
            "tag_match" => Ok(RuleTest::TagMatch(
                data.block_tags
                    .entries(
                        v.get("tag")
                            .and_then(Value::as_str)
                            .unwrap_or("minecraft:air"),
                    )
                    .to_vec(),
            )),
            other => Err(WorldError::Unsupported(format!("RuleTest {other}"))),
        }
    }

    pub fn test(
        &self,
        data: &VanillaData,
        state: u32,
        x: i32,
        y: i32,
        z: i32,
        random: &mut WorldgenRandom,
    ) -> bool {
        match self {
            RuleTest::AllOf(list) => list.iter().all(|r| r.test(data, state, x, y, z, random)),
            RuleTest::AnyOf(list) => list.iter().any(|r| r.test(data, state, x, y, z, random)),
            RuleTest::AlwaysTrue => true,
            RuleTest::BlockMatch(name) => data.blocks.name(state) == name,
            RuleTest::BlockStateMatch(s) => state == *s,
            RuleTest::HeightMatch { min, max } => *min <= y && y <= *max,
            RuleTest::Not(r) => !r.test(data, state, x, y, z, random),
            RuleTest::RandomBlockMatch { block, probability } => {
                data.blocks.name(state) == block && random.next_float() < *probability
            }
            RuleTest::RandomBlockStateMatch {
                state: s,
                probability,
            } => state == *s && random.next_float() < *probability,
            RuleTest::TagMatch(entries) => {
                let name = data.blocks.name(state);
                entries.iter().any(|e| e == name)
            }
        }
    }
}

/// `BlockState.canSurvive(LevelReader, BlockPos)` dispatch (vanilla block classes).
pub fn can_survive(
    data: &VanillaData,
    state: u32,
    level: &dyn LevelView,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let name = data.blocks.name(state);
    let class = data.blocks.class_name(state);
    let below = level.get_block(x, y - 1, z);
    let below_name = data.blocks.name(below);
    let tag = |tag: &str, s: u32| {
        data.block_tags
            .tags_of(data.blocks.name(s))
            .is_some_and(|tags| tags.contains(tag))
    };
    let class_of = |s: u32| data.blocks.class_name(s);

    match class {
        "VegetationBlock" => tag("minecraft:supports_vegetation", below),
        "TallGrassBlock"
        | "FlowerBlock"
        | "BushBlock"
        | "SaplingBlock"
        | "FireflyBushBlock"
        | "FlowerBedBlock"
        | "MushroomBlock"
        | "NetherSproutsBlock"
        | "WitherRoseBlock"
        | "SweetBerryBushBlock"
        | "CactusFlowerBlock"
        | "EyeblossomBlock" => tag("minecraft:supports_vegetation", below),
        "NetherRootsBlock" => {
            if name.contains("crimson") {
                tag("minecraft:supports_crimson_roots", below)
            } else {
                tag("minecraft:supports_warped_roots", below)
            }
        }
        "NetherFungusBlock" => {
            if name.contains("crimson") {
                tag("minecraft:supports_crimson_fungus", below)
            } else {
                tag("minecraft:supports_warped_fungus", below)
            }
        }
        "AzaleaBlock" => tag("minecraft:supports_azalea", below),
        "DryVegetationBlock" | "TallDryGrassBlock" | "ShortDryGrassBlock" => {
            tag("minecraft:supports_dry_vegetation", below)
        }
        "LilyPadBlock" => {
            let below_state = below;
            let fluid_ok = (fluid_is_source(data, below_state)
                && fluid_matches_tag(data, below_state, "minecraft:supports_lily_pad"))
                || tag("minecraft:supports_lily_pad", below_state);
            let above = level.get_block(x, y + 1, z);
            let above_empty =
                crate::decoration::level_view::fluid_id_of_state(data, above) == "empty";
            fluid_ok && above_empty
        }
        "SeagrassBlock" => {
            data.blocks.is_face_sturdy(below, 1) && !tag("minecraft:cannot_support_seagrass", below)
        }
        "MangrovePropaguleBlock" => {
            let hanging = data.blocks.prop_bool(state, "hanging").unwrap_or(false);
            if hanging {
                let above = level.get_block(x, y + 1, z);
                tag("minecraft:supports_hanging_mangrove_propagule", above)
            } else {
                tag("minecraft:supports_mangrove_propagule", below)
            }
        }
        "DoublePlantBlock" | "TallFlowerBlock" | "TallSeagrassBlock" | "SmallDripleafBlock" => {
            if class == "SmallDripleafBlock" {
                let half = data.blocks.prop_str(state, "half").unwrap_or("lower");
                if half == "upper" {
                    return below_name == name
                        && data.blocks.prop_str(below, "half").unwrap_or("") == "lower";
                }
                let fluid_above = level.get_block(x, y + 1, z);
                return tag("minecraft:supports_small_dripleaf", below)
                    || (fluid_is_source(data, fluid_above)
                        && fluid_matches_tag(data, fluid_above, "minecraft:water")
                        && tag("minecraft:supports_vegetation", below));
            }
            let half = data.blocks.prop_str(state, "half").unwrap_or("lower");
            if half == "upper" {
                below_name == name && data.blocks.prop_str(below, "half").unwrap_or("") == "lower"
            } else {
                tag("minecraft:supports_vegetation", below)
            }
        }
        "LeafLitterBlock" => data.blocks.is_face_sturdy(below, 1),
        "CarpetBlock" => !data.blocks.is_air(below),
        "MossyCarpetBlock" => {
            let base = data.blocks.prop_bool(state, "base").unwrap_or(true);
            if base {
                !data.blocks.is_air(below)
            } else {
                below_name == name && data.blocks.prop_bool(below, "base").unwrap_or(false)
            }
        }
        "CactusBlock" => {
            for d in [2usize, 5, 2, 5] {
                let _ = d;
            }
            for off in [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]] {
                let n = level.get_block(x + off[0], y, z + off[2]);
                if data.blocks.is_solid(n) || fluid_matches_tag(data, n, "minecraft:lava") {
                    return false;
                }
            }
            let above = level.get_block(x, y + 1, z);
            (below_name == name || tag("minecraft:supports_cactus", below))
                && !data.blocks.is_liquid(above)
        }
        "SugarCaneBlock" => {
            if below_name == name {
                return true;
            }
            if tag("minecraft:supports_sugar_cane", below) {
                for off in [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]] {
                    let n = level.get_block(x + off[0], y - 1, z + off[2]);
                    if fluid_matches_tag(data, n, "minecraft:supports_sugar_cane_adjacently")
                        || tag("minecraft:supports_sugar_cane_adjacently", n)
                    {
                        return true;
                    }
                }
            }
            false
        }
        "SnowLayerBlock" => {
            if tag("minecraft:cannot_support_snow_layer", below) {
                return false;
            }
            if tag("minecraft:support_override_snow_layer", below) {
                return true;
            }
            data.blocks.is_face_sturdy(below, 1)
                || (below_name == name && data.blocks.prop_str(below, "layers") == Some("8"))
        }
        "VineBlock" => {
            // `hasFaces(getUpdatedState(...))`: at least one attached face remains.
            let above = level.get_block(x, y + 1, z);
            // UP face
            if data.blocks.prop_bool(state, "up").unwrap_or(false)
                && !multiface_can_attach(data, level, x, y + 1, z, 0)
            {
                // not attached upward
            } else if data.blocks.prop_bool(state, "up").unwrap_or(false) {
                return true;
            }
            for (prop, d, off) in [
                ("north", 2usize, [0, 0, -1]),
                ("south", 3usize, [0, 0, 1]),
                ("west", 4usize, [-1, 0, 0]),
                ("east", 5usize, [1, 0, 0]),
            ] {
                if data.blocks.prop_bool(state, prop).unwrap_or(false) {
                    let nx = x + off[0];
                    let nz = z + off[2];
                    if multiface_can_attach(data, level, nx, y, nz, d) {
                        return true;
                    }
                    if data.blocks.name(above) == "minecraft:vine"
                        && data.blocks.prop_bool(above, prop).unwrap_or(false)
                    {
                        return true;
                    }
                }
            }
            false
        }
        "GlowLichenBlock" | "MultifaceBlock" | "SculkVeinBlock" => {
            let mut any = false;
            for (prop, d, off) in [
                ("down", 0usize, [0, -1, 0]),
                ("up", 1usize, [0, 1, 0]),
                ("north", 2usize, [0, 0, -1]),
                ("south", 3usize, [0, 0, 1]),
                ("west", 4usize, [-1, 0, 0]),
                ("east", 5usize, [1, 0, 0]),
            ] {
                if data.blocks.prop_bool(state, prop).unwrap_or(false) {
                    if !multiface_can_attach(data, level, x + off[0], y + off[1], z + off[2], d) {
                        return false;
                    }
                    any = true;
                }
            }
            any
        }
        "KelpBlock"
        | "KelpPlantBlock"
        | "GrowingPlantHeadBlock"
        | "GrowingPlantBodyBlock"
        | "CaveVinesBlock"
        | "CaveVinesPlantBlock"
        | "WeepingVinesBlock"
        | "WeepingVinesPlantBlock"
        | "TwistingVinesBlock"
        | "TwistingVinesPlantBlock" => {
            // GrowingPlantBlock.canSurvive: attached to opposite growth direction.
            let growing_down = matches!(
                class,
                "KelpBlock"
                    | "KelpPlantBlock"
                    | "CaveVinesBlock"
                    | "CaveVinesPlantBlock"
                    | "WeepingVinesBlock"
                    | "WeepingVinesPlantBlock"
            );
            let (attach_y, dir_up) = if growing_down {
                (y + 1, 0usize)
            } else {
                (y - 1, 1usize)
            };
            let attached = level.get_block(x, attach_y, z);
            let attached_class = class_of(attached);
            let head_or_body = matches!(
                attached_class,
                "KelpBlock"
                    | "KelpPlantBlock"
                    | "CaveVinesBlock"
                    | "CaveVinesPlantBlock"
                    | "WeepingVinesBlock"
                    | "WeepingVinesPlantBlock"
                    | "TwistingVinesBlock"
                    | "TwistingVinesPlantBlock"
                    | "GrowingPlantHeadBlock"
                    | "GrowingPlantBodyBlock"
            ) && {
                // same plant family
                let a = data.blocks.name(attached);
                let family = |n: &str| {
                    if n.contains("kelp") {
                        "kelp"
                    } else if n.contains("cave_vines") {
                        "cave_vines"
                    } else if n.contains("weeping_vines") {
                        "weeping"
                    } else if n.contains("twisting_vines") {
                        "twisting"
                    } else {
                        ""
                    }
                };
                family(a) == family(name) && !family(name).is_empty()
            };
            if (attached_class == "KelpBlock" || attached_class == "KelpPlantBlock")
                && name.contains("kelp")
            {
                // canAttachTo: !state.is(CANNOT_SUPPORT_KELP)
                if tag("minecraft:cannot_support_kelp", attached) {
                    return false;
                }
                return attached_class == "KelpBlock"
                    || attached_class == "KelpPlantBlock"
                    || data.blocks.is_face_sturdy(attached, dir_up);
            }
            head_or_body || data.blocks.is_face_sturdy(attached, dir_up)
        }
        "SporeBlossomBlock" => {
            let above = level.get_block(x, y + 1, z);
            data.blocks.is_face_sturdy(above, 0)
                && !tag("minecraft:unstable_bottom_center", above)
                && !level.is_water_at(x, y, z)
        }
        "HangingRootsBlock" => {
            let above = level.get_block(x, y + 1, z);
            data.blocks.is_face_sturdy(above, 0)
        }
        "BigDripleafBlock" => {
            below_name == "minecraft:big_dripleaf"
                || below_name == "minecraft:big_dripleaf_stem"
                || tag("minecraft:supports_big_dripleaf", below)
        }
        "BigDripleafStemBlock" => {
            let above = level.get_block(x, y + 1, z);
            let above_name = data.blocks.name(above);
            (below_name == "minecraft:big_dripleaf_stem"
                || tag("minecraft:supports_big_dripleaf", below))
                && (above_name == "minecraft:big_dripleaf_stem"
                    || above_name == "minecraft:big_dripleaf")
        }
        "BaseTorchBlock" | "TorchBlock" => {
            data.blocks.is_face_sturdy(below, 1) || data.blocks.is_solid(below)
        }
        "WallTorchBlock" | "RedstoneWallTorchBlock" | "BaseCoralWallFanBlock" => {
            // Attached to a sturdy face opposite to the facing direction.
            let facing = data.blocks.prop_str(state, "facing").unwrap_or("north");
            let (d, off) = match facing {
                "north" => (3usize, [0, 0, 1]),
                "south" => (2usize, [0, 0, -1]),
                "west" => (5usize, [1, 0, 0]),
                "east" => (4usize, [-1, 0, 0]),
                _ => (2usize, [0, 0, -1]),
            };
            let n = level.get_block(x + off[0], y, z + off[2]);
            data.blocks.is_face_sturdy(n, d)
        }
        "BaseCoralPlantTypeBlock" => {
            let n = level.get_block(x, y - 1, z);
            data.block_tags
                .tags_of(data.blocks.name(n))
                .is_some_and(|tags| tags.contains("minecraft:coral_blocks"))
                || data.blocks.is_solid(n)
        }
        "ChorusFlowerBlock" => {
            let n = level.get_block(x, y - 1, z);
            data.blocks.name(n) == "minecraft:chorus_plant"
                || data.blocks.name(n) == "minecraft:chorus_flower"
                || data.blocks.is_face_sturdy(n, 1)
        }
        "ChorusPlantBlock" => {
            // Needs at least one sturdy neighbor or another chorus block.
            let mut ok = false;
            for (d, off) in [
                (0usize, [0, -1, 0]),
                (1usize, [0, 1, 0]),
                (2usize, [0, 0, -1]),
                (3usize, [0, 0, 1]),
                (4usize, [-1, 0, 0]),
                (5usize, [1, 0, 0]),
            ] {
                let n = level.get_block(x + off[0], y + off[1], z + off[2]);
                if data.blocks.name(n).starts_with("minecraft:chorus_")
                    || data.blocks.is_face_sturdy(n, d)
                {
                    ok = true;
                }
            }
            ok
        }
        _ => true,
    }
}

fn multiface_can_attach(
    data: &VanillaData,
    level: &dyn LevelView,
    nx: i32,
    ny: i32,
    nz: i32,
    dir_to_neighbour: usize,
) -> bool {
    // canAttachTo: neighbour's support shape or collision shape is full on the
    // face opposite to directionTowardsNeighbour.
    let s = level.get_block(nx, ny, nz);
    data.blocks.is_face_sturdy(s, dir_to_neighbour ^ 1)
}

/// `canSurvive` helper for `would_survive` with offset.
pub fn would_survive_at(
    data: &VanillaData,
    state: u32,
    level: &dyn LevelView,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    can_survive(data, state, level, x, y, z)
}

/// Keeps `HolderSet::contains` useful for plain (non-tag) sets.
impl HolderSet {
    pub fn direct_contains(&self, id: &str) -> bool {
        match self {
            HolderSet::Tag(_) => false,
            HolderSet::Values(v) => v.iter().any(|x| x == id),
        }
    }
}
