//! Static item-use / placement / consumption / durability hooks.
//!
//! Bytecode basis (`joined-26.4.1.jar`):
//! - `Item#use`, `Item#useOn`, `Item#getUseDuration`, `Item#getUseAnimation`,
//!   `Item#finishUsingItem`, `Item#canDestroyBlock`
//! - `ItemStack#use`, `useOn`, `consume`, `hurtAndBreak`,
//!   `applyAfterUseComponentSideEffects`
//! - `Consumable#startConsuming`, `consumeTicks`
//!
//! This module exposes deterministic, world-independent extension points; it is
//! **not** a container, crafting, or full interaction runtime.

use crate::behavior::durability::{DamageResult, damage_item_with_unbreaking};
use crate::behavior::enchantment::EnchantmentModifier;
use crate::behavior::food::{FoodSettlement, eat, food_properties};
use crate::behavior::tool::BlockTarget;
use crate::components::{
    ConsumableComponent, EquippableComponent, UseCooldownComponentMarker,
    UseRemainderComponentMarker,
};
use crate::generated::{DataComponentType, EquipmentSlot, ItemKind, ItemUseAnimation};
use crate::item::ItemFacts;
use crate::stack::ItemStack;

/// Static outcome category matching `net.minecraft.world.InteractionResult`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InteractionKind {
    Pass,
    Success,
    Consume,
    Fail,
}

/// Highest-priority use branch of `Item#use`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UseAction {
    /// `minecraft:consumable` present (`Consumable#startConsuming`).
    Consume { consume_ticks: u32, animation: ItemUseAnimation, remainder: Option<ItemKind> },
    /// `minecraft:equippable#swappable` (`Equippable#swapWithEquipmentSlot`).
    SwapEquipment { slot: EquipmentSlot },
    /// `minecraft:blocks_attacks` present (shield blocking).
    Block,
    /// `minecraft:kinetic_weapon` present (spear charge).
    ChargeKineticWeapon,
    /// No built-in use behavior; delegate to specialized item logic.
    None,
}

/// Static outcome of `Item#useOn`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UseOnAction {
    /// `minecraft:block_transformer` present (`BlockTransformer#transformBlock`).
    TransformBlock,
    /// Block item with a linked block state; may place a block.
    PlaceBlock { block_state_id: u32 },
    /// No block interaction.
    Pass,
}

/// Result of a static use decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UseOutcome {
    pub kind: InteractionKind,
    pub action: UseAction,
    pub use_duration_ticks: u32,
    pub animation: ItemUseAnimation,
}

/// Result of completing a held-item use (`ItemStack#finishUsingItem`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct UseCompletion {
    pub nutrition: u32,
    pub saturation: f32,
    pub remainder: Option<ItemKind>,
    pub use_cooldown_seconds: Option<f32>,
}

fn effective_consumable(stack: &ItemStack) -> Option<ConsumableComponent> {
    stack
        .components()
        .consumable()
        .cloned()
        .or_else(|| ItemFacts.consumable(stack.item()))
}

fn effective_equippable(stack: &ItemStack) -> Option<EquippableComponent> {
    stack
        .components()
        .equippable()
        .cloned()
        .or_else(|| ItemFacts.equippable(stack.item()))
}

/// `Item#getUseDuration` + `Item#getUseAnimation` + `Item#use` decision chain.
pub fn use_action(stack: &ItemStack) -> UseAction {
    if let Some(consumable) = effective_consumable(stack) {
        return UseAction::Consume {
            consume_ticks: (consumable.consume_seconds * 20.0) as u32,
            animation: consumable.animation,
            remainder: use_remainder_of(stack),
        };
    }
    if let Some(equippable) = effective_equippable(stack)
        && equippable.swappable
    {
        return UseAction::SwapEquipment { slot: equippable.slot };
    }
    if stack.has_component(DataComponentType::BlocksAttacks) {
        return UseAction::Block;
    }
    if stack.has_component(DataComponentType::KineticWeapon) {
        return UseAction::ChargeKineticWeapon;
    }
    UseAction::None
}

fn use_remainder_of(stack: &ItemStack) -> Option<ItemKind> {
    stack
        .get_or_default::<UseRemainderComponentMarker>()
        .map(|r| r.item)
        .or_else(|| stack.meta().use_remainder.map(|r| r.item))
}

