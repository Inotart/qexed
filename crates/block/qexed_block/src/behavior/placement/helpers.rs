//! Bytecode-derived family algorithms for placement, survival, shape updates and orientation.

use crate::behavior::placement::{
    PlacementContext, Rotation, SupportType, UpdateResult, can_support_center, can_support_rigid,
    get_bool, get_facing, get_int, horizontal, horizontal_side_prop, is_collision_full, is_door,
    is_face_sturdy, is_fence, is_fence_gate, is_iron_bars, is_slab, is_stairs, is_wall,
    mirror_facing, mirror_sides_xz, offset, rotate_facing, rotate_sides,
    set_bool, set_int, side_prop, waterlogged_from_ctx,
};
use crate::generated::{Axis, BlockKind, BlockState, Facing, Prop, Value};
use crate::traits::BlockWorldView;

pub(crate) const NORTH: Facing = Facing::North;
pub(crate) const EAST: Facing = Facing::East;
pub(crate) const SOUTH: Facing = Facing::South;
pub(crate) const WEST: Facing = Facing::West;

pub(crate) fn axis_of(f: Facing) -> Axis {
    match f {
        Facing::Up | Facing::Down => Axis::Y,
        Facing::North | Facing::South => Axis::Z,
        Facing::East | Facing::West => Axis::X,
    }
}

pub(crate) fn is_vertical(f: Facing) -> bool {
    matches!(f, Facing::Up | Facing::Down)
}

pub(crate) fn has_neighbor_signal<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    for &dir in Facing::ALL {
        let n = BlockState(world.neighbor_state(pos, dir));
        if !crate::is_signal_source_kind!(n.kind()) {
            continue;
        }
        if let Some(sig) = crate::behavior::redstone::redstone_signal_for_state(n, Some(dir.opposite())) {
            if sig > 0 {
                return true;
            }
        } else if n.meta().is_signal_source {
            return true;
        }
    }
    false
}

/// Initial `WATERLOGGED` / `has_neighbor_signal` update for SimpleWaterloggedBlock.
pub(crate) fn water_tick(_state: BlockState) -> UpdateResult {
    // Water tick scheduling does not alter the block state itself.
    UpdateResult::UNCHANGED
}

/// `BlockState.canBeReplaced(BlockPlaceContext)` approximation (replaceable blocks).
pub(crate) fn can_be_replaced(state: BlockState) -> bool {
    matches!(
        state.kind(),
        BlockKind::Air | BlockKind::CaveAir | BlockKind::VoidAir | BlockKind::Water | BlockKind::Lava
    ) || matches!(state.kind(), BlockKind::ShortGrass | BlockKind::Fern | BlockKind::TallGrass | BlockKind::DeadBush)
}

// ===========================================================================
// Property-driven placement helpers
// ===========================================================================

pub(crate) fn place_facing_player(state: BlockState, ctx: &PlacementContext) -> Option<BlockState> {
    Some(state.with_facing(horizontal(ctx.player_facing)))
}

pub(crate) fn place_facing_player_opposite(state: BlockState, ctx: &PlacementContext) -> Option<BlockState> {
    Some(state.with_facing(horizontal(ctx.player_facing).opposite()))
}

pub(crate) fn place_facing_hit(state: BlockState, ctx: &PlacementContext) -> Option<BlockState> {
    Some(state.with_facing(ctx.hit_face))
}

pub(crate) fn place_axis(state: BlockState, ctx: &PlacementContext) -> Option<BlockState> {
    Some(state.with(Prop::Axis, match axis_of(ctx.hit_face) {
        Axis::X => Value::X,
        Axis::Y => Value::Y,
        Axis::Z => Value::Z,
    }))
}

/// Horizontal-only wall attachment (`ShelfMushroomBlock` / `CocoaBlock.getStateForPlacement`).
pub(crate) fn place_horizontal_attached<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    for &look in &ctx.nearest_looking_directions() {
        if is_vertical(look) {
            continue;
        }
        let cand = state.with_facing(look.opposite());
        if survive_horizontal_attached(cand, world, pos) {
            return Some(cand);
        }
    }
    None
}

/// `ShelfMushroomBlock.canSurvive` / `CocoaBlock.canSurvive` (`supports_cocoa` tag = jungle logs).
pub(crate) fn survive_horizontal_attached<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    let facing = get_facing(state, Prop::Facing);
    let side = offset(pos, facing.opposite());
    let neighbor = BlockState(world.get_state(side));
    if state.kind() == BlockKind::ShelfMushroom {
        is_face_sturdy(world, side, facing, SupportType::Full)
    } else {
        matches!(
            neighbor.kind(),
            BlockKind::JungleLog | BlockKind::JungleWood
                | BlockKind::StrippedJungleLog | BlockKind::StrippedJungleWood
        )
    }
}

/// `FaceAttachedHorizontalDirectionalBlock.getStateForPlacement`.
pub(crate) fn place_face_attached<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    for &look in &ctx.nearest_looking_directions() {
        if is_vertical(look) {
            let face = if look == Facing::Up { Value::Floor } else { Value::Ceiling };
            let cand = state
                .with(Prop::Face, face)
                .with_facing(horizontal(ctx.player_facing));
            if survive_face_attached(cand, world, pos) {
                return Some(cand);
            }
        } else {
            let cand = state
                .with(Prop::Face, Value::Wall)
                .with_facing(look.opposite());
            if survive_face_attached(cand, world, pos) {
                return Some(cand);
            }
        }
    }
    None
}

/// `FaceAttachedHorizontalDirectionalBlock.canSurvive`.
pub(crate) fn survive_face_attached<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    let attached = attached_dir(state);
    is_face_sturdy(world, offset(pos, attached), attached, SupportType::Full)
}

pub(crate) fn attached_dir(state: BlockState) -> Facing {
    match state.get(Prop::Face) {
        Some(Value::Floor) => Facing::Down,
        Some(Value::Ceiling) => Facing::Up,
        _ => get_facing(state, Prop::Facing),
    }
}

/// `StandingAndWallBlockItem` wall/standing variant search for facing-only wall blocks.
pub(crate) fn place_wall_variant<W: BlockWorldView>(
    wall_state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
    lit: bool,
) -> Option<BlockState> {
    for &look in &ctx.nearest_looking_directions() {
        if is_vertical(look) {
            continue;
        }
        let facing = look.opposite();
        let cand = wall_state.with_facing(facing);
        if lit {
            let cand = set_bool(cand, Prop::Lit, true);
            if survive_wall_attached(cand, world, pos) {
                return Some(cand);
            }
        } else if survive_wall_attached(cand, world, pos) {
            return Some(cand);
        }
    }
    None
}

pub(crate) fn survive_wall_attached<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    let facing = get_facing(state, Prop::Facing);
    is_face_sturdy(world, offset(pos, facing.opposite()), facing, SupportType::Full)
}

