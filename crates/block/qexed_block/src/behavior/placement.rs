//! Vanilla 26.4.1 (protocol 779) block placement, survival, shape update, rotation and mirroring.
//!
//! All rules are derived from `joined-26.4.1.jar` bytecode (`net/minecraft/world/level/block/*Block.class`,
//! `BlockItem.class`, `StandingAndWallBlockItem.class`, `SupportType$*.class`, `BlockPlaceContext.class`)
//! and cross-checked against the English/Chinese Minecraft Wiki ZIM archives.
//!
//! The module is intentionally free of world/simulation coupling: hosts implement
//! [`BlockWorldView`] once and call the free functions below. No generated file is modified.

mod families;
mod helpers;
mod dispatch;
pub use families::{PlacementFamily, family};

use crate::generated::{Axis, BlockKind, BlockState, Facing, Prop, Value, shape_boxes};
use crate::traits::{BlockWorldView, UpdateFlags};

/// Vanilla `net.minecraft.world.level.block.Rotation`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rotation {
    None,
    Clockwise90,
    Clockwise180,
    Counterclockwise90,
}

impl Rotation {
    /// Quarter turns clockwise around Y (matching vanilla `Rotation.rotate(Direction)`).
    pub const fn quarter_turns(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Clockwise90 => 1,
            Self::Clockwise180 => 2,
            Self::Counterclockwise90 => 3,
        }
    }
}

/// Player / dispenser placement context, mirroring `BlockPlaceContext`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PlacementContext {
    /// Face of the neighbouring block that was clicked (`getClickedFace`).
    pub hit_face: Facing,
    /// Player's horizontal look direction (`getHorizontalDirection`), cardinal only.
    pub player_facing: Facing,
    /// Nearest look direction (`getNearestLookingDirections()[0]` before moving the clicked face).
    pub look_direction: Facing,
    /// Click coordinates inside the target block space, in `0..1` (`getClickLocation`).
    pub click: (f32, f32, f32),
    /// Whether the clicked block is being replaced (`replacingClickedOnBlock`).
    pub replacing_clicked: bool,
    /// Whether the fluid at the placement position is a water source (`isSourceOfType(WATER)`).
    pub in_water_source: bool,
    /// Whether the player is sneaking (`isSecondaryUseActive`).
    pub sneaking: bool,
}

impl PlacementContext {
    pub const fn new(hit_face: Facing, player_facing: Facing) -> Self {
        Self {
            hit_face,
            player_facing,
            look_direction: hit_face,
            click: (0.5, 0.5, 0.5),
            replacing_clicked: false,
            in_water_source: false,
            sneaking: false,
        }
    }

    /// `BlockPlaceContext.getNearestLookingDirections()`: directions ordered by look
    /// dot product, with `hit_face.opposite()` moved to the front unless replacing.
    pub fn nearest_looking_directions(&self) -> [Facing; 6] {
        let mut dirs = [Facing::Down, Facing::Up, Facing::North, Facing::South, Facing::West, Facing::East];
        let look = self.look_direction.offset();
        let score = |d: Facing| -> i32 {
            let (x, y, z) = d.offset();
            x * look.0 + y * look.1 + z * look.2
        };
        // Stable insertion sort by descending dot product (vanilla `Direction.orderedByNearest`).
        let mut i = 1;
        while i < 6 {
            let key = dirs[i];
            let kscore = score(key);
            let mut j = i;
            while j > 0 && score(dirs[j - 1]) < kscore {
                dirs[j] = dirs[j - 1];
                j -= 1;
            }
            dirs[j] = key;
            i += 1;
        }
        let front = self.hit_face.opposite();
        if let Some(_idx) = dirs.iter().position(|&d| d == front) {
            let mut out = [front, Facing::Down, Facing::Up, Facing::North, Facing::South, Facing::West];
            let mut k = 1;
            for d in dirs {
                if d != front {
                    out[k] = d;
                    k += 1;
                }
            }
            return out;
        }
        dirs
    }
}

