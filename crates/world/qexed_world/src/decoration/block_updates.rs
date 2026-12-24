//! Block `updateShape` behaviours needed by tree placement and structure
//! template placement (`updateShapeAtEdge`).

use crate::data::VanillaData;
use crate::decoration::direction::{Direction, HORIZONTAL};
use crate::decoration::level_view::LevelView;
use crate::noise::random::WorldgenRandom;

pub fn air_state(data: &VanillaData) -> u32 {
    data.blocks.default_state("minecraft:air").unwrap_or(0)
}

/// `MultifaceBlock.canAttachTo(level, directionTowardsNeighbour, neighbourPos, neighbourState)`.
///
/// Java checks `Block.isFaceFull(blockSupportShape, opp) || Block.isFaceFull(collisionShape, opp)`.
pub fn can_attach_to(data: &VanillaData, dir: Direction, neighbor_state: u32) -> bool {
    let opp = dir.get_opposite().index();
    data.blocks.is_face_sturdy(neighbor_state, opp)
        || data.blocks.collision_full_block(neighbor_state)
}

/// `MultifaceBlock.canAttachTo(level, pos, directionTowardsNeighbour)`.
pub fn can_attach_to_neighbor(
    level: &dyn LevelView,
    x: i32,
    y: i32,
    z: i32,
    dir: Direction,
) -> bool {
    let (nx, ny, nz) = dir.offset(x, y, z);
    let ns = level.get_block(nx, ny, nz);
    can_attach_to(level.data(), dir, ns)
}

fn is_vine(data: &VanillaData, state: u32) -> bool {
    data.blocks.name(state) == "minecraft:vine"
}

fn is_pale_moss_carpet(data: &VanillaData, state: u32) -> bool {
    data.blocks.name(state) == "minecraft:pale_moss_carpet"
}

fn prop_bool(data: &VanillaData, state: u32, key: &str) -> bool {
    data.blocks.prop_bool(state, key).unwrap_or(false)
}

fn prop_str<'a>(data: &'a VanillaData, state: u32, key: &str) -> &'a str {
    data.blocks.prop_str(state, key).unwrap_or("")
}

// ---------------------------------------------------------------------------
// VineBlock
// ---------------------------------------------------------------------------

fn vine_can_support_at_face(level: &dyn LevelView, x: i32, y: i32, z: i32, dir: Direction) -> bool {
    let data = level.data();
    if dir == Direction::Down {
        return false;
    }
    if can_attach_to_neighbor(level, x, y, z, dir) {
        return true;
    }
    if dir.axis() == crate::decoration::direction::Axis::Y {
        return false;
    }
    let above = level.get_block(x, y + 1, z);
    is_vine(data, above) && prop_bool(data, above, dir.name())
}

fn vine_get_updated_state(level: &dyn LevelView, state: u32, x: i32, y: i32, z: i32) -> u32 {
    let data = level.data();
    let mut st = state;
    if prop_bool(data, st, "up") {
        let above_state = level.get_block(x, y + 1, z);
        let acc = can_attach_to(data, Direction::Down, above_state);
        st = data
            .blocks
            .with_property(st, "up", if acc { "true" } else { "false" });
    }
    for dir in HORIZONTAL {
        let prop = dir.name();
        if prop_bool(data, st, prop) {
            let mut can_support = vine_can_support_at_face(level, x, y, z, dir);
            if !can_support {
                let above_state = level.get_block(x, y + 1, z);
                can_support = is_vine(data, above_state) && prop_bool(data, above_state, prop);
            }
            st = data
                .blocks
                .with_property(st, prop, if can_support { "true" } else { "false" });
        }
    }
    st
}

fn vine_has_faces(data: &VanillaData, state: u32) -> bool {
    ["up", "north", "east", "south", "west"]
        .iter()
        .any(|p| prop_bool(data, state, p))
}

fn vine_update_shape(
    level: &dyn LevelView,
    state: u32,
    x: i32,
    y: i32,
    z: i32,
    dir: Direction,
) -> u32 {
    let data = level.data();
    if dir == Direction::Down {
        return state;
    }
    let updated = vine_get_updated_state(level, state, x, y, z);
    if !vine_has_faces(data, updated) {
        air_state(data)
    } else {
        updated
    }
}

// ---------------------------------------------------------------------------
// MultifaceBlock (glow lichen, sculk vein)
// ---------------------------------------------------------------------------

fn multiface_has_face(data: &VanillaData, state: u32, dir: Direction) -> bool {
    prop_bool(data, state, dir.name())
}

fn multiface_has_any_face(data: &VanillaData, state: u32) -> bool {
    crate::decoration::direction::DIRECTIONS
        .iter()
        .any(|d| multiface_has_face(data, state, *d))
}

fn multiface_update_shape(
    level: &dyn LevelView,
    state: u32,
    dir: Direction,
    neighbor_state: u32,
) -> u32 {
    let data = level.data();
    if !multiface_has_any_face(data, state) {
        return air_state(data);
    }
    if multiface_has_face(data, state, dir) && !can_attach_to(data, dir, neighbor_state) {
        let new_state = data.blocks.with_property(state, dir.name(), "false");
        if multiface_has_any_face(data, new_state) {
            new_state
        } else {
            air_state(data)
        }
    } else {
        state
    }
}

// ---------------------------------------------------------------------------
// MossyCarpetBlock (pale moss carpet)
// ---------------------------------------------------------------------------

