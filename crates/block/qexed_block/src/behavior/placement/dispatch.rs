//! Exhaustive 134-family dispatch. No wildcard arms: every `PlacementFamily`
//! variant must be handled in all five functions.

use super::*;
use super::helpers::*;
use crate::behavior::placement::PlacementFamily;
use crate::traits::BlockWorldView;

fn survive_center_above<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    can_support_center(world, (pos.0, pos.1 + 1, pos.2), Facing::Down)
}

fn piston_head_survives<W: BlockWorldView>(world: &W, pos: (i32, i32, i32), state: BlockState) -> bool {
    let f = get_facing(state, Prop::Facing);
    let n = BlockState(world.get_state(offset(pos, f.opposite())));
    matches!(n.kind(), BlockKind::Piston | BlockKind::StickyPiston) && get_facing(n, Prop::Facing) == f
}

fn axis_of_value(v: Option<Value>) -> Axis {
    match v {
        Some(Value::X) => Axis::X,
        Some(Value::Z) => Axis::Z,
        _ => Axis::Y,
    }
}

fn mirror_axis(a: Axis, _m: Axis) -> Axis {
    // RotatedPillarBlock / ChainBlock do not override mirror in 26.4.1.
    a
}

fn rotate_16_prop(state: BlockState, prop: Prop, rotation: Rotation) -> BlockState {
    let v = get_int(state, prop);
    set_int(state, prop, rotate_16(v, rotation))
}

fn mirror_16_prop(state: BlockState, prop: Prop, axis: Axis) -> BlockState {
    let v = get_int(state, prop);
    set_int(state, prop, mirror_16(v, axis))
}

fn rotate_rail(state: BlockState, rotation: Rotation) -> BlockState {
    let v = state.get(Prop::Shape).unwrap_or(Value::NorthSouth);
    let v = match (v, rotation) {
        (_, Rotation::None) => v,
        (Value::NorthSouth, Rotation::Clockwise90 | Rotation::Counterclockwise90) => Value::EastWest,
        (Value::EastWest, Rotation::Clockwise90 | Rotation::Counterclockwise90) => Value::NorthSouth,
        (Value::AscendingNorth, Rotation::Clockwise90) => Value::AscendingEast,
        (Value::AscendingNorth, Rotation::Counterclockwise90) => Value::AscendingWest,
        (Value::AscendingSouth, Rotation::Clockwise90) => Value::AscendingWest,
        (Value::AscendingSouth, Rotation::Counterclockwise90) => Value::AscendingEast,
        (Value::AscendingEast, Rotation::Clockwise90) => Value::AscendingSouth,
        (Value::AscendingEast, Rotation::Counterclockwise90) => Value::AscendingNorth,
        (Value::AscendingWest, Rotation::Clockwise90) => Value::AscendingNorth,
        (Value::AscendingWest, Rotation::Counterclockwise90) => Value::AscendingSouth,
        (Value::NorthEast, Rotation::Clockwise90) => Value::SouthEast,
        (Value::NorthEast, Rotation::Clockwise180) => Value::SouthWest,
        (Value::NorthEast, Rotation::Counterclockwise90) => Value::NorthWest,
        (Value::SouthEast, Rotation::Clockwise90) => Value::SouthWest,
        (Value::SouthEast, Rotation::Clockwise180) => Value::NorthWest,
        (Value::SouthEast, Rotation::Counterclockwise90) => Value::NorthEast,
        (Value::SouthWest, Rotation::Clockwise90) => Value::NorthWest,
        (Value::SouthWest, Rotation::Clockwise180) => Value::NorthEast,
        (Value::SouthWest, Rotation::Counterclockwise90) => Value::SouthEast,
        (Value::NorthWest, Rotation::Clockwise90) => Value::NorthEast,
        (Value::NorthWest, Rotation::Clockwise180) => Value::SouthEast,
        (Value::NorthWest, Rotation::Counterclockwise90) => Value::SouthWest,
        (v, Rotation::Clockwise180) => match v {
            Value::AscendingNorth => Value::AscendingSouth,
            Value::AscendingSouth => Value::AscendingNorth,
            Value::AscendingEast => Value::AscendingWest,
            Value::AscendingWest => Value::AscendingEast,
            other => other,
        },
        (v, _) => v,
    };
    state.with(Prop::Shape, v)
}

fn mirror_rail(state: BlockState, axis: Axis) -> BlockState {
    let v = state.get(Prop::Shape).unwrap_or(Value::NorthSouth);
    let v = match (v, axis) {
        (Value::AscendingNorth, Axis::X) => Value::AscendingSouth,
        (Value::AscendingSouth, Axis::X) => Value::AscendingNorth,
        (Value::AscendingEast, Axis::Z) => Value::AscendingWest,
        (Value::AscendingWest, Axis::Z) => Value::AscendingEast,
        (Value::NorthEast, Axis::X) => Value::NorthWest,
        (Value::NorthWest, Axis::X) => Value::NorthEast,
        (Value::SouthEast, Axis::X) => Value::SouthWest,
        (Value::SouthWest, Axis::X) => Value::SouthEast,
        (Value::NorthEast, Axis::Z) => Value::SouthEast,
        (Value::SouthEast, Axis::Z) => Value::NorthEast,
        (Value::NorthWest, Axis::Z) => Value::SouthWest,
        (Value::SouthWest, Axis::Z) => Value::NorthWest,
        (v, _) => v,
    };
    state.with(Prop::Shape, v)
}

fn mirror_stairs(state: BlockState, axis: Axis) -> BlockState {
    let facing = get_facing(state, Prop::Facing);
    let shape = state.get(Prop::Shape).unwrap_or(Value::Straight);
    if axis == Axis::Y {
        return state;
    }
    let flip = matches!((axis, axis_of(facing)), (Axis::X, Axis::Z) | (Axis::Z, Axis::X));
    let new_shape = if flip {
        match shape {
            Value::InnerLeft => Value::InnerRight,
            Value::InnerRight => Value::InnerLeft,
            Value::OuterLeft => Value::OuterRight,
            Value::OuterRight => Value::OuterLeft,
            other => other,
        }
    } else {
        shape
    };
    state.with_facing(mirror_facing(facing, axis)).with(Prop::Shape, new_shape)
}

