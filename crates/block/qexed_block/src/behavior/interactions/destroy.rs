//! `playerWillDestroy` / `getCloneItemStack` plus drop mapping for two-part
//! blocks and block-entity item retention.
//!
//! Ground truth: `DoorBlock`, `AbstractBedBlock`, `DoublePlantBlock`,
//! `ShulkerBoxBlock`, `BeehiveBlock`, `DecoratedPotBlock`, `TntBlock`,
//! `TripWireBlock`, `CreakingHeartBlock`, `PistonHeadBlock` and the 25
//! `getCloneItemStack` overrides in `joined-26.4.1.jar`; conventions from the
//! English Wiki ZIM ("Breaking", "Drops").

use crate::behavior::block_entities::{BlockEntityStore, block_entity_for_kind};
use crate::generated::{BlockEntityKind, BlockKind, Facing, Prop, Value};
use crate::generated::states::BlockState;
use crate::traits::{BlockWorldView, UpdateFlags};

use super::classify::{InteractionFamily, family};
use super::outcome::{CloneOutcome, DestroyContext, DestroyOutcome, Sound, item_by_name, item_id_for_block_kind};
use super::use_behavior::menu_provider;

fn val(state: BlockState, prop: Prop) -> Option<Value> {
    state.get(prop)
}

fn is_shears(item: Option<u32>) -> bool {
    item == item_by_name("shears")
}

/// Drop item ID used by vanilla loot tables for a simple block kind.
pub const fn default_drop_for_kind(kind: BlockKind) -> Option<u32> {
    item_id_for_block_kind(kind)
}

/// Vanilla `Block.playerWillDestroy` structured projection.
pub fn player_will_destroy<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &DestroyContext,
) -> DestroyOutcome {
    two_part_destroy(state, world, pos, ctx)
}

/// Variant integrating [`BlockEntityStore`] for container/BE item retention.
///
/// Mirrors vanilla `ShulkerBoxBlock.playerWillDestroy` (collect components and
/// remove the block entity so the host can attach them to the dropped stack),
/// `BeehiveBlock.playerWillDestroy` (anger bees) and `DecoratedPotBlock`
/// (preserve decorations when cracked/broken with the right tool).
pub fn player_will_destroy_with_store<W: BlockWorldView, S: BlockEntityStore>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &DestroyContext,
    store: &mut S,
) -> DestroyOutcome {
    let mut out = two_part_destroy(state, world, pos, ctx);
    let kind = state.kind();
    let has_be = store.get(pos).is_some();
    let expected = block_entity_for_kind(kind);
    match family(kind) {
        InteractionFamily::ShulkerBox if has_be && expected == Some(BlockEntityKind::ShulkerBox) => {
            out.preserve_block_entity = true;
            out.drop_contents = true;
            out.drop = item_id_for_block_kind(kind);
            // Vanilla removes the block entity and spawns an item carrying its
            // collected components; the host re-attaches the returned entity.
            let _ = store.remove(pos);
        }
        InteractionFamily::Beehive if has_be && expected == Some(BlockEntityKind::Beehive) => {
            out.anger_bees = !ctx.creative;
            out.preserve_block_entity = ctx.silk_touch;
            out.drop = item_id_for_block_kind(kind);
        }
        InteractionFamily::DecoratedPot if has_be && expected == Some(BlockEntityKind::DecoratedPot) => {
            out.preserve_block_entity = ctx.silk_touch || out.crack_decorated_pot;
            out.drop_contents = true;
        }
        InteractionFamily::CopperGolemStatue
        | InteractionFamily::Crafter
        | InteractionFamily::Barrel
        | InteractionFamily::Chest
        | InteractionFamily::TrappedChest
        | InteractionFamily::CopperChest
        | InteractionFamily::Furnace
        | InteractionFamily::BlastFurnace
        | InteractionFamily::Smoker
        | InteractionFamily::Hopper
        | InteractionFamily::Dispenser
        | InteractionFamily::Dropper
        | InteractionFamily::ChiseledBookshelf
        | InteractionFamily::Shelf
        | InteractionFamily::Jukebox
        | InteractionFamily::Lectern
        | InteractionFamily::Sign
        | InteractionFamily::HangingSign
            if has_be =>
        {
            out.preserve_block_entity = ctx.silk_touch;
            out.drop_contents = !ctx.silk_touch;
        }
        _ => {}
    }
    out
}

