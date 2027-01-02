//! Durability consumption extension point.
//!
//! Bytecode basis: `ItemStack#hurtAndBreak`, `processDurabilityChange`,
//! `applyDamage`, `isDamageableItem`, `isBroken`, and
//! `data/minecraft/enchantment/unbreaking.json` + `RemoveBinomial#process`.

use crate::behavior::armor::is_armor;
use crate::behavior::enchantment::{EnchantmentModifier, unbreaking_remove_chance};
use crate::generated::ItemKind;
use crate::stack::ItemStack;

/// Outcome of applying durability damage to a stack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DamageResult {
    /// Stack does not take durability damage (not damageable, unbreakable, empty or zero amount).
    Unchanged,
    /// Damage increased but the item survived.
    Damaged { damage: u32, remaining: u32 },
    /// The item broke and one item was consumed from the stack.
    Broken { item: ItemKind },
}

/// Apply raw durability damage to a stack, bypassing random unbreaking rolls.
/// Respects the `minecraft:unbreakable` component. On break, one item is
/// consumed (single-item stacks become empty).
pub fn damage_item(stack: &mut ItemStack, amount: u32) -> DamageResult {
    if stack.is_empty() || amount == 0 || !stack.is_damageable() {
        return DamageResult::Unchanged;
    }
    let max_damage = stack.max_damage().unwrap_or(0);
    let next = stack.damage().saturating_add(amount);
    if next >= max_damage {
        let item = stack.item();
        stack.shrink(1);
        DamageResult::Broken { item }
    } else {
        stack.set_damage(next);
        DamageResult::Damaged {
            damage: next,
            remaining: max_damage.saturating_sub(next),
        }
    }
}

/// Apply durability damage with vanilla unbreaking luck.
///
/// `roll` is expected in `[0, 1)`. Uses the 26.4.1 `unbreaking.json` removal
/// chance (`level / (level + 1)` for non-armor, `2*level / (5*level + 5)` for
/// armor): `roll < chance` negates the damage point. For `amount > 1` this
/// single-roll overload applies the chance once; use
/// [`damage_item_with_unbreaking_rolls`] for exact per-point rolls.
pub fn damage_item_with_unbreaking(
    stack: &mut ItemStack,
    amount: u32,
    roll: f32,
    enchantments: &impl EnchantmentModifier,
) -> DamageResult {
    let level = enchantments.unbreaking_level(stack);
    let chance = unbreaking_remove_chance(level, is_armor(stack));
    if level > 0 && roll < chance {
        return DamageResult::Unchanged;
    }
    damage_item(stack, amount)
}

/// Exact per-point Unbreaking resolution (matching `RemoveBinomial#process`
/// for `amount <= 128`): one independent `roll in [0, 1)` per damage point;
/// rolls below the removal chance negate that point.
pub fn damage_item_with_unbreaking_rolls(
    stack: &mut ItemStack,
    amount: u32,
    rolls: impl IntoIterator<Item = f32>,
    enchantments: &impl EnchantmentModifier,
) -> DamageResult {
    let level = enchantments.unbreaking_level(stack);
    let chance = unbreaking_remove_chance(level, is_armor(stack));
    let effective: u32 = if level == 0 {
        amount
    } else {
        rolls.into_iter().take(amount as usize).filter(|&roll| roll >= chance).count() as u32
    };
    damage_item(stack, effective)
}

/// Break a stack immediately (used by extension hooks/tests).
pub fn break_item(stack: &mut ItemStack) -> DamageResult {
    if stack.is_empty() || !stack.is_damageable() {
        return DamageResult::Unchanged;
    }
    let item = stack.item();
    stack.shrink(1);
    DamageResult::Broken { item }
}