fn mirror_door(state: BlockState, axis: Axis) -> BlockState {
    if axis == Axis::Y { return state; }
    let facing = get_facing(state, Prop::Facing);
    let hinge = state.get(Prop::Hinge);
    let new_hinge = match hinge {
        Some(Value::Left) => Value::Right,
        _ => Value::Left,
    };
    state.with_facing(rotate_facing(facing, mirror_rotation(facing, axis))).with(Prop::Hinge, new_hinge)
}

fn mirror_chest(state: BlockState, axis: Axis) -> BlockState {
    if axis == Axis::Y { return state; }
    let facing = get_facing(state, Prop::Facing);
    let t = state.get(Prop::Type);
    let new_t = match (axis, axis_of(facing), t) {
        (Axis::X, Axis::Z, Some(Value::Left)) => Value::Right,
        (Axis::X, Axis::Z, Some(Value::Right)) => Value::Left,
        (Axis::Z, Axis::X, Some(Value::Left)) => Value::Right,
        (Axis::Z, Axis::X, Some(Value::Right)) => Value::Left,
        _ => t.unwrap_or(Value::Single),
    };
    state.with_facing(mirror_facing(facing, axis)).with(Prop::Type, new_t)
}

fn rotate_lever_button(state: BlockState, rotation: Rotation) -> BlockState {
    let face = state.get(Prop::Face);
    let facing = get_facing(state, Prop::Facing);
    let nf = if face == Some(Value::Wall) { rotate_facing(facing, rotation) } else { facing };
    state.with_facing(nf)
}

fn mirror_lever_button(state: BlockState, axis: Axis) -> BlockState {
    if axis == Axis::Y { return state; }
    let face = state.get(Prop::Face);
    let facing = get_facing(state, Prop::Facing);
    let nf = if face == Some(Value::Wall) { mirror_facing(facing, axis) } else { facing };
    state.with_facing(nf)
}

fn rotate_bell(state: BlockState, rotation: Rotation) -> BlockState {
    let att = state.get(Prop::Attachment);
    let facing = get_facing(state, Prop::Facing);
    let nf = if att == Some(Value::Wall) { rotate_facing(facing, rotation) } else { facing };
    state.with_facing(nf)
}

fn mirror_bell(state: BlockState, axis: Axis) -> BlockState {
    if axis == Axis::Y { return state; }
    let att = state.get(Prop::Attachment);
    let facing = get_facing(state, Prop::Facing);
    let nf = if att == Some(Value::Wall) { mirror_facing(facing, axis) } else { facing };
    state.with_facing(nf)
}

fn rotate_grindstone(state: BlockState, rotation: Rotation) -> BlockState {
    let face = state.get(Prop::Face);
    let facing = get_facing(state, Prop::Facing);
    let nf = if face == Some(Value::Wall) { rotate_facing(facing, rotation) } else { facing };
    state.with_facing(nf)
}

fn mirror_grindstone(state: BlockState, axis: Axis) -> BlockState {
    if axis == Axis::Y { return state; }
    let face = state.get(Prop::Face);
    let facing = get_facing(state, Prop::Facing);
    let nf = if face == Some(Value::Wall) { mirror_facing(facing, axis) } else { facing };
    state.with_facing(nf)
}

fn mirror_shelf(state: BlockState, axis: Axis) -> BlockState {
    state.with_facing(mirror_facing(get_facing(state, Prop::Facing), axis))
}

fn rotate_dripstone(state: BlockState, rotation: Rotation) -> BlockState {
    // Vertical direction orientation is unaffected by horizontal rotations.
    let _ = rotation;
    state
}

fn mirror_dripstone(state: BlockState, axis: Axis) -> BlockState {
    let _ = axis;
    state
}

fn rotate_fire(state: BlockState, rotation: Rotation) -> BlockState {
    let dirs = [Facing::North, Facing::East, Facing::South, Facing::West];
    let mut out = state;
    for d in dirs {
        let p = side_prop(d);
        let v = state.get(p);
        let nd = rotate_facing(d, rotation);
        if let Some(v) = v { out = out.with(side_prop(nd), v); }
    }
    out
}

fn mirror_fire(state: BlockState, axis: Axis) -> BlockState {
    let dirs = [Facing::North, Facing::East, Facing::South, Facing::West];
    let mut out = state;
    for d in dirs {
        let p = side_prop(d);
        let v = state.get(p);
        let nd = mirror_facing(d, axis);
        if let Some(v) = v { out = out.with(side_prop(nd), v); }
    }
    out
}

fn place_ladder<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let existing = BlockState(world.get_state(offset(pos, ctx.hit_face.opposite())));
    if existing.kind() == state.kind() && get_facing(existing, Prop::Facing) == ctx.hit_face {
        return None;
    }
    for &look in &ctx.nearest_looking_directions() {
        if axis_of(look) == Axis::Y { continue; }
        let cand = waterlogged_from_ctx(state, ctx).with_facing(look.opposite());
        let attached = offset(pos, look.opposite().opposite());
        if is_face_sturdy(world, attached, look.opposite(), SupportType::Full) {
            return Some(cand);
        }
    }
    None
}

fn update_cocoa<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    if direction == get_facing(state, Prop::Facing).opposite()
        && !survive_horizontal_attached(state, world, pos)
    {
        return UpdateResult::broken();
    }
    UpdateResult::UNCHANGED
}

fn survive_bell<W: BlockWorldView>(state: BlockState, world: &W, pos: (i32, i32, i32)) -> bool {
    let attached = match state.get(Prop::Attachment) {
        Some(Value::Floor) => Facing::Down,
        Some(Value::Ceiling) => Facing::Up,
        _ => get_facing(state, Prop::Facing),
    };
    is_face_sturdy(world, offset(pos, attached), attached, SupportType::Full)
}

