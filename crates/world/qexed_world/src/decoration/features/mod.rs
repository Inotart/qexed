//! Configured features, placed features and the feature registry.

pub mod cave_features;
pub mod column;
pub mod end_features;
pub mod geode;
pub mod misc_features;
pub mod ore;
pub mod overworld;
pub mod pile_spring_disk;
pub mod selector;
pub mod simple;
pub mod speleothem;
pub mod template;
pub mod tree;
pub mod vegetation_features;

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
    RandomNeighborSpread(overworld::RandomNeighborSpreadConfig),
    Geode(geode::GeodeConfig),
    EndIsland,
    EndSpike(end_features::EndSpikeConfig),
    EndPlatform,
    EndGateway(end_features::EndGatewayConfig),
    ChorusPlant,
    VoidStartPlatform,
    Delta(cave_features::DeltaConfig),
    Spike(cave_features::SpikeConfig),
    BlueIce,
    Iceberg(cave_features::IcebergConfig),
    SpeleothemCluster(cave_features::SpeleothemClusterConfig),
    LargeSpeleothem(cave_features::LargeSpeleothemConfig),
    Crevasse(cave_features::CrevasseConfig),
    VegetationPatch(vegetation_features::VegetationPatchConfig),
    WaterloggedVegetationPatch(vegetation_features::VegetationPatchConfig),
    Vines,
    Fossil(vegetation_features::FossilConfig),
    Bamboo(vegetation_features::BambooConfig),
    HugeFungus(vegetation_features::HugeFungusConfig),
    HugeBrownMushroom(vegetation_features::HugeMushroomConfig),
    HugeRedMushroom(vegetation_features::HugeMushroomConfig),
    RootSystem(vegetation_features::RootSystemConfig),
    UnderwaterMagma(overworld::UnderwaterMagmaConfig),
    MultifaceGrowth(overworld::MultifaceGrowthConfig),
    Template(template::TemplateConfig),
    Speleothem(speleothem::SpeleothemConfig),
    BonusChest(misc_features::BonusChestConfig),
    EndPodium(misc_features::EndPodiumConfig),
    FallenTree(misc_features::FallenTreeConfig),
    Unsupported,
    Invalid(String),
}

#[cfg(test)]
struct FeatGuard {
    t0: Option<std::time::Instant>,
    idx: usize,
}
#[cfg(test)]
impl Drop for FeatGuard {
    fn drop(&mut self) {
        use crate::decoration::placement::prof;
        prof::add(&prof::FEAT_NS[self.idx], self.t0);
    }
}

fn feature_debug() -> bool {
    static DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEBUG.get_or_init(|| std::env::var_os("QEXED_FEATURE_DEBUG").is_some())
}

/// Resolves a block state string for built-in features.
/// Cached per data root: the same 7 literal strings were being parsed into
/// `Vec<(&str,&str)>` + canonical-key `String` + HashMap lookup on every call.
fn builtin_state(data: &VanillaData, name: &'static str) -> u32 {
    #[cfg(test)]
    let t = crate::decoration::placement::prof::start();
    #[cfg(test)]
    crate::decoration::placement::prof::inc(
        &crate::decoration::placement::prof::STATE_LOOKUP_CALLS,
    );
    static CACHE: std::sync::OnceLock<(
        std::path::PathBuf,
        std::collections::HashMap<&'static str, u32>,
    )> = std::sync::OnceLock::new();
    const BUILTIN_STATE_NAMES: [&str; 9] = [
        "minecraft:cave_air",
        "minecraft:ice",
        "minecraft:water[level=0]",
        "minecraft:air",
        "minecraft:cobblestone",
        "minecraft:mossy_cobblestone",
        "minecraft:chest",
        "minecraft:spawner",
        "minecraft:magma_block",
    ];
    let s = if let Some((root, map)) = CACHE.get()
        && root == &data.root
    {
        map.get(name).copied().unwrap_or(0)
    } else {
        let state = data.blocks.state_from_string(name).unwrap_or(0);
        CACHE.get_or_init(|| {
            let mut map = std::collections::HashMap::new();
            for &n in &BUILTIN_STATE_NAMES {
                if let Some(id) = data.blocks.state_from_string(n) {
                    map.insert(n, id);
                }
            }
            (data.root.clone(), map)
        });
        state
    };
    #[cfg(test)]
    crate::decoration::placement::prof::add(
        &crate::decoration::placement::prof::STATE_LOOKUP_NS,
        t,
    );
    s
}

