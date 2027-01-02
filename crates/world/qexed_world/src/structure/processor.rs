//! `processor_list` JSON 解析与 `StructureProcessor` 执行
//! （`block_rot` / `rule` / `protected_blocks` / `capped`）。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::data::VanillaData;
use crate::error::WorldResult;
use crate::noise::random::WorldgenRandom;
use crate::structure::BlockPos;
use crate::structure::registry::HolderSet;

#[derive(Debug, Clone)]
pub enum RuleTest {
    AlwaysTrue,
    BlockMatch(String),
    BlockStateMatch(String),
    RandomBlockMatch { block: String, probability: f32 },
    TagMatch(String),
    AllOf(Vec<RuleTest>),
    AnyOf(Vec<RuleTest>),
    Not(Box<RuleTest>),
}

impl RuleTest {
    pub fn parse(v: &Value) -> Self {
        let Some(obj) = v.as_object() else {
            return RuleTest::AlwaysTrue;
        };
        let kind = obj
            .get("predicate_type")
            .and_then(Value::as_str)
            .unwrap_or("minecraft:always_true");
        match kind.rsplit(':').next().unwrap_or(kind) {
            "always_true" => RuleTest::AlwaysTrue,
            "block_match" => RuleTest::BlockMatch(
                obj.get("block")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            "blockstate_match" => RuleTest::BlockStateMatch(
                obj.get("block_state")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            "random_block_match" => RuleTest::RandomBlockMatch {
                block: obj
                    .get("block")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                probability: obj
                    .get("probability")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0) as f32,
            },
            "tag_match" => RuleTest::TagMatch(
                obj.get("tag")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
            "all_of" => RuleTest::AllOf(
                obj.get("predicates")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(Self::parse).collect())
                    .unwrap_or_default(),
            ),
            "any_of" => RuleTest::AnyOf(
                obj.get("predicates")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(Self::parse).collect())
                    .unwrap_or_default(),
            ),
            "not" => RuleTest::Not(Box::new(
                obj.get("predicate")
                    .map(Self::parse)
                    .unwrap_or(RuleTest::AlwaysTrue),
            )),
            _ => RuleTest::AlwaysTrue,
        }
    }

    /// `RuleTest.test(BlockState, BlockPos, RandomSource)`。
    pub fn test(&self, data: &VanillaData, state: u32, rng: &mut WorldgenRandom) -> bool {
        match self {
            RuleTest::AlwaysTrue => true,
            RuleTest::BlockMatch(block) => data.blocks.name(state) == block.as_str(),
            RuleTest::BlockStateMatch(key) => data.blocks.state_from_string(key) == Some(state),
            RuleTest::RandomBlockMatch { block, probability } => {
                data.blocks.name(state) == block.as_str() && rng.next_float() < *probability
            }
            RuleTest::TagMatch(tag) => data.block_tags.contains(tag, data.blocks.name(state)),
            RuleTest::AllOf(list) => list.iter().all(|t| t.test(data, state, rng)),
            RuleTest::AnyOf(list) => list.iter().any(|t| t.test(data, state, rng)),
            RuleTest::Not(inner) => !inner.test(data, state, rng),
        }
    }

    /// `RuleTest.testAgainstWorldState`（空世界状态视作空气）。
    pub fn test_world(
        &self,
        data: &VanillaData,
        world_state: Option<u32>,
        rng: &mut WorldgenRandom,
    ) -> bool {
        let air = data.blocks.require_default("minecraft:air");
        self.test(data, world_state.unwrap_or(air), rng)
    }
}

#[derive(Debug, Clone)]
pub struct ProcessorRule {
    pub input: RuleTest,
    pub location: RuleTest,
    pub output: String,
}

impl ProcessorRule {
    pub fn parse(v: &Value) -> Option<Self> {
        Some(Self {
            input: RuleTest::parse(v.get("input_predicate").unwrap_or(&Value::Null)),
            location: RuleTest::parse(v.get("location_predicate").unwrap_or(&Value::Null)),
            output: v.get("output_state").and_then(Value::as_str)?.to_string(),
        })
    }
}

#[derive(Debug, Clone)]
pub enum ProcessorSpec {
    BlockRot {
        integrity: f32,
        rottable_blocks: Option<HolderSet>,
    },
    Rule(Vec<ProcessorRule>),
    ProtectedBlocks(HolderSet),
    Capped {
        delegate: Box<ProcessorSpec>,
        limit: i32,
    },
    Nop,
}