pub(crate) fn update_wall_attached<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    if direction == get_facing(state, Prop::Facing).opposite()
        && !survive_wall_attached(state, world, pos)
    {
        return UpdateResult::broken();
    }
    UpdateResult::UNCHANGED
}

/// `SlabBlock.getStateForPlacement`.
pub(crate) fn place_slab<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let existing = BlockState(world.get_state(pos));
    if existing.kind() == state.kind() {
        let t = existing.get(Prop::Type);
        if t != Some(Value::Double) {
            return Some(existing.with(Prop::Type, Value::Double).with_waterlogged(false));
        }
    }
    let top = ctx.hit_face == Facing::Down
        || (ctx.hit_face != Facing::Up && ctx.click.1 > 0.5);
    let slab_type = if top { Value::Top } else { Value::Bottom };
    Some(waterlogged_from_ctx(state.with(Prop::Type, slab_type), ctx))
}

/// `StairBlock.getStairsShape` (exact bytecode translation).
pub(crate) fn stairs_shape<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> Value {
    let facing = get_facing(state, Prop::Facing);
    let half = state.get(Prop::Half);
    let front = BlockState(world.get_state(offset(pos, facing)));
    if is_stairs(front) && front.get(Prop::Half) == half {
        let f2 = get_facing(front, Prop::Facing);
        if axis_of(f2) != axis_of(facing)
            && stairs_can_take_shape(state, world, pos, f2.opposite())
        {
            return if f2 == facing.counter_clockwise() {
                Value::OuterLeft
            } else {
                Value::OuterRight
            };
        }
    }
    let back = BlockState(world.get_state(offset(pos, facing.opposite())));
    if is_stairs(back) && back.get(Prop::Half) == half {
        let f2 = get_facing(back, Prop::Facing);
        if axis_of(f2) != axis_of(facing)
            && stairs_can_take_shape(state, world, pos, f2)
        {
            return if f2 == facing.counter_clockwise() {
                Value::InnerLeft
            } else {
                Value::InnerRight
            };
        }
    }
    Value::Straight
}

fn stairs_can_take_shape<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    dir: Facing,
) -> bool {
    let n = BlockState(world.get_state(offset(pos, dir)));
    !(is_stairs(n)
        && get_facing(n, Prop::Facing) == get_facing(state, Prop::Facing)
        && n.get(Prop::Half) == state.get(Prop::Half))
}

/// `StairBlock.getStateForPlacement` / `updateShape` shape computation.
pub(crate) fn place_stairs<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let top = ctx.hit_face == Facing::Down
        || (ctx.hit_face != Facing::Up && ctx.click.1 > 0.5);
    let half = if top { Value::Top } else { Value::Bottom };
    let base = waterlogged_from_ctx(
        state.with_facing(horizontal(ctx.player_facing)).with(Prop::Half, half),
        ctx,
    );
    let shape = stairs_shape(base, world, pos);
    Some(base.with(Prop::Shape, shape))
}

pub(crate) fn update_stairs<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    if axis_of(direction) == Axis::Y {
        return UpdateResult::UNCHANGED;
    }
    let shape = stairs_shape(state, world, pos);
    if state.get(Prop::Shape) == Some(shape) {
        water_tick(state)
    } else {
        UpdateResult::changed(state.with(Prop::Shape, shape))
    }
}

// ===========================================================================
// Connected side families: Wall, Fence, Pane, CrossCollision
// ===========================================================================

pub(crate) fn wall_should_connect<W: BlockWorldView>(
    _state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    dir: Facing,
) -> Value {
    let side = offset(pos, dir);
    let neighbor = BlockState(world.get_state(side));
    let sturdy = is_face_sturdy(world, side, dir.opposite(), SupportType::Full);
    let connect = sturdy
        || is_wall(neighbor)
        || (dir == Facing::Up
            && (is_slab(neighbor)
                && neighbor.get(Prop::Type) == Some(Value::Bottom)
                || is_stairs(neighbor)
                    && neighbor.get(Prop::Half) == Some(Value::Top)))
        || (dir == Facing::Down && is_slab(neighbor));
    if !connect {
        return Value::None;
    }
    let tall = sturdy
        && (!is_wall(neighbor)
            || neighbor.get(side_prop(dir.opposite())) == Some(Value::Tall)
            || neighbor.get(Prop::Up) == Some(Value::True));
    if tall { Value::Tall } else { Value::Low }
}

/// `WallBlock.getStateForPlacement` / `topUpdate` / `sideUpdate`.
pub(crate) fn compute_wall_state<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> BlockState {
    let mut out = state;
    for &dir in &[Facing::North, Facing::East, Facing::South, Facing::West] {
        out = out.with(side_prop(dir), wall_should_connect(state, world, pos, dir));
    }
    let up_sturdy = is_face_sturdy(world, offset(pos, Facing::Up), Facing::Down, SupportType::Full);
    let up = up_sturdy
        || (state.get(Prop::North) == Some(Value::Tall)
            || state.get(Prop::East) == Some(Value::Tall)
            || state.get(Prop::South) == Some(Value::Tall)
            || state.get(Prop::West) == Some(Value::Tall));
    out.with(Prop::Up, if up { Value::True } else { Value::False })
}

pub(crate) fn place_wall<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let base = waterlogged_from_ctx(state, ctx);
    Some(compute_wall_state(base, world, pos))
}

pub(crate) fn update_wall<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    let new = match direction {
        Facing::Down => return water_tick(state),
        Facing::Up => {
            let up_sturdy = is_face_sturdy(world, offset(pos, Facing::Up), Facing::Down, SupportType::Full);
            let up = up_sturdy
                || (state.get(Prop::North) == Some(Value::Tall)
                    || state.get(Prop::East) == Some(Value::Tall)
                    || state.get(Prop::South) == Some(Value::Tall)
                    || state.get(Prop::West) == Some(Value::Tall));
            state.with(Prop::Up, if up { Value::True } else { Value::False })
        }
        dir => {
            if let Some(prop) = horizontal_side_prop(dir) {
                state.with(prop, wall_should_connect(state, world, pos, dir))
            } else {
                state
            }
        }
    };
    change_or_water(state, new)
}

/// `CrossCollisionBlock.connectsTo` for fences / iron bars / copper bars.
pub(crate) fn cross_connects_to(
    _state: BlockState,
    neighbor: BlockState,
    _side: Facing,
    rigid_only: bool,
) -> bool {
    if rigid_only {
        // IronBarsBlock / pane connection: same family or solid full-cube face.
        is_iron_bars(neighbor) || neighbor.meta().is_opaque_full_cube()
    } else {
        // FenceBlock: any full-cube face, fences, or specific gate/pane connections.
        neighbor.meta().is_opaque_full_cube()
            || is_fence(neighbor)
            || is_wall(neighbor)
            || is_fence_gate(neighbor.kind())
            || matches!(
                neighbor.kind(),
                BlockKind::IronBars
                    | BlockKind::GlassPane
                    | BlockKind::OakFenceGate
            )
    }
}

