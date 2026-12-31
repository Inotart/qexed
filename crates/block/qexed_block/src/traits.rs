//! Hand-written trait layer. Never touched by `tools/gen_blocks.py`.
//!
//! All traits are deliberately decoupled from the world/simulation crates: a host
//! implements [`BlockWorldView`] once and can then attach behaviour to any
//! [`BlockKind`] or typed state struct without modifying generated code.

use crate::generated::meta::{BlockEntityKind, BlockMeta, BreakInfo, SoundSet, sound_events};
use crate::generated::registry::BlockKind;
use crate::generated::states::{BlockState, StateView};
use crate::generated::{Facing, Half, Prop, Value};

/// Static identity + derived facts shared by all block state representations.
pub trait BlockType {
    fn kind(&self) -> BlockKind;
    fn state_id(&self) -> u32;
    fn meta(&self) -> BlockMeta {
        crate::generated::meta(self.state_id())
    }
    fn break_info(&self) -> BreakInfo {
        crate::generated::break_info(self.state_id())
    }
    fn with_prop(&self, prop: Prop, value: Value) -> BlockState {
        BlockState(self.state_id()).with(prop, value)
    }
}

impl<T: StateView> BlockType for T {
    fn kind(&self) -> BlockKind {
        StateView::kind(self)
    }
    fn state_id(&self) -> u32 {
        StateView::state_id(self)
    }
}

impl BlockType for BlockKind {
    fn kind(&self) -> BlockKind {
        *self
    }
    fn state_id(&self) -> u32 {
        self.first_state_id()
    }
}

/// Minimal host view over a block world, mirroring vanilla `LevelChunk.setBlockState`
/// update flags without binding to any storage layout.
///
/// Hot paths query only the single direction they need via [`Self::neighbor_state`];
/// hosts with chunk-based storage may override [`Self::neighbor_states`] to resolve
/// the chunk(s) once instead of six independent lookups.
pub trait BlockWorldView {
    /// State ID at `pos`, or 0 (air) for unloaded/out-of-bounds positions.
    fn get_state(&self, pos: (i32, i32, i32)) -> u32;
    fn set_state(&mut self, pos: (i32, i32, i32), state: u32, flags: UpdateFlags) -> bool;
    fn schedule_tick(&mut self, pos: (i32, i32, i32), delay: u32);

    /// Single-direction neighbour lookup; inlines to `get_state(pos + facing.offset())`.
    #[inline]
    fn neighbor_state(&self, pos: (i32, i32, i32), direction: crate::generated::Facing) -> u32 {
        let (dx, dy, dz) = direction.offset();
        self.get_state((pos.0 + dx, pos.1 + dy, pos.2 + dz))
    }

    /// Six direct neighbours ordered by `Facing::ALL`. Override in chunked
    /// worlds to batch chunk lookups; avoid in single-direction redstone paths.
    #[inline]
    fn neighbor_states(&self, pos: (i32, i32, i32)) -> [u32; 6] {
        let mut out = [0u32; 6];
        let mut i = 0;
        while i < 6 {
            out[i] = self.neighbor_state(pos, crate::generated::Facing::ALL[i]);
            i += 1;
        }
        out
    }
}

/// Bit flags aligned with vanilla `LevelChunk.setBlockState` plus project-specific hints.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct UpdateFlags(u32);

impl UpdateFlags {
    /// Notify neighbouring blocks of shape/state changes.
    pub const NEIGHBORS: Self = Self(1 << 0);
    /// Send the state change to tracking clients.
    pub const CLIENTS: Self = Self(1 << 1);
    /// Mark internal block/fluid caches dirty.
    pub const INTERNALS: Self = Self(1 << 2);
    /// Suppress chunk persistence for this change.
    pub const NO_SAVE: Self = Self(1 << 3);
    /// Recheck whether attached/dependent blocks remain supported.
    pub const SUPPORT_CHECK: Self = Self(1 << 4);
    /// Recompute heightmap entries for this column.
    pub const HEIGHTMAP: Self = Self(1 << 5);
    /// Update neighbouring redstone without immediate propagation.
    pub const REDSTONE_NO_PROPAGATE: Self = Self(1 << 6);

    pub const ALL: Self = Self(0x7F);

    pub const fn empty() -> Self { Self(0) }
    pub const fn bits(self) -> u32 { self.0 }
    pub const fn from_bits_truncate(bits: u32) -> Self { Self(bits & Self::ALL.0) }
    pub const fn contains(self, other: Self) -> bool { (self.0 & other.0) == other.0 }
    pub const fn intersects(self, other: Self) -> bool { (self.0 & other.0) != 0 }
    pub const fn union(self, other: Self) -> Self { Self(self.0 | other.0) }
    pub const fn intersection(self, other: Self) -> Self { Self(self.0 & other.0) }
    pub const fn with(self, other: Self) -> Self { Self(self.0 | other.0) }
    pub const fn without(self, other: Self) -> Self { Self(self.0 & !other.0) }
}

impl core::ops::BitOr for UpdateFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self { self.union(rhs) }
}
impl core::ops::BitAnd for UpdateFlags {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self { self.intersection(rhs) }
}

/// Hook invoked when neighbours, support, or scheduled updates change.
pub trait BlockUpdateHook {
    fn on_neighbor_update<W: BlockWorldView>(
        &self,
        world: &mut W,
        pos: (i32, i32, i32),
        from: Facing,
        new_neighbor: BlockState,
        flags: UpdateFlags,
    );
    fn on_support_changed<W: BlockWorldView>(
        &self,
        world: &mut W,
        pos: (i32, i32, i32),
        supported: bool,
        flags: UpdateFlags,
    ) {
        let _ = (world, pos, supported, flags);
    }
}

