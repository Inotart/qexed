//! Vanilla 26.4.1 (protocol 779) block-entity behaviours for every generated
//! `BlockEntityKind`, decoupled from NBT / inventory / world-storage crates.
//!
//! Step 1: query the generated `BlockEntityKind` for a state (`block_entity_for_state`).
//! Step 2: implement [`BlockEntityStore`] in the host (backed by your chunk map).
//! Step 3: implement [`BlockEntityBehavior`] for each kind you support, mirroring
//!         the [`FurnaceBehavior`] example below, or store a [`VanillaBlockEntity`]
//!         (structured state + pure `server_tick` / comparator methods).
//!
//! Mapping to vanilla code:
//! * `core.rs`   — static per-kind specs: type id, slot count/roles, ticker
//!   class, comparator rule, drop rule and saved NBT keys.
//! * `states.rs` — structured state models + pure tick/comparator methods that
//!   mirror `net/minecraft/world/level/block/entity/*BlockEntity`.
//! * `tick.rs`   — `BlockEntityData` (48 variants) / [`VanillaBlockEntity`]
//!   dispatch over `BlockWorldView`.
//!
//! See the "COVERAGE / CAVEATS" comment at the bottom of this file for the
//! exact list of behaviours that remain host-owned or coarser than vanilla.

mod core;
mod states;
mod tick;

pub use core::{
    ALL_BLOCK_ENTITY_KINDS, BANNER_VANILLA_TYPE_ID, BlockEntitySpec, ComparatorRule, DropKind,
    ItemStack, Pos, TickerKind, spec_for_kind,
};
pub use states::{
    BeaconEffect, BeaconState, BeaconTickResult, BEACON_EFFECTS, BannerPatternLayer, BannerState,
    BeeOccupant, BeehiveState, BeehiveTickResult, BellState, BellTickResult, BrewingFuel,
    BrewingRules, BrewingStandState, BrewingTickResult, BrushResult, BrushableState, CampfireCooked,
    CampfireState, ChiseledBookshelfState, CommandBlockState, ComparatorState, ConduitState,
    ConduitTickResult, CrafterState, CrafterTickResult, CreakingHeartState, CreakingHeartTickResult,
    DecoratedPotState, DEFAULT_POT_SHERD, EmptyBlockEntityState, EnchantingAnimationFrame,
    EnchantingTableState, EndGatewayState, EnderChestState, FurnaceRecipe, FurnaceState,
    FurnaceTickInput, FurnaceTickResult, GameProfileLite, HopperState, HopperTickAction,
    JigsawJoint, JigsawState, JukeboxState, JukeboxTickResult, LecternState, MobSpawnerState,
    MobSpawnerTickResult, MovingPistonState, PistonTickResult, PotentSulfurPhase, PotentSulfurState,
    PotentSulfurTickResult, SculkSensorState, SculkShriekerEvent, SculkShriekerState,
    ShelfState, ShulkerAnimationStatus, ShulkerBoxState, SignState, SignText, SkullState,
    SpawnPotential, StructureBlockState, StructureMirror, StructureMode, StructureRotation,
    TestBlockMode, TestBlockState, TestInstanceStatus, TestInstanceState, TrialSpawnerConfig,
    TrialSpawnerGuiState, TrialSpawnerState, TrialSpawnerTickResult, VaultConfigData,
    VaultGuiState, VaultServerData, VaultSharedData, VaultState, VaultTickResult, VibrationData, WobbleStyle,
    container_comparator_signal, calibrated_accepts_from, move_one_item,
};
pub use tick::{
    BE_UPDATE_FLAGS, BlockEntityData, BlockEntityEvent, VanillaBlockEntity,
    comparator_rule_for_kind, ticker_kind_for_kind,
};

use crate::generated::states::BlockState;
pub use crate::generated::{BlockEntityKind, BlockKind};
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
/// and lifecycle hooks.  For the full 26.4.1 furnace simulation use
/// [`FurnaceState::server_tick`] / [`VanillaBlockEntity`].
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

/// Kind-tagged [`BlockEntityBehavior`] marker usable by hosts that keep their
/// own entity storage but want a uniform trait object per generated kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KindBehavior {
    pub kind: BlockEntityKind,
}

impl KindBehavior {
    pub const fn new(kind: BlockEntityKind) -> Self {
        Self { kind }
    }

    pub const fn spec(&self) -> BlockEntitySpec {
        spec_for_kind(self.kind)
    }
}

impl BlockEntityBehavior for KindBehavior {
    fn block_entity_kind(&self) -> Option<BlockEntityKind> {
        Some(self.kind)
    }

    fn on_entity_tick<W: BlockWorldView>(&self, world: &mut W, pos: (i32, i32, i32)) {
        let state = BlockState(world.get_state(pos));
        // Stateful ticks live on `VanillaBlockEntity::tick` / per-kind state
        // structs; this trait hook only verifies kind/state validity.
        let _ = is_valid_block_entity(state, self.kind);
    }
}