fn two_part_destroy<W: BlockWorldView>(
    state: BlockState,
    world: &W,
    pos: (i32, i32, i32),
    ctx: &DestroyContext,
) -> DestroyOutcome {
    use InteractionFamily as F;
    let kind = state.kind();
    let mut out = DestroyOutcome {
        flags: UpdateFlags::ALL,
        ..DestroyOutcome::default()
    };
    let main_hand = ctx.main_hand;

    match family(kind) {
        F::Door => {
            let lower = val(state, Prop::Half) == Some(Value::Lower);
            out.companion = Some(if lower { (0, 1, 0) } else { (0, -1, 0) });
            if !ctx.has_correct_tool {
                out.suppress_drop = true;
                out.companion_drop = None;
            } else {
                out.drop = item_id_for_block_kind(kind);
                out.companion_drop = None;
            }
        }
        F::Bed => {
            let foot = val(state, Prop::Part) == Some(Value::Foot);
            let facing = facing_from_value(val(state, Prop::Facing).unwrap_or(Value::North));
            out.companion = Some(if foot { facing.offset() } else { opposite(facing).offset() });
            out.suppress_drop = !foot;
            out.drop = if foot { item_id_for_block_kind(kind) } else { None };
            out.sound = Some(Sound::WoodenDoorOpen);
        }
        F::DoublePlant | F::TallSeagrass => {
            let upper = val(state, Prop::Half) == Some(Value::Upper);
            out.companion = Some(if upper { (0, -1, 0) } else { (0, 1, 0) });
            let shears = is_shears(main_hand);
            out.suppress_drop = !shears && !ctx.creative;
            out.drop = if shears || ctx.creative { double_plant_item(kind) } else { None };
            out.companion_drop = None;
        }
        F::BigDripleaf | F::SmallDripleaf => {
            let upper = val(state, Prop::Half) == Some(Value::Upper);
            if upper {
                out.companion = Some((0, -1, 0));
                out.suppress_drop = true;
            } else {
                out.companion = Some((0, 1, 0));
                out.drop = if kind == BlockKind::BigDripleafStem {
                    BlockKind::BigDripleaf.item_id()
                } else {
                    item_id_for_block_kind(kind)
                };
            }
        }
        F::Kelp | F::CaveVines => {
            out.drop = clone_item_stack(state, world, pos).item;
            out.companion = Some((0, 1, 0));
            out.suppress_drop = true;
            out.companion_drop = out.drop;
        }
        F::Crop | F::SweetBerryBush => {
            out.drop = clone_item_stack(state, world, pos).item;
        }
        F::PistonHead => {
            let facing = facing_from_value(val(state, Prop::Facing).unwrap_or(Value::North));
            out.companion = Some(opposite(facing).offset());
            out.drop = clone_item_stack(state, world, pos).item;
            out.suppress_drop = true;
        }
        F::MovingPiston | F::Portal => {
            out.suppress_drop = true;
            out.drop = None;
        }
        F::Tnt => {
            if ctx.creative {
                out.prime_tnt = true;
                out.suppress_drop = true;
            }
        }
        F::TripWire => {
            if main_hand.is_none() || is_shears(main_hand) {
                out.disarm_tripwire = true;
                out.suppress_drop = true;
            }
        }
        F::DecoratedPot => {
            let brush = main_hand == item_by_name("brush");
            if ctx.silk_touch || brush {
                out.crack_decorated_pot = true;
                out.suppress_drop = true;
                out.preserve_block_entity = true;
            }
        }
        F::Beehive => {
            out.anger_bees = !ctx.creative;
            out.drop = item_id_for_block_kind(kind);
        }
        F::CreakingHeart => {
            out.drop = item_id_for_block_kind(kind);
        }
        F::ShulkerBox => {
            out.preserve_block_entity = true;
            out.drop_contents = true;
            out.drop = item_id_for_block_kind(kind);
        }
        _ => {
            out.drop = item_id_for_block_kind(kind);
        }
    }
    out
}

