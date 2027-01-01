//! Configured features, placed features and the feature registry.

pub mod column;
pub mod ore;
pub mod overworld;
pub mod pile_spring_disk;
pub mod selector;
pub mod simple;
pub mod tree;

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::LevelView;
use crate::decoration::meta::{BiomeFeatures, WorldgenMeta};
use crate::decoration::placement::PlacementModifier;
use crate::decoration::predicates::{BlockPredicate, HolderSet, RuleTest};
use crate::decoration::providers::IntProvider;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

#[derive(Debug)]
pub struct BlockReplacement {
    pub target: RuleTest,
    pub state: u32,
}

/// Parsed (typed) feature configuration, computed once per configured feature.
#[derive(Debug)]
pub enum ParsedFeature {
    SimpleBlock {
        provider: BlockStateProvider,
    },
    Ore {
        targets: Vec<BlockReplacement>,
        size: i32,
        discard_chance: f32,
    },
    ScatteredOre {
        targets: Vec<BlockReplacement>,
        size: i32,
        discard_chance: f32,
    },
    RandomSelector {
        features: Vec<(Value, f32)>,
        default: Value,
    },
    SimpleRandomSelector {
        features: Vec<Value>,
    },
    WeightedRandomSelector {
        entries: Vec<(Value, i32)>,
    },
    Sequence {
        features: Vec<Value>,
    },
    RandomBooleanSelector {
        feature_true: Value,
        feature_false: Value,
    },
    BlockColumn {
        layers: Vec<(IntProvider, BlockStateProvider)>,
        direction: usize,
        allowed_placement: BlockPredicate,
        prioritize_tip: bool,
    },
    Overlay {
        features: Vec<Value>,
    },
    BlockPile {
        provider: BlockStateProvider,
    },
    Spring {
        state: u32,
        requires_block_below: bool,
        rock_count: i32,
        hole_count: i32,
        valid_blocks: HolderSet,
    },
    Disk {
        provider: BlockStateProvider,
        target: BlockPredicate,
        radius: IntProvider,
        half_height: i32,
    },
    ReplaceBlobs {
        target_state: u32,
        replace_state: u32,
        radius: IntProvider,
    },
    BlockBlob {
        state: u32,
        can_place_on: BlockPredicate,
    },
    SingleBlockPillar {
        block: BlockStateProvider,
        can_replace: BlockPredicate,
        direction: usize,
        chance_to_continue: f32,
        cap_feature: Option<Value>,
    },
    Tree(tree::TreeConfig),
    Lake(overworld::LakeConfig),
    FreezeTopLayer,
    MonsterRoom,
    Unsupported,
    Invalid(String),
}

/// A configured feature.
#[derive(Debug)]
pub struct Feature {
    pub type_name: String,
    pub config: Value,
    parsed: OnceLock<ParsedFeature>,
}