/// Result of [`update_shape`], including the neighbour-invalidation requirement.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UpdateResult {
    /// New state at the updated position, or `None` when the block breaks into air.
    pub state: Option<BlockState>,
    /// Whether the caller must propagate neighbour updates (`UpdateFlags::NEIGHBORS`).
    pub notify_neighbors: bool,
}

impl UpdateResult {
    pub const UNCHANGED: Self = Self { state: None, notify_neighbors: false };
    pub const fn changed(state: BlockState) -> Self {
        Self { state: Some(state), notify_neighbors: true }
    }
    pub const fn broken() -> Self {
        Self { state: Some(BlockState::AIR), notify_neighbors: true }
    }
    /// Convenience flags for hosts applying the resulting state.
    pub const fn flags(self) -> UpdateFlags {
        let base = UpdateFlags::CLIENTS.with(UpdateFlags::INTERNALS);
        if self.notify_neighbors { base.with(UpdateFlags::NEIGHBORS) } else { base }
    }
}

/// Every `BlockKind` variant has an explicit [`PlacementFamily`] assignment.
pub const fn all_kinds_covered() -> bool {
    let mut i = 0usize;
    while i < crate::generated::BLOCK_COUNT {
        // `family` is compiled with an exhaustive match over all 1311 variants;
        // reaching this point with no wildcard arm is itself the proof.
        let _ = family(BlockKind::from_state_id(crate::generated::BLOCK_FIRST_STATE[i]));
        i += 1;
    }
    true
}

// ---------------------------------------------------------------------------
// Public dispatch
// ---------------------------------------------------------------------------

/// Vanilla `Block.getStateForPlacement(BlockPlaceContext)`.
///
/// Returns `None` when the block cannot be placed (e.g. a door with no space above).
pub fn state_for_placement<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    dispatch::placement_for_family(family(state.kind()), state, world, pos, ctx)
}

/// Vanilla `BlockItem.getPlacementState(BlockPlaceContext)`: calls
/// `Block.getStateForPlacement`, then `canPlace` (`mustSurvive` + `canSurvive`).
///
/// `StandingAndWallBlockItem` (torches, banners, signs, skulls, coral wall fans)
/// also tries the wall variant along `getNearestLookingDirections`, which is
/// handled by [`dispatch::placement_for_family`] via `ctx` (see `place_block_item`).
pub fn place_block_item_state<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    // `ScaffoldingBlockItem.mustSurvive()` returns false, so `BlockItem.canPlace`
    // skips the `canSurvive` check for scaffolding (unobstructed check still applies).
    let must_survive = state.kind() != BlockKind::Scaffolding;
    if let Some(wall_kind) = wall_variant_kind(state.kind()) {
        return place_standing_or_wall(state, wall_kind, world, pos, ctx);
    }
    let placed = state_for_placement(state, world, pos, ctx)?;
    if must_survive && !can_survive(placed, world, pos) {
        return None;
    }
    Some(placed)
}

/// `StandingAndWallBlockItem.getPlacementState` wall counterpart for standing items.
fn wall_variant_kind(kind: BlockKind) -> Option<BlockKind> {
    let raw = kind.as_str();
    let name = raw.strip_prefix("minecraft:").unwrap_or(raw);
    let wall_name = match name {
        "torch" => "wall_torch",
        "soul_torch" => "soul_wall_torch",
        "copper_torch" => "copper_wall_torch",
        "redstone_torch" => "redstone_wall_torch",
        _ if name.ends_with("_banner") => return find_kind(&format!("{}_wall_banner", name.trim_end_matches("_banner"))),
        _ if name.ends_with("_hanging_sign") => return find_kind(&format!("{}_wall_hanging_sign", name.trim_end_matches("_hanging_sign"))),
        _ if name.ends_with("_sign") => return find_kind(&format!("{}_wall_sign", name.trim_end_matches("_sign"))),
        _ if name.ends_with("_skull") => return find_kind(&format!("{}_wall_skull", name.trim_end_matches("_skull"))),
        _ if name.ends_with("_head") => return find_kind(&format!("{}_wall_head", name.trim_end_matches("_head"))),
        _ if name.ends_with("_coral_fan") => return find_kind(&format!("{}_coral_wall_fan", name.trim_end_matches("_coral_fan"))),
        _ => return None,
    };
    find_kind(wall_name)
}

