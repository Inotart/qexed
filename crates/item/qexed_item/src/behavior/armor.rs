//! Armor attributes and equipment slots.

use crate::components::{
    AttributeDisplay, AttributeModifierEntry, ItemAttributeModifiers, ResourceId,
};
use crate::generated::{
    AttributeKind, AttributeOperation, EquipmentSlot, EquipmentSlotGroup,
};
use crate::stack::ItemStack;

/// Effective armor stats derived from attribute modifiers.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ArmorAttributes {
    pub defense: f32,
    pub toughness: f32,
    pub knockback_resistance: f32,
}

/// Effective attribute modifier entries, preferring the stack component.
pub fn attribute_modifier_entries(stack: &ItemStack) -> Vec<AttributeModifierEntry> {
    if let Some(modifiers) = stack.components().attribute_modifiers() {
        return modifiers.entries.clone();
    }
    stack
        .meta()
        .attribute_modifiers
        .iter()
        .map(|m| AttributeModifierEntry {
            attribute: m.attribute,
            id: ResourceId::parse(m.id).unwrap_or_else(|| ResourceId::minecraft(m.id)),
            amount: m.amount,
            operation: m.operation,
            slot: m.slot,
            display: AttributeDisplay::Default,
        })
        .collect()
}

/// Evaluate all modifiers for one attribute in vanilla order:
/// `(base + sum(add_value)) * (1 + sum(add_multiplied_base)) * (1 + sum(add_multiplied_total))`.
pub fn attribute_modifier_total(stack: &ItemStack, attribute: AttributeKind) -> f64 {
    let mut add_value = 0.0f64;
    let mut mult_base = 0.0f64;
    let mut mult_total = 0.0f64;
    for entry in attribute_modifier_entries(stack) {
        if entry.attribute != attribute {
            continue;
        }
        match entry.operation {
            AttributeOperation::AddValue => add_value += entry.amount,
            AttributeOperation::AddMultipliedBase => mult_base += entry.amount,
            AttributeOperation::AddMultipliedTotal => mult_total += entry.amount,
        }
    }
    add_value * (1.0 + mult_base) * (1.0 + mult_total)
}

/// Armor defense, toughness and knockback resistance of one item.
pub fn armor_attributes(stack: &ItemStack) -> ArmorAttributes {
    let entries = attribute_modifier_entries(stack);
    let sum_add = |attribute: AttributeKind| -> f32 {
        entries
            .iter()
            .filter(|e| e.attribute == attribute && e.operation == AttributeOperation::AddValue)
            .map(|e| e.amount)
            .sum::<f64>() as f32
    };
    ArmorAttributes {
        defense: sum_add(AttributeKind::Armor),
        toughness: sum_add(AttributeKind::ArmorToughness),
        knockback_resistance: sum_add(AttributeKind::KnockbackResistance),
    }
}

/// Equipment slot the item can be equipped into, if any.
pub fn equipment_slot(stack: &ItemStack) -> Option<EquipmentSlot> {
    stack
        .components()
        .equippable()
        .map(|e| e.slot)
        .or_else(|| stack.meta().equip_slot)
}

/// Whether the item occupies an armor slot (head/chest/legs/feet/body).
pub fn is_armor(stack: &ItemStack) -> bool {
    matches!(
        equipment_slot(stack),
        Some(EquipmentSlot::Head | EquipmentSlot::Chest | EquipmentSlot::Legs | EquipmentSlot::Feet | EquipmentSlot::Body)
    )
}

/// Convenience: all modifiers of a custom component, matching slot group.
pub fn modifiers_for_group(
    modifiers: &ItemAttributeModifiers,
    group: EquipmentSlotGroup,
) -> impl Iterator<Item = &AttributeModifierEntry> {
    modifiers.entries.iter().filter(move |e| e.slot == group)
}
