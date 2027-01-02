//! Armor attributes, equipment slots and attribute modifier evaluation.
//!
//! Bytecode basis: `net.minecraft.world.item.component.ItemAttributeModifiers#compute`
//! and `net.minecraft.world.entity.EquipmentSlotGroup#test` in `joined-26.4.1.jar`.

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

/// Equipment slot group corresponding to an equipment slot
/// (`EquipmentSlotGroup#test`). `Armor` includes all humanoid and animal armor
/// slots (feet/legs/chest/head/body); `Hand` includes mainhand and offhand.
pub const fn slot_group(slot: EquipmentSlot) -> EquipmentSlotGroup {
    match slot {
        EquipmentSlot::Mainhand => EquipmentSlotGroup::Mainhand,
        EquipmentSlot::Offhand => EquipmentSlotGroup::Offhand,
        EquipmentSlot::Feet => EquipmentSlotGroup::Feet,
        EquipmentSlot::Legs => EquipmentSlotGroup::Legs,
        EquipmentSlot::Chest => EquipmentSlotGroup::Chest,
        EquipmentSlot::Head => EquipmentSlotGroup::Head,
        EquipmentSlot::Body => EquipmentSlotGroup::Body,
        EquipmentSlot::Saddle => EquipmentSlotGroup::Saddle,
    }
}

/// Vanilla `EquipmentSlotGroup#test(EquipmentSlot)`.
pub const fn slot_matches_group(slot: EquipmentSlot, group: EquipmentSlotGroup) -> bool {
    match group {
        EquipmentSlotGroup::Any => true,
        EquipmentSlotGroup::Hand => matches!(slot, EquipmentSlot::Mainhand | EquipmentSlot::Offhand),
        EquipmentSlotGroup::Armor => matches!(
            slot,
            EquipmentSlot::Feet
                | EquipmentSlot::Legs
                | EquipmentSlot::Chest
                | EquipmentSlot::Head
                | EquipmentSlot::Body
        ),
        _ => slot_group(slot) as u16 == group as u16,
    }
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

/// Vanilla `ItemAttributeModifiers#compute(attribute, base, slot)`:
/// entries are applied in order to `value`, with `AddMultipliedBase` using the
/// *original* `base` and `AddMultipliedTotal` using the running `value`.
pub fn compute_attribute_modifiers(
    stack: &ItemStack,
    attribute: AttributeKind,
    base: f64,
    slot: EquipmentSlot,
) -> f64 {
    let mut value = base;
    for entry in attribute_modifier_entries(stack) {
        if entry.attribute != attribute || !slot_matches_group(slot, entry.slot) {
            continue;
        }
        value = match entry.operation {
            AttributeOperation::AddValue => value + entry.amount,
            AttributeOperation::AddMultipliedBase => value + entry.amount * base,
            AttributeOperation::AddMultipliedTotal => value + entry.amount * value,
        };
    }
    value
}

/// Total modifier delta for one attribute across all entries (slot-agnostic),
/// using vanilla's sequential operation order with base `0.0`.
pub fn attribute_modifier_total(stack: &ItemStack, attribute: AttributeKind) -> f64 {
    let mut value = 0.0f64;
    for entry in attribute_modifier_entries(stack) {
        if entry.attribute != attribute {
            continue;
        }
        value = match entry.operation {
            AttributeOperation::AddValue => value + entry.amount,
            AttributeOperation::AddMultipliedBase => value,
            AttributeOperation::AddMultipliedTotal => value + entry.amount * value,
        };
    }
    value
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

/// Whether the item occupies an armor slot (head/chest/legs/feet/body),
/// matching `EquipmentSlot#isArmor`.
pub fn is_armor(stack: &ItemStack) -> bool {
    matches!(
        equipment_slot(stack),
        Some(EquipmentSlot::Head | EquipmentSlot::Chest | EquipmentSlot::Legs | EquipmentSlot::Feet | EquipmentSlot::Body)
    )
}

/// Modifiers of a custom component matching a slot group.
pub fn modifiers_for_group(
    modifiers: &ItemAttributeModifiers,
    group: EquipmentSlotGroup,
) -> impl Iterator<Item = &AttributeModifierEntry> {
    modifiers.entries.iter().filter(move |e| e.slot == group)
}

/// Modifiers matching an equipment slot via `EquipmentSlotGroup#test`.
pub fn modifiers_for_slot(
    modifiers: &ItemAttributeModifiers,
    slot: EquipmentSlot,
) -> impl Iterator<Item = &AttributeModifierEntry> {
    modifiers.entries.iter().filter(move |e| slot_matches_group(slot, e.slot))
}