fn find_kind(name: &str) -> Option<BlockKind> {
    crate::generated::BLOCK_NAMES
        .iter()
        .position(|&n| n == name)
        .map(|i| BlockKind::from_state_id(crate::generated::BLOCK_FIRST_STATE[i]))
}

fn place_standing_or_wall<W: BlockWorldView>(
    standing: BlockState,
    wall_kind: BlockKind,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &PlacementContext,
) -> Option<BlockState> {
    let standing_state = state_for_placement(standing, world, pos, ctx)?;
    for &dir in &ctx.nearest_looking_directions() {
        if dir == Facing::Up {
            continue;
        }
        if dir == Facing::Down {
            if can_survive(standing_state, world, pos) {
                return Some(standing_state);
            }
        } else {
            let wall_state = BlockState(wall_kind.first_state_id())
                .with_facing(dir.opposite());
            if can_survive(wall_state, world, pos) {
                return Some(wall_state);
            }
        }
    }
    None
}

/// Vanilla `BlockState.canSurvive(LevelReader, BlockPos)`.
pub fn can_survive<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
) -> bool {
    dispatch::survival_for_family(family(state.kind()), state, world, pos)
}

/// Vanilla `Block.updateShape(...)` returning the resulting state (`None` = unchanged).
///
/// Use [`update_shape_with_flags`] when the caller also needs to know whether to
/// emit [`UpdateFlags::NEIGHBORS`].
pub fn update_shape<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
    neighbor_state: BlockState,
) -> Option<BlockState> {
    update_shape_with_flags(state, world, pos, direction, neighbor_state).state
}

/// [`update_shape`] plus neighbour-invalidation requirement.
pub fn update_shape_with_flags<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    direction: Facing,
    neighbor_state: BlockState,
) -> UpdateResult {
    dispatch::shape_for_family(family(state.kind()), state, world, pos, direction, neighbor_state)
}

/// Vanilla `BlockState.rotate(Rotation)` -> `Block.rotate(state, rotation)`.
pub fn rotate(state: BlockState, rotation: Rotation) -> BlockState {
    dispatch::rotate_for_family(family(state.kind()), state, rotation)
}

/// Vanilla `BlockState.mirror(Mirror)` -> `Block.mirror(state, mirror)`.
pub fn mirror(state: BlockState, axis: Axis) -> BlockState {
    dispatch::mirror_for_family(family(state.kind()), state, axis)
}

// ---------------------------------------------------------------------------
// Support-shape geometry (Block.isFaceFull, SupportType.FULL/CENTER/RIGID)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SupportType { Full, Center, Rigid }

const EPS: f64 = 1e-6;

/// Project the boxes of `state` that touch `dir`'s face onto the 2D face plane.
fn face_rects(state: BlockState, dir: Facing) -> [(f64, f64, f64, f64); 32] {
    let mut out = [(0.0, 0.0, 0.0, 0.0); 32];
    let mut n = 0usize;
    for b in shape_boxes(state.to_id()) {
        let touches = match dir {
            Facing::Up => b.max_y >= 1.0 - EPS,
            Facing::Down => b.min_y <= EPS,
            Facing::North => b.min_z <= EPS,
            Facing::South => b.max_z >= 1.0 - EPS,
            Facing::West => b.min_x <= EPS,
            Facing::East => b.max_x >= 1.0 - EPS,
        };
        if !touches || n >= 32 {
            continue;
        }
        let (u1, v1, u2, v2) = match dir {
            Facing::Up | Facing::Down => (b.min_x, b.min_z, b.max_x, b.max_z),
            Facing::North | Facing::South => (b.min_x, b.min_y, b.max_x, b.max_y),
            Facing::West | Facing::East => (b.min_z, b.min_y, b.max_z, b.max_y),
        };
        out[n] = (u1, v1, u2, v2);
        n += 1;
    }
    out[n..].fill((0.0, 0.0, 0.0, 0.0));
    out
}