pub(super) fn placement_for_family<W: BlockWorldView>(f: PlacementFamily, state: BlockState, world: &W, pos: (i32, i32, i32), ctx: &PlacementContext) -> Option<BlockState> {
    match f {
        PlacementFamily::Anvil => Some(state.with_facing(horizontal(ctx.player_facing).clockwise())),
        PlacementFamily::AttachedStem | PlacementFamily::Dispenser | PlacementFamily::EndRod | PlacementFamily::MovingPiston | PlacementFamily::PistonBase
            | PlacementFamily::PistonHead | PlacementFamily::ShulkerBox => place_facing_hit(state, ctx),
        PlacementFamily::AxisPillar | PlacementFamily::Chain => place_axis(state, ctx),
        PlacementFamily::BambooStalk => Some(state.with(Prop::Age, Value::V0).with(Prop::Leaves, Value::V0).with(Prop::Stage, Value::V0)),
        PlacementFamily::Banner | PlacementFamily::HangingSign | PlacementFamily::StandingSign => place_rotatable_16(state, ctx, true),
        PlacementFamily::Barrel => place_barrel(state, ctx),
        PlacementFamily::Bed => place_bed(state, world, pos, ctx),
        PlacementFamily::Beehive => Some(state.with_facing(horizontal(ctx.player_facing)).with(Prop::HoneyLevel, Value::V0)),
        PlacementFamily::Bell => place_bell(state, ctx),
        PlacementFamily::BigDripleaf => place_big_dripleaf(state, ctx),
        PlacementFamily::BigDripleafStem => Some(waterlogged_from_ctx(place_facing_player_opposite(state, ctx).unwrap(), ctx)),
        PlacementFamily::BubbleColumn | PlacementFamily::Carpet | PlacementFamily::ChiseledBookshelf | PlacementFamily::Falling | PlacementFamily::FlowerPot
            | PlacementFamily::Frogspawn | PlacementFamily::Leaves | PlacementFamily::LilyPad | PlacementFamily::LitOnly | PlacementFamily::MossyCarpet
            | PlacementFamily::Plain | PlacementFamily::PlainPlant | PlacementFamily::PowderSnow | PlacementFamily::StructureBlock | PlacementFamily::Target
            | PlacementFamily::Torch => Some(state),
        PlacementFamily::CactusCane | PlacementFamily::ChorusFlower | PlacementFamily::Crop | PlacementFamily::GrowingPlant => Some(set_int(state, Prop::Age, 0)),
        PlacementFamily::Cake => Some(set_int(state, Prop::Bites, 0)),
        PlacementFamily::CalibratedSculkSensor => Some(waterlogged_from_ctx(state, ctx).with_facing(horizontal(ctx.player_facing)).with(Prop::Power, Value::V0)),
        PlacementFamily::Campfire => place_campfire(state, ctx),
        PlacementFamily::Candle => Some(waterlogged_from_ctx(state, ctx).with(Prop::Candles, Value::V1).with_lit(false)),
        PlacementFamily::CarvedPumpkin | PlacementFamily::EnderChest | PlacementFamily::Observer => place_facing_player_opposite(state, ctx),
        PlacementFamily::CaveVines => Some(state.with(Prop::Age, Value::V0).with(Prop::Berries, Value::False)),
        PlacementFamily::CaveVinesPlant => Some(set_bool(state, Prop::Berries, false)),
        PlacementFamily::Chest => place_chest(state, world, pos, ctx),
        PlacementFamily::ChorusPlant | PlacementFamily::Fire | PlacementFamily::HugeMushroom | PlacementFamily::Multiface => Some(update_faces(state, world, pos)),
        PlacementFamily::Cocoa => place_horizontal_attached(state, world, pos, ctx),
        PlacementFamily::CommandBlock => Some(state.with_facing(horizontal(ctx.player_facing)).with(Prop::Conditional, Value::False)),
        PlacementFamily::Comparator => Some(state.with_facing(horizontal(ctx.player_facing)).with(Prop::Mode, Value::Compare).with_powered(false)),
        PlacementFamily::CopperBulb => Some(set_bool(state, Prop::Lit, false)),
        PlacementFamily::CopperGolemStatue => Some(waterlogged_from_ctx(state, ctx).with_facing(horizontal(ctx.player_facing))),
        PlacementFamily::CoralFan | PlacementFamily::CoralPlant | PlacementFamily::HangingRoots | PlacementFamily::WaterloggedPlain => Some(waterlogged_from_ctx(state, ctx)),
        PlacementFamily::CoralWallFan | PlacementFamily::WallBanner | PlacementFamily::WallHangingSign | PlacementFamily::WallSign | PlacementFamily::WallSkull => place_sign(state, world, pos, ctx),
        PlacementFamily::Crafter => Some(state.with(Prop::Triggered, Value::False)),
        PlacementFamily::CreakingHeart => Some(state.with(Prop::Axis, match axis_of(ctx.hit_face) { Axis::X => Value::X, Axis::Y => Value::Y, Axis::Z => Value::Z }).with(Prop::CreakingHeartState, Value::Dormant).with(Prop::Natural, Value::False)),
        PlacementFamily::CrystalCluster => Some(waterlogged_from_ctx(place_facing_hit(state, ctx).unwrap(), ctx)),
        PlacementFamily::DaylightDetector | PlacementFamily::WeightedPressurePlate => Some(set_int(state, Prop::Power, 0)),
        PlacementFamily::DecoratedPot => Some(waterlogged_from_ctx(state, ctx).with_facing(horizontal(ctx.player_facing)).with(Prop::Cracked, Value::False)),
        PlacementFamily::Directional | PlacementFamily::Furnace => place_facing_player(state, ctx),
        PlacementFamily::Door => place_door(state, world, pos, ctx),
        PlacementFamily::DriedGhast => Some(waterlogged_from_ctx(state, ctx).with_facing(horizontal(ctx.player_facing)).with(Prop::Hydration, Value::V0)),
        PlacementFamily::EndPortalFrame => Some(state.with_facing(horizontal(ctx.player_facing).opposite()).with(Prop::Eye, Value::False)),
        PlacementFamily::Farmland => Some(set_int(state, Prop::Moisture, 0)),
        PlacementFamily::Fence => place_cross(state, world, pos, ctx, false),
        PlacementFamily::FenceGate => place_fence_gate(state, world, pos, ctx),
        PlacementFamily::FlowerBed => Some(state.with(Prop::FlowerAmount, Value::V1)),
        PlacementFamily::FluidCauldronComposter => Some(set_int(state, Prop::Level, 0)),
        PlacementFamily::Grindstone => place_grindstone(state, ctx),
        PlacementFamily::HangingMoss => Some(set_bool(state, Prop::Tip, false)),
        PlacementFamily::Hopper => place_hopper(state, ctx),
        PlacementFamily::Icicle | PlacementFamily::PointedDripstone => place_pointed_dripstone(state, world, pos, ctx),
        PlacementFamily::Jigsaw => Some(set_int(state, Prop::Orientation, 0)),
        PlacementFamily::Jukebox => Some(set_bool(state, Prop::HasRecord, false)),
        PlacementFamily::Ladder => place_ladder(state, world, pos, ctx),
        PlacementFamily::Lantern => place_lantern(state, world, pos, ctx),
        PlacementFamily::LeafLitter => Some(state.with_facing(horizontal(ctx.player_facing)).with(Prop::SegmentAmount, Value::V1)),
        PlacementFamily::Lectern => Some(state.with_facing(horizontal(ctx.player_facing)).with(Prop::HasBook, Value::False).with_powered(false)),
        PlacementFamily::LeverButton => place_face_attached(state, world, pos, ctx),
        PlacementFamily::Light => Some(waterlogged_from_ctx(state, ctx).with(Prop::Level, Value::V15)),
        PlacementFamily::LightningRod => Some(waterlogged_from_ctx(place_facing_hit(state, ctx).unwrap(), ctx).with_powered(false)),
        PlacementFamily::MangrovePropagule => Some(waterlogged_from_ctx(state, ctx).with(Prop::Hanging, if ctx.hit_face == Facing::Down { Value::True } else { Value::False }).with(Prop::Age, Value::V0).with(Prop::Stage, Value::V0)),
        PlacementFamily::NoteBlock => Some(state.with_powered(false)),
        PlacementFamily::Pane => place_cross(state, world, pos, ctx, true),
        PlacementFamily::PitcherCrop => Some(state.with(Prop::Age, Value::V0).with(Prop::Half, Value::Lower)),
        PlacementFamily::PoweredRail | PlacementFamily::Rail => place_rail(state, world, pos, ctx),
        PlacementFamily::PressurePlate | PlacementFamily::Tripwire => Some(set_bool(state, Prop::Powered, false)),
        PlacementFamily::RedstoneTorch => Some(set_bool(state, Prop::Lit, true)),
        PlacementFamily::RedstoneWallTorch => place_wall_variant(state, world, pos, ctx, true),
        PlacementFamily::RedstoneWire => Some(redstone_wire_state(state, world, pos)),
        PlacementFamily::Repeater => Some(state.with_facing(horizontal(ctx.player_facing)).with(Prop::Delay, Value::V1).with_powered(false).with(Prop::Locked, Value::False)),
        PlacementFamily::RespawnAnchor => Some(set_int(state, Prop::Charges, 0)),
        PlacementFamily::Sapling => Some(set_int(state, Prop::Stage, 0)),
        PlacementFamily::Scaffolding => place_scaffolding(state, world, pos, ctx),
        PlacementFamily::SculkCatalyst => Some(set_int(state, Prop::Bloom, 0)),
        PlacementFamily::SculkSensor => Some(waterlogged_from_ctx(state, ctx).with(Prop::Power, Value::V0)),
        PlacementFamily::SculkShrieker => Some(waterlogged_from_ctx(state, ctx).with(Prop::CanSummon, Value::True).with(Prop::Shrieking, Value::False)),
        PlacementFamily::SeaPickle => Some(waterlogged_from_ctx(state, ctx).with(Prop::Pickles, Value::V1)),
        PlacementFamily::Shelf => place_shelf(state, world, pos, ctx),
        PlacementFamily::Skull => place_rotatable_16(state, ctx, false),
        PlacementFamily::Slab => place_slab(state, world, pos, ctx),
        PlacementFamily::SmallDripleaf => place_small_dripleaf(state, ctx),
        PlacementFamily::SnifferEgg => Some(set_int(state, Prop::Hatch, 0)),
        PlacementFamily::SnowLayer => Some(state.with(Prop::Layers, Value::V1)),
        PlacementFamily::Snowy => Some(set_bool(state, Prop::Snowy, false)),
        PlacementFamily::Stairs => place_stairs(state, world, pos, ctx),
        PlacementFamily::TallPlant => Some(state.with(Prop::Half, Value::Lower)),
        PlacementFamily::Trapdoor => place_trapdoor(state, world, pos, ctx),
        PlacementFamily::TrialSpawner => Some(state.with(Prop::Ominous, Value::False)),
        PlacementFamily::TripwireHook => Some(state.with_facing(horizontal(ctx.player_facing)).with(Prop::Attached, Value::False).with_powered(false)),
        PlacementFamily::TurtleEgg => Some(state.with(Prop::Eggs, Value::V1).with(Prop::Hatch, Value::V0)),
        PlacementFamily::Vault => Some(state.with_facing(horizontal(ctx.player_facing))),
        PlacementFamily::Vine => place_vine(state, world, pos, ctx),
        PlacementFamily::Wall => place_wall(state, world, pos, ctx),
        PlacementFamily::WallTorch => place_wall_variant(state, world, pos, ctx, false),
    }
}

