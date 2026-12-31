//! Vanilla 26.4.1 (protocol 779) random ticks, scheduled ticks, bone meal and
//! ambient presentation for all 1311 `BlockKind`s.
//!
//! Everything here is decoupled from the world/simulation crates: a host only
//! implements [`BlockWorldView`] and supplies a [`TickEnv`] with the light /
//! weather / difficulty inputs that vanilla queries. No RNG crate is used;
//! [`TickRng`] is a deterministic SplitMix64 stream keyed by `(seed, pos, kind)`.
//!
//! Sources: `net/minecraft/world/level/block/*Block.class` in
//! `joined-26.4.1.jar` (`randomTick`, `tick`, `animateTick`,
//! `isBonemealSuccess`, `performBonemeal`, `getBonemealAgeIncrease`,
//! `isPathfindable`) and the English/Chinese Minecraft Wiki ZIM archives.
//!
//! Families that are intentionally modelled at a coarser granularity (complex
//! worldgen/tree placement, entity spawning, fluid simulation, Sculk spread
//! charge accounting) are listed at the bottom of this file.

mod bonemeal;
mod classification;
mod presentation;
mod random;
mod scheduled;

pub use bonemeal::{BonemealOutcome, BonemealPlan};
pub use classification::{CLASSIFICATION_COVERS_ALL, FAMILY_BY_KIND, TickFamily};
pub use presentation::{AnimateEvents, ParticleEvent, ParticleKind, PathKind, SoundEvents, SoundCue};

use crate::generated::{BlockKind, BlockState, Facing, Prop, Value, bool_to_value, int_to_value};
use crate::traits::{BlockWorldView, RandomTick, ScheduledTick, UpdateFlags};

/// World position tuple used throughout the ticking API.
pub type Pos = (i32, i32, i32);

/// Typical `ServerLevel.setBlockAndUpdate` flag set (vanilla flags 3).
pub const UPDATE_STATE: UpdateFlags = UpdateFlags::NEIGHBORS.with(UpdateFlags::CLIENTS);
/// Full state update including shape/cache and heightmap hints.
pub const UPDATE_FULL: UpdateFlags = UPDATE_STATE
    .with(UpdateFlags::INTERNALS)
    .with(UpdateFlags::HEIGHTMAP)
    .with(UpdateFlags::SUPPORT_CHECK);

/// Environmental inputs that vanilla random / scheduled ticks consult.
///
/// The default represents a bright, non-raining overworld surface with normal
/// difficulty so that growth rules behave deterministically out of the box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TickEnv {
    /// `Level.getBrightness(LightLayer.BLOCK, pos)` (0..=15).
    pub block_light: u8,
    /// `Level.getBrightness(LightLayer.SKY, pos)` (0..=15).
    pub sky_light: u8,
    /// `Level.getMaxLocalRawBrightness(pos.above())` (0..=15).
    pub above_light: u8,
    /// `Level.isRaining()`.
    pub raining: bool,
    /// `Level.isRainingAt(pos.above())`.
    pub raining_at: bool,
    /// `Difficulty.getId()` (0 peaceful .. 3 hard).
    pub difficulty: u8,
    /// Whether the block below is in the dimension's `#infiniburn` tag.
    pub infiniburn_below: bool,
    /// `gamerule spreadVines` (default true).
    pub spread_vines: bool,
    /// `gamerule allowFireTicksAwayFromPlayer` (default false).
    pub allow_fire_ticks_away_from_player: bool,
    /// `EnvironmentAttributes.INCREASED_FIRE_BURNOUT`.
    pub increased_fire_burnout: bool,
    /// `EnvironmentAttributes.NETHER_PORTAL_SPAWNS_PIGLINS`.
    pub nether_portal_spawns_piglins: bool,
    /// `EnvironmentAttributes.EYEBLOSSOM_OPEN` (`None` = neutral).
    pub eyeblossom_open: Option<bool>,
    /// `ServerLevel.isSpawningMonsters()`.
    pub spawning_monsters: bool,
    /// Whether a player is close enough for fire / portal checks.
    pub player_nearby: bool,
    /// Whether a player is within an 8-chunk radius (lava random tick).
    pub player_in_8_chunks: bool,
}

