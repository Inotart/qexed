//! Hand-written behavior layer for items.
//!
//! The generator never writes this directory; every function here is an
//! explicit extension point that operates on typed [`crate::ItemStack`] and
//! generated [`crate::generated::ItemMeta`] facts.

pub mod armor;
pub mod durability;
pub mod enchantment;
pub mod food;
pub mod stacking;
pub mod tool;
pub mod usage;

pub use armor::{
    ArmorAttributes, armor_attributes, attribute_modifier_entries, attribute_modifier_total,
    compute_attribute_modifiers, equipment_slot, is_armor, modifiers_for_group, modifiers_for_slot,
    slot_group, slot_matches_group,
};
pub use durability::{
    DamageResult, break_item, damage_item, damage_item_with_unbreaking,
    damage_item_with_unbreaking_rolls,
};
pub use enchantment::{
    ComponentEnchantments, EnchantmentModifier, NoEnchantments, ProtectionContext,
    armor_damage_multiplier, can_store_enchantments, damage_protection, efficiency_bonus,
    enchantment_component, enchantment_component_for, enchantment_levels, equipment_damage_protection,
    is_enchantable, is_enchanted, magic_damage_multiplier, power_bonus, protection_bonus,
    sharpness_bonus, unbreaking_negate_chance, unbreaking_remove_chance, undead_bonus,
};
pub use food::{FoodSettlement, can_eat, eat, food_properties, nutrition, saturation};
pub use stacking::{can_merge, max_stack_size, merge_stacks};
pub use tool::{
    BlockTarget, attack_damage, correct_for_drops, mining_speed, mining_speed_with_enchantments,
    weapon_durability_damage,
};
pub use usage::{
    InteractionKind, ItemUseHandler, StaticItemUse, UseAction, UseCompletion, UseOnAction,
    UseOutcome, can_destroy_block_in_creative, finish_using, static_use_item, static_use_on_block,
    use_action, use_animation, use_duration_ticks,
};
