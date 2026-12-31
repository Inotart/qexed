//! `getFluidState`, `canPlaceLiquid`, `placeLiquid` for waterlogged blocks,
//! flowing/source liquids, cauldrons, kelp/seagrass and bubble columns.
//!
//! Ground truth: the 45 `getFluidState`, 7 `canPlaceLiquid` and 9 `placeLiquid`
//! overrides under `net/minecraft/world/level/block/` in `joined-26.4.1.jar`,
//! plus `LiquidBlock.<init>` (`stateCache[0] = source`,
//! `stateCache[level] = flowing(8 - min(level, 7))`).

use crate::generated::{BlockKind, Prop, Value};
use crate::generated::states::BlockState;
use crate::traits::{BlockWorldView, UpdateFlags};

use super::classify::{InteractionFamily, family};
use super::outcome::{FluidKind, FluidState, item_by_name};

fn b(state: BlockState, prop: Prop) -> bool {
    matches!(state.get(prop), Some(Value::True))
}

fn num(state: BlockState, prop: Prop) -> u8 {
    state.get(prop).and_then(Value::as_u8).unwrap_or(0)
}

/// Vanilla `BlockState.getFluidState`.
pub fn fluid_state(state: BlockState) -> FluidState {
    let kind = state.kind();
    match family(kind) {
        InteractionFamily::Liquid => {
            let level = num(state, Prop::Level);
            flowing_or_source(liquid_kind(kind), level)
        }
        InteractionFamily::BubbleColumn => FluidState {
            drag_down: b(state, Prop::Drag),
            ..FluidState::WATER_SOURCE
        },
        InteractionFamily::Kelp | InteractionFamily::Seagrass | InteractionFamily::TallSeagrass => {
            FluidState::WATER_SOURCE
        }
        // Vanilla `AbstractCauldronBlock.getFluidState` returns EMPTY; the
        // cauldron's contents are block-entity/inventory state, not a fluid tick.
        InteractionFamily::Cauldron => FluidState::EMPTY,
        _ => {
            if b(state, Prop::Waterlogged) {
                FluidState::WATER_SOURCE
            } else {
                FluidState::EMPTY
            }
        }
    }
}

fn liquid_kind(kind: BlockKind) -> FluidKind {
    if kind == BlockKind::Water { FluidKind::Water } else { FluidKind::Lava }
}

/// `LiquidBlock.stateCache[Math.min(LEVEL, 8)]`.
fn flowing_or_source(kind: FluidKind, level: u8) -> FluidState {
    if level == 0 {
        return match kind {
            FluidKind::Water => FluidState::WATER_SOURCE,
            FluidKind::Lava => FluidState::LAVA_SOURCE,
            FluidKind::Empty => FluidState::EMPTY,
        };
    }
    let clamped = level.min(8);
    FluidState {
        kind,
        amount: if clamped == 8 { 8 } else { 8 - clamped },
        falling: clamped == 8,
        drag_down: false,
    }
}

/// Extension helper: liquid represented by a cauldron's `LEVEL` property
/// (`0..3`), distinct from vanilla `getFluidState` (which is always empty).
pub fn cauldron_liquid(state: BlockState) -> FluidState {
    let level = num(state, Prop::Level);
    let kind = match state.kind() {
        BlockKind::LavaCauldron => FluidKind::Lava,
        BlockKind::WaterCauldron | BlockKind::PowderSnowCauldron => FluidKind::Water,
        _ => FluidKind::Empty,
    };
    FluidState { kind, amount: level, falling: false, drag_down: false }
}

/// Vanilla `BlockBehaviour.canPlaceLiquid`: fluid must be a water source for
/// `SimpleWaterloggedBlock`, and the target must not already be waterlogged.
pub fn can_place_liquid(state: BlockState, fluid: FluidKind) -> bool {
    let kind = state.kind();
    let name = kind.as_str();
    match family(kind) {
        InteractionFamily::Liquid | InteractionFamily::BubbleColumn
        | InteractionFamily::Kelp | InteractionFamily::Seagrass
        | InteractionFamily::TallSeagrass => false,
        InteractionFamily::Slab => {
            if state.get(Prop::Type) == Some(Value::Double) {
                return false;
            }
            fluid == FluidKind::Water && state.get(Prop::Waterlogged) != Some(Value::True)
        }
        InteractionFamily::Cauldron => {
            matches!(fluid, FluidKind::Water | FluidKind::Lava)
                && num(state, Prop::Level) < 3
        }
        InteractionFamily::Campfire | InteractionFamily::Candle | InteractionFamily::DriedGhast => {
            fluid == FluidKind::Water && !b(state, Prop::Waterlogged)
        }
        _ => {
            // `BarrierBlock.canPlaceLiquid` is gated on creative mode; without a
            // player capability context we conservatively refuse it.
            if name == "barrier" {
                return false;
            }
            fluid == FluidKind::Water
                && matches!(state.get(Prop::Waterlogged), Some(Value::False))
        }
    }
}

/// Vanilla `BlockBehaviour.placeLiquid`, returning the resulting `BlockState`
/// (`None` means the liquid cannot be placed). The host applies it with
/// `flags` (typically `UpdateFlags::CLIENTS | UpdateFlags::INTERNALS`).
pub fn place_liquid<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
    fluid: FluidKind,
    source: bool,
    _flags: UpdateFlags,
) -> Option<BlockState> {
    if !can_place_liquid(state, fluid) {
        return None;
    }
    let kind = state.kind();
    match family(kind) {
        InteractionFamily::Cauldron => {
            let next = if fluid == FluidKind::Lava {
                BlockKind::LavaCauldron
            } else {
                BlockKind::WaterCauldron
            };
            let level = if source { 3 } else { 1 };
            Some(BlockState(next.first_state_id()).with(Prop::Level, int_to_value(level)))
        }
        InteractionFamily::Campfire => Some(
            state.with_waterlogged(true).with_lit(false),
        ),
        InteractionFamily::Candle => Some(
            state.with_waterlogged(true).with_lit(false),
        ),
        InteractionFamily::DriedGhast => Some(state.with_waterlogged(true)),
        InteractionFamily::Slab => Some(state.with_waterlogged(true)),
        _ => Some(state.with_waterlogged(true)),
    }
}

#[inline]
fn int_to_value(n: u8) -> Value {
    crate::generated::int_to_value(n)
}

/// Convenience: protocol item ID of the bucket that empties into this liquid.
pub const fn bucket_for_fluid(fluid: FluidKind) -> Option<u32> {
    match fluid {
        FluidKind::Water => item_by_name("water_bucket"),
        FluidKind::Lava => item_by_name("lava_bucket"),
        FluidKind::Empty => None,
    }
}