pub(crate) fn compute_cross_state<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    rigid_only: bool,
) -> BlockState {
    let mut out = state;
    for &dir in &[Facing::North, Facing::East, Facing::South, Facing::West] {
        let side = offset(pos, dir);
        let neighbor = BlockState(world.get_state(side));
        let sturdy = is_face_sturdy(world, side, dir.opposite(), SupportType::Full);
        let conn = sturdy || cross_connects_to(state, neighbor, dir, rigid_only);
        out = out.with(side_prop(dir), if conn { Value::True } else { Value::False });
    }
    out
}

pub(crate) fn place_cross<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
    rigid_only: bool,
) -> Option<BlockState> {
    let base = waterlogged_from_ctx(state, ctx);
    Some(compute_cross_state(base, world, pos, rigid_only))
}

pub(crate) fn update_cross<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
    rigid_only: bool,
) -> UpdateResult {
    if let Some(prop) = horizontal_side_prop(direction) {
        let side = offset(pos, direction);
        let neighbor = BlockState(world.get_state(side));
        let sturdy = is_face_sturdy(world, side, direction.opposite(), SupportType::Full);
        let conn = sturdy || cross_connects_to(state, neighbor, direction, rigid_only);
        let new = state.with(prop, if conn { Value::True } else { Value::False });
        return change_or_water(state, new);
    }
    water_tick(state)
}

/// `FenceGateBlock.isWall` / `updateShape` `in_wall` calculation.
pub(crate) fn fence_gate_in_wall<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    let facing = get_facing(state, Prop::Facing);
    let perp = facing.clockwise();
    let p1 = offset(pos, perp);
    let p2 = offset(pos, perp.opposite());
    is_wall(BlockState(world.get_state(p1))) || is_wall(BlockState(world.get_state(p2)))
}

pub(crate) fn place_fence_gate<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let powered = has_neighbor_signal(world, pos);
    let base = state
        .with_facing(horizontal(ctx.player_facing))
        .with_open(powered)
        .with_powered(powered);
    let in_wall = fence_gate_in_wall(base, world, pos);
    Some(base.with_in_wall(in_wall))
}

pub(crate) fn update_fence_gate<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    let facing = get_facing(state, Prop::Facing);
    if axis_of(direction) == axis_of(facing.clockwise()) {
        let in_wall = fence_gate_in_wall(state, world, pos);
        return change_or_water(state, state.with_in_wall(in_wall));
    }
    UpdateResult::UNCHANGED
}

// ===========================================================================
// Doors, trapdoors, beds
// ===========================================================================

pub(crate) fn door_hinge<W: BlockWorldView>(
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Value {
    let facing = horizontal(ctx.player_facing);
    let ccw = facing.counter_clockwise();
    let cw = facing.clockwise();
    let above = (pos.0, pos.1 + 1, pos.2);
    let p1 = offset(pos, ccw);
    let p2 = offset(above, ccw);
    let p3 = offset(pos, cw);
    let p4 = offset(above, cw);
    let s1 = BlockState(world.get_state(p1));
    let _s2 = BlockState(world.get_state(p2));
    let s3 = BlockState(world.get_state(p3));
    let _s4 = BlockState(world.get_state(p4));
    let mut score = 0i32;
    if is_collision_full(world, p1) { score -= 1; }
    if is_collision_full(world, p2) { score -= 1; }
    if is_collision_full(world, p3) { score += 1; }
    if is_collision_full(world, p4) { score += 1; }
    let left_door = is_door(s1) && s1.get(Prop::Half) == Some(Value::Lower);
    let right_door = is_door(s3) && s3.get(Prop::Half) == Some(Value::Lower);
    if (left_door || right_door || score > 0) && !(left_door && right_door) {
        return Value::Right;
    }
    if (left_door && right_door) || score < 0 {
        return Value::Left;
    }
    let dx = ctx.click.0 - 0.5;
    let dz = ctx.click.2 - 0.5;
    let sx = facing.clockwise().offset().0;
    let sz = facing.clockwise().offset().2;
    let right = if sx >= 0 { dz > 0.5 } else if sx <= 0 { dz < 0.5 } else if sz >= 0 { dx < 0.5 } else { dx > 0.5 };
    if right { Value::Right } else { Value::Left }
}

pub(crate) fn place_door<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let above = (pos.0, pos.1 + 1, pos.2);
    if pos.1 >= 319 || !can_be_replaced(BlockState(world.get_state(above))) {
        return None;
    }
    let powered = has_neighbor_signal(world, pos) || has_neighbor_signal(world, above);
    let facing = horizontal(ctx.player_facing);
    let hinge = door_hinge(world, pos, ctx);
    Some(
        state
            .with_facing(facing)
            .with(Prop::Hinge, hinge)
            .with_powered(powered)
            .with_open(powered)
            .with(Prop::Half, Value::Lower),
    )
}

pub(crate) fn survive_door<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    let below = BlockState(world.get_state((pos.0, pos.1 - 1, pos.2)));
    match state.get(Prop::Half) {
        Some(Value::Lower) => is_face_sturdy(world, (pos.0, pos.1 - 1, pos.2), Facing::Up, SupportType::Full),
        _ => is_door(below) && below.get(Prop::Half) == Some(Value::Lower),
    }
}

pub(crate) fn update_door<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    let half = state.get(Prop::Half);
    if axis_of(direction) == Axis::Y {
        if half == Some(Value::Lower) && direction == Facing::Up {
            let above = BlockState(world.get_state((pos.0, pos.1 + 1, pos.2)));
            if is_door(above) && above.get(Prop::Half) == half {
                return UpdateResult::UNCHANGED;
            }
            return UpdateResult::broken();
        }
        if half != Some(Value::Lower) && direction == Facing::Down {
            let below = BlockState(world.get_state((pos.0, pos.1 - 1, pos.2)));
            return if is_door(below) && below.get(Prop::Half) == Some(Value::Lower) {
                UpdateResult::changed(state.with(Prop::Half, Value::Lower))
            } else {
                UpdateResult::broken()
            };
        }
        if half == Some(Value::Lower) && direction == Facing::Down && !survive_door(state, world, pos) {
            return UpdateResult::broken();
        }
    }
    UpdateResult::UNCHANGED
}

pub(crate) fn place_trapdoor<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let facing = if is_vertical(ctx.hit_face) || ctx.replacing_clicked {
        horizontal(ctx.player_facing)
    } else {
        horizontal(ctx.player_facing).opposite()
    };
    let half = if ctx.hit_face == Facing::Up {
        Value::Bottom
    } else if ctx.hit_face == Facing::Down {
        Value::Top
    } else if ctx.click.1 > 0.5 {
        Value::Top
    } else {
        Value::Bottom
    };
    let powered = has_neighbor_signal(world, pos);
    Some(
        waterlogged_from_ctx(state, ctx)
            .with_facing(facing)
            .with(Prop::Half, half)
            .with_open(powered)
            .with_powered(powered),
    )
}