fn mossy_carpet_can_survive(data: &VanillaData, state: u32, below_state: u32) -> bool {
    if prop_bool(data, state, "bottom") {
        !data.blocks.is_air(below_state)
    } else {
        is_pale_moss_carpet(data, below_state) && prop_bool(data, below_state, "bottom")
    }
}

fn mossy_carpet_has_faces(data: &VanillaData, state: u32) -> bool {
    if prop_bool(data, state, "bottom") {
        return true;
    }
    HORIZONTAL
        .iter()
        .any(|d| prop_str(data, state, d.name()) != "none")
}

fn mossy_carpet_can_support_at_face(
    level: &dyn LevelView,
    x: i32,
    y: i32,
    z: i32,
    dir: Direction,
) -> bool {
    dir != Direction::Up && can_attach_to_neighbor(level, x, y, z, dir)
}

fn mossy_carpet_get_updated_state(
    level: &dyn LevelView,
    state: u32,
    x: i32,
    y: i32,
    z: i32,
    create_sides: bool,
) -> u32 {
    let data = level.data();
    let mut st = state;
    let base = prop_bool(data, st, "bottom");
    let create_sides = create_sides || base;
    let mut above_state: Option<u32> = None;
    let mut below_state: Option<u32> = None;
    for dir in HORIZONTAL {
        let prop = dir.name();
        let can_support = mossy_carpet_can_support_at_face(level, x, y, z, dir);
        let mut side: &str = if can_support {
            if create_sides {
                "low"
            } else {
                prop_str(data, st, prop)
            }
        } else {
            "none"
        };
        if side == "low" {
            let above = *above_state.get_or_insert_with(|| level.get_block(x, y + 1, z));
            if is_pale_moss_carpet(data, above)
                && prop_str(data, above, prop) != "none"
                && !prop_bool(data, above, "bottom")
            {
                side = "tall";
            }
            if !base {
                let below = *below_state.get_or_insert_with(|| level.get_block(x, y - 1, z));
                if is_pale_moss_carpet(data, below) && prop_str(data, below, prop) == "none" {
                    side = "none";
                }
            }
        }
        st = data.blocks.with_property(st, prop, side);
    }
    st
}

fn mossy_carpet_update_shape(level: &dyn LevelView, state: u32, x: i32, y: i32, z: i32) -> u32 {
    let data = level.data();
    let below = level.get_block(x, y - 1, z);
    if !mossy_carpet_can_survive(data, state, below) {
        return air_state(data);
    }
    let updated = mossy_carpet_get_updated_state(level, state, x, y, z, false);
    if !mossy_carpet_has_faces(data, updated) {
        air_state(data)
    } else {
        updated
    }
}

fn mossy_carpet_create_topper_with_side_chance(
    level: &dyn LevelView,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) -> u32 {
    let data = level.data();
    let above_prev = level.get_block(x, y + 1, z);
    let is_carpet_above = is_pale_moss_carpet(data, above_prev);
    let above_is_base_carpet = is_carpet_above && prop_bool(data, above_prev, "bottom");
    let can_place =
        if !above_is_base_carpet && (is_carpet_above || data.blocks.can_be_replaced(above_prev)) {
            let default_carpet = data
                .blocks
                .default_state("minecraft:pale_moss_carpet")
                .unwrap_or(0);
            let no_base = data.blocks.with_property(default_carpet, "bottom", "false");
            let mut above_state = mossy_carpet_get_updated_state(level, no_base, x, y + 1, z, true);
            for dir in HORIZONTAL {
                let prop = dir.name();
                if prop_str(data, above_state, prop) != "none" && !random.next_bool() {
                    above_state = data.blocks.with_property(above_state, prop, "none");
                }
            }
            if mossy_carpet_has_faces(data, above_state) && above_state != above_prev {
                above_state
            } else {
                air_state(data)
            }
        } else {
            air_state(data)
        };
    can_place
}

/// `MossyCarpetBlock.placeAt(level, pos, random, updateType)`.
pub fn mossy_carpet_place_at(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    x: i32,
    y: i32,
    z: i32,
) {
    let default_carpet = match level
        .data()
        .blocks
        .default_state("minecraft:pale_moss_carpet")
    {
        Some(s) => s,
        None => return,
    };
    let adjusted = mossy_carpet_get_updated_state(level, default_carpet, x, y, z, true);
    level.set_block(x, y, z, adjusted);
    let topper = mossy_carpet_create_topper_with_side_chance(level, random, x, y, z);
    if !level.data().blocks.is_air(topper) {
        level.set_block(x, y + 1, z, topper);
        let updated_bottom = mossy_carpet_get_updated_state(level, adjusted, x, y, z, true);
        level.set_block(x, y, z, updated_bottom);
    }
}

/// Dispatches `BlockState.updateShape(...)`.
#[allow(clippy::too_many_arguments)]
pub fn update_shape(
    level: &dyn LevelView,
    state: u32,
    x: i32,
    y: i32,
    z: i32,
    dir: Direction,
    neighbor_state: u32,
) -> u32 {
    let class = level.data().blocks.class_name(state).to_string();
    match class.as_str() {
        "VineBlock" => vine_update_shape(level, state, x, y, z, dir),
        "GlowLichenBlock" | "SculkVeinBlock" => {
            multiface_update_shape(level, state, dir, neighbor_state)
        }
        "MossyCarpetBlock" => mossy_carpet_update_shape(level, state, x, y, z),
        _ => state,
    }
}