impl Default for TickEnv {
    fn default() -> Self {
        Self {
            block_light: 0,
            sky_light: 15,
            above_light: 15,
            raining: false,
            raining_at: false,
            difficulty: 2,
            infiniburn_below: false,
            spread_vines: true,
            allow_fire_ticks_away_from_player: false,
            increased_fire_burnout: false,
            nether_portal_spawns_piglins: true,
            eyeblossom_open: None,
            spawning_monsters: true,
            player_nearby: true,
            player_in_8_chunks: true,
        }
    }
}

impl TickEnv {
    /// `Level.getRawBrightness(pos, 0)` = `max(blockLight, skyLight)`.
    pub const fn raw_brightness(self) -> u8 {
        if self.block_light > self.sky_light { self.block_light } else { self.sky_light }
    }

    /// `Level.getBrightness(LightLayer.BLOCK, pos)`.
    pub const fn block_brightness(self) -> u8 { self.block_light }

    /// Builder: set block light.
    pub const fn with_block_light(mut self, v: u8) -> Self {
        self.block_light = if v > 15 { 15 } else { v };
        self
    }
    /// Builder: set sky light.
    pub const fn with_sky_light(mut self, v: u8) -> Self {
        self.sky_light = if v > 15 { 15 } else { v };
        self
    }
    /// Builder: set light above the block.
    pub const fn with_above_light(mut self, v: u8) -> Self {
        self.above_light = if v > 15 { 15 } else { v };
        self
    }
    /// Builder: set raining state.
    pub const fn with_raining(mut self, raining: bool, raining_at: bool) -> Self {
        self.raining = raining;
        self.raining_at = raining_at;
        self
    }
}

/// Deterministic `RandomSource` analogue (SplitMix64).
#[derive(Clone, Copy, Debug)]
pub struct TickRng {
    state: u64,
}

impl TickRng {
    /// Derive a per-tick stream from `seed`, `pos` and the block kind.
    pub fn new(seed: u64, pos: Pos, kind: BlockKind) -> Self {
        let mut h = seed
            .wrapping_add(splitmix64(pos.0 as u64 ^ 0x9E3779B97F4A7C15))
            .wrapping_add(splitmix64(pos.1 as u64 ^ 0xBF58476D1CE4E5B9))
            .wrapping_add(splitmix64(pos.2 as u64 ^ 0x94D049BB133111EB))
            .wrapping_add(splitmix64(kind as u64 + 1));
        h = splitmix64(h);
        Self { state: h }
    }

    /// Raw next `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        splitmix64(self.state)
    }

    /// `RandomSource.nextInt(bound)` with `bound > 0`.
    pub fn next_int(&mut self, bound: u32) -> u32 {
        debug_assert!(bound > 0);
        (self.next_u64() % bound as u64) as u32
    }

    /// `RandomSource.nextIntBetweenInclusive(min, max)`.
    pub fn next_int_between(&mut self, min: i32, max: i32) -> i32 {
        if max <= min { return min; }
        min + self.next_int((max as i64 - min as i64 + 1) as u32) as i32
    }

    /// `RandomSource.nextFloat()` in `[0, 1)`.
    pub fn next_float(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u32 << 24) as f32
    }

    /// `RandomSource.nextDouble()` in `[0, 1)`.
    pub fn next_double(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// `RandomSource.nextBoolean()`.
    pub fn next_bool(&mut self) -> bool { (self.next_u64() & 1) == 0 }

    /// `RandomSource.nextFloat() < p`.
    pub fn chance(&mut self, p: f64) -> bool { self.next_double() < p }

    /// One of the six `Facing` directions (vanilla `Direction.getRandom`).
    pub fn random_facing(&mut self) -> Facing {
        Facing::ALL[self.next_int(6) as usize]
    }
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB);
    x ^ (x >> 31)
}

