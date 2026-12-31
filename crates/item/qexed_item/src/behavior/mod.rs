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

pub use armor::{ArmorAttributes, armor_attributes, attribute_modifier_total, equipment_slot, is_armor};
pub use durability::{DamageResult, damage_item, damage_item_with_unbreaking};
pub use enchantment::{ComponentEnchantments, EnchantmentModifier, NoEnchantments, sharpness_bonus};
pub use food::{FoodSettlement, can_eat, eat, nutrition, saturation};
pub use stacking::{can_merge, max_stack_size, merge_stacks};
pub use tool::{
    BlockTarget, attack_damage, correct_for_drops, mining_speed, mining_speed_with_enchantments,
};
