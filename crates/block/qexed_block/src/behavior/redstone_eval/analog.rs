//! Java Edition analog output signals (`Block.hasAnalogOutputSignal` /
//! `Block.getAnalogOutputSignal`, 26.4.1 bytecode).
//!
//! Java has exactly **26 concrete block classes** overriding `hasAnalogOutputSignal`
//! (families: chest/trapped chest/copper chest, barrel, hopper, dispenser/dropper,
//! furnace/blast furnace/smoker, brewing stand, beehive/bee nest, cake/candle cake,
//! chiseled bookshelf, composter, copper bulb, copper golem statue, crafter,
//! creaking heart, decorated pot, detector rail, end portal frame, jukebox, lectern,
//! respawn anchor, sculk sensor, shelf, command block, shulker box) plus
//! **`ItemFrame.getAnalogOutput()`** = 27 analog output sources in total.
//!
//! `NoteBlock`, `Target`, farmland `Moisture`, `SnowLayer`, `ChorusFlower`,
//! `Piston`, `Boat` and `Minecart` appear in comparator tables of the Wiki for
//! *Bedrock Edition*; in Java 26.4.1 they do **not** override
//! `hasAnalogOutputSignal` and return 0 here.

use crate::behavior::redstone_eval::{
    BlockPos, MAX_SIGNAL, add, prop_bool, prop_facing, prop_u8,
};
use crate::generated::{BlockKind, BlockState, Facing, Prop, Value};
use crate::traits::BlockWorldView;

/// Optional block-entity / entity data a host can expose to the analog evaluator.
/// Defaults return 0 so a host only overrides the data sources it actually
/// tracks (containers, command success counts, item frames, ...).
///
/// Implemented once per host world alongside [`BlockWorldView`]; `SignalView`
/// delegates every accessor to the wrapped world.
pub trait AnalogBlockEntityView: BlockWorldView {
    /// `(count, max_stack_size)` for every slot of the container at `pos`.
    fn container_slots(&self, _pos: BlockPos) -> Option<Vec<(u8, u8)>> { None }
    /// `CommandBlockEntity.getCommandBlock().getSuccessCount()`.
    fn command_success_count(&self, _pos: BlockPos) -> i32 { 0 }
    /// `ComparatorBlockEntity.getOutputSignal()` (may exceed 15 due to vanilla bugs).
    fn comparator_output_signal(&self, _pos: BlockPos) -> i32 { 0 }
    /// Whether redstone wires currently emit signals (`RedstoneWireBlock.shouldSignal`).
    /// `SignalView::suppressed` returns false while computing `getBlockSignal`.
    fn should_redstone_wire_signal(&self) -> bool { true }
    /// `JukeboxBlockEntity.getSongPlayer().isPlaying()`.
    /// Fallback uses the `has_record` state property.
    fn jukebox_playing(&self, pos: BlockPos) -> bool {
        prop_bool(crate::generated::BlockState(self.get_state(pos)), Prop::HasRecord)
    }
    /// `TestBlockEntity.isPowered()`.
    fn test_block_powered(&self, _pos: BlockPos) -> bool { false }
    /// `JukeboxBlockEntity.getComparatorOutput()`.
    fn jukebox_comparator_output(&self, _pos: BlockPos) -> u8 { 0 }
    /// `LecternBlockEntity`: `(current_page, page_count)`.
    fn lectern_page(&self, _pos: BlockPos) -> Option<(u16, u16)> { None }
    /// `CrafterBlockEntity.getRedstoneSignal()` (occupied or disabled slots).
    fn crafter_signal(&self, _pos: BlockPos) -> u8 { 0 }
    /// `CreakingHeartBlockEntity.getAnalogOutputSignal()`.
    fn creaking_heart_signal(&self, _pos: BlockPos) -> u8 { 0 }
    /// `SculkSensorBlockEntity.getLastVibrationFrequency()`.
    fn sculk_vibration_frequency(&self, _pos: BlockPos) -> u8 { 0 }
    /// `ChiseledBookShelfBlockEntity.getLastInteractedSlot()` (0..=5, `None` = untouched).
    fn chiseled_bookshelf_last_slot(&self, _pos: BlockPos) -> Option<u8> { None }
    /// `ShelfBlockEntity`: occupied flags of the three slots (left, middle, right).
    fn shelf_slots(&self, _pos: BlockPos) -> Option<[bool; 3]> { None }
    /// `DetectorRailBlock`: container minecart's `AbstractContainerMenu.getRedstoneSignalFromContainer`.
    fn minecart_container_signal(&self, _pos: BlockPos) -> u8 { 0 }
    /// `DetectorRailBlock`: command-block minecart's success count.
    fn minecart_command_success(&self, _pos: BlockPos) -> i32 { 0 }
    /// `ItemFrame.getAnalogOutput()` (0..=8) for a frame on the block at `pos`.
    fn item_frame_analog_output(&self, _pos: BlockPos) -> Option<u8> { None }
    /// Entity-driven pressure-plate signal (0..=15); 0 when no entity is present.
    fn pressure_plate_signal(&self, _pos: BlockPos) -> u8 { 0 }
    /// `DetectorRailBlock`: whether a minecart currently occupies the rail.
    fn detector_rail_has_minecart(&self, _pos: BlockPos) -> bool { false }
    /// `TripWireHookBlock`: currently connected tripwire signal.
    fn tripwire_hook_powered(&self, _pos: BlockPos) -> bool { false }
}