impl Feature {
    pub fn from_json(data: &VanillaData, v: &Value) -> WorldResult<Self> {
        let ty = v
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| WorldError::Data(format!("feature missing type: {v}")))?;
        let short = ty.strip_prefix("minecraft:").unwrap_or(ty).to_string();
        // 26.4.1 stores the configuration inline at the top level of the
        // feature JSON (older data packs nested it under `config`).
        let config = match v.get("config") {
            Some(c) if c.is_object() && v.get("type").is_some() => c.clone(),
            _ => v.clone(),
        };
        // Validate eagerly so registry load reports unsupported/broken configs.
        let parsed = parse_feature(data, &short, &config);
        let cell = OnceLock::new();
        let _ = cell.set(parsed);
        Ok(Self {
            type_name: short,
            config,
            parsed: cell,
        })
    }

    pub fn parsed(&self) -> &ParsedFeature {
        self.parsed.get().expect("parsed at construction")
    }

    #[allow(clippy::too_many_arguments)]
    pub fn place(
        &self,
        level: &mut dyn LevelView,
        reg: &FeatureRegistry,
        random: &mut WorldgenRandom,
        x: i32,
        y: i32,
        z: i32,
    ) -> bool {
        match self.parsed() {
            ParsedFeature::SimpleBlock { provider } => {
                simple::place_simple_block(provider, level, random, x, y, z)
            }
            ParsedFeature::Ore {
                targets,
                size,
                discard_chance,
            } => ore::place_ore(targets, *size, *discard_chance, level, random, x, y, z),
            ParsedFeature::ScatteredOre {
                targets,
                size,
                discard_chance,
            } => ore::place_scattered_ore(targets, *size, *discard_chance, level, random, x, y, z),
            ParsedFeature::RandomSelector { features, default } => {
                selector::place_random_selector(features, default, level, reg, random, x, y, z)
            }
            ParsedFeature::SimpleRandomSelector { features } => {
                selector::place_simple_random_selector(features, level, reg, random, x, y, z)
            }
            ParsedFeature::WeightedRandomSelector { entries } => {
                selector::place_weighted_random_selector(entries, level, reg, random, x, y, z)
            }
            ParsedFeature::Sequence { features } => {
                selector::place_sequence(features, level, reg, random, x, y, z)
            }
            ParsedFeature::RandomBooleanSelector {
                feature_true,
                feature_false,
            } => selector::place_random_boolean_selector(
                feature_true,
                feature_false,
                level,
                reg,
                random,
                x,
                y,
                z,
            ),
            ParsedFeature::BlockColumn {
                layers,
                direction,
                allowed_placement,
                prioritize_tip,
            } => column::place_block_column(
                layers,
                *direction,
                allowed_placement,
                *prioritize_tip,
                level,
                random,
                x,
                y,
                z,
            ),
            ParsedFeature::Overlay { features } => {
                column::place_overlay(features, level, reg, random, x, y, z)
            }
            ParsedFeature::BlockPile { provider } => {
                pile_spring_disk::place_block_pile(provider, level, random, x, y, z)
            }
            ParsedFeature::Spring {
                state,
                requires_block_below,
                rock_count,
                hole_count,
                valid_blocks,
            } => pile_spring_disk::place_spring(
                *state,
                *requires_block_below,
                *rock_count,
                *hole_count,
                valid_blocks,
                level,
                x,
                y,
                z,
            ),
            ParsedFeature::Disk {
                provider,
                target,
                radius,
                half_height,
            } => pile_spring_disk::place_disk(
                provider,
                target,
                radius,
                *half_height,
                level,
                random,
                x,
                y,
                z,
            ),
            ParsedFeature::ReplaceBlobs {
                target_state,
                replace_state,
                radius,
            } => pile_spring_disk::place_replace_blobs(
                *target_state,
                *replace_state,
                radius,
                level,
                random,
                x,
                y,
                z,
            ),
            ParsedFeature::BlockBlob {
                state,
                can_place_on,
            } => pile_spring_disk::place_block_blob(*state, can_place_on, level, random, x, y, z),
            ParsedFeature::SingleBlockPillar {
                block,
                can_replace,
                direction,
                chance_to_continue,
                cap_feature,
            } => column::place_single_block_pillar(
                block,
                can_replace,
                *direction,
                *chance_to_continue,
                cap_feature.as_ref(),
                level,
                reg,
                random,
                x,
                y,
                z,
            ),
            ParsedFeature::Tree(cfg) => tree::place_tree(cfg, level, reg, random, x, y, z),
            ParsedFeature::Lake(cfg) => {
                let cave_air = level
                    .data()
                    .blocks
                    .state_from_string("minecraft:cave_air")
                    .unwrap_or(0);
                let ice = level
                    .data()
                    .blocks
                    .state_from_string("minecraft:ice")
                    .unwrap_or(0);
                overworld::place_lake(level, random, (x, y, z), cfg, cave_air, ice)
            }
            ParsedFeature::FreezeTopLayer => {
                let water = level
                    .data()
                    .blocks
                    .state_from_string("minecraft:water[level=0]")
                    .unwrap_or(0);
                let ice = level
                    .data()
                    .blocks
                    .state_from_string("minecraft:ice")
                    .unwrap_or(0);
                overworld::place_freeze_top_layer(level, (x, y, z), water, ice)
            }
            ParsedFeature::MonsterRoom => {
                let (air, cobble, mossy, chest, spawner) = {
                    let blocks = &level.data().blocks;
                    (
                        blocks.state_from_string("minecraft:air").unwrap_or(0),
                        blocks.state_from_string("minecraft:cobblestone").unwrap_or(0),
                        blocks.state_from_string("minecraft:mossy_cobblestone").unwrap_or(0),
                        blocks.state_from_string("minecraft:chest").unwrap_or(0),
                        blocks.state_from_string("minecraft:spawner").unwrap_or(0),
                    )
                };
                overworld::place_monster_room(
                    level,
                    random,
                    (x, y, z),
                    air,
                    cobble,
                    mossy,
                    chest,
                    spawner,
                )
            }
            ParsedFeature::Unsupported => {
                if std::env::var_os("QEXED_FEATURE_DEBUG").is_some() {
                    log::info!(
                        "feature {} type {} unsupported",
                        self.type_name, self.type_name
                    );
                }
                false
            }
            ParsedFeature::Invalid(msg) => {
                if std::env::var_os("QEXED_FEATURE_DEBUG").is_some() {
                    log::info!("feature type {} invalid: {}", self.type_name, msg);
                }
                false
            }
        }
    }
}