/// `BedBlock.getStateForPlacement` (foot part; head companion must be replaceable).
pub(crate) fn place_bed<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let facing = horizontal(ctx.player_facing);
    let head = offset(pos, facing);
    if !can_be_replaced(BlockState(world.get_state(head))) {
        return None;
    }
    Some(
        state
            .with_facing(facing)
            .with(Prop::Part, Value::Foot)
            .with(Prop::Occupied, Value::False),
    )
}

pub(crate) fn survive_bed<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    let facing = get_facing(state, Prop::Facing);
    let support = if state.get(Prop::Part) == Some(Value::Head) {
        offset(pos, facing.opposite())
    } else {
        pos
    };
    is_face_sturdy(world, (support.0, support.1 - 1, support.2), Facing::Up, SupportType::Full)
}

// ===========================================================================
// Chests, furnaces, directional, hoppers, pistons
// ===========================================================================

/// `ChestBlock.getStateForPlacement` / `getChestType` / `candidatePartnerFacing`.
pub(crate) fn place_chest<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let clicked = ctx.hit_face;
    let mut facing = horizontal(ctx.player_facing).opposite();
    let mut chest_type = Value::Single;
    if (axis_of(clicked) == Axis::X || axis_of(clicked) == Axis::Z)
        && ctx.sneaking
        && let Some(pf) = candidate_partner_facing(state, world, pos, clicked.opposite())
        && axis_of(pf) != axis_of(clicked)
    {
        facing = pf;
        chest_type = if pf.counter_clockwise() == clicked.opposite() {
            Value::Right
        } else {
            Value::Left
        };
    }
    if chest_type == Value::Single && !ctx.sneaking {
        chest_type = chest_type_for(state, world, pos, facing);
    }
    Some(
        waterlogged_from_ctx(state, ctx)
            .with_facing(facing)
            .with(Prop::Type, chest_type),
    )
}

fn candidate_partner_facing<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    side: Facing,
) -> Option<Facing> {
    let n = BlockState(world.get_state(offset(pos, side)));
    if n.kind() == state.kind() && n.get(Prop::Type) == Some(Value::Single) {
        Some(get_facing(n, Prop::Facing))
    } else {
        None
    }
}

fn chest_type_for<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    facing: Facing,
) -> Value {
    if candidate_partner_facing(state, world, pos, facing.clockwise()) == Some(facing) {
        Value::Left
    } else if candidate_partner_facing(state, world, pos, facing.counter_clockwise()) == Some(facing) {
        Value::Right
    } else {
        Value::Single
    }
}

fn chest_connected_dir(state: BlockState) -> Facing {
    let facing = get_facing(state, Prop::Facing);
    match state.get(Prop::Type) {
        Some(Value::Left) => facing.clockwise(),
        _ => facing.counter_clockwise(),
    }
}

pub(crate) fn update_chest<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
    direction: Facing,
    neighbor_state: BlockState,
) -> UpdateResult {
    if axis_of(direction) != Axis::Y && neighbor_state.kind() == state.kind() {
        let cur = state.get(Prop::Type);
        let ntype = neighbor_state.get(Prop::Type);
        let facing = get_facing(state, Prop::Facing);
        if cur != Some(Value::Single)
            && cur == ntype
            && facing == get_facing(neighbor_state, Prop::Facing)
            && direction == chest_connected_dir(neighbor_state).opposite()
        {
            let flipped = if cur == Some(Value::Left) { Value::Right } else { Value::Left };
            return UpdateResult::changed(state.with(Prop::Type, flipped));
        }
        if cur != Some(Value::Single) && direction == chest_connected_dir(state) {
            return UpdateResult::changed(state.with(Prop::Type, Value::Single));
        }
    }
    water_tick(state)
}

pub(crate) fn place_hopper(
    state: BlockState,
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let facing = if is_vertical(ctx.hit_face) { Facing::Down } else { ctx.hit_face.opposite() };
    Some(state.with_facing(facing).with(Prop::Enabled, Value::True))
}

pub(crate) fn place_barrel(
    state: BlockState,
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let facing = if ctx.hit_face == Facing::Up || ctx.hit_face == Facing::Down {
        ctx.hit_face
    } else {
        horizontal(ctx.player_facing).opposite()
    };
    Some(state.with_facing(facing).with(Prop::Open, Value::False))
}

// ===========================================================================
// Rails & redstone wire
// ===========================================================================

pub(crate) fn place_rail<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let shape = if axis_of(horizontal(ctx.player_facing)) == Axis::X {
        Value::EastWest
    } else {
        Value::NorthSouth
    };
    let mut out = waterlogged_from_ctx(state, ctx).with(Prop::Shape, shape);
    if out.has(Prop::Powered) {
        out = set_bool(out, Prop::Powered, false);
    }
    // Straight/curve upgrade from neighbouring rails (vanilla RailBlock.updateShape on placement).
    Some(update_rail_shape(out, world, pos))
}

/// `BaseRailBlock.updateShape` straight/curved rail corner selection.
pub(crate) fn update_rail_shape<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> BlockState {
    let shape = state.get(Prop::Shape).unwrap_or(Value::NorthSouth);
    if is_ascending(shape) {
        return state;
    }
    let n = matches!(shape, Value::NorthSouth | Value::NorthEast | Value::NorthWest)
        && rail_connects(world, pos, NORTH, false);
    let s = matches!(shape, Value::NorthSouth | Value::SouthEast | Value::SouthWest)
        && rail_connects(world, pos, SOUTH, false);
    let e = matches!(shape, Value::EastWest | Value::NorthEast | Value::SouthEast)
        && rail_connects(world, pos, EAST, false);
    let w = matches!(shape, Value::EastWest | Value::NorthWest | Value::SouthWest)
        && rail_connects(world, pos, WEST, false);
    let new = match (n, s, e, w) {
        (true, true, _, _) => Value::NorthSouth,
        (_, _, true, true) => Value::EastWest,
        (true, _, true, _) => Value::NorthEast,
        (true, _, _, true) => Value::NorthWest,
        (_, true, true, _) => Value::SouthEast,
        (_, true, _, true) => Value::SouthWest,
        _ => return state,
    };
    state.with(Prop::Shape, new)
}

fn is_ascending(v: Value) -> bool {
    matches!(v, Value::AscendingNorth | Value::AscendingSouth | Value::AscendingEast | Value::AscendingWest)
}

fn is_rail(state: BlockState) -> bool {
    matches!(
        crate::behavior::placement::family(state.kind()),
        crate::behavior::placement::PlacementFamily::Rail
            | crate::behavior::placement::PlacementFamily::PoweredRail
    )
}

