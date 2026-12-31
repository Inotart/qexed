//! Block-entity skeleton: how to attach typed entities to blocks without
//! coupling `qexed_block` to NBT, inventory or world-storage crates.
//!
//! Step 1: query the generated `BlockEntityKind` for a state (`block_entity_for_state`).
//! Step 2: implement [`BlockEntityStore`] in the host (backed by your chunk map).
//! Step 3: implement [`BlockEntityBehavior`] for each kind you support, mirroring
//!         the [`FurnaceBehavior`] example below.

use crate::generated::states::BlockState;
use crate::generated::{BlockEntityKind, BlockKind};
use crate::traits::{BlockEntityBehavior, BlockWorldView, UpdateFlags};

/// O(1) const lookup generated from 26.4.1 `BlockEntityTypes`.
pub const fn block_entity_for_kind(kind: BlockKind) -> Option<BlockEntityKind> {
    crate::generated::block_entity_kind(kind)
}

/// Returns the block entity type required by this state, if any.
/// Only ~130 of 1311 blocks have one (chests, furnaces, signs, hoppers, ...).
pub const fn block_entity_for_state(state: BlockState) -> Option<BlockEntityKind> {
    state.block_entity_kind()
}

/// Validity check matching vanilla `BlockEntityType.isValid(state)`.
pub const fn is_valid_block_entity(state: BlockState, kind: BlockEntityKind) -> bool {
    match block_entity_for_state(state) {
        Some(actual) => actual as u8 == kind as u8,
        None => false,
    }
}

/// Host-owned storage contract for block entity instances.
/// The host chooses its own entity type (NBT-backed, ECS component, etc.).
pub trait BlockEntityStore {
    type Entity;
    fn get(&self, pos: (i32, i32, i32)) -> Option<&Self::Entity>;
    fn get_mut(&mut self, pos: (i32, i32, i32)) -> Option<&mut Self::Entity>;
    fn insert(&mut self, pos: (i32, i32, i32), kind: BlockEntityKind, entity: Self::Entity);
    fn remove(&mut self, pos: (i32, i32, i32)) -> Option<Self::Entity>;
}

/// Factory creating an entity instance for a newly placed block state.
pub trait BlockEntityFactory<E> {
    fn create(kind: BlockEntityKind, state: BlockState) -> Option<E>;
}

/// Concrete example: furnace behaviour bound to the generated `Furnace` kind.
/// Real cooking logic belongs in the host; `qexed_block` only declares identity
/// and lifecycle hooks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FurnaceBehavior;

impl BlockEntityBehavior for FurnaceBehavior {
    fn block_entity_kind(&self) -> Option<BlockEntityKind> {
        Some(BlockEntityKind::Furnace)
    }

    fn on_entity_tick<W: BlockWorldView>(&self, world: &mut W, pos: (i32, i32, i32)) {
        let state = BlockState(world.get_state(pos));
        if !is_valid_block_entity(state, BlockEntityKind::Furnace) {
            return;
        }
        // Host drives fuel/progress here; toggle generated lit state via:
        let lit = crate::generated::states::LitState::from_id(state.to_id()).with_lit(true);
        world.set_state(pos, lit.to_id(), UpdateFlags::CLIENTS.with(UpdateFlags::INTERNALS));
    }
}

/// Example chest behaviour skeleton.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ChestBehavior;

impl BlockEntityBehavior for ChestBehavior {
    fn block_entity_kind(&self) -> Option<BlockEntityKind> {
        Some(BlockEntityKind::Chest)
    }

    fn on_entity_tick<W: BlockWorldView>(&self, _world: &mut W, _pos: (i32, i32, i32)) {}
}