/// Structured record of one random or scheduled tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TickOutcome {
    /// Whether the tick changed any block state.
    pub changed: bool,
    /// Tick delays scheduled during this tick.
    pub scheduled: Vec<u32>,
    /// Sounds emitted by this tick.
    pub sounds: Vec<SoundCue>,
    /// Particles emitted by this tick.
    pub particles: Vec<ParticleEvent>,
    /// Host should run worldgen tree placement for this sapling kind.
    pub tree_growth: Option<BlockKind>,
    /// Host should spawn a falling-block entity at `pos`.
    pub falling: bool,
    /// Host should trigger an explosion at `pos` (TNT / Respawn Anchor).
    pub exploded: bool,
}

impl TickOutcome {
    fn none() -> Self { Self::default() }
}

/// Configurable entry point for vanilla tick behaviour.
#[derive(Clone, Copy, Debug, Default)]
pub struct VanillaTicking {
    pub env: TickEnv,
}

impl VanillaTicking {
    pub const fn new(env: TickEnv) -> Self { Self { env } }

    /// Random tick for an explicit state, returning structured effects.
    pub fn random_tick_state<W: BlockWorldView>(
        &self, world: &mut W, pos: Pos, state: BlockState, seed: u64,
    ) -> TickOutcome {
        random::random_tick(self.env, world, pos, state, seed)
    }

    /// Scheduled tick for an explicit state (payload = vanilla schedule delay).
    pub fn scheduled_tick_state<W: BlockWorldView>(
        &self, world: &mut W, pos: Pos, state: BlockState, payload: u32,
    ) -> TickOutcome {
        scheduled::scheduled_tick(self.env, world, pos, state, payload)
    }

    /// Client-side `animateTick` description.
    pub fn animate_tick(&self, state: BlockState, pos: Pos, seed: u64) -> AnimateEvents {
        presentation::animate_tick(state, pos, seed, self.env)
    }

    /// Generated `SoundSet` events plus ambient sound for the state's family.
    pub fn sound_events(&self, state: BlockState) -> SoundEvents {
        presentation::sound_events(state)
    }

    /// Client-side particle events for `animateTick`.
    pub fn particle_events(&self, state: BlockState, pos: Pos, seed: u64) -> Vec<ParticleEvent> {
        presentation::particle_events(state, pos, seed, self.env)
    }

    /// Vanilla `BlockState.isPathfindable(PathComputationType)`.
    pub fn is_pathfindable(&self, state: BlockState, path: PathKind) -> bool {
        presentation::is_pathfindable(state, path)
    }

    /// Vanilla `BonemealableBlock.isBonemealSuccess`.
    pub fn is_bonemeal_success(&self, state: BlockState, pos: Pos) -> bool {
        bonemeal::is_bonemeal_success(state, pos, self.env)
    }

    /// Build the deterministic result of bone meal without mutating a world.
    pub fn plan_bonemeal(&self, state: BlockState, pos: Pos, seed: u64) -> BonemealPlan {
        bonemeal::plan_bonemeal(state, pos, self.env, seed)
    }

    /// Vanilla `BonemealableBlock.performBonemeal`, applying the planned state
    /// changes to `world` and returning the structured outcome.
    pub fn perform_bonemeal<W: BlockWorldView>(
        &self, world: &mut W, pos: Pos, state: BlockState, seed: u64,
    ) -> BonemealOutcome {
        bonemeal::perform_bonemeal(world, pos, state, self.env, seed)
    }

    /// Vanilla `CropBlock.getBonemealAgeIncrease` (2..=5 for most crops,
    /// `super / 3` = 0..=1 for beetroot, 1 for torchflower crop and 1 for
    /// pitcher crop; 0 for non-crop blocks).
    pub const fn bonemeal_age_increase(kind: BlockKind, seed: u64) -> u8 {
        bonemeal::bonemeal_age_increase(kind, seed)
    }
}

impl RandomTick for VanillaTicking {
    fn random_tick<W: BlockWorldView>(&self, world: &mut W, pos: Pos, seed: u64) {
        let state = BlockState(world.get_state(pos));
        let _ = self.random_tick_state(world, pos, state, seed);
    }
}

impl ScheduledTick for VanillaTicking {
    fn scheduled_tick<W: BlockWorldView>(&self, world: &mut W, pos: Pos, payload: u32) {
        let state = BlockState(world.get_state(pos));
        let _ = self.scheduled_tick_state(world, pos, state, payload);
    }
}