fn rail_connects<W: BlockWorldView>(world: &W, pos: (i32, i32, i32), dir: Facing, strict: bool) -> bool {
    let n = BlockState(world.get_state(offset(pos, dir)));
    if is_rail(n) {
        let s = n.get(Prop::Shape).unwrap_or(Value::NorthSouth);
        let matching = match dir {
            NORTH => matches!(s, Value::NorthSouth | Value::NorthEast | Value::NorthWest | Value::AscendingNorth),
            SOUTH => matches!(s, Value::NorthSouth | Value::SouthEast | Value::SouthWest | Value::AscendingSouth),
            EAST => matches!(s, Value::EastWest | Value::NorthEast | Value::SouthEast | Value::AscendingEast),
            WEST => matches!(s, Value::EastWest | Value::NorthWest | Value::SouthWest | Value::AscendingWest),
            _ => false,
        };
        if matching {
            return true;
        }
    }
    if strict {
        return false;
    }
    let up = offset(pos, Facing::Up);
    let below_up = BlockState(world.get_state(up));
    is_rail(below_up) && rail_connects(world, up, dir, true)
}

pub(crate) fn survive_rail<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    can_support_rigid(world, (pos.0, pos.1 - 1, pos.2))
}

/// `RedstoneWireBlock.getConnectionState` / `getMissingConnections`.
pub(crate) fn redstone_wire_state<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> BlockState {
    let dot = state.get(Prop::North) == Some(Value::None)
        && state.get(Prop::East) == Some(Value::None)
        && state.get(Prop::South) == Some(Value::None)
        && state.get(Prop::West) == Some(Value::None);
    let mut out = state;
    if dot {
        out = set_int(out, Prop::Power, 0);
        let mut any = false;
        for &dir in &[NORTH, EAST, SOUTH, WEST] {
            if wire_should_connect(world, pos, dir) {
                any = true;
                break;
            }
        }
        if !any {
            return out;
        }
    }
    for &dir in &[NORTH, EAST, SOUTH, WEST] {
        let conn = wire_should_connect(world, pos, dir);
        out = out.with(side_prop(dir), if conn { Value::Side } else { Value::None });
    }
    out
}

fn wire_should_connect<W: BlockWorldView>(world: &W, pos: (i32, i32, i32), dir: Facing) -> bool {
    let side = offset(pos, dir);
    let n = BlockState(world.get_state(side));
    if n.kind() == BlockKind::RedstoneWire {
        return true;
    }
    let up = (side.0, side.1 + 1, side.2);
    let above = BlockState(world.get_state(up));
    if is_face_sturdy(world, up, Facing::Down, SupportType::Full)
        && !crate::generated::is_waterloggable(above.kind())
    {
        return wire_connects_to(n, dir.opposite());
    }
    let below = (side.0, side.1 - 1, side.2);
    if is_face_sturdy(world, below, Facing::Up, SupportType::Full) {
        return wire_connects_to(BlockState(world.get_state(below)), dir.opposite());
    }
    false
}

fn wire_connects_to(state: BlockState, dir: Facing) -> bool {
    state.is_redstone_conductor()
        || crate::is_signal_source_kind!(state.kind())
        || (matches!(state.kind(), BlockKind::Repeater | BlockKind::Comparator)
            && get_facing(state, Prop::Facing).opposite() == dir)
}

pub(crate) fn update_redstone_wire<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
    neighbor_state: BlockState,
) -> UpdateResult {
    if direction == Facing::Down {
        if !wire_can_survive_on(world, (pos.0, pos.1 - 1, pos.2), neighbor_state) {
            return UpdateResult::broken();
        }
        return UpdateResult::UNCHANGED;
    }
    let new = if direction == Facing::Up {
        redstone_wire_state(state, world, pos)
    } else {
        let prop = match horizontal_side_prop(direction) {
            Some(p) => p,
            None => return UpdateResult::UNCHANGED,
        };
        let cur_side = state.get(prop).unwrap_or(Value::None);
        let should = wire_should_connect(world, pos, direction);
        if (cur_side == Value::Side) == should && state.get(Prop::Power) != Some(Value::V0) {
            return UpdateResult::UNCHANGED;
        }
        let mut next = state.with(prop, if should { Value::Side } else { Value::None });
        if next.get(Prop::North) == Some(Value::None)
            && next.get(Prop::East) == Some(Value::None)
            && next.get(Prop::South) == Some(Value::None)
            && next.get(Prop::West) == Some(Value::None)
        {
            next = set_int(next, Prop::Power, 0);
        }
        redstone_wire_state(next, world, pos)
    };
    change_or_water(state, new)
}

pub(crate) fn wire_can_survive_on<W: BlockWorldView>(
    world: &W,
    pos: (i32, i32, i32),
    state: BlockState,
) -> bool {
    is_face_sturdy(world, pos, Facing::Up, SupportType::Full)
        || matches!(state.kind(), BlockKind::Hopper)
}

// ===========================================================================
// Plants, attachments, multiface & plant-family updates
// ===========================================================================

pub(crate) fn survive_sturdy_below<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    is_face_sturdy(world, (pos.0, pos.1 - 1, pos.2), Facing::Up, SupportType::Full)
}

pub(crate) fn survive_center_below<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    can_support_center(world, (pos.0, pos.1 - 1, pos.2), Facing::Up)
}

pub(crate) fn survive_rigid_below<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    can_support_rigid(world, (pos.0, pos.1 - 1, pos.2))
}

pub(crate) fn break_when_unsupported<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    if direction == Facing::Down && !can_survive_generic(state, world, pos) {
        return UpdateResult::broken();
    }
    UpdateResult::UNCHANGED
}