macro_rules! impl_signal_view_entity {
    ($(fn $name:ident(&self, $pos:ident: BlockPos) -> $ret:ty;)*) => {
        impl<W: AnalogBlockEntityView + ?Sized> AnalogBlockEntityView
            for crate::behavior::redstone_eval::signal::SignalView<'_, W>
        {
            #[inline]
            fn should_redstone_wire_signal(&self) -> bool { self.should_signal }
            $(
                #[inline]
                fn $name(&self, $pos: BlockPos) -> $ret {
                    self.world.$name($pos)
                }
            )*
        }
    };
}

impl_signal_view_entity! {
    fn container_slots(&self, pos: BlockPos) -> Option<Vec<(u8, u8)>>;
    fn command_success_count(&self, pos: BlockPos) -> i32;
    fn comparator_output_signal(&self, pos: BlockPos) -> i32;
    fn jukebox_playing(&self, pos: BlockPos) -> bool;
    fn test_block_powered(&self, pos: BlockPos) -> bool;
    fn jukebox_comparator_output(&self, pos: BlockPos) -> u8;
    fn lectern_page(&self, pos: BlockPos) -> Option<(u16, u16)>;
    fn crafter_signal(&self, pos: BlockPos) -> u8;
    fn creaking_heart_signal(&self, pos: BlockPos) -> u8;
    fn sculk_vibration_frequency(&self, pos: BlockPos) -> u8;
    fn chiseled_bookshelf_last_slot(&self, pos: BlockPos) -> Option<u8>;
    fn shelf_slots(&self, pos: BlockPos) -> Option<[bool; 3]>;
    fn minecart_container_signal(&self, pos: BlockPos) -> u8;
    fn minecart_command_success(&self, pos: BlockPos) -> i32;
    fn item_frame_analog_output(&self, pos: BlockPos) -> Option<u8>;
    fn pressure_plate_signal(&self, pos: BlockPos) -> u8;
    fn detector_rail_has_minecart(&self, pos: BlockPos) -> bool;
    fn tripwire_hook_powered(&self, pos: BlockPos) -> bool;
}

/// Read-only adapter for hosts that only implement [`BlockWorldView`]:
/// all block-entity / entity signals default to 0.
pub struct NoEntitySignal<'a, W: ?Sized> {
    pub world: &'a W,
}