fn parse_feature(data: &VanillaData, type_name: &str, config: &Value) -> ParsedFeature {
    let res: WorldResult<ParsedFeature> = match type_name {
        "simple_block" => simple::parse(data, config),
        "ore" => ore::parse(data, config, false),
        "scattered_ore" => ore::parse(data, config, true),
        "random_selector" => selector::parse_random_selector(config),
        "simple_random_selector" => selector::parse_simple_random_selector(config),
        "weighted_random_selector" => selector::parse_weighted_random_selector(config),
        "sequence" => selector::parse_sequence(config),
        "random_boolean_selector" => selector::parse_random_boolean_selector(config),
        "no_op" => Ok(ParsedFeature::Unsupported),
        "block_column" => column::parse_block_column(data, config),
        "overlay" => column::parse_overlay(config),
        "block_pile" => pile_spring_disk::parse_block_pile(data, config),
        "spring_feature" => pile_spring_disk::parse_spring(data, config),
        "disk" => pile_spring_disk::parse_disk(data, config),
        "netherrack_replace_blobs" => pile_spring_disk::parse_replace_blobs(data, config),
        "block_blob" => pile_spring_disk::parse_block_blob(data, config),
        "single_block_pillar" => column::parse_single_block_pillar(data, config),
        "tree" => tree::parse_tree(data, config),
        "lake" => overworld::parse_lake(data, config).map(ParsedFeature::Lake),
        "freeze_top_layer" => Ok(ParsedFeature::FreezeTopLayer),
        "monster_room" => Ok(ParsedFeature::MonsterRoom),
        other => {
            let _ = other;
            Ok(ParsedFeature::Unsupported)
        }
    };
    match res {
        Ok(p) => p,
        Err(e) => ParsedFeature::Invalid(format!("{type_name}: {e}")),
    }
}

#[derive(Debug)]
pub struct PlacedFeature {
    pub id: String,
    pub feature_id: String,
    pub placement: Vec<PlacementModifier>,
    pub feature: Arc<Feature>,
}

impl PlacedFeature {
    /// Builds a placed feature from a JSON reference (string id) or an inline
    /// `{feature, placement}` object.
    pub fn from_ref(
        data: &VanillaData,
        configured: Option<&HashMap<String, Arc<Feature>>>,
        v: &Value,
        id_hint: &str,
    ) -> WorldResult<Arc<PlacedFeature>> {
        let obj = v
            .as_object()
            .ok_or_else(|| WorldError::Data(format!("invalid placed feature ref: {v}")))?;
        let feature_v = obj
            .get("feature")
            .ok_or_else(|| WorldError::Data(format!("placed feature {id_hint} missing feature")))?;
        let (feature_id, feature) = match feature_v {
            Value::String(s) => {
                let f = match configured.and_then(|m| m.get(s)) {
                    Some(f) => f.clone(),
                    None => Arc::new(Feature::from_json(data, data.require_raw("feature", s)?)?),
                };
                (s.clone(), f)
            }
            obj @ Value::Object(_) => (
                format!("{id_hint}#inline"),
                Arc::new(Feature::from_json(data, obj)?),
            ),
            _ => {
                return Err(WorldError::Data(format!(
                    "placed feature {id_hint} invalid feature"
                )));
            }
        };
        let mut placement = Vec::new();
        if let Some(arr) = obj.get("placement").and_then(Value::as_array) {
            for m in arr {
                placement.push(PlacementModifier::from_json(data, m)?);
            }
        }
        Ok(Arc::new(PlacedFeature {
            id: id_hint.to_string(),
            feature_id,
            placement,
            feature,
        }))
    }
}

#[derive(Debug)]
pub struct FeatureRegistry {
    pub placed: HashMap<String, Arc<PlacedFeature>>,
    pub configured: HashMap<String, Arc<Feature>>,
    pub biome_features: BiomeFeatures,
    pub meta: WorldgenMeta,
}

impl FeatureRegistry {
    pub fn load(data: &VanillaData) -> WorldResult<Self> {
        let meta = WorldgenMeta::load(data)?;
        let biome_features = BiomeFeatures::load(data);
        let mut configured = HashMap::new();
        for id in data.ids("feature") {
            let raw = data.raw("feature", id).unwrap();
            let feature = Feature::from_json(data, raw)
                .map_err(|e| WorldError::Data(format!("feature {id}: {e}")))?;
            configured.insert(id.to_string(), Arc::new(feature));
        }
        let mut placed = HashMap::new();
        for id in data.ids("placed_feature") {
            let raw = data.raw("placed_feature", id).unwrap();
            let pf = PlacedFeature::from_ref(data, Some(&configured), raw, id)?;
            placed.insert(id.to_string(), pf);
        }
        Ok(Self {
            placed,
            configured,
            biome_features,
            meta,
        })
    }

    pub fn biome_features(&self) -> &BiomeFeatures {
        &self.biome_features
    }

    pub fn placed(&self, id: &str) -> Option<&Arc<PlacedFeature>> {
        self.placed.get(id)
    }

    /// Resolves a `Holder<PlacedFeature>`-like JSON value at placement time.
    pub fn resolve_placed(
        &self,
        data: &VanillaData,
        v: &Value,
        id_hint: &str,
    ) -> Option<Arc<PlacedFeature>> {
        if let Some(s) = v.as_str() {
            return self.placed.get(s).cloned();
        }
        PlacedFeature::from_ref(data, Some(&self.configured), v, id_hint).ok()
    }
}
