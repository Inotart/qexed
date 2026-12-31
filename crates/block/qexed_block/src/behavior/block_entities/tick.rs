//! Per-kind state enum, tick dispatch and comparator dispatch.
//!
//! Hosts can either call the pure methods on the individual state structs
//! (passing recipe/fuel callbacks where vanilla queries registries), or drive
//! [`VanillaBlockEntity`] through [`crate::traits::BlockWorldView`] for the
//! world-facing subset of ticks (lit state sync, campfire progress, hopper
//! cooldown, jukebox playback, moving-piston finalize, vibration travel, ...).

use super::core::{
    BlockEntitySpec, ComparatorRule, ItemStack, Pos, TickerKind, spec_for_kind,
};
use super::states::*;
use crate::generated::{
    BlockEntityKind, BlockState, Facing, Prop, Value, bool_to_value,
};
use crate::traits::{BlockWorldView, UpdateFlags};

/// Update flags used when a block entity synchronizes a block-state property.
pub const BE_UPDATE_FLAGS: UpdateFlags =
    UpdateFlags::NEIGHBORS.with(UpdateFlags::CLIENTS);

/// Structured effects emitted by [`VanillaBlockEntity::tick`].
#[derive(Clone, Debug, PartialEq)]
pub enum BlockEntityEvent {
    SetBlockState { pos: Pos, state: u32, flags: UpdateFlags },
    PlaySound { pos: Pos, id: &'static str },
    SpawnParticle { pos: Pos, kind: &'static str },
    DropItem { pos: Pos, stack: ItemStack },
    SpawnEntity { pos: Pos, entity: &'static str },
    BroadcastBlockEvent { pos: Pos, id: i32, data: i32 },
    HopperTransferDue { pos: Pos },
    VibrationArrived { pos: Pos, frequency: u8 },
    JukeboxSongFinished { pos: Pos },
    MovingPistonFinalized { pos: Pos, moved_state: u32 },
    TrialSpawnerStateChanged { pos: Pos, state: &'static str },
    VaultEjected { pos: Pos, stack: ItemStack },
    PotentSulfurErupted { pos: Pos },
}

/// Complete per-kind block-entity data model (one variant for each generated
/// 26.4.1 `BlockEntityKind`; the 49th vanilla `BANNER` type is modelled by
/// [`BannerState`] because the generated enum has no variant for it).
#[derive(Clone, Debug, PartialEq)]
pub enum BlockEntityData {
    Barrel(ContainerState),
    Beacon(BeaconState),
    Beehive(BeehiveState),
    Bell(BellState),
    BlastFurnace(FurnaceState),
    BrewingStand(BrewingStandState),
    BrushableBlock(BrushableState),
    CalibratedSculkSensor(SculkSensorState),
    Campfire(CampfireState),
    Chest(ContainerState),
    ChiseledBookshelf(ChiseledBookshelfState),
    CommandBlock(CommandBlockState),
    Comparator(ComparatorState),
    Conduit(ConduitState),
    CopperGolemStatue(EmptyBlockEntityState),
    Crafter(CrafterState),
    CreakingHeart(CreakingHeartState),
    DaylightDetector(EmptyBlockEntityState),
    DecoratedPot(DecoratedPotState),
    Dispenser(ContainerState),
    Dropper(ContainerState),
    EnchantingTable(EnchantingTableState),
    EndGateway(EndGatewayState),
    EndPortal(EmptyBlockEntityState),
    EnderChest(EnderChestState),
    Furnace(FurnaceState),
    HangingSign(SignState),
    Hopper(HopperState),
    Jigsaw(JigsawState),
    Jukebox(JukeboxState),
    Lectern(LecternState),
    MobSpawner(MobSpawnerState),
    Piston(MovingPistonState),
    PotentSulfur(PotentSulfurState),
    SculkCatalyst(EmptyBlockEntityState),
    SculkSensor(SculkSensorState),
    SculkShrieker(SculkShriekerState),
    Shelf(ShelfState),
    ShulkerBox(ShulkerBoxState),
    Sign(SignState),
    Skull(SkullState),
    Smoker(FurnaceState),
    StructureBlock(StructureBlockState),
    TestBlock(TestBlockState),
    TestInstanceBlock(TestInstanceState),
    TrappedChest(ContainerState),
    TrialSpawner(TrialSpawnerState),
    Vault(VaultState),
}

impl BlockEntityData {
    /// Default structured state for `kind` (all 48 generated kinds covered).
    pub fn from_kind(kind: BlockEntityKind) -> Self {
        match kind {
            BlockEntityKind::Barrel => Self::Barrel(ContainerState::new(27)),
            BlockEntityKind::Beacon => Self::Beacon(BeaconState::default()),
            BlockEntityKind::Beehive => Self::Beehive(BeehiveState::default()),
            BlockEntityKind::Bell => Self::Bell(BellState::default()),
            BlockEntityKind::BlastFurnace => Self::BlastFurnace(FurnaceState::default()),
            BlockEntityKind::BrewingStand => Self::BrewingStand(BrewingStandState::default()),
            BlockEntityKind::BrushableBlock => Self::BrushableBlock(BrushableState::default()),
            BlockEntityKind::CalibratedSculkSensor => {
                Self::CalibratedSculkSensor(SculkSensorState::default())
            }
            BlockEntityKind::Campfire => Self::Campfire(CampfireState::default()),
            BlockEntityKind::Chest => Self::Chest(ContainerState::new(27)),
            BlockEntityKind::ChiseledBookshelf => {
                Self::ChiseledBookshelf(ChiseledBookshelfState::default())
            }
            BlockEntityKind::CommandBlock => Self::CommandBlock(CommandBlockState::default()),
            BlockEntityKind::Comparator => Self::Comparator(ComparatorState::default()),
            BlockEntityKind::Conduit => Self::Conduit(ConduitState::default()),
            BlockEntityKind::CopperGolemStatue => {
                Self::CopperGolemStatue(EmptyBlockEntityState)
            }
            BlockEntityKind::Crafter => Self::Crafter(CrafterState::default()),
            BlockEntityKind::CreakingHeart => Self::CreakingHeart(CreakingHeartState::default()),
            BlockEntityKind::DaylightDetector => {
                Self::DaylightDetector(EmptyBlockEntityState)
            }
            BlockEntityKind::DecoratedPot => Self::DecoratedPot(DecoratedPotState::default()),
            BlockEntityKind::Dispenser => Self::Dispenser(ContainerState::new(9)),
            BlockEntityKind::Dropper => Self::Dropper(ContainerState::new(9)),
            BlockEntityKind::EnchantingTable => {
                Self::EnchantingTable(EnchantingTableState::default())
            }
            BlockEntityKind::EndGateway => Self::EndGateway(EndGatewayState::default()),
            BlockEntityKind::EndPortal => Self::EndPortal(EmptyBlockEntityState),
            BlockEntityKind::EnderChest => Self::EnderChest(EnderChestState::default()),
            BlockEntityKind::Furnace => Self::Furnace(FurnaceState::default()),
            BlockEntityKind::HangingSign => Self::HangingSign(SignState::default()),
            BlockEntityKind::Hopper => Self::Hopper(HopperState::default()),
            BlockEntityKind::Jigsaw => Self::Jigsaw(JigsawState::default()),
            BlockEntityKind::Jukebox => Self::Jukebox(JukeboxState::default()),
            BlockEntityKind::Lectern => Self::Lectern(LecternState::default()),
            BlockEntityKind::MobSpawner => Self::MobSpawner(MobSpawnerState::default()),
            BlockEntityKind::Piston => Self::Piston(MovingPistonState::default()),
            BlockEntityKind::PotentSulfur => Self::PotentSulfur(PotentSulfurState::default()),
            BlockEntityKind::SculkCatalyst => Self::SculkCatalyst(EmptyBlockEntityState),
            BlockEntityKind::SculkSensor => Self::SculkSensor(SculkSensorState::default()),
            BlockEntityKind::SculkShrieker => Self::SculkShrieker(SculkShriekerState::default()),
            BlockEntityKind::Shelf => Self::Shelf(ShelfState::default()),
            BlockEntityKind::ShulkerBox => Self::ShulkerBox(ShulkerBoxState::default()),
            BlockEntityKind::Sign => Self::Sign(SignState::default()),
            BlockEntityKind::Skull => Self::Skull(SkullState::default()),
            BlockEntityKind::Smoker => Self::Smoker(FurnaceState::default()),
            BlockEntityKind::StructureBlock => {
                Self::StructureBlock(StructureBlockState::default())
            }
            BlockEntityKind::TestBlock => Self::TestBlock(TestBlockState::default()),
            BlockEntityKind::TestInstanceBlock => {
                Self::TestInstanceBlock(TestInstanceState::default())
            }
            BlockEntityKind::TrappedChest => Self::TrappedChest(ContainerState::new(27)),
            BlockEntityKind::TrialSpawner => Self::TrialSpawner(TrialSpawnerState::default()),
            BlockEntityKind::Vault => Self::Vault(VaultState::default()),
        }
    }

    /// Reverse mapping of [`Self::from_kind`].
    pub const fn kind(&self) -> BlockEntityKind {
        match self {
            Self::Barrel(_) => BlockEntityKind::Barrel,
            Self::Beacon(_) => BlockEntityKind::Beacon,
            Self::Beehive(_) => BlockEntityKind::Beehive,
            Self::Bell(_) => BlockEntityKind::Bell,
            Self::BlastFurnace(_) => BlockEntityKind::BlastFurnace,
            Self::BrewingStand(_) => BlockEntityKind::BrewingStand,
            Self::BrushableBlock(_) => BlockEntityKind::BrushableBlock,
            Self::CalibratedSculkSensor(_) => BlockEntityKind::CalibratedSculkSensor,
            Self::Campfire(_) => BlockEntityKind::Campfire,
            Self::Chest(_) => BlockEntityKind::Chest,
            Self::ChiseledBookshelf(_) => BlockEntityKind::ChiseledBookshelf,
            Self::CommandBlock(_) => BlockEntityKind::CommandBlock,
            Self::Comparator(_) => BlockEntityKind::Comparator,
            Self::Conduit(_) => BlockEntityKind::Conduit,
            Self::CopperGolemStatue(_) => BlockEntityKind::CopperGolemStatue,
            Self::Crafter(_) => BlockEntityKind::Crafter,
            Self::CreakingHeart(_) => BlockEntityKind::CreakingHeart,
            Self::DaylightDetector(_) => BlockEntityKind::DaylightDetector,
            Self::DecoratedPot(_) => BlockEntityKind::DecoratedPot,
            Self::Dispenser(_) => BlockEntityKind::Dispenser,
            Self::Dropper(_) => BlockEntityKind::Dropper,
            Self::EnchantingTable(_) => BlockEntityKind::EnchantingTable,
            Self::EndGateway(_) => BlockEntityKind::EndGateway,
            Self::EndPortal(_) => BlockEntityKind::EndPortal,
            Self::EnderChest(_) => BlockEntityKind::EnderChest,
            Self::Furnace(_) => BlockEntityKind::Furnace,
            Self::HangingSign(_) => BlockEntityKind::HangingSign,
            Self::Hopper(_) => BlockEntityKind::Hopper,
            Self::Jigsaw(_) => BlockEntityKind::Jigsaw,
            Self::Jukebox(_) => BlockEntityKind::Jukebox,
            Self::Lectern(_) => BlockEntityKind::Lectern,
            Self::MobSpawner(_) => BlockEntityKind::MobSpawner,
            Self::Piston(_) => BlockEntityKind::Piston,
            Self::PotentSulfur(_) => BlockEntityKind::PotentSulfur,
            Self::SculkCatalyst(_) => BlockEntityKind::SculkCatalyst,
            Self::SculkSensor(_) => BlockEntityKind::SculkSensor,
            Self::SculkShrieker(_) => BlockEntityKind::SculkShrieker,
            Self::Shelf(_) => BlockEntityKind::Shelf,
            Self::ShulkerBox(_) => BlockEntityKind::ShulkerBox,
            Self::Sign(_) => BlockEntityKind::Sign,
            Self::Skull(_) => BlockEntityKind::Skull,
            Self::Smoker(_) => BlockEntityKind::Smoker,
            Self::StructureBlock(_) => BlockEntityKind::StructureBlock,
            Self::TestBlock(_) => BlockEntityKind::TestBlock,
            Self::TestInstanceBlock(_) => BlockEntityKind::TestInstanceBlock,
            Self::TrappedChest(_) => BlockEntityKind::TrappedChest,
            Self::TrialSpawner(_) => BlockEntityKind::TrialSpawner,
            Self::Vault(_) => BlockEntityKind::Vault,
        }
    }

    pub fn spec(&self) -> BlockEntitySpec {
        spec_for_kind(self.kind())
    }

    /// Comparator output for this state. `side` is the direction passed to
    /// `BlockState.getAnalogOutputSignal` (needed by shelves).
    pub fn comparator_signal(&self, state: BlockState, side: Option<Facing>) -> u8 {
        let rule = self.spec().comparator;
        match rule {
            ComparatorRule::None => 0,
            ComparatorRule::Container => match self {
                Self::Barrel(container)
                | Self::Chest(container)
                | Self::TrappedChest(container)
                | Self::Dispenser(container)
                | Self::Dropper(container) => container.comparator_signal(),
                Self::Hopper(hopper) => hopper.comparator_signal(),
                Self::BrewingStand(brewing) => brewing.comparator_signal(),
                Self::Furnace(furnace)
                | Self::BlastFurnace(furnace)
                | Self::Smoker(furnace) => furnace.comparator_signal(),
                Self::ShulkerBox(shulker) => shulker.comparator_signal(),
                Self::DecoratedPot(pot) => pot.comparator_signal(),
                _ => 0,
            },
            ComparatorRule::BeehiveHoneyLevel => {
                let level = int_prop(state, Prop::HoneyLevel).unwrap_or(0);
                BeehiveState::comparator_signal(level)
            }
            ComparatorRule::ChiseledBookshelfLastSlot => match self {
                Self::ChiseledBookshelf(shelf) => shelf.comparator_signal(),
                _ => 0,
            },
            ComparatorRule::ShelfBitmask => match self {
                Self::Shelf(shelf) => match (side, facing_prop(state)) {
                    (Some(query_direction), Some(facing)) => {
                        shelf.comparator_signal(facing, query_direction)
                    }
                    _ => 0,
                },
                _ => 0,
            },
            ComparatorRule::JukeboxSong => match self {
                Self::Jukebox(jukebox) => jukebox.comparator_signal(),
                _ => 0,
            },
            ComparatorRule::LecternPage => match self {
                Self::Lectern(lectern) => lectern.comparator_signal(),
                _ => 0,
            },
            ComparatorRule::CrafterSlotMask => match self {
                Self::Crafter(crafter) => crafter.comparator_signal(),
                _ => 0,
            },
            ComparatorRule::CommandBlockSuccess => match self {
                Self::CommandBlock(command) => command.comparator_signal(),
                _ => 0,
            },
            ComparatorRule::ComparatorSignal => match self {
                Self::Comparator(comparator) => comparator.comparator_signal(),
                _ => 0,
            },
            ComparatorRule::CreakingHeartDistance => match self {
                Self::CreakingHeart(heart) => heart.comparator_signal().clamp(0, 15) as u8,
                _ => 0,
            },
            ComparatorRule::SculkSensorFrequency => {
                let active = matches!(state.get(Prop::SculkSensorPhase), Some(Value::Active));
                match self {
                    Self::SculkSensor(sensor) | Self::CalibratedSculkSensor(sensor) => {
                        sensor.comparator_signal(active)
                    }
                    _ => 0,
                }
            }
            ComparatorRule::CopperGolemPose => match state.get(Prop::CopperGolemPose) {
                Some(Value::Standing) => 1,
                Some(Value::Sitting) => 2,
                Some(Value::Running) => 3,
                Some(Value::Star) => 4,
                _ => 0,
            },
        }
    }

    /// World-facing tick dispatch.  Registry/entity lookups that vanilla
    /// performs are host-owned; see individual `server_tick` methods for the
    /// complete callback-driven simulation.
    pub fn tick<W: BlockWorldView>(
        &mut self,
        world: &mut W,
        pos: Pos,
        game_time: i64,
    ) -> Vec<BlockEntityEvent> {
        let state = BlockState(world.get_state(pos));
        let mut events = Vec::new();
        match self {
            Self::Furnace(furnace)
            | Self::BlastFurnace(furnace)
            | Self::Smoker(furnace) => {
                let was_lit = furnace.lit_time_remaining > 0;
                if was_lit {
                    furnace.lit_time_remaining -= 1;
                }
                let now_lit = furnace.lit_time_remaining > 0;
                if was_lit != now_lit
                    && let Some(next_state) = with_bool_prop(state, Prop::Lit, now_lit)
                {
                    let _ = world.set_state(pos, next_state.to_id(), BE_UPDATE_FLAGS);
                    events.push(BlockEntityEvent::SetBlockState {
                        pos,
                        state: next_state.to_id(),
                        flags: BE_UPDATE_FLAGS,
                    });
                }
            }
            Self::BrewingStand(brewing) => {
                if brewing.brew_time > 0 {
                    brewing.brew_time -= 1;
                }
                let bits = brewing.potion_bits();
                let props = [Prop::HasBottle0, Prop::HasBottle1, Prop::HasBottle2];
                let mut next_state = state;
                let mut changed = false;
                for (index, prop) in props.iter().enumerate() {
                    if let Some(updated) = with_bool_prop(next_state, *prop, bits[index]) {
                        next_state = updated;
                        changed = true;
                    }
                }
                if changed {
                    let _ = world.set_state(pos, next_state.to_id(), BE_UPDATE_FLAGS);
                    events.push(BlockEntityEvent::SetBlockState {
                        pos,
                        state: next_state.to_id(),
                        flags: BE_UPDATE_FLAGS,
                    });
                }
            }
            Self::Hopper(hopper) => {
                let enabled = !matches!(state.get(Prop::Enabled), Some(Value::False));
                if hopper.server_tick(game_time, enabled) == HopperTickAction::TryMove {
                    events.push(BlockEntityEvent::HopperTransferDue { pos });
                }
            }
            Self::Beehive(hive) => {
                let roll = mix64(
                    game_time as u64
                        ^ ((pos.0 as i64 * 312_987_123) as u64)
                        ^ ((pos.2 as i64 * 74_711) as u64),
                );
                let result = hive.server_tick(true, roll);
                for bee in result.released {
                    events.push(BlockEntityEvent::SpawnEntity {
                        pos,
                        entity: bee.entity_id,
                    });
                }
                if result.work_sound {
                    events.push(BlockEntityEvent::PlaySound {
                        pos,
                        id: "minecraft:block.beehive.work",
                    });
                }
            }
            Self::Bell(bell) => {
                let result = bell.server_tick();
                if result.glow_tick {
                    events.push(BlockEntityEvent::SpawnParticle {
                        pos,
                        kind: "minecraft:glow",
                    });
                }
            }
            Self::Campfire(campfire) => {
                let lit = matches!(state.get(Prop::Lit), Some(Value::True));
                if lit {
                    let cooked = campfire.cook_tick(|_| None);
                    for entry in cooked {
                        events.push(BlockEntityEvent::DropItem { pos, stack: entry.result });
                    }
                } else {
                    campfire.cooldown_tick();
                }
            }
            Self::Conduit(conduit) => {
                let frame_blocks = if conduit.is_hunting {
                    ConduitState::MIN_KILL_SIZE
                } else if conduit.is_active {
                    ConduitState::MIN_ACTIVE_SIZE
                } else {
                    0
                };
                let result = conduit.server_tick(frame_blocks, game_time);
                if result.ambient_sound {
                    events.push(BlockEntityEvent::PlaySound {
                        pos,
                        id: "minecraft:block.conduit.ambient",
                    });
                }
            }
            Self::Crafter(crafter) => {
                let result = crafter.server_tick();
                if result.crafting_finished
                    && let Some(next_state) = with_bool_prop(state, Prop::Crafting, false)
                {
                    let _ = world.set_state(pos, next_state.to_id(), BE_UPDATE_FLAGS);
                    events.push(BlockEntityEvent::SetBlockState {
                        pos,
                        state: next_state.to_id(),
                        flags: BE_UPDATE_FLAGS,
                    });
                }
            }
            Self::CreakingHeart(heart) => {
                let result = heart.server_tick();
                if result.particles {
                    events.push(BlockEntityEvent::SpawnParticle {
                        pos,
                        kind: "minecraft:creaking_heart",
                    });
                }
                if result.hurt_sound {
                    events.push(BlockEntityEvent::PlaySound {
                        pos,
                        id: "minecraft:block.creaking_heart.hurt",
                    });
                }
            }
            Self::EnchantingTable(table) => {
                table.animation_tick();
            }
            Self::EndGateway(gateway) => {
                gateway.server_tick();
            }
            Self::Jukebox(jukebox) => {
                if !jukebox.item.is_empty() {
                    let result = jukebox.tick_with_record();
                    if result.song_finished {
                        events.push(BlockEntityEvent::JukeboxSongFinished { pos });
                    }
                }
            }
            Self::Piston(piston) => {
                let result = piston.tick(game_time);
                if let Some(moved_state) = result.finalize_state {
                    let _ = world.set_state(pos, moved_state, UpdateFlags::ALL);
                    events.push(BlockEntityEvent::SetBlockState {
                        pos,
                        state: moved_state,
                        flags: UpdateFlags::ALL,
                    });
                    events.push(BlockEntityEvent::MovingPistonFinalized { pos, moved_state });
                }
            }
            Self::PotentSulfur(sulfur) => {
                let phase = match state.get(Prop::PotentSulfurState) {
                    Some(Value::Dry) => PotentSulfurPhase::Dry,
                    Some(Value::Wet) => PotentSulfurPhase::Wet,
                    Some(Value::Dormant) => PotentSulfurPhase::Dormant,
                    Some(Value::Erupting) => PotentSulfurPhase::Erupting,
                    Some(Value::Continuous) => PotentSulfurPhase::Continuous,
                    _ => PotentSulfurPhase::Dry,
                };
                let result = sulfur.server_tick(game_time, phase);
                if result.effect_tick {
                    events.push(BlockEntityEvent::SpawnParticle {
                        pos,
                        kind: "minecraft:noxious_gas",
                    });
                }
                if result.particle_tick {
                    events.push(BlockEntityEvent::SpawnParticle {
                        pos,
                        kind: "minecraft:potent_sulfur",
                    });
                }
                if result.sound_tick {
                    events.push(BlockEntityEvent::PlaySound {
                        pos,
                        id: "minecraft:block.potent_sulfur.geyser",
                    });
                }
                if result.erupted {
                    events.push(BlockEntityEvent::PotentSulfurErupted { pos });
                }
            }
            Self::SculkSensor(sensor) | Self::CalibratedSculkSensor(sensor) => {
                if let Some(frequency) = sensor.server_tick() {
                    events.push(BlockEntityEvent::VibrationArrived { pos, frequency });
                }
            }
            Self::SculkShrieker(shrieker) => {
                if shrieker.server_tick()
                    && let Some(next_state) = with_bool_prop(state, Prop::Shrieking, false)
                {
                    let _ = world.set_state(pos, next_state.to_id(), BE_UPDATE_FLAGS);
                    events.push(BlockEntityEvent::SetBlockState {
                        pos,
                        state: next_state.to_id(),
                        flags: BE_UPDATE_FLAGS,
                    });
                }
            }
            Self::ShulkerBox(shulker) => {
                shulker.lid_tick();
            }
            Self::EnderChest(chest) => {
                chest.lid_tick();
            }
            Self::Skull(skull) => {
                let powered = matches!(state.get(Prop::Powered), Some(Value::True));
                skull.animation_tick(powered);
            }
            Self::TrialSpawner(spawner) => {
                let result = spawner.server_tick(game_time);
                if let Some(next) = result.state {
                    let _ = world.set_state(
                        pos,
                        state
                            .with(Prop::TrialSpawnerState, trial_spawner_value(next))
                            .to_id(),
                        BE_UPDATE_FLAGS,
                    );
                    events.push(BlockEntityEvent::TrialSpawnerStateChanged {
                        pos,
                        state: next.as_str(),
                    });
                }
            }
            Self::Vault(vault) => {
                let result = vault.server_tick(game_time, &[], false);
                if let Some(next) = result.state {
                    let _ = world.set_state(
                        pos,
                        state
                            .with(Prop::VaultState, vault_state_value(next))
                            .to_id(),
                        BE_UPDATE_FLAGS,
                    );
                }
                for stack in result.ejected {
                    events.push(BlockEntityEvent::VaultEjected { pos, stack });
                }
            }
            Self::Barrel(_)
            | Self::Beacon(_)
            | Self::BrushableBlock(_)
            | Self::Chest(_)
            | Self::ChiseledBookshelf(_)
            | Self::CommandBlock(_)
            | Self::Comparator(_)
            | Self::CopperGolemStatue(_)
            | Self::DaylightDetector(_)
            | Self::DecoratedPot(_)
            | Self::Dispenser(_)
            | Self::Dropper(_)
            | Self::HangingSign(_)
            | Self::Jigsaw(_)
            | Self::Lectern(_)
            | Self::MobSpawner(_)
            | Self::SculkCatalyst(_)
            | Self::Shelf(_)
            | Self::Sign(_)
            | Self::StructureBlock(_)
            | Self::TestBlock(_)
            | Self::TestInstanceBlock(_)
            | Self::TrappedChest(_)
            | Self::EndPortal(_) => {}
        }
        events
    }
}

/// Complete block-entity instance model: kind tag + structured state.
#[derive(Clone, Debug, PartialEq)]
pub struct VanillaBlockEntity {
    pub data: BlockEntityData,
}

impl VanillaBlockEntity {
    /// Create default state for any generated `BlockEntityKind`.
    pub fn from_kind(kind: BlockEntityKind) -> Self {
        Self { data: BlockEntityData::from_kind(kind) }
    }

    pub fn kind(&self) -> BlockEntityKind {
        self.data.kind()
    }

    pub fn spec(&self) -> BlockEntitySpec {
        self.data.spec()
    }

    pub fn is_valid_state(&self, state: BlockState) -> bool {
        super::is_valid_block_entity(state, self.kind())
    }

    pub fn comparator_signal(&self, state: BlockState, side: Option<Facing>) -> u8 {
        self.data.comparator_signal(state, side)
    }

    pub fn tick<W: BlockWorldView>(
        &mut self,
        world: &mut W,
        pos: Pos,
        game_time: i64,
    ) -> Vec<BlockEntityEvent> {
        self.data.tick(world, pos, game_time)
    }
}

/// Access the comparator rule for a kind without instantiating state.
pub const fn comparator_rule_for_kind(kind: BlockEntityKind) -> ComparatorRule {
    spec_for_kind(kind).comparator
}

/// Access the ticker class for a kind.
pub const fn ticker_kind_for_kind(kind: BlockEntityKind) -> TickerKind {
    spec_for_kind(kind).ticker
}

fn int_prop(state: BlockState, prop: Prop) -> Option<u8> {
    state.get(prop).and_then(Value::as_u8)
}

fn facing_prop(state: BlockState) -> Option<Facing> {
    state
        .get(Prop::Facing)
        .and_then(Facing::from_value)
}

fn with_bool_prop(state: BlockState, prop: Prop, value: bool) -> Option<BlockState> {
    let current = matches!(state.get(prop), Some(Value::True));
    if current == value || state.get(prop).is_none() {
        None
    } else {
        Some(state.with(prop, bool_to_value(value)))
    }
}

fn trial_spawner_value(state: TrialSpawnerGuiState) -> Value {
    match state {
        TrialSpawnerGuiState::Inactive => Value::Inactive,
        TrialSpawnerGuiState::WaitingForPlayers => Value::WaitingForPlayers,
        TrialSpawnerGuiState::Active => Value::Active,
        TrialSpawnerGuiState::WaitingForRewardEjection => Value::WaitingForRewardEjection,
        TrialSpawnerGuiState::EjectingReward => Value::EjectingReward,
        TrialSpawnerGuiState::Cooldown => Value::Cooldown,
    }
}

fn vault_state_value(state: VaultGuiState) -> Value {
    match state {
        VaultGuiState::Inactive => Value::Inactive,
        VaultGuiState::Active => Value::Active,
        VaultGuiState::Unlocking => Value::Unlocking,
        VaultGuiState::Ejecting => Value::Ejecting,
    }
}

fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