pub(super) fn survival_for_family<W: BlockWorldView>(f: PlacementFamily, state: BlockState, world: &W, pos: (i32, i32, i32)) -> bool {
    match f {
        PlacementFamily::Anvil | PlacementFamily::AttachedStem | PlacementFamily::AxisPillar | PlacementFamily::Barrel | PlacementFamily::Beehive
            | PlacementFamily::BubbleColumn | PlacementFamily::Cake | PlacementFamily::CalibratedSculkSensor | PlacementFamily::Campfire | PlacementFamily::CarvedPumpkin
            | PlacementFamily::Chain | PlacementFamily::Chest | PlacementFamily::ChiseledBookshelf | PlacementFamily::ChorusFlower | PlacementFamily::CommandBlock
            | PlacementFamily::CopperBulb | PlacementFamily::CopperGolemStatue | PlacementFamily::Crafter | PlacementFamily::CreakingHeart | PlacementFamily::DaylightDetector
            | PlacementFamily::DecoratedPot | PlacementFamily::Directional | PlacementFamily::Dispenser | PlacementFamily::DriedGhast | PlacementFamily::EndPortalFrame
            | PlacementFamily::EndRod | PlacementFamily::EnderChest | PlacementFamily::Falling | PlacementFamily::Farmland | PlacementFamily::Fence
            | PlacementFamily::FenceGate | PlacementFamily::FlowerPot | PlacementFamily::FluidCauldronComposter | PlacementFamily::Frogspawn | PlacementFamily::Furnace
            | PlacementFamily::Hopper | PlacementFamily::Jigsaw | PlacementFamily::Jukebox | PlacementFamily::Leaves | PlacementFamily::Lectern
            | PlacementFamily::Light | PlacementFamily::LightningRod | PlacementFamily::LilyPad | PlacementFamily::LitOnly | PlacementFamily::MovingPiston
            | PlacementFamily::NoteBlock | PlacementFamily::Observer | PlacementFamily::Pane | PlacementFamily::PistonBase | PlacementFamily::PistonHead
            | PlacementFamily::Plain | PlacementFamily::PowderSnow | PlacementFamily::RespawnAnchor | PlacementFamily::SculkCatalyst | PlacementFamily::SculkSensor
            | PlacementFamily::SculkShrieker | PlacementFamily::ShulkerBox | PlacementFamily::Slab | PlacementFamily::Snowy | PlacementFamily::Stairs
            | PlacementFamily::StructureBlock | PlacementFamily::Target | PlacementFamily::Trapdoor | PlacementFamily::TrialSpawner | PlacementFamily::Tripwire
            | PlacementFamily::TripwireHook | PlacementFamily::Vault | PlacementFamily::Wall | PlacementFamily::WaterloggedPlain => true,
        PlacementFamily::BambooStalk | PlacementFamily::BigDripleaf | PlacementFamily::BigDripleafStem | PlacementFamily::CoralFan | PlacementFamily::CoralPlant
            | PlacementFamily::Crop | PlacementFamily::FlowerBed | PlacementFamily::LeafLitter | PlacementFamily::PitcherCrop | PlacementFamily::PlainPlant
            | PlacementFamily::Sapling | PlacementFamily::SeaPickle | PlacementFamily::SmallDripleaf | PlacementFamily::SnifferEgg | PlacementFamily::TurtleEgg => survive_sturdy_below(world, pos),
        PlacementFamily::Banner | PlacementFamily::Candle | PlacementFamily::RedstoneTorch | PlacementFamily::Shelf | PlacementFamily::Skull
            | PlacementFamily::StandingSign | PlacementFamily::Torch => survive_center_below(world, pos),
        PlacementFamily::Bed => survive_bed(state, world, pos),
        PlacementFamily::Bell => survive_bell(state, world, pos),
        PlacementFamily::CactusCane => survive_sturdy_below(world, pos) && !is_solid_side(world, pos, NORTH) && !is_solid_side(world, pos, SOUTH) && !is_solid_side(world, pos, EAST) && !is_solid_side(world, pos, WEST),
        PlacementFamily::Carpet | PlacementFamily::Comparator | PlacementFamily::PressurePlate | PlacementFamily::Repeater | PlacementFamily::SnowLayer
            | PlacementFamily::WeightedPressurePlate => survive_rigid_below(world, pos) || survive_center_below(world, pos),
        PlacementFamily::CaveVines => has_any_face(state) || can_support_center(world, (pos.0, pos.1 + 1, pos.2), Facing::Down),
        PlacementFamily::CaveVinesPlant | PlacementFamily::GrowingPlant | PlacementFamily::HangingMoss | PlacementFamily::HangingRoots | PlacementFamily::HangingSign => can_support_center(world, (pos.0, pos.1 + 1, pos.2), Facing::Down),
        PlacementFamily::ChorusPlant | PlacementFamily::Fire | PlacementFamily::HugeMushroom | PlacementFamily::Multiface => has_any_face(update_faces(state, world, pos)),
        PlacementFamily::Cocoa => survive_horizontal_attached(state, world, pos),
        PlacementFamily::CoralWallFan | PlacementFamily::CrystalCluster | PlacementFamily::RedstoneWallTorch | PlacementFamily::WallBanner | PlacementFamily::WallHangingSign
            | PlacementFamily::WallSign | PlacementFamily::WallSkull | PlacementFamily::WallTorch => survive_wall_attached(state, world, pos),
        PlacementFamily::Door => survive_door(state, world, pos),
        PlacementFamily::Grindstone | PlacementFamily::LeverButton => survive_face_attached(state, world, pos),
        PlacementFamily::Icicle => is_face_sturdy(world, (pos.0, pos.1 + 1, pos.2), Facing::Down, SupportType::Full),
        PlacementFamily::Ladder => can_survive_generic(state, world, pos),
        PlacementFamily::Lantern => if get_bool(state, Prop::Hanging) { can_support_center(world, (pos.0, pos.1 + 1, pos.2), Facing::Down) } else { survive_center_below(world, pos) },
        PlacementFamily::MangrovePropagule => if get_bool(state, Prop::Hanging) { can_support_center(world, (pos.0, pos.1 + 1, pos.2), Facing::Down) } else { survive_sturdy_below(world, pos) },
        PlacementFamily::MossyCarpet => is_face_sturdy(world, (pos.0, pos.1 - 1, pos.2), Facing::Up, SupportType::Full),
        PlacementFamily::PointedDripstone => is_face_sturdy(world, offset(pos, get_facing(state, Prop::VerticalDirection).opposite()), get_facing(state, Prop::VerticalDirection), SupportType::Full),
        PlacementFamily::PoweredRail | PlacementFamily::Rail => survive_rail(world, pos),
        PlacementFamily::RedstoneWire => wire_can_survive_on(world, (pos.0, pos.1 - 1, pos.2), BlockState(world.get_state((pos.0, pos.1 - 1, pos.2)))),
        PlacementFamily::Scaffolding => survive_scaffolding(state, world, pos),
        PlacementFamily::TallPlant => survive_tall_plant(state, world, pos),
        PlacementFamily::Vine => update_faces(state, world, pos) != state,
    }
}

