//! Durability consumption extension point.

use crate::behavior::enchantment::EnchantmentModifier;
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
    if stack.is_empty() || amount == 0 || !stack.is_damageable() || stack.components().is_unbreakable() {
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
/// `roll` is expected in `[0, 1)` (e.g. `random.nextFloat()`). Returns
/// `Unchanged` when unbreaking negates the damage, otherwise delegates to
/// [`damage_item`].
pub fn damage_item_with_unbreaking(
    stack: &mut ItemStack,
    amount: u32,
    roll: f32,
    enchantments: &impl EnchantmentModifier,
) -> DamageResult {
    let level = enchantments.unbreaking_level(stack);
    if level > 0 {
        let negate_chance = 1.0 / (level as f32 + 1.0);
        if roll < negate_chance {
            return DamageResult::Unchanged;
        }
    }
    damage_item(stack, amount)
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
