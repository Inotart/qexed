//! `useWithoutItem` / `useItemOn` / `getMenuProvider` dispatch for all 1311 kinds.
//!
//! Ground truth: `net/minecraft/world/level/block/*Block.class` in
//! `joined-26.4.1.jar` (25 `useItemOn`, 52 `useWithoutItem`, 11 `getMenuProvider`
//! overrides), cross-checked against the English/Chinese Minecraft Wiki ZIM.
//!
//! `None` means vanilla `InteractionResult.PASS` / `TRY_WITH_EMPTY_HAND` (the host
//! may still place a held block item). All state mutations are returned as
//! structured [`StateChange`] values; this crate never mutates the world in use
//! hooks, so hosts can apply them with their own validation and event pipeline.

use crate::behavior::block_entities::block_entity_for_kind;
use crate::generated::{BlockEntityKind, BlockKind, Facing, Prop, Value, bool_to_value, int_to_value};
use crate::traits::{BlockWorldView, UpdateFlags, UseContext};
use crate::generated::states::BlockState;

use super::classify::{InteractionFamily, family};
use super::outcome::*;

const FLAGS_CLIENT_INTERNAL: UpdateFlags = UpdateFlags::CLIENTS.with(UpdateFlags::INTERNALS);
const FLAGS_REDSTONE: UpdateFlags = UpdateFlags::CLIENTS
    .with(UpdateFlags::NEIGHBORS)
    .with(UpdateFlags::REDSTONE_NO_PROPAGATE);

#[inline]
fn b(state: BlockState, prop: Prop) -> bool {
    matches!(state.get(prop), Some(Value::True))
}

#[inline]
fn num(state: BlockState, prop: Prop) -> u8 {
    state.get(prop).and_then(Value::as_u8).unwrap_or(0)
}

#[inline]
fn toggle(state: BlockState, prop: Prop) -> StateChange {
    StateChange::here(prop, bool_to_value(!b(state, prop)))
}

#[inline]
fn is_axe(held: HeldItem) -> bool {
    held.has_tag(&["_axe"])
}

#[inline]
fn is_shovel(held: HeldItem) -> bool {
    held.has_tag(&["_shovel"])
}

#[inline]
fn is_book(held: HeldItem) -> bool {
    held.is("book") || held.is("written_book") || held.is("book_and_quill")
        || held.is("knowledge_book") || held.is("enchanted_book")
}

#[inline]
fn is_dye(held: HeldItem) -> bool {
    const DYES: &[&str] = &[
        "white_dye", "orange_dye", "magenta_dye", "light_blue_dye", "yellow_dye",
        "lime_dye", "pink_dye", "gray_dye", "light_gray_dye", "cyan_dye",
        "purple_dye", "blue_dye", "brown_dye", "green_dye", "red_dye", "black_dye",
    ];
    held.has_tag(DYES)
}

#[inline]
fn is_candle(held: HeldItem) -> bool {
    held.is("candle") || (held.item.is_some()
        && crate::generated::ITEM_NAMES[held.item.unwrap_or(0) as usize].ends_with("_candle"))
}

#[inline]
fn is_sherd(held: HeldItem) -> bool {
    held.item.is_some()
        && crate::generated::ITEM_NAMES[held.item.unwrap_or(0) as usize].ends_with("_pottery_sherd")
}

/// Vanilla `MenuType` opened by a block kind, aligned with
/// [`block_entity_for_kind`]. Returns `None` for blocks that have no GUI menu
/// (e.g. flower pots, chiseled bookshelves, shelves, jukebox, signs, beehives).
pub const fn menu_provider(kind: BlockKind) -> Option<Menu> {
    use Menu as M;
    match family(kind) {
        InteractionFamily::Chest | InteractionFamily::TrappedChest
        | InteractionFamily::CopperChest | InteractionFamily::Barrel
        | InteractionFamily::EnderChest | InteractionFamily::Dispenser
        | InteractionFamily::Dropper => Some(M::Generic9x3),
        InteractionFamily::ShulkerBox => Some(M::ShulkerBox),
        InteractionFamily::Hopper => Some(M::Hopper),
        InteractionFamily::Crafter => Some(M::Crafter3x3),
        InteractionFamily::Furnace => Some(M::Furnace),
        InteractionFamily::BlastFurnace => Some(M::BlastFurnace),
        InteractionFamily::Smoker => Some(M::Smoker),
        InteractionFamily::BrewingStand => Some(M::BrewingStand),
        InteractionFamily::Beacon => Some(M::Beacon),
        InteractionFamily::Anvil => Some(M::Anvil),
        InteractionFamily::Grindstone => Some(M::Grindstone),
        InteractionFamily::Loom => Some(M::Loom),
        InteractionFamily::CartographyTable => Some(M::CartographyTable),
        InteractionFamily::Stonecutter => Some(M::Stonecutter),
        InteractionFamily::SmithingTable => Some(M::Smithing),
        InteractionFamily::CraftingTable => Some(M::Crafting),
        InteractionFamily::EnchantingTable => Some(M::Enchantment),
        InteractionFamily::Lectern => Some(M::Lectern),
        InteractionFamily::CommandBlock | InteractionFamily::StructureBlock
        | InteractionFamily::Jigsaw | InteractionFamily::TestBlock => Some(M::Generic9x3),
        _ => None,
    }
}