impl<W: BlockWorldView + ?Sized> BlockWorldView for NoEntitySignal<'_, W> {
    #[inline]
    fn get_state(&self, pos: BlockPos) -> u32 { self.world.get_state(pos) }
    #[inline]
    fn set_state(&mut self, _pos: BlockPos, _state: u32, _flags: crate::traits::UpdateFlags) -> bool { false }
    #[inline]
    fn schedule_tick(&mut self, _pos: BlockPos, _delay: u32) {}
}

impl<W: BlockWorldView + ?Sized> AnalogBlockEntityView for NoEntitySignal<'_, W> {
    #[inline]
    fn should_redstone_wire_signal(&self) -> bool {
        // NoEntitySignal wraps arbitrary BlockWorldView, which has no suppression flag.
        true
    }
}


/// Exact `AbstractContainerMenu.getRedstoneSignalFromContainer`:
/// `Mth.lerpDiscrete(sum(count / maxStack) / slots, 0, 15)` =
/// `floor(alpha * 14) + (alpha > 0 ? 1 : 0)`.
pub fn container_fill_signal(slots: &[(u8, u8)]) -> u8 {
    if slots.is_empty() { return 0; }
    let mut total = 0.0_f32;
    for &(count, max_stack) in slots {
        if count == 0 || max_stack == 0 { continue; }
        total += f32::from(count) / f32::from(max_stack);
    }
    let alpha = total / slots.len() as f32;
    if alpha <= 0.0 { return 0; }
    let signal = (alpha * 14.0).floor() as i32 + 1;
    signal.clamp(0, i32::from(MAX_SIGNAL)) as u8
}

/// `LecternBlockEntity.getRedstoneSignal` with a 0-based `page` (`0..page_count`):
/// `floor(page / (page_count - 1) * 14) + 1`, single-page book = 15.
pub fn lectern_page_signal(page: u16, page_count: u16) -> u8 {
    if page_count <= 1 { return 15; }
    let progress = f32::from(page) / f32::from(page_count.saturating_sub(1));
    ((progress * 14.0).floor() as u8 + 1).min(15)
}

/// `Block.hasAnalogOutputSignal()` — 26 Java block families.
pub fn has_analog_output_signal(state: BlockState) -> bool {
    use BlockKind::*;
    matches!(
        state.kind(),
        // AbstractCauldronBlock (empty cauldron included, output 0)
        Cauldron | WaterCauldron | LavaCauldron | PowderSnowCauldron
        // AbstractFurnaceBlock / container BEs
        | Furnace | BlastFurnace | Smoker | Barrel | BrewingStand | Hopper
        | Dispenser | Dropper | ShulkerBox
        | WhiteShulkerBox | OrangeShulkerBox | MagentaShulkerBox | LightBlueShulkerBox
        | YellowShulkerBox | LimeShulkerBox | PinkShulkerBox | GrayShulkerBox
        | LightGrayShulkerBox | CyanShulkerBox | PurpleShulkerBox | BlueShulkerBox
        | BrownShulkerBox | GreenShulkerBox | RedShulkerBox | BlackShulkerBox
        | Chest | TrappedChest
        | CopperChest | ExposedCopperChest | WeatheredCopperChest | OxidizedCopperChest
        | WaxedCopperChest | WaxedExposedCopperChest | WaxedWeatheredCopperChest
        | WaxedOxidizedCopperChest
        // BeehiveBlock
        | BeeNest | Beehive
        // Cake / CandleCake
        | Cake | CandleCake
        | WhiteCandleCake | OrangeCandleCake | MagentaCandleCake | LightBlueCandleCake
        | YellowCandleCake | LimeCandleCake | PinkCandleCake | GrayCandleCake
        | LightGrayCandleCake | CyanCandleCake | PurpleCandleCake | BlueCandleCake
        | BrownCandleCake | GreenCandleCake | RedCandleCake | BlackCandleCake
        | ChiseledBookshelf | Composter
        // CopperBulbBlock
        | CopperBulb | ExposedCopperBulb | WeatheredCopperBulb | OxidizedCopperBulb
        | WaxedCopperBulb | WaxedExposedCopperBulb | WaxedWeatheredCopperBulb
        | WaxedOxidizedCopperBulb
        // CopperGolemStatueBlock
        | CopperGolemStatue | ExposedCopperGolemStatue | WeatheredCopperGolemStatue
        | OxidizedCopperGolemStatue | WaxedCopperGolemStatue
        | WaxedExposedCopperGolemStatue | WaxedWeatheredCopperGolemStatue
        | WaxedOxidizedCopperGolemStatue
        | Crafter | CreakingHeart | DecoratedPot | DetectorRail | EndPortalFrame
        // CommandBlock
        | CommandBlock | RepeatingCommandBlock | ChainCommandBlock
        | Jukebox | Lectern | RespawnAnchor
        // SculkSensorBlock / CalibratedSculkSensorBlock
        | SculkSensor | CalibratedSculkSensor
        // ShelfBlock
        | AcaciaShelf | BambooShelf | BirchShelf | CherryShelf | CrimsonShelf
        | DarkOakShelf | JungleShelf | MangroveShelf | OakShelf | PaleOakShelf
        | PoplarShelf | SpruceShelf | WarpedShelf
    )
}