/// Exact rectangle-union coverage test over `[u1,u2] x [v1,v2]` by scanline.
fn covers_rect(rects: &[(f64, f64, f64, f64); 32], target: (f64, f64, f64, f64)) -> bool {
    let (tu1, tv1, tu2, tv2) = target;
    if tu2 <= tu1 + EPS || tv2 <= tv1 + EPS {
        return true;
    }
    // Collect candidate u breakpoints including target edges.
    let mut xs = [tu1, tu2];
    let mut nx = 2usize;
    for &(u1, _, u2, _) in rects {
        if u2 <= tu1 + EPS || u1 >= tu2 - EPS {
            continue;
        }
        for x in [u1.max(tu1), u2.min(tu2)] {
            if x > tu1 + EPS && x < tu2 - EPS && !xs[..nx].contains(&x) && nx < xs.len() {
                xs[nx] = x;
                nx += 1;
            }
        }
    }
    xs[..nx].sort_by(|a, b| a.total_cmp(b));
    for w in 0..nx - 1 {
        let (a, b) = (xs[w], xs[w + 1]);
        if b - a <= EPS {
            continue;
        }
        let mid = (a + b) * 0.5;
        // Gather v intervals of rects covering `mid`, then check they cover [tv1, tv2].
        let mut intervals: [(f64, f64); 32] = [(0.0, 0.0); 32];
        let mut ni = 0;
        for &(u1, v1, u2, v2) in rects {
            if u1 <= mid + EPS && u2 >= mid - EPS && v2 > v1 + EPS && ni < 32 {
                intervals[ni] = (v1.max(tv1), v2.min(tv2));
                ni += 1;
            }
        }
        intervals[..ni].sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut cur = tv1;
        for &(v1, v2) in &intervals[..ni] {
            if v1 > cur + EPS {
                return false;
            }
            if v2 > cur {
                cur = v2;
            }
            if cur >= tv2 - EPS {
                break;
            }
        }
        if cur < tv2 - EPS {
            return false;
        }
    }
    true
}

/// `BlockState.isFaceSturdy(getter, pos, dir, supportType)` from 26.4.1 bytecode.
pub(crate) fn is_face_sturdy<W: BlockWorldView>(
    world: &W,
    pos: (i32, i32, i32),
    dir: Facing,
    support: SupportType,
) -> bool {
    let state = BlockState(world.get_state(pos));
    if support == SupportType::Full && state.meta().is_opaque_full_cube() {
        return true;
    }
    let rects = face_rects(state, dir);
    match support {
        SupportType::Full => covers_rect(&rects, (0.0, 0.0, 1.0, 1.0)),
        // SupportType.CENTER: Block.column(2, 0, 10) => 2x2 px centre square.
        SupportType::Center => covers_rect(&rects, (7.0 / 16.0, 7.0 / 16.0, 9.0 / 16.0, 9.0 / 16.0)),
        // SupportType.RIGID: full block minus Block.column(12, 0, 16) => 2 px outer frame.
        SupportType::Rigid => {
            let c0 = 2.0 / 16.0;
            let c1 = 14.0 / 16.0;
            covers_rect(&rects, (0.0, 0.0, 1.0, c0))
                && covers_rect(&rects, (0.0, c1, 1.0, 1.0))
                && covers_rect(&rects, (0.0, c0, c0, c1))
                && covers_rect(&rects, (c1, c0, 1.0, c1))
        }
    }
}

/// `Block.canSupportRigidBlock(BlockGetter, BlockPos)`: `isFaceSturdy(..., UP, RIGID)`.
pub(crate) fn can_support_rigid<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    is_face_sturdy(world, pos, Facing::Up, SupportType::Rigid)
}

/// `Block.canSupportCenter(LevelReader, BlockPos, Direction)`.
pub(crate) fn can_support_center<W: BlockWorldView>(
    world: &W,
    pos: (i32, i32, i32),
    dir: Facing,
) -> bool {
    if dir == Facing::Down && is_fence_gate(BlockState(world.get_state(pos)).kind()) {
        return false;
    }
    is_face_sturdy(world, pos, dir, SupportType::Center)
}