/// State-sensitive menu provider: `Lectern` only opens when `has_book=true`.
pub fn menu_provider_for_state(state: BlockState) -> Option<Menu> {
    if state.kind() == BlockKind::Lectern && !b(state, Prop::HasBook) {
        return None;
    }
    menu_provider(state.kind())
}

/// Menu associated with a vanilla `BlockEntityKind`, or `None` for block
/// entities that are configured/edited via items or commands instead of a GUI.
pub const fn menu_for_block_entity(kind: BlockEntityKind) -> Option<Menu> {
    use BlockEntityKind as BE;
    use Menu as M;
    match kind {
        BE::Barrel | BE::Chest | BE::TrappedChest | BE::EnderChest
        | BE::Dispenser | BE::Dropper | BE::CommandBlock | BE::StructureBlock
        | BE::Jigsaw | BE::TestBlock | BE::TestInstanceBlock => Some(M::Generic9x3),
        BE::ShulkerBox => Some(M::ShulkerBox),
        BE::Hopper => Some(M::Hopper),
        BE::Crafter => Some(M::Crafter3x3),
        BE::Furnace => Some(M::Furnace),
        BE::BlastFurnace => Some(M::BlastFurnace),
        BE::Smoker => Some(M::Smoker),
        BE::BrewingStand => Some(M::BrewingStand),
        BE::Beacon => Some(M::Beacon),
        BE::EnchantingTable => Some(M::Enchantment),
        BE::Lectern => Some(M::Lectern),
        _ => None,
    }
}

/// Vanilla `BlockBehaviour.useWithoutItem`.
pub fn use_without_item<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
    ctx: &UseContext,
) -> Option<UseOutcome> {
    empty_hand_use(state, ctx)
}

/// Vanilla `BlockBehaviour.useItemOn`, including item-specific overrides on
/// otherwise passive blocks (waxing, scraping, bone meal, dye, brush, buckets).
pub fn use_item_on<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &UseContext,
    held: HeldItem,
) -> Option<UseOutcome> {
    if let Some(outcome) = item_use(state, world, pos, ctx, held) {
        return Some(outcome);
    }
    if held.is_empty() {
        return empty_hand_use(state, ctx);
    }
    // BlockBehaviour.useItemOn defaults to TRY_WITH_EMPTY_HAND, so vanilla
    // retries with an empty hand for all useWithoutItem families.
    if let Some(outcome) = empty_hand_use(state, ctx) {
        return Some(outcome);
    }
    None
}