/// Default `canSurvive` for families whose survival is governed by a sturdy ground.
pub(crate) fn can_survive_generic<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    match crate::behavior::placement::family(state.kind()) {
        crate::behavior::placement::PlacementFamily::CactusCane => {
            survive_sturdy_below(world, pos)
                && !is_solid_side(world, pos, NORTH)
                && !is_solid_side(world, pos, SOUTH)
                && !is_solid_side(world, pos, EAST)
                && !is_solid_side(world, pos, WEST)
        }
        crate::behavior::placement::PlacementFamily::Torch
        | crate::behavior::placement::PlacementFamily::Candle
        | crate::behavior::placement::PlacementFamily::PlainPlant => survive_center_below(world, pos),
        crate::behavior::placement::PlacementFamily::Carpet
        | crate::behavior::placement::PlacementFamily::SnowLayer
        | crate::behavior::placement::PlacementFamily::PressurePlate
        | crate::behavior::placement::PlacementFamily::WeightedPressurePlate
        | crate::behavior::placement::PlacementFamily::Rail
        | crate::behavior::placement::PlacementFamily::PoweredRail
        | crate::behavior::placement::PlacementFamily::Repeater
        | crate::behavior::placement::PlacementFamily::Comparator
        | crate::behavior::placement::PlacementFamily::Scaffolding => {
            survive_rigid_below(world, pos)
                || (state.get(Prop::Distance).is_some() && scaffolding_nearby(world, pos))
                || (matches!(
                    crate::behavior::placement::family(state.kind()),
                    crate::behavior::placement::PlacementFamily::PressurePlate
                        | crate::behavior::placement::PlacementFamily::WeightedPressurePlate
                        | crate::behavior::placement::PlacementFamily::Repeater
                        | crate::behavior::placement::PlacementFamily::Comparator
                ) && survive_center_below(world, pos))
        }
        crate::behavior::placement::PlacementFamily::RedstoneWire => {
            wire_can_survive_on(world, (pos.0, pos.1 - 1, pos.2), BlockState(world.get_state((pos.0, pos.1 - 1, pos.2))))
        }
        crate::behavior::placement::PlacementFamily::Door
        | crate::behavior::placement::PlacementFamily::Bed => survive_door(state, world, pos),
        crate::behavior::placement::PlacementFamily::TallPlant
        | crate::behavior::placement::PlacementFamily::Crop
        | crate::behavior::placement::PlacementFamily::PitcherCrop
        | crate::behavior::placement::PlacementFamily::Sapling
        | crate::behavior::placement::PlacementFamily::BambooStalk
        | crate::behavior::placement::PlacementFamily::SeaPickle
        | crate::behavior::placement::PlacementFamily::TurtleEgg
        | crate::behavior::placement::PlacementFamily::SnifferEgg => survive_sturdy_below(world, pos),
        crate::behavior::placement::PlacementFamily::CoralPlant
        | crate::behavior::placement::PlacementFamily::CoralFan
        | crate::behavior::placement::PlacementFamily::FlowerBed
        | crate::behavior::placement::PlacementFamily::LeafLitter => survive_sturdy_below(world, pos),
        crate::behavior::placement::PlacementFamily::WallTorch
        | crate::behavior::placement::PlacementFamily::RedstoneWallTorch
        | crate::behavior::placement::PlacementFamily::WallSign
        | crate::behavior::placement::PlacementFamily::WallBanner
        | crate::behavior::placement::PlacementFamily::WallSkull
        | crate::behavior::placement::PlacementFamily::WallHangingSign
        | crate::behavior::placement::PlacementFamily::CoralWallFan
        | crate::behavior::placement::PlacementFamily::CrystalCluster => survive_wall_attached(state, world, pos),
        crate::behavior::placement::PlacementFamily::Ladder => {
            let facing = get_facing(state, Prop::Facing);
            is_face_sturdy(world, offset(pos, facing.opposite()), facing, SupportType::Full)
        }
        crate::behavior::placement::PlacementFamily::Vine
        | crate::behavior::placement::PlacementFamily::Multiface
        | crate::behavior::placement::PlacementFamily::HugeMushroom
        | crate::behavior::placement::PlacementFamily::ChorusPlant
        | crate::behavior::placement::PlacementFamily::MossyCarpet => update_faces(state, world, pos) != state,
        crate::behavior::placement::PlacementFamily::HangingRoots
        | crate::behavior::placement::PlacementFamily::HangingMoss
        | crate::behavior::placement::PlacementFamily::HangingSign
        | crate::behavior::placement::PlacementFamily::CaveVines
        | crate::behavior::placement::PlacementFamily::CaveVinesPlant
        | crate::behavior::placement::PlacementFamily::GrowingPlant => {
            can_support_center(world, (pos.0, pos.1 + 1, pos.2), Facing::Down)
        }
        crate::behavior::placement::PlacementFamily::Lantern => {
            if get_bool(state, Prop::Hanging) {
                can_support_center(world, (pos.0, pos.1 + 1, pos.2), Facing::Down)
            } else {
                survive_center_below(world, pos)
            }
        }
        crate::behavior::placement::PlacementFamily::LeverButton
        | crate::behavior::placement::PlacementFamily::TripwireHook
        | crate::behavior::placement::PlacementFamily::Cocoa => survive_face_attached(state, world, pos),
        crate::behavior::placement::PlacementFamily::Grindstone => {
            let attached = attached_dir(state);
            is_face_sturdy(world, offset(pos, attached), attached, SupportType::Full)
        }
        crate::behavior::placement::PlacementFamily::Bell => {
            let attached = match state.get(Prop::Attachment) {
                Some(Value::Floor) => Facing::Down,
                Some(Value::Ceiling) => Facing::Up,
                _ => get_facing(state, Prop::Facing),
            };
            is_face_sturdy(world, offset(pos, attached), attached, SupportType::Full)
        }
        crate::behavior::placement::PlacementFamily::PointedDripstone
        | crate::behavior::placement::PlacementFamily::Icicle => {
            let dir = get_facing(state, Prop::VerticalDirection);
            is_face_sturdy(world, offset(pos, dir.opposite()), dir, SupportType::Full)
        }
        crate::behavior::placement::PlacementFamily::Shelf
        | crate::behavior::placement::PlacementFamily::StandingSign
        | crate::behavior::placement::PlacementFamily::Banner
        | crate::behavior::placement::PlacementFamily::Skull => survive_center_below(world, pos),
        crate::behavior::placement::PlacementFamily::MangrovePropagule => {
            if get_bool(state, Prop::Hanging) {
                can_support_center(world, (pos.0, pos.1 + 1, pos.2), Facing::Down)
            } else {
                survive_sturdy_below(world, pos)
            }
        }
        crate::behavior::placement::PlacementFamily::Fire => update_faces(state, world, pos) != state,
        _ => true,
    }
}

pub(crate) fn is_solid_side<W: BlockWorldView>(world: &W, pos: (i32, i32, i32), dir: Facing) -> bool {
    let side = offset(pos, dir);
    let n = BlockState(world.get_state(side));
    n.meta().solid && n.meta().has_collision
}

fn scaffolding_nearby<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    pos.1 > 0 && BlockState(world.get_state((pos.0, pos.1 - 1, pos.2))).kind() == BlockKind::Scaffolding
}

/// Recompute boolean/enum side properties for all 4/6 neighbours (Vine, Multiface, etc.).
pub(crate) fn update_faces<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> BlockState {
    let fam = crate::behavior::placement::family(state.kind());
    let mut out = state;
    for &dir in Facing::ALL {
        let prop = side_prop(dir);
        if !out.has(prop) {
            continue;
        }
        let side = offset(pos, dir);
        let neighbor = BlockState(world.get_state(side));
        let sturdy = is_face_sturdy(world, side, dir.opposite(), SupportType::Full);
        let value = match fam {
            crate::behavior::placement::PlacementFamily::Vine => {
                let can = if dir == Facing::Down {
                    false
                } else {
                    sturdy && !matches!(neighbor.kind(),
                        BlockKind::Vine | BlockKind::TwistingVines | BlockKind::WeepingVines)
                };
                if can { Value::True } else { Value::False }
            }
            crate::behavior::placement::PlacementFamily::Fire => {
                let flammable = neighbor.meta().ignited_by_lava
                    || neighbor.is_redstone_conductor()
                    || !neighbor.meta().has_collision;
                let can = if dir == Facing::Down {
                    sturdy
                } else {
                    flammable || sturdy
                };
                if can { Value::True } else { Value::False }
            }
            crate::behavior::placement::PlacementFamily::MossyCarpet => {
                if dir == Facing::Up { Value::True } else {
                    let solid = sturdy;
                    if solid { Value::True } else { Value::False }
                }
            }
            _ => {
                let conn = sturdy || match fam {
                    crate::behavior::placement::PlacementFamily::Multiface => neighbor.kind() == state.kind(),
                    crate::behavior::placement::PlacementFamily::HugeMushroom => matches!(neighbor.kind(),
                        BlockKind::BrownMushroomBlock | BlockKind::RedMushroomBlock | BlockKind::MushroomStem),
                    crate::behavior::placement::PlacementFamily::ChorusPlant => matches!(neighbor.kind(),
                        BlockKind::ChorusPlant | BlockKind::ChorusFlower | BlockKind::EndStone),
                    _ => false,
                };
                if conn { Value::True } else { Value::False }
            }
        };
        out = out.with(prop, value);
    }
    out
}

