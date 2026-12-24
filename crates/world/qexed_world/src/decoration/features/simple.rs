//! `simple_block` feature.

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::features::ParsedFeature;
use crate::decoration::level_view::LevelView;
use crate::decoration::predicates::{can_survive, parse_state_json};
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::WorldResult;
use crate::noise::random::WorldgenRandom;

pub fn parse(data: &VanillaData, config: &Value) -> WorldResult<ParsedFeature> {
    let provider =
        BlockStateProvider::from_json(data, config.get("to_place").unwrap_or(&Value::Null))?;
    Ok(ParsedFeature::SimpleBlock { provider })
}

pub fn place_simple_block(
    provider: &BlockStateProvider,
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let data = level.data();
    let Some(state) = provider.get_optional_state(level, random, x, y, z) else {
        return false;
    };
    if !can_survive(data, state, level, x, y, z) {
        return false;
    }
    let class = data.blocks.class_name(state).to_string();
    if class == "DoublePlantBlock" || class == "TallFlowerBlock" || class == "TallSeagrassBlock" {
        let above = level.get_block(x, y + 1, z);
        if !data.blocks.is_air(above)
            && (!same_fluid(data, state, above) || !data.blocks.can_be_replaced(above))
        {
            return false;
        }
        // DoublePlantBlock.placeAt(level, state, pos, 2)
        let lower = data.blocks.with_property(state, "half", "lower");
        let upper = data.blocks.with_property(state, "half", "upper");
        let lower = copy_waterlogged(data, level, x, y, z, lower);
        let upper = copy_waterlogged(data, level, x, y + 1, z, upper);
        level.set_block(x, y, z, lower);
        level.set_block(x, y + 1, z, upper);
    } else if class == "MossyCarpetBlock" {
        crate::decoration::block_updates::mossy_carpet_place_at(level, random, x, y, z);
    } else {
        level.set_block(x, y, z, state);
    }
    true
}

fn same_fluid(data: &crate::data::VanillaData, a: u32, b: u32) -> bool {
    crate::decoration::level_view::fluid_id_of_state(data, a)
        == crate::decoration::level_view::fluid_id_of_state(data, b)
}

fn copy_waterlogged(
    data: &crate::data::VanillaData,
    level: &dyn LevelView,
    x: i32,
    y: i32,
    z: i32,
    state: u32,
) -> u32 {
    if data.blocks.prop_str(state, "waterlogged").is_some() {
        let w = if level.is_water_at(x, y, z) {
            "true"
        } else {
            "false"
        };
        data.blocks.with_property(state, "waterlogged", w)
    } else {
        state
    }
}

/// Helper used by other features to parse a state value that is either a
/// block-state string or an inline `{id, properties}` object.
pub fn state_of(data: &crate::data::VanillaData, v: &Value) -> Option<u32> {
    parse_state_json(data, v).ok()
}