fn empty_hand_use(state: BlockState, ctx: &UseContext) -> Option<UseOutcome> {
    use InteractionFamily as F;
    let kind = state.kind();
    let name = kind.as_str();
    const PASS: UseOutcome = UseOutcome {
        result: UseResult::Pass,
        menu: None,
        block_entity: None,
        replacement_kind: None,
        sound: None,
        consumed: ConsumedItem::NONE,
        container: None,
        state_changes: [StateChange { pos_offset: (0, 0, 0), prop: Prop::Power, value: Value::False }; 4],
        change_count: 0,
        schedule_tick: None,
        effect: None,
        flags: UpdateFlags::empty(),
    };
    // `None` is vanilla `InteractionResult.PASS` (no block-side action).
    let pass = || None;

    match family(kind) {
        F::Door => {
            // DoorBlock.useWithoutItem: `type.canOpenByHand()` gate.
            if name == "iron_door" || const_str_contains(name, "copper_door") {
                return pass();
            }
            let open = !b(state, Prop::Open);
            let sound = if is_wooden(name) {
                if open { Sound::WoodenDoorOpen } else { Sound::WoodenDoorClose }
            } else if open { Sound::IronDoorOpen } else { Sound::IronDoorClose };
            let other = if b(state, Prop::Half) { (0, -1, 0) } else { (0, 1, 0) };
            Some(
                UseOutcome::state(StateChange::here(Prop::Open, bool_to_value(open)))
                    .push_state(StateChange::at(other, Prop::Open, bool_to_value(open)))
                    .with_sound(sound)
                    .with_flags(FLAGS_CLIENT_INTERNAL),
            )
        }
        F::Trapdoor => {
            if name == "iron_trapdoor" || const_str_contains(name, "copper_trapdoor") {
                return pass();
            }
            let open = !b(state, Prop::Open);
            let sound = if name == "iron_trapdoor" {
                if open { Sound::IronTrapdoorOpen } else { Sound::IronTrapdoorClose }
            } else if open { Sound::WoodenTrapdoorOpen } else { Sound::WoodenTrapdoorClose };
            Some(
                UseOutcome::state(StateChange::here(Prop::Open, bool_to_value(open)))
                    .with_sound(sound)
                    .with_flags(FLAGS_CLIENT_INTERNAL),
            )
        }
        F::FenceGate => {
            let open = !b(state, Prop::Open);
            let mut out = if open {
                // FenceGateBlock: rotate facing to player direction if facing
                // equals the opposite of the player's horizontal direction.
                let facing = state.get(Prop::Facing).unwrap_or(Value::North);
                let player_side = facing_to_value(ctx.hit_face);
                let change = if facing == opposite_value(player_side) {
                    StateChange::here(Prop::Facing, player_side)
                } else {
                    StateChange::here(Prop::Facing, facing)
                };
                UseOutcome::state(change)
                    .push_state(StateChange::here(Prop::Open, Value::True))
            } else {
                UseOutcome::state(StateChange::here(Prop::Open, Value::False))
            };
            out = out.with_sound(if open { Sound::FenceGateOpen } else { Sound::FenceGateClose })
                .with_flags(FLAGS_CLIENT_INTERNAL);
            Some(out)
        }
        F::Button => {
            if b(state, Prop::Powered) {
                return Some(UseOutcome { result: UseResult::Consume, ..PASS });
            }
            let stone = is_stone_button(name);
            Some(
                UseOutcome::state(StateChange::here(Prop::Powered, Value::True))
                    .with_sound(if stone { Sound::StoneButtonPress } else { Sound::WoodenButtonPress })
                    .with_tick(if stone { 10 } else { 20 })
                    .with_flags(FLAGS_CLIENT_INTERNAL),
            )
        }
        F::Lever => Some(
            UseOutcome::state(toggle(state, Prop::Powered))
                .with_sound(Sound::LeverClick)
                .with_flags(FLAGS_REDSTONE),
        ),
        F::Chest | F::TrappedChest | F::CopperChest | F::EnderChest | F::Barrel
        | F::ShulkerBox | F::Furnace | F::BlastFurnace | F::Smoker | F::BrewingStand
        | F::Beacon | F::Anvil | F::Grindstone | F::Loom | F::CartographyTable
        | F::Stonecutter | F::SmithingTable | F::CraftingTable | F::EnchantingTable
        | F::Hopper | F::Dispenser | F::Dropper | F::Crafter
        | F::CommandBlock | F::StructureBlock | F::Jigsaw | F::TestBlock => {
            let menu = menu_provider(kind)?;
            let mut out = UseOutcome::menu_open(menu, block_entity_for_kind(kind));
            out.sound = Some(container_open_sound(family(kind), true));
            out.container = Some(ContainerAction::OpenMenu(menu));
            Some(out)
        }
        F::Lectern => {
            if !b(state, Prop::HasBook) {
                return Some(UseOutcome { result: UseResult::Consume, ..PASS });
            }
            Some(UseOutcome::menu_open(Menu::Lectern, block_entity_for_kind(kind)))
        }
        F::Jukebox => {
            if !b(state, Prop::HasRecord) {
                return pass();
            }
            Some(
                UseOutcome::state(StateChange::here(Prop::HasRecord, Value::False))
                    .with_container(ContainerAction::EjectRecord)
                    .with_block_entity(block_entity_for_kind(kind)),
            )
        }
        F::Cake => {
            let bites = num(state, Prop::Bites);
            let mut out = if bites >= 6 {
                UseOutcome::action().with_kind(BlockKind::Air)
            } else {
                UseOutcome::state(StateChange::here(Prop::Bites, int_to_value(bites + 1)))
            };
            out = out.with_container(ContainerAction::EatCake);
            Some(out)
        }
        F::CandleCake => Some(
            UseOutcome::state(StateChange::here(Prop::Lit, Value::False))
                .with_sound(Sound::CandleExtinguish)
                .with_container(ContainerAction::ExtinguishCandle),
        ),
        F::Composter => {
            let level = num(state, Prop::Level);
            if level < 8 {
                return pass();
            }
            Some(
                UseOutcome::state(StateChange::here(Prop::Level, Value::V0))
                    .with_sound(Sound::ComposterEmpty)
                    .with_container(ContainerAction::TakeFromComposter),
            )
        }
        F::FlowerPot => {
            if kind == BlockKind::FlowerPot {
                return Some(UseOutcome { result: UseResult::Consume, ..PASS });
            }
            Some(
                UseOutcome::action()
                    .with_kind(BlockKind::FlowerPot)
                    .with_container(ContainerAction::TakeFlower),
            )
        }
        F::SweetBerryBush => {
            if num(state, Prop::Age) < 3 {
                return pass();
            }
            Some(
                UseOutcome::state(StateChange::here(Prop::Age, Value::V1))
                    .with_sound(Sound::SweetBerryBushPick)
                    .with_container(ContainerAction::PickSweetBerries),
            )
        }
        F::CaveVines => {
            if !b(state, Prop::Berries) {
                return pass();
            }
            Some(
                UseOutcome::state(StateChange::here(Prop::Berries, Value::False))
                    .with_container(ContainerAction::PickGlowBerries),
            )
        }
        F::NoteBlock => {
            let note = num(state, Prop::Note);
            Some(
                UseOutcome::state(StateChange::here(Prop::Note, int_to_value((note + 1) % 25)))
                    .with_sound(Sound::NoteBass)
                    .with_effect(Effect::PlayNote),
            )
        }
        F::ChiseledBookshelf => {
            let slot = hit_slot(ctx);
            let prop = slot_prop(slot);
            if state.get(prop) != Some(Value::True) {
                return Some(UseOutcome { result: UseResult::Consume, ..PASS });
            }
            Some(
                UseOutcome::state(StateChange::here(prop, Value::False))
                    .with_sound(Sound::ChiseledBookshelfPickBook)
                    .with_container(ContainerAction::TakeBook { slot })
                    .with_block_entity(block_entity_for_kind(kind)),
            )
        }
        F::Bell => Some(
            UseOutcome::action()
                .with_sound(Sound::BellHit)
                .with_effect(Effect::RingBell),
        ),
        F::RespawnAnchor => {
            if num(state, Prop::Charges) == 0 {
                return pass();
            }
            Some(
                UseOutcome::action()
                    .with_sound(Sound::RespawnAnchorSetSpawn)
                    .with_effect(Effect::SetRespawnPoint),
            )
        }
        F::DecoratedPot => Some(
            UseOutcome::action()
                .with_sound(Sound::DecoratedPotInsertFail)
                .with_container(ContainerAction::TakeDecoratedPotItem)
                .with_block_entity(block_entity_for_kind(kind)),
        ),
        F::RedstoneDiode => {
            if kind == BlockKind::Repeater {
                let delay = num(state, Prop::Delay);
                Some(
                    UseOutcome::state(StateChange::here(Prop::Delay, int_to_value((delay % 4) + 1)))
                        .with_flags(FLAGS_REDSTONE),
                )
            } else {
                let next = if state.get(Prop::Mode) == Some(Value::Compare) { Value::Subtract } else { Value::Compare };
                Some(
                    UseOutcome::state(StateChange::here(Prop::Mode, next))
                        .with_sound(Sound::LeverClick)
                        .with_flags(FLAGS_REDSTONE),
                )
            }
        }
        F::RedstoneWire => {
            let shape = if state.get(Prop::North) == Some(Value::None)
                || state.get(Prop::North) == Some(Value::Unconnected)
            {
                Value::Side
            } else {
                Value::None
            };
            Some(UseOutcome::state(StateChange::here(Prop::North, shape)).with_flags(FLAGS_REDSTONE))
        }
        F::DaylightDetector => Some(
            UseOutcome::state(toggle(state, Prop::Inverted))
                .with_flags(FLAGS_REDSTONE)
                .with_effect(Effect::Vibrate { event: GameEvent::BlockChange }),
        ),
        F::Light => {
            let level = num(state, Prop::Level);
            let next = if ctx.sneaking { level.saturating_sub(1) } else { (level + 1) % 16 };
            Some(UseOutcome::state(StateChange::here(Prop::Level, int_to_value(next))))
        }
        F::Bed => Some(
            UseOutcome::state(StateChange::here(Prop::Occupied, Value::True))
                .with_effect(Effect::SetRespawnPoint),
        ),
        F::Tnt | F::Pumpkin | F::RedStoneOre | F::Vault | F::Shelf
        | F::CopperGolemStatue | F::Sign | F::HangingSign | F::Banner | F::Skull
        | F::Campfire | F::Candle | F::Beehive | F::BrushableBlock | F::DriedGhast
        | F::DragonEgg | F::CreakingHeart | F::TripWire | F::TripWireHook
        | F::AmethystBlock | F::TargetBlock | F::Portal | F::Liquid | F::Cauldron
        | F::Kelp | F::Seagrass | F::BubbleColumn | F::Cactus | F::CactusFlower
        | F::MagmaBlock | F::Fire | F::PowderSnow | F::Cobweb | F::HoneyBlock
        | F::SlimeBlock | F::WitherRose | F::Eyeblossom | F::Frogspawn | F::LilyPad
        | F::Ice | F::DripstoneSpike | F::BigDripleaf | F::SmallDripleaf
        | F::Farmland | F::TurtleEgg | F::HayBlock | F::SculkSensor | F::SculkShrieker
        | F::DetectorRail | F::ChorusFlower | F::PistonHead | F::MovingPiston
        | F::DoublePlant | F::TallSeagrass | F::Crop | F::TrialSpawner
        | F::PressurePlate | F::WeightedPressurePlate | F::Air
        | F::Plain | F::WaterloggedTemplate | F::FallingBlock | F::Sapling
        | F::Flower | F::Coral | F::Torch | F::Lantern | F::Rail | F::Piston
        | F::Spawner | F::Fence | F::Wall | F::Slab | F::Stair | F::CandleHolder
        | F::Unclassified => None,
    }
}

