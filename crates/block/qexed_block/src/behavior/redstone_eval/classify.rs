//! Exhaustive per-`BlockKind` redstone classification for all 1311 kinds.
//!
//! Every kind gets exactly one [`RedstoneRole`]; [`REDSTONE_ROLES`] is a
//! compile-time table indexed by `BlockKind as usize`. Active redstone families
//! are enumerated explicitly (generated from Java 26.4.1 class inheritance);
//! all remaining kinds are partitioned by generated `BlockMeta.redstone_conductor`
//! into `PassiveConductor` / `InertNonConductor`.

use crate::generated::{BlockKind, BLOCK_COUNT};

/// Redstone behavioural family of a `BlockKind`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RedstoneRole {
    /// Passive full-cube redstone conductor (`isRedstoneConductor == true`).
    PassiveConductor,
    /// No redstone signal, no analog output, not a conductor.
    InertNonConductor,
    /// `PoweredBlock` (`redstone_block`): constant 15 in every direction.
    ConstantSource,
    /// `RedstoneTorchBlock` / `RedstoneWallTorchBlock`.
    Torch,
    /// `RedstoneWireBlock`.
    Wire,
    /// `RepeaterBlock` (directional delayed 15 signal, lockable).
    Repeater,
    /// `ComparatorBlock` (compare / subtract analog output).
    Comparator,
    /// `ObserverBlock` (2-tick pulse on facing neighbour update).
    Observer,
    /// `LeverBlock`.
    Lever,
    /// `ButtonBlock` (15 kinds, weak/strong toward attached face).
    Button,
    /// `BasePressurePlateBlock` / `WeightedPressurePlateBlock` (17 kinds).
    PressurePlate,
    /// `DetectorRailBlock`.
    DetectorRail,
    /// `TripWireHookBlock`.
    TripwireHook,
    /// `TripWireBlock`.
    Tripwire,
    /// `TrappedChestBlock` (strong UP signal + container analog).
    TrappedChest,
    /// `LecternBlock`.
    Lectern,
    /// `JukeboxBlock`.
    Jukebox,
    /// `DaylightDetectorBlock`.
    DaylightDetector,
    /// `TargetBlock`.
    Target,
    /// `SculkSensorBlock` / `CalibratedSculkSensorBlock`.
    SculkSensor,
    /// `LightningRodBlock` (bytecode `isSignalSource` true; not in generated 49).
    LightningRod,
    /// `RedstoneLampBlock` (4-tick turn-off delay).
    RedstoneLamp,
    /// `CopperBulbBlock` (8 oxidation/wax variants).
    CopperBulb,
    /// `DoorBlock` (22 kinds, incl. iron/copper).
    Door,
    /// `TrapDoorBlock` (22 kinds, incl. iron/copper).
    Trapdoor,
    /// `FenceGateBlock` (13 kinds).
    FenceGate,
    /// `PistonBaseBlock` (piston / sticky_piston).
    Piston,
    /// `PistonHeadBlock`.
    PistonHead,
    /// `MovingPistonBlock`.
    MovingPiston,
    /// Slime / honey block (sticky separation rules).
    StickyBlock,
    /// `DispenserBlock` / `DropperBlock` (4-tick dispatch).
    Dispenser,
    /// `CrafterBlock` (4-tick craft + slot-mask analog).
    Crafter,
    /// `NoteBlock`.
    NoteBlock,
    /// `BellBlock`.
    Bell,
    /// `CommandBlock` / `RepeatingCommandBlock` / `ChainCommandBlock`.
    CommandBlock,
    /// `ChestBlock` / `CopperChestBlock` (analog container, blocked above = 0).
    Chest,
    /// `BarrelBlock` / `HopperBlock` / `BrewingStandBlock` / `Furnace` family /
    /// `ShulkerBoxBlock` / `DecoratedPotBlock` (container analog).
    AnalogContainer,
    /// `CakeBlock` (`(7 - bites) * 2`) and `CandleCakeBlock` (14).
    Cake,
    /// `ComposterBlock` (`LEVEL`, 0..=8).
    Composter,
    /// `AbstractCauldronBlock` family (`LEVEL` / lava = 3 / empty = 0).
    Cauldron,
    /// `BeehiveBlock` (`HONEY_LEVEL`, 0..=5).
    Beehive,
    /// `ChiseledBookShelfBlock` (last interacted slot + 1).
    ChiseledBookshelf,
    /// `CopperGolemStatueBlock` (pose ordinal + 1).
    CopperGolemStatue,
    /// `CreakingHeartBlock` (distance-based analog).
    CreakingHeart,
    /// `EndPortalFrameBlock` (`EYE ? 15 : 0`).
    EndPortalFrame,
    /// `RespawnAnchorBlock` (`floor(CHARGES / 4 * 15)`).
    RespawnAnchor,
    /// `ShelfBlock` (13 wood variants; bitmask from front).
    Shelf,
    /// `TestBlock` (creative/command `ownSignal`).
    TestBlock,
}