pub(super) fn shape_for_family<W: BlockWorldView>(f: PlacementFamily, state: BlockState, world: &W, pos: (i32, i32, i32), direction: Facing, neighbor_state: BlockState) -> UpdateResult {
    match f {
        PlacementFamily::Anvil | PlacementFamily::AttachedStem | PlacementFamily::AxisPillar | PlacementFamily::Banner | PlacementFamily::Barrel
            | PlacementFamily::Beehive | PlacementFamily::BigDripleaf | PlacementFamily::BigDripleafStem | PlacementFamily::BubbleColumn | PlacementFamily::Cake
            | PlacementFamily::CalibratedSculkSensor | PlacementFamily::Campfire | PlacementFamily::CarvedPumpkin | PlacementFamily::Chain | PlacementFamily::ChiseledBookshelf
            | PlacementFamily::ChorusFlower | PlacementFamily::CommandBlock | PlacementFamily::CopperBulb | PlacementFamily::CopperGolemStatue | PlacementFamily::CoralFan
            | PlacementFamily::CoralPlant | PlacementFamily::Crafter | PlacementFamily::CreakingHeart | PlacementFamily::DaylightDetector | PlacementFamily::DecoratedPot
            | PlacementFamily::Directional | PlacementFamily::Dispenser | PlacementFamily::DriedGhast | PlacementFamily::EndPortalFrame | PlacementFamily::EndRod
            | PlacementFamily::EnderChest | PlacementFamily::Falling | PlacementFamily::Farmland | PlacementFamily::FlowerBed | PlacementFamily::FlowerPot
            | PlacementFamily::FluidCauldronComposter | PlacementFamily::Frogspawn | PlacementFamily::Furnace | PlacementFamily::Hopper | PlacementFamily::Jigsaw
            | PlacementFamily::Jukebox | PlacementFamily::LeafLitter | PlacementFamily::Leaves | PlacementFamily::Lectern | PlacementFamily::Light
            | PlacementFamily::LightningRod | PlacementFamily::LilyPad | PlacementFamily::LitOnly | PlacementFamily::MossyCarpet | PlacementFamily::MovingPiston
            | PlacementFamily::NoteBlock | PlacementFamily::Observer | PlacementFamily::PistonBase | PlacementFamily::Plain | PlacementFamily::PlainPlant
            | PlacementFamily::PowderSnow | PlacementFamily::RespawnAnchor | PlacementFamily::SculkCatalyst | PlacementFamily::SculkSensor | PlacementFamily::SculkShrieker
            | PlacementFamily::ShulkerBox | PlacementFamily::Skull | PlacementFamily::SmallDripleaf | PlacementFamily::Snowy | PlacementFamily::StandingSign
            | PlacementFamily::StructureBlock | PlacementFamily::Target | PlacementFamily::Trapdoor | PlacementFamily::TrialSpawner | PlacementFamily::Tripwire
            | PlacementFamily::Vault | PlacementFamily::WaterloggedPlain => UpdateResult::UNCHANGED,
        PlacementFamily::BambooStalk | PlacementFamily::Bell | PlacementFamily::CactusCane | PlacementFamily::Candle | PlacementFamily::Carpet
            | PlacementFamily::Comparator | PlacementFamily::Crop | PlacementFamily::Grindstone | PlacementFamily::Icicle | PlacementFamily::Lantern
            | PlacementFamily::MangrovePropagule | PlacementFamily::PitcherCrop | PlacementFamily::PointedDripstone | PlacementFamily::PoweredRail | PlacementFamily::PressurePlate
            | PlacementFamily::Rail | PlacementFamily::RedstoneTorch | PlacementFamily::Repeater | PlacementFamily::Sapling | PlacementFamily::SeaPickle
            | PlacementFamily::SnifferEgg | PlacementFamily::SnowLayer | PlacementFamily::Torch | PlacementFamily::TurtleEgg | PlacementFamily::WeightedPressurePlate => break_when_unsupported(state, world, pos, direction),
        PlacementFamily::Bed => if axis_of(direction) == Axis::Y && !survive_bed(state, world, pos) { UpdateResult::broken() } else { UpdateResult::UNCHANGED },
        PlacementFamily::CaveVines | PlacementFamily::CaveVinesPlant | PlacementFamily::GrowingPlant | PlacementFamily::HangingMoss => if direction == Facing::Up && !survive_center_above(world, pos) { UpdateResult::broken() } else { UpdateResult::UNCHANGED },
        PlacementFamily::Chest => update_chest(state, world, pos, direction, neighbor_state),
        PlacementFamily::ChorusPlant | PlacementFamily::Fire => update_multiface(state, world, pos, direction, true),
        PlacementFamily::Cocoa => update_cocoa(state, world, pos, direction),
        PlacementFamily::CoralWallFan | PlacementFamily::CrystalCluster | PlacementFamily::Ladder | PlacementFamily::LeverButton | PlacementFamily::RedstoneWallTorch
            | PlacementFamily::Shelf | PlacementFamily::TripwireHook | PlacementFamily::WallBanner | PlacementFamily::WallHangingSign | PlacementFamily::WallSign
            | PlacementFamily::WallSkull | PlacementFamily::WallTorch => update_wall_attached(state, world, pos, direction),
        PlacementFamily::Door => update_door(state, world, pos, direction),
        PlacementFamily::Fence => update_cross(state, world, pos, direction, false),
        PlacementFamily::FenceGate => update_fence_gate(state, world, pos, direction),
        PlacementFamily::HangingRoots | PlacementFamily::HangingSign => if direction == Facing::Up && !survive_center_above(world, pos) { UpdateResult::broken() } else { water_tick(state) },
        PlacementFamily::HugeMushroom | PlacementFamily::Multiface => update_multiface(state, world, pos, direction, false),
        PlacementFamily::Pane => update_cross(state, world, pos, direction, true),
        PlacementFamily::PistonHead => if direction == get_facing(state, Prop::Facing).opposite() && !piston_head_survives(world, pos, state) { UpdateResult::broken() } else { UpdateResult::UNCHANGED },
        PlacementFamily::RedstoneWire => update_redstone_wire(state, world, pos, direction, neighbor_state),
        PlacementFamily::Scaffolding => update_scaffolding(state, world, pos, direction),
        PlacementFamily::Slab => water_tick(state),
        PlacementFamily::Stairs => update_stairs(state, world, pos, direction),
        PlacementFamily::TallPlant => update_tall_plant(state, world, pos, direction),
        PlacementFamily::Vine => update_vine(state, world, pos, direction),
        PlacementFamily::Wall => update_wall(state, world, pos, direction),
    }
}