fn item_use<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &UseContext,
    held: HeldItem,
) -> Option<UseOutcome> {
    use InteractionFamily as F;
    let kind = state.kind();
    let name = kind.as_str();

    if let Some(out) = generic_item_use(state, world, pos, held) {
        return Some(out);
    }

    match family(kind) {
        F::Cake if is_candle(held) => {
            let candle_item = held.item?;
            let candle_kind = block_kind_by_item(candle_item)?;
            let cake_name = if name == "cake" { "cake" } else { "candle_cake" };
            let _ = cake_name;
            Some(
                UseOutcome::state(StateChange::here(Prop::Candles, Value::V1))
                    .with_sound(Sound::CakeAddCandle)
                    .with_consumed(ConsumedItem::ONE)
                    .with_container(ContainerAction::PlaceCandleOnCake)
                    .with_kind(candle_cake_kind_for(candle_kind)),
            )
        }
        F::CandleCake | F::Candle => {
            if held.is("flint_and_steel") || held.is("fire_charge") {
                if b(state, Prop::Lit) {
                    return None;
                }
                return Some(
                    UseOutcome::state(StateChange::here(Prop::Lit, Value::True))
                        .with_consumed(if held.is("fire_charge") { ConsumedItem::ONE } else { ConsumedItem { count: 0, durability: 1, replacement: None } })
                        .with_sound(Sound::FlintAndSteelFire),
                );
            }
            None
        }
        F::Tnt if held.is("flint_and_steel") || held.is("fire_charge") => Some(
            UseOutcome {
                result: UseResult::Success,
                ..UseOutcome::state(StateChange::here(Prop::Unstable, Value::True))
            }
            .with_sound(if held.is("fire_charge") { Sound::FireCharge } else { Sound::FlintAndSteelFire })
            .with_consumed(if held.is("fire_charge") {
                ConsumedItem::ONE
            } else {
                ConsumedItem { count: 0, durability: 1, replacement: None }
            })
            .with_effect(Effect::IgniteTnt),
        ),
        F::Pumpkin if held.is("shears") => {
            let carved = if name == "pumpkin" {
                Some(BlockKind::CarvedPumpkin)
            } else if name == "carved_pumpkin" {
                Some(BlockKind::JackOLantern)
            } else {
                None
            };
            carved.map(|k| {
                UseOutcome::action()
                    .with_kind(k)
                    .with_sound(Sound::PumpkinCarve)
                    .with_consumed(ConsumedItem { count: 0, durability: 1, replacement: None })
                    .with_container(ContainerAction::TakeItemFromBlockEntity)
            })
        }
        F::RedStoneOre => Some(
            UseOutcome::state(StateChange::here(Prop::Lit, Value::True))
                .with_flags(FLAGS_CLIENT_INTERNAL),
        ),
        F::FlowerPot => {
            let item_kind = block_kind_by_item(held.item?)?;
            let potted = potted_kind_for(item_kind)?;
            Some(
                UseOutcome::action()
                    .with_kind(potted)
                    .with_consumed(ConsumedItem::ONE)
                    .with_container(ContainerAction::InsertFlower),
            )
        }
        F::Composter => Some(
            UseOutcome::state(StateChange::here(Prop::Level, int_to_value((num(state, Prop::Level) + 1).min(8))))
                .with_sound(Sound::ComposterFill)
                .with_consumed(ConsumedItem::ONE)
                .with_container(ContainerAction::AddToComposter),
        ),
        F::Beehive => {
            if held.is("shears") {
                Some(
                    UseOutcome::state(StateChange::here(Prop::HoneyLevel, Value::V0))
                        .with_sound(Sound::BeehiveShear)
                        .with_consumed(ConsumedItem { count: 0, durability: 1, replacement: None })
                        .with_container(ContainerAction::ShearBeehive),
                )
            } else if held.is("glass_bottle") && num(state, Prop::HoneyLevel) >= 5 {
                Some(
                    UseOutcome::state(StateChange::here(Prop::HoneyLevel, int_to_value(num(state, Prop::HoneyLevel) - 3)))
                        .with_sound(Sound::BottleFill)
                        .with_consumed(ConsumedItem { count: 1, durability: 0, replacement: item_by_name("honey_bottle") })
                        .with_container(ContainerAction::TakeHoneyBottle),
                )
            } else {
                None
            }
        }
        F::Campfire => {
            if held.is("water_bucket") {
                Some(
                    UseOutcome::state(StateChange::here(Prop::Lit, Value::False))
                        .push_state(StateChange::here(Prop::Waterlogged, Value::True))
                        .with_sound(Sound::GenericExtinguishFire)
                        .with_consumed(ConsumedItem { count: 1, durability: 0, replacement: item_by_name("bucket") })
                        .with_flags(FLAGS_CLIENT_INTERNAL),
                )
            } else if is_shovel(held) {
                Some(
                    UseOutcome::state(StateChange::here(Prop::Lit, Value::False))
                        .with_sound(Sound::GenericExtinguishFire)
                        .with_consumed(ConsumedItem { count: 0, durability: 1, replacement: None })
                        .with_flags(FLAGS_CLIENT_INTERNAL),
                )
            } else if !held.is_empty() {
                Some(
                    UseOutcome::action()
                        .with_consumed(ConsumedItem::ONE)
                        .with_container(ContainerAction::InsertItemIntoBlockEntity),
                )
            } else {
                None
            }
        }
        F::RespawnAnchor if held.is("glowstone") => {
            let charges = num(state, Prop::Charges);
            if charges >= 4 {
                return None;
            }
            Some(
                UseOutcome::state(StateChange::here(Prop::Charges, int_to_value(charges + 1)))
                    .with_sound(Sound::RespawnAnchorCharge)
                    .with_consumed(ConsumedItem::ONE)
                    .with_container(ContainerAction::ChargeRespawnAnchor),
            )
        }
        F::DecoratedPot if is_sherd(held) || held.is("brick") => Some(
            UseOutcome::state(StateChange::here(Prop::Cracked, Value::False))
                .with_sound(Sound::DecoratedPotInsert)
                .with_consumed(ConsumedItem::ONE)
                .with_container(ContainerAction::InsertDecoratedPotItem)
                .with_block_entity(block_entity_for_kind(kind)),
        ),
        F::Lectern if is_book(held) && !b(state, Prop::HasBook) => Some(
            UseOutcome::state(StateChange::here(Prop::HasBook, Value::True))
                .with_consumed(ConsumedItem::ONE)
                .with_container(ContainerAction::InsertItemIntoBlockEntity)
                .with_block_entity(block_entity_for_kind(kind)),
        ),
        F::Jukebox if held.item.is_some()
            && crate::generated::ITEM_NAMES[held.item.unwrap_or(0) as usize].starts_with("music_disc_") =>
        {
            Some(
                UseOutcome::state(StateChange::here(Prop::HasRecord, Value::True))
                    .with_consumed(ConsumedItem::ONE)
                    .with_container(ContainerAction::InsertRecord)
                    .with_block_entity(block_entity_for_kind(kind)),
            )
        }
        F::ChiseledBookshelf if is_book(held) => {
            let slot = hit_slot(ctx);
            let prop = slot_prop(slot);
            Some(
                UseOutcome::state(StateChange::here(prop, Value::True))
                    .with_sound(Sound::ChiseledBookshelfPlaceBook)
                    .with_consumed(ConsumedItem::ONE)
                    .with_container(ContainerAction::InsertBook { slot })
                    .with_block_entity(block_entity_for_kind(kind)),
            )
        }
        F::Shelf => {
            let sound = if held.is_empty() { Sound::ShelfTakeItem } else { Sound::ShelfPlaceItem };
            Some(
                UseOutcome::action()
                    .with_sound(sound)
                    .with_container(if held.is_empty() {
                        ContainerAction::TakeShelfItem
                    } else {
                        ContainerAction::InsertShelfItem
                    })
                    .with_block_entity(block_entity_for_kind(kind)),
            )
        }
        F::Sign | F::HangingSign | F::Banner if is_dye(held) => Some(
            UseOutcome::action()
                .with_consumed(ConsumedItem::ONE)
                .with_container(ContainerAction::DyeBlock),
        ),
        F::CopperGolemStatue => {
            if is_axe(held) {
                let statue_kind = if name.contains("waxed_") {
                    Some(BlockKind::CopperGolemStatue)
                } else {
                    None
                };
                Some(
                    UseOutcome::state(StateChange::here(Prop::CopperGolemPose, Value::Standing))
                        .with_sound(Sound::CopperScrape)
                        .with_consumed(ConsumedItem { count: 0, durability: 1, replacement: None })
                        .with_container(ContainerAction::RemoveCopperGolemStatue)
                        .with_effect(Effect::ReleaseCopperGolem),
                )
                .map(|mut o| {
                    if let Some(k) = statue_kind { o.replacement_kind = Some(k); }
                    o
                })
            } else if held.is("honeycomb") {
                Some(
                    UseOutcome::action()
                        .with_sound(Sound::CopperWaxApply)
                        .with_consumed(ConsumedItem::ONE)
                        .with_container(ContainerAction::WaxCopper),
                )
            } else {
                None
            }
        }
        F::Vault if !held.is_empty() => Some(
            UseOutcome::action()
                .with_container(ContainerAction::InsertItemIntoBlockEntity)
                .with_block_entity(block_entity_for_kind(kind)),
        ),
        _ => None,
    }
}