#[inline]
pub const fn is_door(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        OakDoor | IronDoor | SpruceDoor | BirchDoor | JungleDoor | AcaciaDoor | CherryDoor
            | DarkOakDoor | PaleOakDoor | MangroveDoor | PoplarDoor | BambooDoor
            | CrimsonDoor | WarpedDoor | CopperDoor | ExposedCopperDoor
            | WeatheredCopperDoor | OxidizedCopperDoor | WaxedCopperDoor
            | WaxedExposedCopperDoor | WaxedWeatheredCopperDoor | WaxedOxidizedCopperDoor
    )
}

#[inline]
pub const fn is_copper_bulb(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        CopperBulb | ExposedCopperBulb | WeatheredCopperBulb | OxidizedCopperBulb
            | WaxedCopperBulb | WaxedExposedCopperBulb | WaxedWeatheredCopperBulb
            | WaxedOxidizedCopperBulb
    )
}

/// Explicit behavioural classification for one `BlockKind`.
pub const fn classify_kind(kind: BlockKind) -> RedstoneRole {
    use BlockKind::*;
    use RedstoneRole as R;
    match kind {
        Air => R::InertNonConductor,
        RedstoneBlock => R::ConstantSource,
        RedstoneTorch | RedstoneWallTorch => R::Torch,
        RedstoneWire => R::Wire,
        Repeater => R::Repeater,
        Comparator => R::Comparator,
        Observer => R::Observer,
        Lever => R::Lever,
        k if crate::is_button_kind!(k) => R::Button,
        k if is_pressure_plate(k) => R::PressurePlate,
        DetectorRail => R::DetectorRail,
        TripwireHook => R::TripwireHook,
        Tripwire => R::Tripwire,
        TrappedChest => R::TrappedChest,
        Lectern => R::Lectern,
        Jukebox => R::Jukebox,
        DaylightDetector => R::DaylightDetector,
        Target => R::Target,
        SculkSensor | CalibratedSculkSensor => R::SculkSensor,
        k if is_lightning_rod(k) => R::LightningRod,
        RedstoneLamp => R::RedstoneLamp,
        k if is_copper_bulb(k) => R::CopperBulb,
        k if is_door(k) => R::Door,
        k if crate::behavior::redstone_eval::signal::is_trapdoor(k) => R::Trapdoor,
        k if is_fence_gate(k) => R::FenceGate,
        Piston | StickyPiston => R::Piston,
        PistonHead => R::PistonHead,
        MovingPiston => R::MovingPiston,
        SlimeBlock | HoneyBlock => R::StickyBlock,
        Dispenser | Dropper => R::Dispenser,
        Crafter => R::Crafter,
        NoteBlock => R::NoteBlock,
        Bell => R::Bell,
        CommandBlock | RepeatingCommandBlock | ChainCommandBlock => R::CommandBlock,
        Chest | CopperChest | ExposedCopperChest | WeatheredCopperChest | OxidizedCopperChest
        | WaxedCopperChest | WaxedExposedCopperChest | WaxedWeatheredCopperChest
        | WaxedOxidizedCopperChest => R::Chest,
        k if is_analog_container(k) => R::AnalogContainer,
        Cake => R::Cake,
        k if crate::behavior::redstone_eval::signal::is_candle_cake(k) => R::Cake,
        Composter => R::Composter,
        Cauldron | WaterCauldron | LavaCauldron | PowderSnowCauldron => R::Cauldron,
        BeeNest | Beehive => R::Beehive,
        ChiseledBookshelf => R::ChiseledBookshelf,
        k if is_copper_golem_statue(k) => R::CopperGolemStatue,
        CreakingHeart => R::CreakingHeart,
        EndPortalFrame => R::EndPortalFrame,
        RespawnAnchor => R::RespawnAnchor,
        k if is_shelf(k) => R::Shelf,
        TestBlock => R::TestBlock,
        _ => {
            if crate::generated::meta(kind.first_state_id()).redstone_conductor {
                R::PassiveConductor
            } else {
                R::InertNonConductor
            }
        }
    }
}