/// Connection masks for fences, walls, panes, rails, redstone wire, etc.
pub trait Connectable {
    /// Bitmask of sides that can connect (bit order: north, east, south, west, up, down).
    fn connection_mask(&self, world: &dyn BlockWorldView, pos: (i32, i32, i32)) -> u8;
    fn connects_to(&self, neighbor: BlockState, side: Facing) -> bool;
}

/// Redstone signal emission/propagation contract.
pub trait RedstoneSignal: BlockType {
    /// Signal emitted toward `side`; `None` is the undirected block-level
    /// strong signal (e.g. redstone block / lit redstone torch), so directional
    /// components such as diodes, levers and wires return 0 for `None`.
    fn emitted_signal(&self, side: Option<Facing>) -> u8;
    /// Weak signal emitted toward `side`.
    fn weak_signal(&self, side: Facing) -> u8 { self.emitted_signal(Some(side)) }
    /// Undirected block-level strong signal (e.g. redstone block).
    fn undirected_signal(&self) -> u8 { self.emitted_signal(None) }
    /// Vanilla `BlockState.getSignal(getter, pos, direction)` with world access.
    /// Needed by redstone wire whose output depends on neighbours.
    fn get_signal<W: BlockWorldView>(
        &self, _world: &W, _pos: (i32, i32, i32), side: Facing,
    ) -> u8 { self.emitted_signal(Some(side)) }
    /// Vanilla `BlockState.getDirectSignal(...)`.
    fn get_direct_signal<W: BlockWorldView>(
        &self, world: &W, pos: (i32, i32, i32), side: Facing,
    ) -> u8 { self.get_signal(world, pos, side) }
    /// Vanilla `RedstoneWireBlock.shouldConnectTo(state, getter, pos, direction)`.
    fn should_connect_to<W: BlockWorldView>(
        &self, _world: &W, _pos: (i32, i32, i32), _side: Facing,
    ) -> bool { false }
    fn conducts_redstone(&self) -> bool { self.meta().redstone_conductor }
}

/// Rotation, mirroring and facing queries.
pub trait Orientable {
    fn facing(&self) -> Option<Facing>;
    fn rotate_y(&self, quarter_turns: u8) -> BlockState;
    fn mirror(&self, axis: crate::generated::Axis) -> BlockState;
}

/// Two-part blocks: doors, beds, tall plants, pistons.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PartSlot { Lower, Upper, Head, Foot }

pub trait TwoPart {
    fn part(&self) -> Option<PartSlot>;
    /// Offset of the companion half relative to `self`'s position.
    fn companion_offset(&self) -> Option<(i32, i32, i32)>;
    fn is_complete<W: BlockWorldView>(&self, world: &W, pos: (i32, i32, i32)) -> bool;
}

/// Attachment/support rules (surface, side, hanging).
pub trait SupportRule: BlockType {
    fn can_survive<W: BlockWorldView>(&self, world: &W, pos: (i32, i32, i32)) -> bool;
    fn is_support_for(&self, other: BlockKind) -> bool { self.meta().redstone_conductor || other == BlockKind::Air }
}

/// Context for a player / dispenser interaction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UseContext {
    pub hand: u8,
    pub hit_face: Facing,
    pub sneaking: bool,
}

pub trait UseBehavior {
    fn on_use<W: BlockWorldView>(
        &self,
        world: &mut W,
        pos: (i32, i32, i32),
        ctx: &UseContext,
    ) -> bool;
    fn on_break<W: BlockWorldView>(&self, world: &mut W, pos: (i32, i32, i32), flags: UpdateFlags);
}

/// Random tick behaviour (deterministic seed, no RNG crate dependency).
pub trait RandomTick {
    fn random_tick<W: BlockWorldView>(&self, world: &mut W, pos: (i32, i32, i32), seed: u64);
}

/// Scheduled tick behaviour (light, fluid, redstone, crop growth).
pub trait ScheduledTick {
    fn scheduled_tick<W: BlockWorldView>(&self, world: &mut W, pos: (i32, i32, i32), payload: u32);
}

/// Block entity owning/validation contract.
pub trait BlockEntityBehavior {
    fn block_entity_kind(&self) -> Option<BlockEntityKind>;
    fn on_entity_tick<W: BlockWorldView>(&self, world: &mut W, pos: (i32, i32, i32));
}

/// Sound selection profile; defaults to the generated sound set's events.
pub trait SoundProfile {
    fn sound_set(&self) -> SoundSet;
    fn volume(&self) -> f32 { 1.0 }
    fn pitch(&self) -> f32 { 1.0 }
    fn break_sound(&self) -> &'static str { sound_events(self.sound_set()).break_sound }
    fn step_sound(&self) -> &'static str { sound_events(self.sound_set()).step_sound }
    fn place_sound(&self) -> &'static str { sound_events(self.sound_set()).place_sound }
    fn hit_sound(&self) -> &'static str { sound_events(self.sound_set()).hit_sound }
    fn fall_sound(&self) -> &'static str { sound_events(self.sound_set()).fall_sound }
}

impl SoundProfile for BlockState {
    fn sound_set(&self) -> SoundSet {
        crate::generated::meta(self.to_id()).sound_set
    }
}

/// Convenience: the vertical half of a door, trapdoor, or tall plant.
pub fn half_is_upper(half: Half) -> bool {
    matches!(half, Half::Top | Half::Upper)
}