/// Unclamped Java `getAnalogOutputSignal` (command blocks / comparators may exceed 15
/// through item-stack bugs; see `Redstone mechanics/Redstone signal (technical)`).
pub fn analog_output_signal<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    side: Facing,
) -> i32 {
    use BlockKind::*;
    let state = BlockState(world.get_state(pos));
    if !has_analog_output_signal(state) { return 0; }
    let state = BlockState(world.get_state(pos));
    match state.kind() {
        // state-only signals
        BeeNest | Beehive => i32::from(prop_u8(state, Prop::HoneyLevel)),
        Cake => {
            let bites = prop_u8(state, Prop::Bites).min(7);
            i32::from((7 - bites) * 2) // CakeBlock.getOutputSignal
        }
        CandleCake
        | WhiteCandleCake | OrangeCandleCake | MagentaCandleCake | LightBlueCandleCake
        | YellowCandleCake | LimeCandleCake | PinkCandleCake | GrayCandleCake
        | LightGrayCandleCake | CyanCandleCake | PurpleCandleCake | BlueCandleCake
        | BrownCandleCake | GreenCandleCake | RedCandleCake | BlackCandleCake => 14, // CakeBlock.FULL_CAKE_SIGNAL
        Cauldron => 0,
        WaterCauldron | PowderSnowCauldron => i32::from(prop_u8(state, Prop::Level)),
        LavaCauldron => 3, // LavaCauldronBlock.getAnalogOutputSignal
        Composter => i32::from(prop_u8(state, Prop::Level)),
        CopperBulb
        | ExposedCopperBulb | WeatheredCopperBulb | OxidizedCopperBulb
        | WaxedCopperBulb | WaxedExposedCopperBulb | WaxedWeatheredCopperBulb
        | WaxedOxidizedCopperBulb => if prop_bool(state, Prop::Lit) { 15 } else { 0 },
        CopperGolemStatue
        | ExposedCopperGolemStatue | WeatheredCopperGolemStatue | OxidizedCopperGolemStatue
        | WaxedCopperGolemStatue | WaxedExposedCopperGolemStatue
        | WaxedWeatheredCopperGolemStatue | WaxedOxidizedCopperGolemStatue => {
            // Pose.STANDING(0), SITTING(1), RUNNING(2), STAR(3) -> ordinal + 1
            match state.get(Prop::CopperGolemPose) {
                Some(Value::Standing) => 1,
                Some(Value::Sitting) => 2,
                Some(Value::Running) => 3,
                Some(Value::Star) => 4,
                _ => 1,
            }
        }
        EndPortalFrame => if prop_bool(state, Prop::Eye) { 15 } else { 0 },
        RespawnAnchor => {
            // Mth.floor(Charge / 4.0F * 15), Charge in 0..=4 -> 0,3,7,11,15
            let charge = prop_u8(state, Prop::Charges);
            ((charge as f32 / 4.0) * 15.0).floor() as i32
        }
        ChiseledBookshelf => i32::from(
            world.chiseled_bookshelf_last_slot(pos).map_or(0, |slot| slot.min(5) + 1),
        ),
        CreakingHeart => {
            if matches!(state.get(Prop::CreakingHeartState), Some(Value::Uprooted)) {
                0
            } else {
                i32::from(world.creaking_heart_signal(pos))
            }
        }
        SculkSensor | CalibratedSculkSensor => {
            if matches!(state.get(Prop::SculkSensorPhase), Some(Value::Active)) {
                i32::from(world.sculk_vibration_frequency(pos))
            } else {
                0
            }
        }
        AcaciaShelf | BambooShelf | BirchShelf | CherryShelf | CrimsonShelf
        | DarkOakShelf | JungleShelf | MangroveShelf | OakShelf | PaleOakShelf
        | PoplarShelf | SpruceShelf | WarpedShelf => {
            // ShelfBlock.getAnalogOutputSignal: only from the front (opposite FACING)
            if side != prop_facing(state).opposite() { return 0; }
            let flags = world.shelf_slots(pos).unwrap_or([false; 3]);
            i32::from(u8::from(flags[0]) | (u8::from(flags[1]) << 1) | (u8::from(flags[2]) << 2))
        }
        DetectorRail => {
            if !prop_bool(state, Prop::Powered) { return 0; }
            let cmd = world.minecart_command_success(pos);
            if cmd != 0 { return cmd; }
            i32::from(world.minecart_container_signal(pos))
        }
        CommandBlock | RepeatingCommandBlock | ChainCommandBlock => {
            world.command_success_count(pos)
        }
        Crafter => i32::from(world.crafter_signal(pos).min(9)),
        Jukebox => i32::from(world.jukebox_comparator_output(pos)),
        Lectern => {
            if !prop_bool(state, Prop::HasBook) { return 0; }
            world.lectern_page(pos).map_or(0, |(page, pages)| i32::from(lectern_page_signal(page, pages)))
        }
        // ChestBlock.getContainer(this, state, level, pos, false) -> 0 when blocked above
        Chest | TrappedChest
        | CopperChest | ExposedCopperChest | WeatheredCopperChest | OxidizedCopperChest
        | WaxedCopperChest | WaxedExposedCopperChest | WaxedWeatheredCopperChest
        | WaxedOxidizedCopperChest => {
            let above = add(pos, Facing::Up);
            if BlockState(world.get_state(above)).meta().redstone_conductor { return 0; }
            world.container_slots(pos).map_or(0, |slots| i32::from(container_fill_signal(&slots)))
        }
        // AbstractContainerMenu.getRedstoneSignalFromContainer(BE)
        Furnace | BlastFurnace | Smoker | Barrel | BrewingStand | Hopper
        | Dispenser | Dropper | ShulkerBox
        | WhiteShulkerBox | OrangeShulkerBox | MagentaShulkerBox | LightBlueShulkerBox
        | YellowShulkerBox | LimeShulkerBox | PinkShulkerBox | GrayShulkerBox
        | LightGrayShulkerBox | CyanShulkerBox | PurpleShulkerBox | BlueShulkerBox
        | BrownShulkerBox | GreenShulkerBox | RedShulkerBox | BlackShulkerBox
        | DecoratedPot => {
            world.container_slots(pos).map_or(0, |slots| i32::from(container_fill_signal(&slots)))
        }
        _ => 0,
    }
}

/// Clamped `0..=15` analog output for standard redstone consumers (dust, comparators).
pub fn analog_output_signal_clamped<W: AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    side: Facing,
) -> u8 {
    analog_output_signal(world, pos, side).clamp(0, i32::from(MAX_SIGNAL)) as u8
}