pub(crate) fn has_any_face(state: BlockState) -> bool {
    for &dir in Facing::ALL {
        let p = side_prop(dir);
        if let Some(v) = state.get(p)
            && v != Value::False
            && v != Value::None
        {
            return true;
        }
    }
    false
}

pub(crate) fn update_multiface<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
    break_if_empty: bool,
) -> UpdateResult {
    if direction == Facing::Down && state.is_waterlogged() {
        return water_tick(state);
    }
    let prop = side_prop(direction);
    if !state.has(prop) {
        return UpdateResult::UNCHANGED;
    }
    let side = offset(pos, direction);
    let neighbor = BlockState(world.get_state(side));
    let sturdy = is_face_sturdy(world, side, direction.opposite(), SupportType::Full);
    let connects = sturdy
        || match crate::behavior::placement::family(state.kind()) {
            crate::behavior::placement::PlacementFamily::Multiface => {
                neighbor.kind() == state.kind()
            }
            crate::behavior::placement::PlacementFamily::HugeMushroom => {
                matches!(neighbor.kind(),
                    BlockKind::BrownMushroomBlock | BlockKind::RedMushroomBlock | BlockKind::MushroomStem)
            }
            crate::behavior::placement::PlacementFamily::ChorusPlant => {
                matches!(neighbor.kind(), BlockKind::ChorusPlant | BlockKind::ChorusFlower)
            }
            crate::behavior::placement::PlacementFamily::Vine => false,
            crate::behavior::placement::PlacementFamily::MossyCarpet => false,
            crate::behavior::placement::PlacementFamily::Fire => false,
            _ => false,
        };
    let new = match state.get(prop) {
        Some(Value::None) | Some(Value::Low) | Some(Value::Tall) => {
            if connects { Value::Tall } else { Value::None }
        }
        _ => if connects { Value::True } else { Value::False },
    };
    let next = state.with(prop, new);
    if break_if_empty && !has_any_face(next) {
        return UpdateResult::broken();
    }
    change_or_water(state, next)
}

/// `VineBlock.getUpdatedState` / `canSurvive`.
pub(crate) fn update_vine<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    if direction == Facing::Down {
        return UpdateResult::UNCHANGED;
    }
    update_multiface(state, world, pos, direction, true)
}

pub(crate) fn place_vine<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let base = waterlogged_from_ctx(state, ctx);
    let updated = update_faces(base, world, pos);
    if has_any_face(updated) { Some(updated) } else { None }
}

/// `TallGrassBlock` / `DoublePlantBlock` / `TallFlowerBlock` upper-half survival.
pub(crate) fn survive_tall_plant<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    match state.get(Prop::Half) {
        Some(Value::Upper) => {
            let below = BlockState(world.get_state((pos.0, pos.1 - 1, pos.2)));
            below.kind() == state.kind() && below.get(Prop::Half) == Some(Value::Lower)
        }
        _ => survive_sturdy_below(world, pos),
    }
}

pub(crate) fn update_tall_plant<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    if axis_of(direction) != Axis::Y {
        return UpdateResult::UNCHANGED;
    }
    let upper = state.get(Prop::Half) == Some(Value::Upper);
    let target_dir = if upper { Facing::Down } else { Facing::Up };
    if direction == target_dir {
        let other = BlockState(world.get_state(offset(pos, target_dir)));
        let valid = other.kind() == state.kind()
            && other.get(Prop::Half) == Some(if upper { Value::Lower } else { Value::Upper });
        if !valid {
            return UpdateResult::broken();
        }
    }
    if !upper && direction == Facing::Down && !survive_sturdy_below(world, pos) {
        return UpdateResult::broken();
    }
    UpdateResult::UNCHANGED
}

/// `ScaffoldingBlock.getStateForPlacement` / `updateShape`.
pub(crate) fn place_scaffolding<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let distance = scaffolding_distance(world, pos);
    Some(
        waterlogged_from_ctx(state, ctx)
            .with(Prop::Bottom, if distance == 7 { Value::True } else { Value::False })
            .with(Prop::Distance, crate::generated::int_to_value(distance)),
    )
}

fn scaffolding_distance<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> u8 {
    if pos.1 > 0 && BlockState(world.get_state((pos.0, pos.1 - 1, pos.2))).kind() == BlockKind::Scaffolding {
        let below = BlockState(world.get_state((pos.0, pos.1 - 1, pos.2)));
        let d = get_int(below, Prop::Distance);
        if d < 7 { return d + 1; }
    }
    for &dir in &[NORTH, SOUTH, EAST, WEST] {
        let side = offset(pos, dir);
        if side.1 > 0 && BlockState(world.get_state((side.0, side.1 - 1, side.2))).kind() == BlockKind::Scaffolding {
            let below = BlockState(world.get_state((side.0, side.1 - 1, side.2)));
            let d = get_int(below, Prop::Distance);
            if d < 7 { return d + 1; }
        }
    }
    0
}

pub(crate) fn update_scaffolding<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
) -> UpdateResult {
    if direction == Facing::Down && !survive_scaffolding(state, world, pos) {
        return UpdateResult::broken();
    }
    let d = scaffolding_distance(world, pos);
    let new = state
        .with(Prop::Distance, crate::generated::int_to_value(d))
        .with(Prop::Bottom, if d == 7 { Value::True } else { Value::False });
    if new == state { water_tick(state) } else { UpdateResult::changed(new) }
}

pub(crate) fn survive_scaffolding<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    if get_bool(state, Prop::Bottom) && can_support_rigid(world, (pos.0, pos.1 - 1, pos.2)) {
        return true;
    }
    scaffolding_distance(world, pos) > 0
}

// ===========================================================================
// Small family-specific placement helpers
// ===========================================================================

/// `RotationSegment.convertToSegment(float)` from the 16-way rotation property.
pub(crate) fn rotation_segment(yaw_degrees: f32) -> u8 {
    // SegmentedAnglePrecision.SEGMENTED_ANGLE16: normalize(Math.round(deg * 16 / 360))
    let raw = (yaw_degrees * 16.0 / 360.0).round() as i32;
    raw.rem_euclid(16) as u8
}