/// Vanilla `Block.getCloneItemStack` structured projection (item ID + carried
/// block item state properties).
pub fn clone_item_stack<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
) -> CloneOutcome {
    use InteractionFamily as F;
    let kind = state.kind();
    let mut out = CloneOutcome {
        item: item_id_for_block_kind(kind),
        ..CloneOutcome::default()
    };
    match family(kind) {
        F::Air | F::Portal | F::MovingPiston => out.item = None,
        F::Ice if kind == BlockKind::FrostedIce => out.item = None,
        F::Crop => {
            out.item = crop_seed_item(kind);
        }
        F::CaveVines => out.item = item_by_name("glow_berries"),
        F::SweetBerryBush => out.item = item_by_name("sweet_berries"),
        F::CandleCake => out.item = item_by_name("cake"),
        F::TallSeagrass => out.item = item_by_name("seagrass"),
        F::Kelp if kind == BlockKind::KelpPlant => out.item = item_by_name("kelp"),
        F::DoublePlant => out.item = double_plant_item(kind),
        F::FlowerPot if kind != BlockKind::FlowerPot => {
            // Vanilla `FlowerPotBlock.getCloneItemStack` returns `potted.asItem()`.
            out.item = potted_plant_item(kind);
        }
        F::Beehive => {
            out.honey_level = state.get(Prop::HoneyLevel).and_then(Value::as_u8);
        }
        F::Light => {
            out.light_level = state.get(Prop::Level).and_then(Value::as_u8);
        }
        F::PistonHead => {
            let sticky = state.get(Prop::Type) == Some(Value::Sticky);
            out.item = item_id_for_block_kind(if sticky { BlockKind::StickyPiston } else { BlockKind::Piston });
        }
        F::CopperGolemStatue => {
            // Pose-specific statue item is hosted in `CopperGolemStatueBlockEntity`.
            out.item = item_id_for_block_kind(kind);
        }
        F::Banner => {
            out.item = item_id_for_block_kind(kind);
        }
        F::BrushableBlock | F::DecoratedPot | F::SculkSensor
        | F::SculkShrieker | F::TestBlock => {
            out.item = item_id_for_block_kind(kind);
        }
        _ => {}
    }
    out
}

fn double_plant_item(kind: BlockKind) -> Option<u32> {
    match kind {
        BlockKind::TallGrass => item_by_name("short_grass"),
        BlockKind::LargeFern => item_by_name("fern"),
        BlockKind::TallSeagrass => item_by_name("seagrass"),
        _ => item_id_for_block_kind(kind),
    }
}

/// Item of the plant held by a `potted_*` block (`FlowerPotBlock.potted`).
fn potted_plant_item(kind: BlockKind) -> Option<u32> {
    let plant = kind.as_str().strip_prefix("potted_")?;
    (0..crate::generated::BLOCK_COUNT as u16)
        .map(|id| crate::generated::kind_of(crate::generated::BLOCK_FIRST_STATE[id as usize]))
        .find(|k| k.as_str() == plant)
        .and_then(BlockKind::item_id)
}

fn crop_seed_item(kind: BlockKind) -> Option<u32> {
    match kind {
        BlockKind::Wheat => item_by_name("wheat_seeds"),
        BlockKind::Carrots => item_by_name("carrot"),
        BlockKind::Potatoes => item_by_name("potato"),
        BlockKind::Beetroots => item_by_name("beetroot_seeds"),
        BlockKind::NetherWart => item_by_name("nether_wart"),
        BlockKind::TorchflowerCrop => item_by_name("torchflower_seeds"),
        BlockKind::PitcherCrop => item_by_name("pitcher_pod"),
        _ => item_id_for_block_kind(kind),
    }
}

#[inline]
fn facing_from_value(v: Value) -> Facing {
    match v {
        Value::North => Facing::North,
        Value::East => Facing::East,
        Value::South => Facing::South,
        Value::West => Facing::West,
        Value::Up => Facing::Up,
        Value::Down => Facing::Down,
        _ => Facing::North,
    }
}

#[inline]
fn opposite(f: Facing) -> Facing {
    match f {
        Facing::North => Facing::South,
        Facing::South => Facing::North,
        Facing::East => Facing::West,
        Facing::West => Facing::East,
        Facing::Up => Facing::Down,
        Facing::Down => Facing::Up,
    }
}

/// Convenience: checks whether a block kind opens a GUI menu (delegates to
/// [`super::use_behavior::menu_provider`]).
pub const fn has_menu(kind: BlockKind) -> bool {
    menu_provider(kind).is_some()
}