impl ProcessorSpec {
    pub fn parse(v: &Value) -> Self {
        let Some(obj) = v.as_object() else {
            return ProcessorSpec::Nop;
        };
        let kind = obj
            .get("processor_type")
            .and_then(Value::as_str)
            .unwrap_or("");
        match kind.rsplit(':').next().unwrap_or(kind) {
            "block_rot" => ProcessorSpec::BlockRot {
                integrity: obj.get("integrity").and_then(Value::as_f64).unwrap_or(1.0) as f32,
                rottable_blocks: obj.get("rottable_blocks").map(HolderSet::parse),
            },
            "rule" => ProcessorSpec::Rule(
                obj.get("rules")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(ProcessorRule::parse).collect())
                    .unwrap_or_default(),
            ),
            "protected_blocks" => ProcessorSpec::ProtectedBlocks(HolderSet::parse(
                obj.get("value").unwrap_or(&Value::Null),
            )),
            "capped" => {
                let delegate = obj
                    .get("delegate")
                    .map(Self::parse)
                    .unwrap_or(ProcessorSpec::Nop);
                let limit = int_provider_max(obj.get("limit"));
                ProcessorSpec::Capped {
                    delegate: Box::new(delegate),
                    limit,
                }
            }
            _ => ProcessorSpec::Nop,
        }
    }

    /// 返回 `None` 表示移除该方块（不写入世界）。
    pub fn process(
        &self,
        data: &VanillaData,
        world_state: Option<u32>,
        state: u32,
        pos: BlockPos,
        rng: &mut WorldgenRandom,
    ) -> Option<u32> {
        match self {
            ProcessorSpec::BlockRot {
                integrity,
                rottable_blocks,
            } => {
                let applies = rottable_blocks
                    .as_ref()
                    .is_none_or(|set| set.contains(data.blocks.name(state), &data.block_tags));
                if !applies {
                    return Some(state);
                }
                // 原版：`nextFloat() <= integrity` 时移除方块。
                if rng.next_float() <= *integrity {
                    None
                } else {
                    Some(state)
                }
            }
            ProcessorSpec::Rule(rules) => {
                let mut prng = WorldgenRandom::legacy(crate::math::seed(pos.x, pos.y, pos.z));
                for rule in rules {
                    if rule.input.test(data, state, &mut prng)
                        && rule.location.test_world(data, world_state, &mut prng)
                    {
                        return if rule.output == "minecraft:structure_void" {
                            None
                        } else {
                            data.blocks.state_from_string(&rule.output)
                        };
                    }
                }
                Some(state)
            }
            ProcessorSpec::ProtectedBlocks(cannot_replace) => {
                let world = world_state.unwrap_or(data.blocks.require_default("minecraft:air"));
                if cannot_replace.contains(data.blocks.name(world), &data.block_tags) {
                    None
                } else {
                    Some(state)
                }
            }
            ProcessorSpec::Capped { .. } => Some(state),
            ProcessorSpec::Nop => Some(state),
        }
    }
}

fn int_provider_max(v: Option<&Value>) -> i32 {
    match v {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) as i32,
        Some(Value::Object(o)) => o
            .get("max_inclusive")
            .or_else(|| o.get("value"))
            .and_then(Value::as_i64)
            .unwrap_or(0) as i32,
        _ => 0,
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProcessorListSpec {
    pub processors: Vec<ProcessorSpec>,
}

/// 解析内联 `{"processors": [...]}`。
pub fn parse_inline_processors(v: &Value) -> ProcessorListSpec {
    let processors = v
        .get("processors")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().map(ProcessorSpec::parse).collect())
        .unwrap_or_default();
    ProcessorListSpec { processors }
}

pub fn load_processor_lists(
    data: &VanillaData,
) -> WorldResult<BTreeMap<String, ProcessorListSpec>> {
    let mut out = BTreeMap::new();
    for id in data.ids("processor_list") {
        let raw = data.require_raw("processor_list", id)?;
        out.insert(id.to_string(), parse_inline_processors(raw));
    }
    Ok(out)
}

/// 按顺序执行处理器链，返回最终方块状态（`None` 表示跳过写入）。
pub fn apply_processors(
    data: &VanillaData,
    processors: &[ProcessorSpec],
    world_state: Option<u32>,
    mut state: u32,
    pos: BlockPos,
    rng: &mut WorldgenRandom,
) -> Option<u32> {
    for p in processors {
        state = p.process(data, world_state, state, pos, rng)?;
    }
    Some(state)
}