/// Item overrides that apply to any block (wax/scrape copper, bone meal,
/// buckets, dyes, brush) before family-specific handling.
fn generic_item_use<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
    held: HeldItem,
) -> Option<UseOutcome> {
    let kind = state.kind();
    let name = kind.as_str();
    let copper = const_str_contains(name, "copper")
        && family(kind) != InteractionFamily::CopperGolemStatue;

    if copper && (held.is("honeycomb") || is_axe(held)) {
        if held.is("honeycomb") {
            if const_str_starts_with(name, "waxed_") {
                return None;
            }
            let target = if name == "copper_block" {
                BlockKind::WaxedCopperBlock
            } else {
                kind_by_name(&format!("waxed_{name}")).unwrap_or(kind)
            };
            return Some(
                UseOutcome::action()
                    .with_kind(target)
                    .with_sound(Sound::CopperWaxApply)
                    .with_consumed(ConsumedItem::ONE)
                    .with_container(ContainerAction::WaxCopper),
            );
        }
        // Axe: remove wax, or scrape one weathering stage.
        let waxed = name.strip_prefix("waxed_");
        let target = match waxed {
            Some(base) => kind_by_name(base),
            None => strip_weathering(name).as_deref().and_then(|base| {
                let clean = if base == "copper" { "copper_block" } else { base };
                kind_by_name(clean)
            }),
        };
        let mut out = UseOutcome::action()
            .with_sound(if waxed.is_some() { Sound::CopperWaxRemove } else { Sound::CopperScrape })
            .with_consumed(ConsumedItem { count: 0, durability: 1, replacement: None })
            .with_container(if waxed.is_some() {
                ContainerAction::UnwaxCopper
            } else {
                ContainerAction::ScrapeCopper
            });
        if let Some(k) = target {
            out.replacement_kind = Some(k);
        }
        return Some(out);
    }
    if held.is("bone_meal") {
        match family(kind) {
            InteractionFamily::Crop | InteractionFamily::Sapling | InteractionFamily::Flower
            | InteractionFamily::DoublePlant | InteractionFamily::CaveVines => {
                return Some(
                    UseOutcome::state(StateChange::here(Prop::Age, int_to_value((num(state, Prop::Age) + 1).min(7))))
                        .with_consumed(ConsumedItem::ONE)
                        .with_effect(Effect::Fertilize)
                        .with_container(ContainerAction::Fertilize),
                );
            }
            _ => {}
        }
    }
    match family(kind) {
        InteractionFamily::Cauldron => {
            if held.is("water_bucket") {
                return Some(
                    UseOutcome::state(StateChange::here(Prop::Level, Value::V3))
                        .with_consumed(ConsumedItem { count: 1, durability: 0, replacement: item_by_name("bucket") })
                        .with_sound(Sound::BucketEmpty)
                        .with_container(ContainerAction::FillCauldron { liquid: FluidKind::Water, level: 3 }),
                );
            }
            if held.is("lava_bucket") {
                return Some(
                    UseOutcome::state(StateChange::here(Prop::Level, Value::V3))
                        .with_consumed(ConsumedItem { count: 1, durability: 0, replacement: item_by_name("bucket") })
                        .with_sound(Sound::BucketEmpty)
                        .with_container(ContainerAction::FillCauldron { liquid: FluidKind::Lava, level: 3 }),
                );
            }
            if held.is("powder_snow_bucket") {
                return Some(
                    UseOutcome::state(StateChange::here(Prop::Level, Value::V3))
                        .with_consumed(ConsumedItem { count: 1, durability: 0, replacement: item_by_name("bucket") })
                        .with_sound(Sound::BucketEmpty)
                        .with_container(ContainerAction::FillCauldron { liquid: FluidKind::Water, level: 3 }),
                );
            }
            if held.is("bucket") {
                return Some(
                    UseOutcome::state(StateChange::here(Prop::Level, Value::V0))
                        .with_consumed(ConsumedItem { count: 1, durability: 0, replacement: item_by_name("water_bucket") })
                        .with_sound(Sound::BucketFill)
                        .with_container(ContainerAction::EmptyCauldron { liquid: FluidKind::Water }),
                );
            }
            if is_dye(held) && name == "water_cauldron" {
                return Some(
                    UseOutcome::state(StateChange::here(Prop::Level, int_to_value(num(state, Prop::Level).saturating_sub(1))))
                        .with_consumed(ConsumedItem::ONE)
                        .with_sound(Sound::GenericSplash)
                        .with_container(ContainerAction::DyeCauldron),
                );
            }
        }
        InteractionFamily::BrushableBlock if held.is("brush") => {
            return Some(
                UseOutcome::state(StateChange::here(Prop::Dusted, int_to_value((num(state, Prop::Dusted) + 1).min(3))))
                    .with_sound(Sound::BrushBrush)
                    .with_container(ContainerAction::BrushSuspiciousBlock),
            );
        }
        _ => {}
    }
    None
}