/// Approximate `BlockPlaceContext.getRotation()` from player horizontal facing.
pub(crate) fn player_yaw(player_facing: Facing) -> f32 {
    match player_facing {
        Facing::South => 0.0,
        Facing::West => 90.0,
        Facing::North => 180.0,
        Facing::East => 270.0,
        _ => 180.0,
    }
}

pub(crate) fn place_rotatable_16(state: BlockState, ctx: &PlacementContext, offset_180: bool) -> Option<BlockState> {
    let yaw = player_yaw(horizontal(ctx.player_facing)) + if offset_180 { 180.0 } else { 0.0 };
    Some(set_int(state, Prop::Rotation, rotation_segment(yaw)))
}

pub(crate) fn place_sign<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    for &look in &ctx.nearest_looking_directions() {
        if is_vertical(look) {
            continue;
        }
        let facing = look.opposite();
        let cand = waterlogged_from_ctx(state, ctx).with_facing(facing);
        if survive_wall_attached(cand, world, pos) {
            return Some(cand);
        }
    }
    None
}

pub(crate) fn place_lantern<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let hanging = ctx.hit_face == Facing::Down
        || (ctx.hit_face != Facing::Up
            && !can_support_center(world, (pos.0, pos.1 - 1, pos.2), Facing::Up));
    Some(waterlogged_from_ctx(state, ctx).with(Prop::Hanging, if hanging { Value::True } else { Value::False }))
}

pub(crate) fn place_pointed_dripstone<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let up = match ctx.hit_face {
        Facing::Down => false,
        Facing::Up => true,
        _ => ctx.click.1 > 0.5,
    };
    let dir = if up { Facing::Up } else { Facing::Down };
    let thick = if !ctx.sneaking && is_face_sturdy(world, offset(pos, dir.opposite()), dir, SupportType::Full) {
        Value::Middle
    } else {
        Value::Tip
    };
    Some(
        waterlogged_from_ctx(state, ctx)
            .with(Prop::VerticalDirection, if up { Value::Up } else { Value::Down })
            .with(Prop::Thickness, thick),
    )
}

pub(crate) fn place_campfire(
    state: BlockState,
    ctx: &PlacementContext,
) -> Option<BlockState> {
    Some(
        waterlogged_from_ctx(state, ctx)
            .with_facing(horizontal(ctx.player_facing))
            .with_lit(true)
            .with(Prop::SignalFire, Value::False),
    )
}

pub(crate) fn place_bell(
    state: BlockState,
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let attachment = match ctx.hit_face {
        Facing::Up => Value::Floor,
        Facing::Down => Value::Ceiling,
        _ => Value::Wall,
    };
    Some(
        state
            .with(Prop::Attachment, attachment)
            .with_facing(horizontal(ctx.player_facing))
            .with_powered(false),
    )
}

pub(crate) fn place_grindstone(
    state: BlockState,
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let face = match ctx.hit_face {
        Facing::Up => Value::Floor,
        Facing::Down => Value::Ceiling,
        _ => Value::Wall,
    };
    Some(state.with(Prop::Face, face).with_facing(horizontal(ctx.player_facing)))
}

pub(crate) fn place_big_dripleaf(
    state: BlockState,
    ctx: &PlacementContext,
) -> Option<BlockState> {
    Some(
        waterlogged_from_ctx(state, ctx)
            .with_facing(horizontal(ctx.player_facing).opposite())
            .with(Prop::Tilt, Value::None),
    )
}

pub(crate) fn place_small_dripleaf(
    state: BlockState,
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let half = if ctx.hit_face == Facing::Down || (ctx.hit_face != Facing::Up && ctx.click.1 > 0.5) {
        Value::Upper
    } else {
        Value::Lower
    };
    Some(
        waterlogged_from_ctx(state, ctx)
            .with_facing(horizontal(ctx.player_facing))
            .with(Prop::Half, half),
    )
}

pub(crate) fn place_shelf<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    for &look in &ctx.nearest_looking_directions() {
        if is_vertical(look) {
            continue;
        }
        let facing = look.opposite();
        let cand = waterlogged_from_ctx(state, ctx)
            .with_facing(facing)
            .with(Prop::Powered, Value::False)
            .with(Prop::SideChain, Value::False);
        if survive_face_attached(cand, world, pos) {
            return Some(cand);
        }
    }
    None
}

/// `change_or_water`: returns a changed result only when `next != state`.
pub(crate) fn change_or_water(state: BlockState, next: BlockState) -> UpdateResult {
    if next == state { water_tick(state) } else { UpdateResult::changed(next) }
}

/// Generic `WallConnection` / boolean side rotation.
pub(crate) fn rotate_side_props(state: BlockState, rotation: Rotation) -> BlockState {
    rotate_sides(state, rotation)
}

/// Generic `WallConnection` / boolean side mirroring.
pub(crate) fn mirror_side_props(state: BlockState, axis: Axis) -> BlockState {
    mirror_sides_xz(state, axis)
}

/// `Rotation.rotate(int, 16)` / `Mirror.mirror(int, 16)` for 16-way rotation properties.
pub(crate) fn rotate_16(v: u8, rotation: Rotation) -> u8 {
    match rotation {
        Rotation::None => v,
        Rotation::Clockwise90 => (v + 4) % 16,
        Rotation::Clockwise180 => (v + 8) % 16,
        Rotation::Counterclockwise90 => (v + 12) % 16,
    }
}

pub(crate) fn mirror_16(v: u8, axis: Axis) -> u8 {
    let half = 8u8;
    let v = if v > half { v.wrapping_sub(16) } else { v };
    match axis {
        Axis::X => (half.wrapping_add(v)) % 16,
        Axis::Z => (16u8.wrapping_sub(v)) % 16,
        Axis::Y => v,
    }
}

/// `RotatedPillarBlock.rotatePillar`: any non-identity rotation swaps X and Z; Y stays Y.
pub(crate) fn rotate_axis(axis: Axis, rotation: Rotation) -> Axis {
    if rotation == Rotation::None || axis == Axis::Y {
        axis
    } else {
        match axis { Axis::X => Axis::Z, Axis::Z => Axis::X, Axis::Y => Axis::Y }
    }
}

/// `Facing`-only mirror (used by ~50 families via `HorizontalDirectionalBlock`).
pub(crate) fn mirror_facing_only(state: BlockState, axis: Axis) -> BlockState {
    let f = get_facing(state, Prop::Facing);
    state.with_facing(mirror_facing(f, axis))
}

/// `Facing`-only rotation (used by ~50 families via `HorizontalDirectionalBlock`).
pub(crate) fn rotate_facing_only(state: BlockState, rotation: Rotation) -> BlockState {
    let f = get_facing(state, Prop::Facing);
    state.with_facing(rotate_facing(f, rotation))
}
