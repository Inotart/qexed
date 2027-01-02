//! Enchantment level queries and damage / protection calculation entry points.
//!
//! Bytecode/data basis (`joined-26.4.1.jar`):
//! - `EnchantmentHelper#getComponentType`, `canStoreEnchantments`,
//!   `getItemEnchantmentLevel`, `getDamageProtection`, `modifyDamage`,
//!   `processDurabilityChange`, `runIterationOnItem`
//! - `CombatRules#getDamageAfterAbsorb`, `getDamageAfterMagicAbsorb`
//! - `net.minecraft.world.item.enchantment.effects.RemoveBinomial#process`
//! - `data/minecraft/enchantment/{unbreaking,protection,fire_protection,
//!   blast_protection,projectile_protection,sharpness,smite,bane_of_arthropods,
//!   power,efficiency}.json`

use crate::components::{DataComponent, EnchantableComponent, ItemEnchantments};
use crate::generated::{DamageTypeTag, DataComponentType, EnchantmentKind, ItemKind};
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

/// Reads levels directly from the stack's enchantment component.
#[derive(Clone, Copy, Debug, Default)]
pub struct ComponentEnchantments;

impl EnchantmentModifier for ComponentEnchantments {
    fn level(&self, stack: &ItemStack, kind: EnchantmentKind) -> u32 {
        enchantment_levels(stack).map_or(0, |enchantments| enchantments.level(kind))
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

/// `EnchantmentHelper#getComponentType`: enchanted books use
/// `minecraft:stored_enchantments`, all other items use `minecraft:enchantments`.
pub const fn enchantment_component(item: ItemKind) -> DataComponentType {
    match item {
        ItemKind::EnchantedBook => DataComponentType::StoredEnchantments,
        _ => DataComponentType::Enchantments,
    }
}

/// Effective enchantment component for a stack (including component overrides).
pub fn enchantment_component_for(stack: &ItemStack) -> DataComponentType {
    enchantment_component(stack.item())
}

/// `EnchantmentHelper#canStoreEnchantments`: the relevant enchantment component
/// is present in `prototype + patch`. Since `COMMON_ITEM_COMPONENTS` supplies
/// `ENCHANTMENTS` to all items, this checks component presence; actual
/// eligibility is determined by `Enchantment#canEnchant` / `ItemFacts::is_enchantable`.
pub fn can_store_enchantments(stack: &ItemStack) -> bool {
    stack.has_component(enchantment_component_for(stack))
}

/// Enchantment levels of the stack from the component selected by
/// [`enchantment_component_for`].
pub fn enchantment_levels(stack: &ItemStack) -> Option<&ItemEnchantments> {
    stack
        .components()
        .get(enchantment_component_for(stack))
        .and_then(|value| match value {
            crate::ComponentValue::Enchantments(e)
            | crate::ComponentValue::StoredEnchantments(e) => Some(e),
            _ => None,
        })
}

/// `ItemStack#isEnchanted`: `ENCHANTMENTS` component is non-empty.
pub fn is_enchanted(stack: &ItemStack) -> bool {
    stack.is_enchanted() || stack.item() == ItemKind::EnchantedBook && is_book_enchanted(stack)
}

fn is_book_enchanted(stack: &ItemStack) -> bool {
    stack.stored_enchantments().is_some_and(|e| !e.entries.is_empty())
}

/// `ItemStack#isEnchantable`: has `ENCHANTABLE` and enchantments are empty.
pub fn is_enchantable(stack: &ItemStack) -> bool {
    stack.has_component(EnchantableComponent::TYPE)
        && enchantment_levels(stack).is_none_or(|e| e.entries.is_empty())
        && !is_enchanted(stack)
}

/// Vanilla efficiency bonus (`level^2 + 1`) applied when tool base speed > 1
/// (`efficiency.json`: `levels_squared` with `added = 1.0`).
pub fn efficiency_bonus(level: u32) -> f32 {
    if level == 0 {
        0.0
    } else {
        (level * level + 1) as f32
    }
}

/// Vanilla sharpness bonus (`1 + 0.5 * (level - 1)`) to melee damage
/// (`sharpness.json`: `linear` base 1.0, per level above first 0.5).
pub fn sharpness_bonus(level: u32) -> f32 {
    if level == 0 {
        0.0
    } else {
        1.0 + 0.5 * (level.saturating_sub(1)) as f32
    }
}

/// Smite / Bane of Arthropods bonus (`2.5 * level`) against affected entities.
pub fn undead_bonus(level: u32) -> f32 {
    2.5 * level as f32
}

/// Power enchantment bonus for arrows (`1 + 0.5 * (level - 1)`).
pub fn power_bonus(level: u32) -> f32 {
    sharpness_bonus(level)
}

/// `unbreaking.json`: chance per durability damage point of *removing* that
/// point. Non-armor = `level / (level + 1)`; armor = `2*level / (5*level + 5)`.
pub fn unbreaking_remove_chance(level: u32, armor: bool) -> f32 {
    if level == 0 {
        return 0.0;
    }
    let l = level as f32;
    if armor {
        (2.0 * l) / (5.0 * l + 5.0)
    } else {
        l / (l + 1.0)
    }
}

/// Chance that a single damage point is negated by Unbreaking (same as
/// `unbreaking_remove_chance`, the probability of removing a point).
pub fn unbreaking_negate_chance(level: u32, armor: bool) -> f32 {
    unbreaking_remove_chance(level, armor)
}

/// Damage-source context used for protection calculations.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProtectionContext<'a> {
    /// Damage type tags of the incoming damage (`#minecraft:is_fire`, etc.).
    pub damage_tags: &'a [DamageTypeTag],
    /// Whether `#minecraft:bypasses_invulnerability` is present.
    pub bypasses_invulnerability: bool,
}

impl<'a> ProtectionContext<'a> {
    pub const fn new(damage_tags: &'a [DamageTypeTag], bypasses_invulnerability: bool) -> Self {
        Self { damage_tags, bypasses_invulnerability }
    }
}

/// `damage_protection` bonus of one enchantment at `level` for `ctx`, from the
/// 26.4.1 enchantment definitions (`linear` base/per_level_above_first).
pub fn protection_bonus(kind: EnchantmentKind, level: u32, ctx: &ProtectionContext<'_>) -> f32 {
    if level == 0 || ctx.bypasses_invulnerability {
        return 0.0;
    }
    let tag = match kind {
        EnchantmentKind::Protection => return level as f32,
        EnchantmentKind::FireProtection => DamageTypeTag::IsFire,
        EnchantmentKind::BlastProtection => DamageTypeTag::IsExplosion,
        EnchantmentKind::ProjectileProtection => DamageTypeTag::IsProjectile,
        _ => return 0.0,
    };
    if ctx.damage_tags.contains(&tag) {
        2.0 * level as f32
    } else {
        0.0
    }
}

/// Sum of protection enchantment bonuses on one stack
/// (`EnchantmentHelper#getDamageProtection` per item).
pub fn damage_protection(stack: &ItemStack, ctx: &ProtectionContext<'_>) -> f32 {
    let Some(levels) = enchantment_levels(stack) else {
        return 0.0;
    };
    let mut total = 0.0;
    for entry in &levels.entries {
        total += protection_bonus(entry.kind, entry.level, ctx);
    }
    total
}

/// Total protection enchantment bonus across equipped items.
pub fn equipment_damage_protection<'a>(
    items: impl IntoIterator<Item = &'a ItemStack>,
    ctx: &ProtectionContext<'_>,
) -> f32 {
    items.into_iter().map(|stack| damage_protection(stack, ctx)).sum()
}

/// `CombatRules#getDamageAfterMagicAbsorb`: applies protection enchantments.
pub fn magic_damage_multiplier(protection: f32) -> f32 {
    1.0 - protection.clamp(0.0, 20.0) / 25.0
}

/// `CombatRules#getDamageAfterAbsorb` multiplier for armor + toughness.
pub fn armor_damage_multiplier(damage: f32, armor: f32, toughness: f32) -> f32 {
    let divisor = 2.0 + toughness / 4.0;
    let effective = (armor - damage / divisor).clamp(armor * 0.2, 20.0);
    1.0 - effective / 25.0
}