#[inline]
fn is_wooden(name: &str) -> bool {
    !name.contains("iron") && !name.contains("copper")
}

#[inline]
fn is_stone_button(name: &str) -> bool {
    name.starts_with("stone_") || name.starts_with("polished_blackstone_")
}

#[inline]
fn facing_to_value(f: Facing) -> Value {
    match f {
        Facing::North => Value::North,
        Facing::East => Value::East,
        Facing::South => Value::South,
        Facing::West => Value::West,
        Facing::Up => Value::Up,
        Facing::Down => Value::Down,
    }
}

#[inline]
fn opposite_value(v: Value) -> Value {
    match v {
        Value::North => Value::South,
        Value::South => Value::North,
        Value::East => Value::West,
        Value::West => Value::East,
        Value::Up => Value::Down,
        Value::Down => Value::Up,
        _ => v,
    }
}

#[inline]
fn container_open_sound(f: InteractionFamily, open: bool) -> Sound {
    match f {
        InteractionFamily::Chest | InteractionFamily::TrappedChest => {
            if open { Sound::ChestOpen } else { Sound::ChestClose }
        }
        InteractionFamily::CopperChest => {
            if open { Sound::CopperChestOpen } else { Sound::CopperChestClose }
        }
        InteractionFamily::EnderChest => {
            if open { Sound::EnderChestOpen } else { Sound::EnderChestClose }
        }
        InteractionFamily::Barrel => {
            if open { Sound::BarrelOpen } else { Sound::BarrelClose }
        }
        InteractionFamily::ShulkerBox => {
            if open { Sound::ShulkerBoxOpen } else { Sound::ShulkerBoxClose }
        }
        _ => Sound::ChestOpen,
    }
}