/// Return the marker behaviour for any generated `BlockEntityKind`.
pub const fn behavior_for_kind(kind: BlockEntityKind) -> KindBehavior {
    KindBehavior::new(kind)
}

// ---------------------------------------------------------------------------
// COVERAGE / CAVEATS (honest list of fields/behaviours not modelled exactly)
// ---------------------------------------------------------------------------
// 1. Generated layer mismatch: vanilla 26.4.1 `BlockEntityTypes` registers 49
//    types, but `src/generated/779/meta.rs::BlockEntityKind` has only 48
//    variants and omits `minecraft:banner` (`BannerBlockEntity`).  Banner data
//    is modelled separately as `BannerState` (type id `BANNER_VANILLA_TYPE_ID`);
//    generated `block_entity_kind()` still reports `None` for banner blocks
//    until the generated table is fixed.
// 2. The scope mentions barrier, light, bed, candle cake, chest boat and
//    nether portal block entities.  In 26.4.1 these blocks have no
//    `BlockEntityType` (barrier/light/nether portal/bed/candle cake are
//    stateless; chest boats are entities), so they intentionally have no kind.
// 3. NBT encoding is intentionally not implemented here: `nbt_fields` lists the
//    keys read by `loadAdditional`/written by `saveAdditional`; nested
//    structures (sign `front_text`, banner `patterns`, trial-spawner `Packed`,
//    vault `config`/`server_data`/`shared_data`, test-instance `data`) are
//    represented as typed structs instead of Tag compounds.
// 4. Recipe / registry / entity lookups are host callbacks: furnace smelting
//    recipes + burn durations (`FurnaceTickInput`), brewing fuel/ingredients/
//    recipes (`BrewingRules`), campfire cooking recipe, beacon pyramid scan,
//    mob-spawner entity selection/spawn placement, vault loot tables, trial-
//    spawner spawn potentials/loot ejection and hopper destination containers.
//    `VanillaBlockEntity::tick` provides the recipe-free subset (lit-state
//    sync, hopper cooldown, campfire progress with raw-item fallback, jukebox
//    timer, vibration travel, moving-piston finalize, ...).
// 5. Coarser / deterministic approximations, kept explicit here:
//    * `EnchantingTableState::animation_tick` is a deterministic client book
//      animation (vanilla uses `RandomSource`).
//    * `ConduitState::server_tick` frame validation (3x3x3/5x5x5 shell scan),
//      hostile-mob target selection and 13-second effect refresh are supplied
//      as a block count + host effects.
//    * `BellState` resonance/glow search radii and raider highlighting are
//      represented by flags instead of entity searches.
//    * `BeaconState` pyramid layer validation is delegated to the host;
//      effects/levels/range/durations mirror 26.4.1 constants.
//    * `MobSpawnerState` spawn attempt count/placement/light checks and
//      `SpawnPotentials` weighted selection are simplified (single broadcast
//      result + entity id); client `spin` is an interpolation counter.
//    * `TrialSpawnerState` / `VaultState` state machines mirror state names,
//      timers, counters and transition order, but player line-of-sight/range
//      checks, mob tracking distance, reward rolls and ominous conversion are
//      host-owned; trial-spawner default config values are the vanilla
//      trial-chamber baseline (6 total / 2 simultaneous, +2/+1 per extra
//      player, 40 ticks between spawns, range 4); rarer config variants are
//      loaded from the registry in vanilla and only partially represented.
//    * `PotentSulfurState` combines the four vanilla tickers into periodic
//      effect/particle/sound/launch flags; nausea application, geyser physics
//      and entity launch velocity are host-owned.
//    * `SculkCatalyst` has no persisted fields; game-event listener/bloom
//      cursor is host-owned.  Sculk sensor/shrieker vibration travel and
//      warning levels are modelled, but full game-event frequency tables and
//      calibrated-sensor 2-block amethyst calibration filtering are simplified
//      to `calibrated_accepts_from`.
//    * `MovingPistonState` progress/finalize timing matches bytecode, but
//      entity collision pushing/sticking is host-owned.
//    * `EndGatewayState` age/cooldown/spawn percentages match bytecode
//      constants; exit portal search/creation and teleportation are host-owned.
//    * `JukeboxState` stores resolved song length/comparator output supplied
//      when a record is inserted; playlist container scanning is host-owned.
//    * `SignState`, `SkullState`, `StructureBlockState`, `JigsawState`,
//      `CommandBlockState`, `TestBlockState`, `TestInstanceState` model saved
//      fields and flags; command execution, structure save/load, jigsaw
//      generation and game-test execution remain host-side.
//    * `BrushableState::brush` uses the 10-tick cooldown, 40-tick decay window
//      and 10-brush completion constants; exact loot table resolution is host.
//    * `HopperState` models cooldown/ticked-game-time; slot face restrictions
//      (WorldlyContainer) and container-to-container transfers use
//      `move_one_item` plus host filtering.
//    * Drop notes summarize vanilla loot/drop behaviour; exact loot tables,
//      explosion/piston destruction rules and Silk Touch edge cases are host.