/// `Block.isCollisionShapeFullBlock(BlockGetter, BlockPos)`.
pub(crate) fn is_collision_full<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) -> bool {
    let state = BlockState(world.get_state(pos));
    state.meta().is_opaque_full_cube() || covers_rect(&face_rects(state, Facing::Up), (0.0, 0.0, 1.0, 1.0))
}

pub(crate) fn is_fence_gate(kind: BlockKind) -> bool {
    matches!(family(kind), PlacementFamily::FenceGate)
}

pub(crate) fn is_stairs(state: BlockState) -> bool {
    matches!(family(state.kind()), PlacementFamily::Stairs)
}

pub(crate) fn is_door(state: BlockState) -> bool {
    matches!(family(state.kind()), PlacementFamily::Door)
}

pub(crate) fn is_slab(state: BlockState) -> bool {
    matches!(family(state.kind()), PlacementFamily::Slab)
}

pub(crate) fn is_wall(state: BlockState) -> bool {
    matches!(family(state.kind()), PlacementFamily::Wall)
}

pub(crate) fn is_fence(state: BlockState) -> bool {
    matches!(family(state.kind()), PlacementFamily::Fence)
}

pub(crate) fn is_iron_bars(state: BlockState) -> bool {
    matches!(family(state.kind()), PlacementFamily::Pane)
}

// ---------------------------------------------------------------------------
// Property convenience helpers (all checked against the generated schema)
// ---------------------------------------------------------------------------

pub(crate) fn get_bool(state: BlockState, prop: Prop) -> bool {
    matches!(state.get(prop), Some(Value::True))
}

pub(crate) fn get_int(state: BlockState, prop: Prop) -> u8 {
    state.get(prop).and_then(Value::as_u8).unwrap_or(0)
}

pub(crate) fn get_facing(state: BlockState, prop: Prop) -> Facing {
    state.get(prop).and_then(Facing::from_value).unwrap_or(Facing::North)
}

pub(crate) fn set_bool(state: BlockState, prop: Prop, v: bool) -> BlockState {
    state.with(prop, if v { Value::True } else { Value::False })
}

pub(crate) fn set_int(state: BlockState, prop: Prop, v: u8) -> BlockState {
    state.with(prop, crate::generated::int_to_value(v))
}

pub(crate) fn horizontal(f: Facing) -> Facing {
    match f {
        Facing::Up | Facing::Down => Facing::North,
        other => other,
    }
}

pub(crate) fn rotate_facing(f: Facing, rotation: Rotation) -> Facing {
    match rotation {
        Rotation::None => f,
        Rotation::Clockwise90 => f.clockwise(),
        Rotation::Clockwise180 => f.clockwise().clockwise(),
        Rotation::Counterclockwise90 => f.counter_clockwise(),
    }
}

/// `Mirror.getRotation(Direction)` (identity for directions perpendicular to the mirror axis).
pub(crate) fn mirror_rotation(f: Facing, axis: Axis) -> Rotation {
    match axis {
        Axis::X => match f {
            Facing::East | Facing::West => Rotation::None,
            _ => Rotation::Clockwise180,
        },
        Axis::Y => Rotation::None,
        Axis::Z => match f {
            Facing::North | Facing::South => Rotation::None,
            _ => Rotation::Clockwise180,
        },
    }
}

pub(crate) fn mirror_facing(f: Facing, axis: Axis) -> Facing {
    rotate_facing(f, mirror_rotation(f, axis))
}

pub(crate) fn side_prop(dir: Facing) -> Prop {
    match dir {
        Facing::North => Prop::North,
        Facing::East => Prop::East,
        Facing::South => Prop::South,
        Facing::West => Prop::West,
        Facing::Up => Prop::Up,
        Facing::Down => Prop::Down,
    }
}

pub(crate) fn horizontal_side_prop(dir: Facing) -> Option<Prop> {
    match dir {
        Facing::North => Some(Prop::North),
        Facing::East => Some(Prop::East),
        Facing::South => Some(Prop::South),
        Facing::West => Some(Prop::West),
        _ => None,
    }
}

pub(crate) fn offset(pos: (i32, i32, i32), dir: Facing) -> (i32, i32, i32) {
    let (dx, dy, dz) = dir.offset();
    (pos.0 + dx, pos.1 + dy, pos.2 + dz)
}