#[inline]
fn hit_slot(ctx: &UseContext) -> u8 {
    match ctx.hit_face {
        Facing::North => 0,
        Facing::East => 1,
        Facing::South => 2,
        Facing::West => 3,
        _ => 0,
    }
}

#[inline]
fn slot_prop(slot: u8) -> Prop {
    match slot {
        0 => Prop::Slot0Occupied,
        1 => Prop::Slot1Occupied,
        2 => Prop::Slot2Occupied,
        3 => Prop::Slot3Occupied,
        4 => Prop::Slot4Occupied,
        5 => Prop::Slot5Occupied,
        _ => Prop::Slot0Occupied,
    }
}

fn strip_weathering(name: &str) -> Option<String> {
    const PREFIXES: &[&str] = &["exposed_", "weathered_", "oxidized_"];
    for p in PREFIXES {
        if let Some(rest) = name.strip_prefix(p) {
            return Some(rest.to_string());
        }
    }
    None
}

fn kind_by_name(name: &str) -> Option<BlockKind> {
    (0..crate::generated::BLOCK_COUNT as u16)
        .map(|id| crate::generated::kind_of(crate::generated::BLOCK_FIRST_STATE[id as usize]))
        .find(|k| k.as_str() == name)
}

/// Map a candle item to its corresponding candle cake block kind.
fn candle_cake_kind_for(candle: BlockKind) -> BlockKind {
    let suffix = candle.as_str();
    let full = if suffix == "candle" {
        "candle_cake".to_string()
    } else if let Some(prefix) = suffix.strip_suffix("_candle") {
        format!("{prefix}_candle_cake")
    } else {
        "candle_cake".to_string()
    };
    (0..crate::generated::BLOCK_COUNT as u16)
        .map(|id| crate::generated::kind_of(crate::generated::BLOCK_FIRST_STATE[id as usize]))
        .find(|k| k.as_str() == full)
        .unwrap_or(BlockKind::CandleCake)
}

/// Map a placeable plant item to its `potted_*` block kind.
fn potted_kind_for(item_kind: BlockKind) -> Option<BlockKind> {
    let suffix = item_kind.as_str();
    let full = format!("potted_{suffix}");
    (0..crate::generated::BLOCK_COUNT as u16)
        .map(|id| crate::generated::kind_of(crate::generated::BLOCK_FIRST_STATE[id as usize]))
        .find(|k| k.as_str() == full)
}