pub(super) fn rotate_for_family(f: PlacementFamily, state: BlockState, rotation: Rotation) -> BlockState {
    match f {
        PlacementFamily::Anvil | PlacementFamily::AttachedStem | PlacementFamily::Barrel | PlacementFamily::Bed | PlacementFamily::Beehive
            | PlacementFamily::BigDripleaf | PlacementFamily::BigDripleafStem | PlacementFamily::CalibratedSculkSensor | PlacementFamily::Campfire | PlacementFamily::CarvedPumpkin
            | PlacementFamily::Chest | PlacementFamily::Cocoa | PlacementFamily::CommandBlock | PlacementFamily::Comparator | PlacementFamily::CopperGolemStatue
            | PlacementFamily::CoralWallFan | PlacementFamily::CreakingHeart | PlacementFamily::CrystalCluster | PlacementFamily::DecoratedPot | PlacementFamily::Directional
            | PlacementFamily::Dispenser | PlacementFamily::Door | PlacementFamily::DriedGhast | PlacementFamily::EndPortalFrame | PlacementFamily::EndRod
            | PlacementFamily::EnderChest | PlacementFamily::FenceGate | PlacementFamily::FlowerBed | PlacementFamily::Furnace | PlacementFamily::Hopper
            | PlacementFamily::Ladder | PlacementFamily::LeafLitter | PlacementFamily::Lectern | PlacementFamily::LightningRod | PlacementFamily::MovingPiston
            | PlacementFamily::Observer | PlacementFamily::PistonBase | PlacementFamily::PistonHead | PlacementFamily::RedstoneWallTorch | PlacementFamily::Repeater
            | PlacementFamily::Shelf | PlacementFamily::ShulkerBox | PlacementFamily::SmallDripleaf | PlacementFamily::Stairs | PlacementFamily::Trapdoor
            | PlacementFamily::TripwireHook | PlacementFamily::Vault | PlacementFamily::WallBanner | PlacementFamily::WallHangingSign | PlacementFamily::WallSign
            | PlacementFamily::WallSkull | PlacementFamily::WallTorch | PlacementFamily::WaterloggedPlain => rotate_facing_only(state, rotation),
        PlacementFamily::AxisPillar | PlacementFamily::Chain => state.with(Prop::Axis, match rotate_axis(axis_of_value(state.get(Prop::Axis)), rotation) { Axis::X => Value::X, Axis::Y => Value::Y, Axis::Z => Value::Z }),
        PlacementFamily::BambooStalk | PlacementFamily::BubbleColumn | PlacementFamily::CactusCane | PlacementFamily::Cake | PlacementFamily::Candle
            | PlacementFamily::Carpet | PlacementFamily::CaveVines | PlacementFamily::CaveVinesPlant | PlacementFamily::ChiseledBookshelf | PlacementFamily::ChorusFlower
            | PlacementFamily::CopperBulb | PlacementFamily::CoralFan | PlacementFamily::CoralPlant | PlacementFamily::Crop | PlacementFamily::DaylightDetector
            | PlacementFamily::Falling | PlacementFamily::Farmland | PlacementFamily::FlowerPot | PlacementFamily::FluidCauldronComposter | PlacementFamily::Frogspawn
            | PlacementFamily::GrowingPlant | PlacementFamily::HangingMoss | PlacementFamily::HangingRoots | PlacementFamily::Jukebox | PlacementFamily::Lantern
            | PlacementFamily::Leaves | PlacementFamily::Light | PlacementFamily::LilyPad | PlacementFamily::LitOnly | PlacementFamily::MangrovePropagule
            | PlacementFamily::MossyCarpet | PlacementFamily::NoteBlock | PlacementFamily::PitcherCrop | PlacementFamily::Plain | PlacementFamily::PlainPlant
            | PlacementFamily::PowderSnow | PlacementFamily::PressurePlate | PlacementFamily::RedstoneTorch | PlacementFamily::RespawnAnchor | PlacementFamily::Sapling
            | PlacementFamily::Scaffolding | PlacementFamily::SculkCatalyst | PlacementFamily::SculkSensor | PlacementFamily::SculkShrieker | PlacementFamily::SeaPickle
            | PlacementFamily::Slab | PlacementFamily::SnifferEgg | PlacementFamily::SnowLayer | PlacementFamily::Snowy | PlacementFamily::StructureBlock
            | PlacementFamily::TallPlant | PlacementFamily::Target | PlacementFamily::Torch | PlacementFamily::TrialSpawner | PlacementFamily::TurtleEgg
            | PlacementFamily::WeightedPressurePlate => state,
        PlacementFamily::Banner | PlacementFamily::HangingSign | PlacementFamily::Skull | PlacementFamily::StandingSign => rotate_16_prop(state, Prop::Rotation, rotation),
        PlacementFamily::Bell => rotate_bell(state, rotation),
        PlacementFamily::ChorusPlant | PlacementFamily::Fence | PlacementFamily::HugeMushroom | PlacementFamily::Multiface | PlacementFamily::Pane
            | PlacementFamily::RedstoneWire | PlacementFamily::Tripwire | PlacementFamily::Vine | PlacementFamily::Wall => rotate_side_props(state, rotation),
        PlacementFamily::Crafter | PlacementFamily::Jigsaw => rotate_16_prop(state, Prop::Orientation, rotation),
        PlacementFamily::Fire => rotate_fire(state, rotation),
        PlacementFamily::Grindstone => rotate_grindstone(state, rotation),
        PlacementFamily::Icicle | PlacementFamily::PointedDripstone => rotate_dripstone(state, rotation),
        PlacementFamily::LeverButton => rotate_lever_button(state, rotation),
        PlacementFamily::PoweredRail | PlacementFamily::Rail => rotate_rail(state, rotation),
    }
}

