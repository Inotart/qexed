//! Enchantment modifier extension point.

use crate::generated::EnchantmentKind;
use crate::stack::ItemStack;

/// Extension point for enchantment-derived item modifiers.
///
/// Implementations can read components off the stack, consult a world/player
/// context, or return scripted values in tests. All item behavior functions take
/// this trait by reference so enchantment logic stays decoupled from item data.
pub trait EnchantmentModifier {
    fn level(&self, stack: &ItemStack, kind: EnchantmentKind) -> u32;

    fn efficiency_level(&self, stack: &ItemStack) -> u32 {
        self.level(stack, EnchantmentKind::Efficiency)
    }

    fn unbreaking_level(&self, stack: &ItemStack) -> u32 {
        self.level(stack, EnchantmentKind::Unbreaking)
    }

    fn sharpness_level(&self, stack: &ItemStack) -> u32 {
        self.level(stack, EnchantmentKind::Sharpness)
    }

    fn protection_level(&self, stack: &ItemStack) -> u32 {
        self.level(stack, EnchantmentKind::Protection)
    }
}

/// Reads levels directly from the stack's `minecraft:enchantments` component.
#[derive(Clone, Copy, Debug, Default)]
pub struct ComponentEnchantments;

impl EnchantmentModifier for ComponentEnchantments {
    fn level(&self, stack: &ItemStack, kind: EnchantmentKind) -> u32 {
        stack
            .components()
            .enchantments()
            .map_or(0, |enchantments| enchantments.level(kind))
    }
}

/// No enchantments at all.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoEnchantments;

impl EnchantmentModifier for NoEnchantments {
    fn level(&self, _stack: &ItemStack, _kind: EnchantmentKind) -> u32 {
        0
    }
}

/// Vanilla efficiency bonus (`level^2 + 1`) applied when tool base speed > 1.
pub fn efficiency_bonus(level: u32) -> f32 {
    if level == 0 {
        0.0
    } else {
        (level * level + 1) as f32
    }
}

/// Vanilla sharpness bonus (`1 + 0.5 * (level - 1)`) to melee damage.
pub fn sharpness_bonus(level: u32) -> f32 {
    if level == 0 {
        0.0
    } else {
        1.0 + 0.5 * (level.saturating_sub(1)) as f32
    }
}