/// Pre-resolved `Holder<PlacedFeature>` references for selector features,
/// built once during `FeatureRegistry::load` so placement never re-parses
/// inline JSON objects or looks up string ids in the registry HashMap.
#[derive(Debug, Default)]
pub struct CompiledSelector {
    pub features: Vec<Option<Arc<PlacedFeature>>>,
    pub chances: Vec<f32>,
    pub weights: Vec<i32>,
    pub default: Option<Arc<PlacedFeature>>,
    pub feature_true: Option<Arc<PlacedFeature>>,
    pub feature_false: Option<Arc<PlacedFeature>>,
    pub total_weight: i32,
}

/// A configured feature.
#[derive(Debug)]
pub struct Feature {
    pub type_name: String,
    pub config: Value,
    parsed: OnceLock<ParsedFeature>,
    compiled: OnceLock<CompiledSelector>,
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
            compiled: OnceLock::new(),
        })
    }

    pub fn parsed(&self) -> &ParsedFeature {
        self.parsed.get().expect("parsed at construction")
    }

    /// Builds the pre-resolved selector table once the full `PlacedFeature`
    /// registry is available. Uses the exact same `resolve_placed` calls and
    /// id hints as the previous runtime resolution path.
    pub fn precompile_selectors(&self, data: &VanillaData, reg: &FeatureRegistry) {
        if self.compiled.get().is_some() {
            return;
        }
        let compiled = match self.parsed() {
            ParsedFeature::RandomSelector { features, default } => CompiledSelector {
                features: features
                    .iter()
                    .enumerate()
                    .map(|(i, (f, _))| reg.resolve_placed(data, f, &format!("random_selector#{i}")))
                    .collect(),
                default: reg.resolve_placed(data, default, "random_selector#default"),
                chances: features.iter().map(|(_, chance)| *chance).collect(),
                ..Default::default()
            },
            ParsedFeature::SimpleRandomSelector { features } => CompiledSelector {
                features: features
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        reg.resolve_placed(data, f, &format!("simple_random_selector#{i}"))
                    })
                    .collect(),
                ..Default::default()
            },
            ParsedFeature::WeightedRandomSelector { entries } => CompiledSelector {
                features: entries
                    .iter()
                    .enumerate()
                    .map(|(i, (v, _))| {
                        reg.resolve_placed(data, v, &format!("weighted_random_selector#{i}"))
                    })
                    .collect(),
                total_weight: entries.iter().map(|(_, w)| *w).sum(),
                weights: entries.iter().map(|(_, w)| *w).collect(),
                ..Default::default()
            },
            ParsedFeature::Sequence { features } => CompiledSelector {
                features: features
                    .iter()
                    .enumerate()
                    .map(|(i, f)| reg.resolve_placed(data, f, &format!("sequence#{i}")))
                    .collect(),
                ..Default::default()
            },
            ParsedFeature::RandomBooleanSelector {
                feature_true,
                feature_false,
            } => CompiledSelector {
                feature_true: reg.resolve_placed(data, feature_true, "random_boolean_selector"),
                feature_false: reg.resolve_placed(data, feature_false, "random_boolean_selector"),
                ..Default::default()
            },
            _ => return,
        };
        let _ = self.compiled.set(compiled);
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
        #[cfg(test)]
        let _fguard = {
            use crate::decoration::placement::prof;
            let idx = prof::feat_index(&self.type_name);
            prof::inc(&prof::FEAT_CALLS[idx]);
            FeatGuard {
                t0: prof::start(),
                idx,
            }
        };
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
                if let Some(c) = self.compiled.get() {
                    selector::place_random_selector_compiled(c, level, reg, random, x, y, z)
                } else {
                    selector::place_random_selector(features, default, level, reg, random, x, y, z)
                }
            }
            ParsedFeature::SimpleRandomSelector { features } => {
                if let Some(c) = self.compiled.get() {
                    selector::place_simple_random_selector_compiled(c, level, reg, random, x, y, z)
                } else {
                    selector::place_simple_random_selector(features, level, reg, random, x, y, z)
                }
            }
            ParsedFeature::WeightedRandomSelector { entries } => {
                if let Some(c) = self.compiled.get() {
                    selector::place_weighted_random_selector_compiled(
                        c, level, reg, random, x, y, z,
                    )
                } else {
                    selector::place_weighted_random_selector(entries, level, reg, random, x, y, z)
                }
            }
            ParsedFeature::Sequence { features } => {
                if let Some(c) = self.compiled.get() {
                    selector::place_sequence_compiled(c, level, reg, random, x, y, z)
                } else {
                    selector::place_sequence(features, level, reg, random, x, y, z)
                }
            }
            ParsedFeature::RandomBooleanSelector {
                feature_true,
                feature_false,
            } => {
                if let Some(c) = self.compiled.get() {
                    selector::place_random_boolean_selector_compiled(c, level, reg, random, x, y, z)
                } else {
                    selector::place_random_boolean_selector(
                        feature_true,
                        feature_false,
                        level,
                        reg,
                        random,
                        x,
                        y,
                        z,
                    )
                }
            }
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
                let cave_air = builtin_state(level.data(), "minecraft:cave_air");
                let ice = builtin_state(level.data(), "minecraft:ice");
                overworld::place_lake(level, random, (x, y, z), cfg, cave_air, ice)
            }
            ParsedFeature::FreezeTopLayer => {
                let water = builtin_state(level.data(), "minecraft:water[level=0]");
                let ice = builtin_state(level.data(), "minecraft:ice");
                overworld::place_freeze_top_layer(level, (x, y, z), water, ice)
            }
            ParsedFeature::MonsterRoom => {
                let (air, cobble, mossy, chest, spawner) = {
                    let data = level.data();
                    (
                        builtin_state(data, "minecraft:air"),
                        builtin_state(data, "minecraft:cobblestone"),
                        builtin_state(data, "minecraft:mossy_cobblestone"),
                        builtin_state(data, "minecraft:chest"),
                        builtin_state(data, "minecraft:spawner"),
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
            ParsedFeature::RandomNeighborSpread(cfg) => {
                overworld::place_random_neighbor_spread(level, random, (x, y, z), cfg)
            }
            ParsedFeature::UnderwaterMagma(cfg) => {
                let magma_block = builtin_state(level.data(), "minecraft:magma_block");
                overworld::place_underwater_magma(level, random, (x, y, z), cfg, magma_block)
            }
            ParsedFeature::MultifaceGrowth(cfg) => {
                overworld::place_multiface_growth(level, random, (x, y, z), cfg)
            }
            ParsedFeature::Template(cfg) => template::place_template(level, random, (x, y, z), cfg),
            ParsedFeature::Speleothem(cfg) => {
                speleothem::place_speleothem(level, random, (x, y, z), cfg)
            }
            ParsedFeature::Geode(cfg) => {
                let seed = level.seed();
                geode::place_geode(level, random, (x, y, z), cfg, seed)
            }
            ParsedFeature::EndIsland => end_features::place_end_island(
                level,
                random,
                (x, y, z),
                &end_features::EndIslandConfig,
            ),
            ParsedFeature::EndSpike(cfg) => {
                let seed = level.seed();
                end_features::place_end_spike(level, random, (x, y, z), cfg, seed)
            }
            ParsedFeature::EndPlatform => {
                end_features::place_end_platform(level, (x, y, z), &end_features::EndPlatformConfig)
            }
            ParsedFeature::EndGateway(cfg) => {
                end_features::place_end_gateway(level, random, (x, y, z), cfg)
            }
            ParsedFeature::ChorusPlant => end_features::place_chorus_plant(
                level,
                random,
                (x, y, z),
                &end_features::ChorusPlantConfig,
            ),
            ParsedFeature::VoidStartPlatform => end_features::place_void_start_platform(
                level,
                random,
                (x, y, z),
                &end_features::VoidStartPlatformConfig,
            ),
            ParsedFeature::Delta(cfg) => {
                cave_features::place_delta_feature(level, random, (x, y, z), cfg)
            }
            ParsedFeature::Spike(cfg) => cave_features::place_spike(level, random, (x, y, z), cfg),
            ParsedFeature::BlueIce => cave_features::place_blue_ice(
                level,
                random,
                (x, y, z),
                &cave_features::BlueIceConfig,
            ),
            ParsedFeature::Iceberg(cfg) => {
                cave_features::place_iceberg(level, random, (x, y, z), cfg)
            }
            ParsedFeature::SpeleothemCluster(cfg) => {
                cave_features::place_speleothem_cluster(level, random, (x, y, z), cfg)
            }
            ParsedFeature::LargeSpeleothem(cfg) => {
                cave_features::place_large_speleothem(level, random, (x, y, z), cfg)
            }
            ParsedFeature::Crevasse(cfg) => {
                cave_features::place_crevasse(level, random, (x, y, z), cfg)
            }
            ParsedFeature::VegetationPatch(cfg) => {
                vegetation_features::place_vegetation_patch(level, reg, random, (x, y, z), cfg)
            }
            ParsedFeature::WaterloggedVegetationPatch(cfg) => {
                vegetation_features::place_waterlogged_vegetation_patch(
                    level,
                    reg,
                    random,
                    (x, y, z),
                    cfg,
                )
            }
            ParsedFeature::Vines => vegetation_features::place_vines(level, (x, y, z)),
            ParsedFeature::Fossil(cfg) => {
                vegetation_features::place_fossil(level, random, (x, y, z), cfg)
            }
            ParsedFeature::Bamboo(cfg) => {
                vegetation_features::place_bamboo(level, random, (x, y, z), cfg)
            }
            ParsedFeature::HugeFungus(cfg) => {
                vegetation_features::place_huge_fungus(level, random, (x, y, z), cfg)
            }
            ParsedFeature::HugeBrownMushroom(cfg) => {
                vegetation_features::place_huge_brown_mushroom(level, random, (x, y, z), cfg)
            }
            ParsedFeature::HugeRedMushroom(cfg) => {
                vegetation_features::place_huge_red_mushroom(level, random, (x, y, z), cfg)
            }
            ParsedFeature::RootSystem(cfg) => {
                vegetation_features::place_root_system(level, reg, random, (x, y, z), cfg)
            }
            ParsedFeature::BonusChest(cfg) => {
                misc_features::place_bonus_chest(level, random, (x, y, z), cfg)
            }
            ParsedFeature::EndPodium(cfg) => misc_features::place_end_podium(level, (x, y, z), cfg),
            ParsedFeature::FallenTree(cfg) => {
                misc_features::place_fallen_tree(level, random, (x, y, z), cfg)
            }
            ParsedFeature::Unsupported => {
                if feature_debug() {
                    log::info!(
                        "feature {} type {} unsupported",
                        self.type_name,
                        self.type_name
                    );
                }
                false
            }
            ParsedFeature::Invalid(msg) => {
                if feature_debug() {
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
        "geode" => geode::parse_geode(data, config).map(ParsedFeature::Geode),
        "end_island" => {
            end_features::parse_end_island(data, config).map(|_| ParsedFeature::EndIsland)
        }
        "end_spike" => end_features::parse_end_spike(data, config).map(ParsedFeature::EndSpike),
        "end_platform" => {
            end_features::parse_end_platform(data, config).map(|_| ParsedFeature::EndPlatform)
        }
        "end_gateway" => {
            end_features::parse_end_gateway(data, config).map(ParsedFeature::EndGateway)
        }
        "chorus_plant" => {
            end_features::parse_chorus_plant(data, config).map(|_| ParsedFeature::ChorusPlant)
        }
        "void_start_platform" => end_features::parse_void_start_platform(data, config)
            .map(|_| ParsedFeature::VoidStartPlatform),
        "delta_feature" => {
            cave_features::parse_delta_feature(data, config).map(ParsedFeature::Delta)
        }
        "spike" => cave_features::parse_spike(data, config).map(ParsedFeature::Spike),
        "blue_ice" => cave_features::parse_blue_ice(data, config).map(|_| ParsedFeature::BlueIce),
        "iceberg" => cave_features::parse_iceberg(data, config).map(ParsedFeature::Iceberg),
        "speleothem_cluster" => cave_features::parse_speleothem_cluster(data, config)
            .map(ParsedFeature::SpeleothemCluster),
        "large_speleothem" => {
            cave_features::parse_large_speleothem(data, config).map(ParsedFeature::LargeSpeleothem)
        }
        "crevasse" => cave_features::parse_crevasse(data, config).map(ParsedFeature::Crevasse),
        "vegetation_patch" => vegetation_features::parse_vegetation_patch(data, config)
            .map(ParsedFeature::VegetationPatch),
        "waterlogged_vegetation_patch" => {
            vegetation_features::parse_waterlogged_vegetation_patch(data, config)
                .map(ParsedFeature::WaterloggedVegetationPatch)
        }
        "vines" => vegetation_features::parse_vines(data, config).map(|_| ParsedFeature::Vines),
        "fossil" => vegetation_features::parse_fossil(data, config).map(ParsedFeature::Fossil),
        "bamboo" => vegetation_features::parse_bamboo(data, config).map(ParsedFeature::Bamboo),
        "huge_fungus" => {
            vegetation_features::parse_huge_fungus(data, config).map(ParsedFeature::HugeFungus)
        }
        "huge_brown_mushroom" => vegetation_features::parse_huge_brown_mushroom(data, config)
            .map(ParsedFeature::HugeBrownMushroom),
        "huge_red_mushroom" => vegetation_features::parse_huge_red_mushroom(data, config)
            .map(ParsedFeature::HugeRedMushroom),
        "root_system" => {
            vegetation_features::parse_root_system(data, config).map(ParsedFeature::RootSystem)
        }

        "random_neighbor_spread" => overworld::parse_random_neighbor_spread(data, config)
            .map(ParsedFeature::RandomNeighborSpread),
        "underwater_magma" => {
            overworld::parse_underwater_magma(config).map(ParsedFeature::UnderwaterMagma)
        }
        "multiface_growth" => {
            overworld::parse_multiface_growth(data, config).map(ParsedFeature::MultifaceGrowth)
        }
        "template" => template::parse_template(data, config).map(ParsedFeature::Template),
        "speleothem" => speleothem::parse_speleothem(data, config).map(ParsedFeature::Speleothem),
        "bonus_chest" => {
            misc_features::parse_bonus_chest(data, config).map(ParsedFeature::BonusChest)
        }
        "end_podium" => misc_features::parse_end_podium(data, config).map(ParsedFeature::EndPodium),
        "fallen_tree" => {
            misc_features::parse_fallen_tree(data, config).map(ParsedFeature::FallenTree)
        }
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

/// Dense per-biome placed-feature index (`HashMap<biome, sorted Vec<feature_idx>>`).
/// Equivalent to `BiomeFeatures::has_feature` but replaces ~40 string comparisons
/// with one HashMap lookup + binary search over `u32` indices.
#[derive(Debug, Default)]
pub struct BiomeFeatureIndex {
    features_by_biome: HashMap<String, Vec<u32>>,
}

impl BiomeFeatureIndex {
    pub fn has_feature(&self, biome: &str, feature_idx: u32) -> bool {
        self.features_by_biome
            .get(biome)
            .is_some_and(|v| v.binary_search(&feature_idx).is_ok())
    }
}

#[derive(Debug)]
pub struct FeatureRegistry {
    pub placed: HashMap<String, Arc<PlacedFeature>>,
    pub configured: HashMap<String, Arc<Feature>>,
    pub biome_features: BiomeFeatures,
    pub meta: WorldgenMeta,
    /// Dense id index for `PlacedFeature::id` (used by `PlacementModifier::Biome`).
    pub feature_indices: HashMap<String, u32>,
    pub biome_feature_index: BiomeFeatureIndex,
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
        let mut feature_indices = HashMap::with_capacity(placed.len());
        for (i, id) in placed.keys().enumerate() {
            feature_indices.insert(id.clone(), i as u32);
        }
        let mut features_by_biome = HashMap::new();
        for id in data.ids("biome") {
            if let Some(raw) = data.raw("biome", id)
                && let Some(feats) = raw.get("features").and_then(Value::as_array)
            {
                let mut list = Vec::new();
                for step in feats {
                    if let Some(arr) = step.as_array() {
                        for f in arr {
                            let s = f.as_str().or_else(|| f.get("id").and_then(Value::as_str));
                            if let Some(&idx) = s.and_then(|s| feature_indices.get(s)) {
                                list.push(idx);
                            }
                        }
                    }
                }
                list.sort_unstable();
                list.dedup();
                features_by_biome.insert(id.to_string(), list);
            }
        }
        let reg = Self {
            placed,
            configured,
            biome_features,
            meta,
            feature_indices,
            biome_feature_index: BiomeFeatureIndex { features_by_biome },
        };
        // Pre-resolve selector references (including inline JSON objects) now
        // that the entire placed feature registry is known.
        for f in reg.configured.values() {
            f.precompile_selectors(data, &reg);
        }
        for pf in reg.placed.values() {
            pf.feature.precompile_selectors(data, &reg);
        }
        Ok(reg)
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