/// `Item#getUseDuration`: consume ticks for consumables, 72000 for
/// blocking/kinetic weapons, 0 otherwise.
pub fn use_duration_ticks(stack: &ItemStack) -> u32 {
    match use_action(stack) {
        UseAction::Consume { consume_ticks, .. } => consume_ticks,
        UseAction::Block | UseAction::ChargeKineticWeapon => 72000,
        UseAction::SwapEquipment { .. } | UseAction::None => 0,
    }
}

/// `Item#getUseAnimation`.
pub fn use_animation(stack: &ItemStack) -> ItemUseAnimation {
    match use_action(stack) {
        UseAction::Consume { animation, .. } => animation,
        UseAction::Block => ItemUseAnimation::Block,
        UseAction::ChargeKineticWeapon => ItemUseAnimation::Spear,
        UseAction::SwapEquipment { .. } | UseAction::None => ItemUseAnimation::None,
    }
}

/// Static `ItemStack#use` decision (no world/player side effects).
pub fn static_use_item(stack: &ItemStack) -> UseOutcome {
    let action = use_action(stack);
    let kind = match action {
        UseAction::Consume { consume_ticks, .. } => {
            if consume_ticks > 0 { InteractionKind::Consume } else { InteractionKind::Fail }
        }
        UseAction::SwapEquipment { .. } => InteractionKind::Success,
        UseAction::Block | UseAction::ChargeKineticWeapon => InteractionKind::Consume,
        UseAction::None => InteractionKind::Pass,
    };
    UseOutcome { kind, action, use_duration_ticks: use_duration_ticks(stack), animation: use_animation(stack) }
}

/// Static `Item#useOn` decision.
pub fn static_use_on_block(stack: &ItemStack, _target: &impl BlockTarget) -> UseOnAction {
    if stack.has_component(DataComponentType::BlockTransformer) {
        return UseOnAction::TransformBlock;
    }
    match stack.meta().block_state_id {
        Some(block_state_id) => UseOnAction::PlaceBlock { block_state_id },
        None => UseOnAction::Pass,
    }
}

/// `Item#canDestroyBlock` for creative-mode destruction.
pub fn can_destroy_block_in_creative(stack: &ItemStack) -> bool {
    stack
        .get_or_default::<crate::components::ToolComponentMarker>()
        .is_none_or(|tool| tool.can_destroy_blocks_in_creative)
}

/// Complete a held use after `ticks_held` ticks (`ItemStack#finishUsingItem`).
/// Returns `None` while the use duration has not elapsed. Consumes one item
/// (applying `minecraft:use_remainder` if present) and settles food values.
pub fn finish_using(stack: &mut ItemStack, ticks_held: u32, hunger: u32, max_hunger: u32) -> Option<UseCompletion> {
    let needed = use_duration_ticks(stack);
    if needed == 0 || ticks_held < needed || stack.is_empty() {
        return None;
    }
    let remainder = use_remainder_of(stack);
    let cooldown = stack
        .get_or_default::<UseCooldownComponentMarker>()
        .map(|c| c.seconds)
        .or(stack.meta().use_cooldown_seconds);
    let food = food_properties(stack);
    let settlement: Option<FoodSettlement> = if food.is_some() {
        eat(stack, hunger, 0.0, max_hunger)
    } else {
        let _ = stack.split(1);
        None
    };
    Some(UseCompletion {
        nutrition: settlement.map_or(0, |s| s.nutrition),
        saturation: settlement.map_or(0.0, |s| s.saturation),
        remainder,
        use_cooldown_seconds: cooldown,
    })
}

/// Extension trait for item use / placement / durability behavior.
///
/// Default methods implement the static component-driven rules from 26.4.1;
/// consumers can override individual hooks for item-specific logic without
/// touching the generated data layer.
pub trait ItemUseHandler {
    fn use_item(&self, stack: &mut ItemStack) -> UseOutcome {
        static_use_item(stack)
    }

    fn use_on_block(&self, stack: &mut ItemStack, target: &impl BlockTarget) -> UseOnAction {
        static_use_on_block(stack, target)
    }

    fn finish_using(
        &self,
        stack: &mut ItemStack,
        ticks_held: u32,
        hunger: u32,
        max_hunger: u32,
    ) -> Option<UseCompletion> {
        finish_using(stack, ticks_held, hunger, max_hunger)
    }

    fn on_hurt(
        &self,
        stack: &mut ItemStack,
        amount: u32,
        roll: f32,
        enchantments: &impl EnchantmentModifier,
    ) -> DamageResult {
        damage_item_with_unbreaking(stack, amount, roll, enchantments)
    }
}

/// Default static handler.
#[derive(Clone, Copy, Debug, Default)]
pub struct StaticItemUse;

impl ItemUseHandler for StaticItemUse {}