pub(super) fn mirror_for_family(f: PlacementFamily, state: BlockState, axis: Axis) -> BlockState {
    match f {
        PlacementFamily::Anvil | PlacementFamily::AttachedStem | PlacementFamily::Barrel | PlacementFamily::Bed | PlacementFamily::Beehive
            | PlacementFamily::BigDripleaf | PlacementFamily::BigDripleafStem | PlacementFamily::CalibratedSculkSensor | PlacementFamily::Campfire | PlacementFamily::CarvedPumpkin
            | PlacementFamily::Cocoa | PlacementFamily::CommandBlock | PlacementFamily::Comparator | PlacementFamily::CopperGolemStatue | PlacementFamily::CoralWallFan
            | PlacementFamily::CreakingHeart | PlacementFamily::CrystalCluster | PlacementFamily::DecoratedPot | PlacementFamily::Directional | PlacementFamily::Dispenser
            | PlacementFamily::DriedGhast | PlacementFamily::EndPortalFrame | PlacementFamily::EndRod | PlacementFamily::EnderChest | PlacementFamily::FenceGate
            | PlacementFamily::FlowerBed | PlacementFamily::Furnace | PlacementFamily::Hopper | PlacementFamily::Ladder | PlacementFamily::LeafLitter
            | PlacementFamily::Lectern | PlacementFamily::LightningRod | PlacementFamily::MovingPiston | PlacementFamily::Observer | PlacementFamily::PistonBase
            | PlacementFamily::PistonHead | PlacementFamily::RedstoneWallTorch | PlacementFamily::Repeater | PlacementFamily::ShulkerBox | PlacementFamily::SmallDripleaf
            | PlacementFamily::Trapdoor | PlacementFamily::TripwireHook | PlacementFamily::Vault | PlacementFamily::WallBanner | PlacementFamily::WallHangingSign
            | PlacementFamily::WallSign | PlacementFamily::WallSkull | PlacementFamily::WallTorch | PlacementFamily::WaterloggedPlain => mirror_facing_only(state, axis),
        PlacementFamily::AxisPillar | PlacementFamily::Chain => state.with(Prop::Axis, match mirror_axis(axis_of_value(state.get(Prop::Axis)), axis) { Axis::X => Value::X, Axis::Y => Value::Y, Axis::Z => Value::Z }),
        PlacementFamily::BambooStalk | PlacementFamily::BubbleColumn | PlacementFamily::CactusCane | PlacementFamily::Cake | PlacementFamily::Candle
            | PlacementFamily::Carpet | PlacementFamily::CaveVines | PlacementFamily::CaveVinesPlant | PlacementFamily::ChiseledBookshelf | PlacementFamily::ChorusFlower
            | PlacementFamily::CopperBulb | PlacementFamily::CoralFan | PlacementFamily::CoralPlant | PlacementFamily::Crop | PlacementFamily::DaylightDetector
            | PlacementFamily::Falling | PlacementFamily::Farmland | PlacementFamily::FlowerPot | PlacementFamily::FluidCauldronComposter | PlacementFamily::Frogspawn
            | PlacementFamily::GrowingPlant | PlacementFamily::HangingMoss | PlacementFamily::HangingRoots | PlacementFamily::Jukebox | PlacementFamily::Lantern
            | PlacementFamily::Leaves | PlacementFamily::Light | PlacementFamily::LilyPad | PlacementFamily::LitOnly | PlacementFamily::MangrovePropagule
            | PlacementFamily::MossyCarpet | PlacementFamily::NoteBlock | PlacementFamily::PitcherCrop | PlacementFamily::Plain | PlacementFamily::PlainPlant
            | PlacementFamily::PowderSnow | PlacementFamily::PressurePlate | PlacementFamily::RedstoneTorch | PlacementFamily::RespawnAnchor | PlacementFamily::Sapling
            | PlacementFamily::Scaffolding | PlacementFamily::SculkCatalyst | PlacementFamily::SculkSensor | PlacementFamily::SculkShrieker | PlacementFamily::SeaPickle
            | PlacementFamily::Slab | PlacementFamily::SnifferEgg | PlacementFamily::SnowLayer | PlacementFamily::Snowy | PlacementFamily::StructureBlock
            | PlacementFamily::TallPlant | PlacementFamily::Target | PlacementFamily::Torch | PlacementFamily::TrialSpawner | PlacementFamily::TurtleEgg
            | PlacementFamily::WeightedPressurePlate => state,
        PlacementFamily::Banner | PlacementFamily::HangingSign | PlacementFamily::Skull | PlacementFamily::StandingSign => mirror_16_prop(state, Prop::Rotation, axis),
        PlacementFamily::Bell => mirror_bell(state, axis),
        PlacementFamily::Chest => mirror_chest(state, axis),
        PlacementFamily::ChorusPlant | PlacementFamily::Fence | PlacementFamily::HugeMushroom | PlacementFamily::Multiface | PlacementFamily::Pane
            | PlacementFamily::RedstoneWire | PlacementFamily::Tripwire | PlacementFamily::Vine | PlacementFamily::Wall => mirror_side_props(state, axis),
        PlacementFamily::Crafter | PlacementFamily::Jigsaw => mirror_16_prop(state, Prop::Orientation, axis),
        PlacementFamily::Door => mirror_door(state, axis),
        PlacementFamily::Fire => mirror_fire(state, axis),
        PlacementFamily::Grindstone => mirror_grindstone(state, axis),
        PlacementFamily::Icicle | PlacementFamily::PointedDripstone => mirror_dripstone(state, axis),
        PlacementFamily::LeverButton => mirror_lever_button(state, axis),
        PlacementFamily::PoweredRail | PlacementFamily::Rail => mirror_rail(state, axis),
        PlacementFamily::Shelf => mirror_shelf(state, axis),
        PlacementFamily::Stairs => mirror_stairs(state, axis),
    }
}