#[inline]
const fn is_pressure_plate(kind: BlockKind) -> bool {
    crate::behavior::redstone_eval::signal::is_wooden_or_stone_plate(kind)
        || crate::behavior::redstone_eval::signal::is_weighted_plate(kind)
}

#[inline]
const fn is_fence_gate(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        OakFenceGate | SpruceFenceGate | BirchFenceGate | JungleFenceGate | AcaciaFenceGate
            | CherryFenceGate | DarkOakFenceGate | PaleOakFenceGate | MangroveFenceGate
            | PoplarFenceGate | BambooFenceGate | CrimsonFenceGate | WarpedFenceGate
    )
}

#[inline]
const fn is_lightning_rod(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        LightningRod | ExposedLightningRod | WeatheredLightningRod | OxidizedLightningRod
            | WaxedLightningRod | WaxedExposedLightningRod | WaxedWeatheredLightningRod
            | WaxedOxidizedLightningRod
    )
}

#[inline]
const fn is_copper_golem_statue(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        CopperGolemStatue | ExposedCopperGolemStatue | WeatheredCopperGolemStatue
            | OxidizedCopperGolemStatue | WaxedCopperGolemStatue
            | WaxedExposedCopperGolemStatue | WaxedWeatheredCopperGolemStatue
            | WaxedOxidizedCopperGolemStatue
    )
}

#[inline]
const fn is_shelf(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        AcaciaShelf | BambooShelf | BirchShelf | CherryShelf | CrimsonShelf | DarkOakShelf
            | JungleShelf | MangroveShelf | OakShelf | PaleOakShelf | PoplarShelf
            | SpruceShelf | WarpedShelf
    )
}

#[inline]
const fn is_analog_container(kind: BlockKind) -> bool {
    use BlockKind::*;
    matches!(
        kind,
        Furnace | BlastFurnace | Smoker | Barrel | BrewingStand | Hopper | ShulkerBox
            | WhiteShulkerBox | OrangeShulkerBox | MagentaShulkerBox | LightBlueShulkerBox
            | YellowShulkerBox | LimeShulkerBox | PinkShulkerBox | GrayShulkerBox
            | LightGrayShulkerBox | CyanShulkerBox | PurpleShulkerBox | BlueShulkerBox
            | BrownShulkerBox | GreenShulkerBox | RedShulkerBox | BlackShulkerBox
            | DecoratedPot
    )
}

/// Const table of all 1311 role assignments, indexed by `BlockKind as usize`.
pub const REDSTONE_ROLES: [RedstoneRole; BLOCK_COUNT] = build_roles();

const fn build_roles() -> [RedstoneRole; BLOCK_COUNT] {
    let mut out = [RedstoneRole::InertNonConductor; BLOCK_COUNT];
    let mut i = 0;
    while i < BLOCK_COUNT {
        out[i] = classify_kind(crate::generated::kind_of(
            crate::generated::BLOCK_FIRST_STATE[i],
        ));
        i += 1;
    }
    out
}

/// Counts of kinds per role; the sum over all roles is exactly 1311.
pub fn role_counts() -> Vec<(RedstoneRole, usize)> {
    use RedstoneRole as R;
    const ALL: [RedstoneRole; 48] = [
        R::PassiveConductor, R::InertNonConductor, R::ConstantSource, R::Torch, R::Wire, R::Repeater,
        R::Comparator, R::Observer, R::Lever, R::Button, R::PressurePlate, R::DetectorRail, R::TripwireHook,
        R::Tripwire, R::TrappedChest, R::Lectern, R::Jukebox, R::DaylightDetector, R::Target, R::SculkSensor,
        R::LightningRod, R::RedstoneLamp, R::CopperBulb, R::Door, R::Trapdoor, R::FenceGate, R::Piston,
        R::PistonHead, R::MovingPiston, R::StickyBlock, R::Dispenser, R::Crafter, R::NoteBlock, R::Bell,
        R::CommandBlock, R::Chest, R::AnalogContainer, R::Cake, R::Composter, R::Cauldron, R::Beehive,
        R::ChiseledBookshelf, R::CopperGolemStatue, R::CreakingHeart, R::EndPortalFrame, R::RespawnAnchor,
        R::Shelf, R::TestBlock,
    ];
    let mut counts = Vec::with_capacity(ALL.len());
    for role in ALL {
        let n = REDSTONE_ROLES.iter().filter(|&&r| r == role).count();
        counts.push((role, n));
    }
    counts
}