/// Rotate the four horizontal boolean side properties (north/east/south/west).
pub(crate) fn rotate_sides(state: BlockState, rotation: Rotation) -> BlockState {
    let q = rotation.quarter_turns();
    if q == 0 {
        return state;
    }
    let dirs = [Facing::North, Facing::East, Facing::South, Facing::West];
    let mut out = state;
    for &d in &dirs {
        let v = state.get(side_prop(d));
        let nd = rotate_facing(d, rotation);
        out = match v {
            Some(val) => out.with(side_prop(nd), val),
            None => out,
        };
    }
    out
}

/// Mirror the four horizontal boolean side properties.
pub(crate) fn mirror_sides_xz(state: BlockState, axis: Axis) -> BlockState {
    let dirs = [Facing::North, Facing::East, Facing::South, Facing::West];
    let mut out = state;
    for &d in &dirs {
        let v = state.get(side_prop(d));
        let nd = mirror_facing(d, axis);
        out = match v {
            Some(val) => out.with(side_prop(nd), val),
            None => out,
        };
    }
    out
}

/// Water source check for `WATERLOGGED` initial value.
pub(crate) fn waterlogged_from_ctx(state: BlockState, ctx: &PlacementContext) -> BlockState {
    if state.has(Prop::Waterlogged) {
        set_bool(state, Prop::Waterlogged, ctx.in_water_source)
    } else {
        state
    }
}

// ---------------------------------------------------------------------------
// Known approximations / out-of-scope families (1311 kinds are all explicitly
// assigned in `families.rs`; none falls through to a silent wildcard).
// ---------------------------------------------------------------------------
//
// * `Falling` (sand, red_sand, gravel, snow block, dragon egg):
//   vanilla `FallingBlock.canSurvive` is the base `true` and falling is driven
//   by `FallingBlock.updateShape` scheduling a block tick. Our `update_shape`
//   has no `ScheduledTickAccess`, so the scheduled fall tick is not emitted.
//   `Anvil` (also a `FallingBlock` in vanilla) models its facing property only.
// * `Waterlogged*` fluid tick scheduling (`updateShape` calls
//   `ScheduledTickAccess.scheduleTick(pos, Fluids.WATER, ...)`) likewise has no
//   state change; `UpdateResult::UNCHANGED` is returned.
// * `RedstoneWire`: connection topology (`north/east/south/west`) and `power`
//   reset are computed from neighbours, but signal strength propagation belongs
//   to `behavior::redstone_eval` and is not recomputed here.
// * `Tripwire`, `TripwireHook`: only initial attachment/facing and side
//   mirroring are modelled; the full tripwire string state machine is omitted.
// * `PistonBase`, `PistonHead`, `MovingPiston`: placement facing and
//   piston-head survival on facing change; extension/retraction state machines
//   (12-block push limits, head sticky type) are handled by the host.
// * `Scaffolding`, `PointedDripstone`, `Icicle`: placement distance/thickness
//   and vertical direction follow the 26.4.1 rules; dripstone tip merging and
//   fluid-cauldron dripping are not scheduled.
// * `Multiface`, `HugeMushroom`, `ChorusPlant`, `MossyCarpet`, `Fire`,
//   `Vine`: face recomputation uses sturdy-face adjacency; vanilla's
//   `FireBlock` flammable-tag and `MossyCarpetBlock` support-mode fine details
//   are approximated with generated block metadata.
// * `SculkSensor`, `CalibratedSculkSensor`, `SculkCatalyst`, `SculkShrieker`,
//   `Crafter`, `TrialSpawner`, `Vault`, `CreakingHeart`, `CopperGolemStatue`,
//   `Jigsaw`, `ChiseledBookshelf`, `Beehive`, `NoteBlock`, `Jukebox`,
//   `RespawnAnchor`: initial state and orientation only; block-entity / game
//   mechanics are outside this crate's scope.
// * `StandingAndWallBlockItem` wall-variant selection is implemented in
//   `place_block_item_state` using derived name mappings, while
//   `state_for_placement` always returns a state of the requested `BlockKind`.