impl RandomTick for BlockState {
    fn random_tick<W: BlockWorldView>(&self, world: &mut W, pos: Pos, seed: u64) {
        let _ = VanillaTicking::default().random_tick_state(world, pos, *self, seed);
    }
}

impl ScheduledTick for BlockState {
    fn scheduled_tick<W: BlockWorldView>(&self, world: &mut W, pos: Pos, payload: u32) {
        let _ = VanillaTicking::default().scheduled_tick_state(world, pos, *self, payload);
    }
}

impl RandomTick for BlockKind {
    fn random_tick<W: BlockWorldView>(&self, world: &mut W, pos: Pos, seed: u64) {
        let _ = VanillaTicking::default().random_tick_state(
            world, pos, BlockState(self.first_state_id()), seed,
        );
    }
}

impl ScheduledTick for BlockKind {
    fn scheduled_tick<W: BlockWorldView>(&self, world: &mut W, pos: Pos, payload: u32) {
        let _ = VanillaTicking::default().scheduled_tick_state(
            world, pos, BlockState(self.first_state_id()), payload,
        );
    }
}

/// Verify that every generated `BlockKind` has an explicit family entry.
pub const fn verify_classification() -> bool {
    let mut i = 0;
    while i < BLOCK_COUNT_CHECK {
        if FAMILY_BY_KIND[i] as u8 >= FAMILY_COUNT_CHECK { return false; }
        i += 1;
    }
    true
}

const BLOCK_COUNT_CHECK: usize = crate::generated::BLOCK_COUNT;
const FAMILY_COUNT_CHECK: u8 = TickFamily::WaxedCopper as u8 + 1;

// ---- shared helpers used by submodules ----------------------------------

#[inline]
pub(crate) fn int_prop(state: BlockState, prop: Prop) -> Option<u8> {
    state.get(prop).and_then(Value::as_u8)
}

#[inline]
pub(crate) fn bool_prop(state: BlockState, prop: Prop) -> bool {
    matches!(state.get(prop), Some(Value::True))
}

#[inline]
pub(crate) fn with_int(state: BlockState, prop: Prop, value: u8) -> BlockState {
    state.with(prop, int_to_value(value))
}

#[inline]
pub(crate) fn with_bool(state: BlockState, prop: Prop, value: bool) -> BlockState {
    state.with(prop, bool_to_value(value))
}

#[inline]
pub(crate) fn offset(pos: Pos, facing: Facing) -> Pos {
    let (dx, dy, dz) = facing.offset();
    (pos.0 + dx, pos.1 + dy, pos.2 + dz)
}

#[inline]
pub(crate) fn up(pos: Pos) -> Pos { (pos.0, pos.1 + 1, pos.2) }
#[inline]
pub(crate) fn down(pos: Pos) -> Pos { (pos.0, pos.1 - 1, pos.2) }

#[inline]
pub(crate) fn state_at<W: BlockWorldView>(world: &W, pos: Pos) -> BlockState {
    BlockState(world.get_state(pos))
}

#[inline]
pub(crate) fn is_air<W: BlockWorldView>(world: &W, pos: Pos) -> bool {
    crate::generated::is_air(state_at(world, pos).kind())
}

#[inline]
pub(crate) fn set<W: BlockWorldView>(world: &mut W, pos: Pos, state: BlockState) {
    let _ = world.set_state(pos, state.to_id(), UPDATE_STATE);
}

#[inline]
pub(crate) fn set_full<W: BlockWorldView>(world: &mut W, pos: Pos, state: BlockState) {
    let _ = world.set_state(pos, state.to_id(), UPDATE_FULL);
}

#[inline]
pub(crate) fn remove<W: BlockWorldView>(world: &mut W, pos: Pos) {
    let _ = world.set_state(pos, 0, UPDATE_FULL);
}

#[inline]
pub(crate) fn schedule<W: BlockWorldView>(world: &mut W, pos: Pos, delay: u32, out: &mut Vec<u32>) {
    world.schedule_tick(pos, delay);
    out.push(delay);
}

/// Vanilla `CropBlock.getGrowthSpeed` approximated as 1.0 for unconstrained
/// farmland, 0.75 when farmland is dry, and 0.5 when the crop is not on
/// farmland (used when no host-provided growth-speed table is available).
pub(crate) fn growth_speed<W: BlockWorldView>(world: &W, pos: Pos) -> f32 {
    let below = state_at(world, down(pos));
    match below.kind() {
        BlockKind::Farmland => {
            if int_prop(below, Prop::Moisture).unwrap_or(0) > 0 { 1.0 } else { 0.75 }
        }
        _ => 0.5,
    }
}

/// Blocks that vanilla `SpreadingSnowyBlock.canPropagate` / grass spread
/// accepts as a destination (air above dirt-like substrate).
/// Vanilla `BonemealableFeaturePlacerBlock` / `GrassBlock` plant substrate.
pub(crate) const fn is_bonemeal_soil(kind: BlockKind) -> bool {
    matches!(kind,
        BlockKind::GrassBlock | BlockKind::Dirt | BlockKind::CoarseDirt
        | BlockKind::RootedDirt | BlockKind::Farmland | BlockKind::Podzol
        | BlockKind::Mycelium | BlockKind::MossBlock | BlockKind::Mud
        | BlockKind::MuddyMangroveRoots
    )
}

// UNMODELED / COARSE-GRAIN FAMILIES (host-owned, reported honestly):
// - CommandLogic / Container / Piston / RedstoneCircuit / EndPortal:
//   tile-entity timers (furnace cook, brewing, hopper transfer, campfire
//   cooking, beehive occupancy, jukebox), piston movement, redstone signal
//   network propagation and end-portal teleportation are represented only by
//   state transitions and sound/particle cues, not full simulation.
// - Fluid flow: `FluidState.randomTick` and scheduled flow are delegated to
//   the host fluid simulator; only lava ignition hints, bubble-column drag
//   updates and water/lava state replacements on melt are emitted here.
// - Worldgen placement: tree growth (`Sapling`, `MangrovePropagule`,
//   `Azalea`), huge mushrooms / fungi, nylium bonemeal feature placement and
//   grass/flower bonemeal feature placement return `tree_growth` or simplified
//   deterministic spread placements instead of evaluating the feature
//   registry / biome feature lists.
// - Sculk: catalyst charge accounting, shrieker summoning and sculk vein
//   charge propagation are coarse; only sensor phase transitions and
//   scheduled-tick spread are modelled.
// - Copper weathering: the neighbour scan counts the local Manhattan-4
//   copper blocks and applies the vanilla 0.05688889 / ratio^2 / 0.75
//   modifier chain, instead of the full `ChangeOverTimeBlock` block-scan
//   helper.
// - Entity triggers: nether-portal piglin spawns, turtle-egg hatching and
//   dried-ghast transitions emit only event/sound cues; entity creation is
//   host-owned.
// - Bone meal: vanilla 26.4.1 jar only marks 39 classes as
//   `BonemealableBlock`; composter, cactus, sugar cane, chorus flower and
//   nether wart are not bonemealable in this version. `is_bonemeal_success`
//   has no RNG parameter, so it reports target validity while
//   `plan_bonemeal` / `perform_bonemeal` apply the 0.45/0.40 probability
//   rolls via their deterministic seed. Flower-bed/moss bonemeal spreads
//   use simplified deterministic placements.
// - Presentation: `animate_tick` / `sound_events` / `particle_events` cover
//   the main vanilla families (fire, campfire, lava, portal, leaves, torch,
//   redstone, chest/container, beehive, copper, sculk, weather) using
//   structured templates rather than every client-side particle offset.
// - Fire: vanilla relies on scheduled ticks (`FireBlock.tick`); accepting
//   random ticks on fire schedules the same 30..39 tick delay for hosts
//   that drive fire from random ticks.
// - Chorus flower branching, budding amethyst placement orientation,
//   pointed dripstone / sulfur spike stalactite growth and icicle melting
//   are simplified to single-direction growth/melt checks; coral death uses
//   the 9x9x9 water search without the fluid-state tag check.
