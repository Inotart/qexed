//! Protocol 779 component-ID and patch validation entry points.
//!
//! These helpers are the bridge to `ItemStackPayload` / slot codecs: they expose
//! the official 123 `DataComponents` registry IDs (verified against
//! `net.minecraft.core.component.DataComponents` bytecode and
//! `generated/779/components.rs`) and validate network NBT component patches
//! using the same invariants as `ItemStack#validateStrict` /
//! `ItemStack#validateComponents`.
//!
//! Actual byte-level NBT / `RegistryFriendlyByteBuf` encoding of component
//! values stays in the protocol layer; this crate does not implement a codec.

use crate::components::{ComponentValue, ItemComponents};
use crate::generated::{DATA_COMPONENT_TYPE_COUNT, DATA_COMPONENT_TYPES, DataComponentType};
use crate::stack::ItemStack;

/// Highest valid component ID (122 for 123 registered components).
pub const MAX_COMPONENT_ID: u16 = (DATA_COMPONENT_TYPE_COUNT - 1) as u16;

/// Guard against deeply nested container payloads from the network.
pub const MAX_CONTAINER_DEPTH: usize = 8;

/// Official `DataComponents` registry ID (`DataComponentType` enum ordinal).
pub const fn component_id(ty: DataComponentType) -> u16 {
    ty.protocol_id()
}

/// Resolve a network component ID.
pub const fn component_by_id(id: u16) -> Option<DataComponentType> {
    DataComponentType::from_id(id)
}

/// Whether `id` is a valid 26.4.1 data component registry ID.
pub const fn is_known_component_id(id: u16) -> bool {
    (id as usize) < DATA_COMPONENT_TYPE_COUNT
}

/// All `(id, namespaced-name)` pairs in official registry order.
pub fn component_ids() -> impl Iterator<Item = (u16, &'static str)> {
    DATA_COMPONENT_TYPES.iter().enumerate().map(|(id, ty)| (id as u16, ty.as_str()))
}

/// One component override in a network patch (`id` + typed value).
#[derive(Clone, PartialEq, Debug)]
pub struct ComponentPatchEntry {
    pub id: u16,
    pub value: ComponentValue,
}

impl ComponentPatchEntry {
    pub fn new(value: ComponentValue) -> Self {
        Self { id: value.component_type().protocol_id(), value }
    }

    pub const fn with_id(id: u16, value: ComponentValue) -> Self {
        Self { id, value }
    }

    pub const fn component_type(&self) -> Option<DataComponentType> {
        DataComponentType::from_id(self.id)
    }
}

/// Errors detected while validating a stack / component patch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PatchValidationError {
    UnknownComponentId(u16),
    TypeMismatch { id: u16, expected: DataComponentType },
    DamageableWithStackSize { max_damage: u32, max_stack_size: u32 },
    CountExceedsMaxStackSize { count: u32, max_stack_size: u32 },
    BrokenStack,
    ContainerTooDeep,
}

/// Convert a typed patch map into network patch entries (ordered by component ID).
pub fn patch_entries(components: &ItemComponents) -> Vec<ComponentPatchEntry> {
    components
        .iter()
        .map(|(ty, value)| ComponentPatchEntry::with_id(ty.protocol_id(), value.clone()))
        .collect()
}

/// Validate component ID / value-type alignment for one patch entry.
pub fn validate_entry(entry: &ComponentPatchEntry) -> Result<(), PatchValidationError> {
    let Some(expected) = component_by_id(entry.id) else {
        return Err(PatchValidationError::UnknownComponentId(entry.id));
    };
    if entry.value.component_type() != expected {
        return Err(PatchValidationError::TypeMismatch { id: entry.id, expected });
    }
    Ok(())
}

/// Validate a whole patch before applying it to a stack.
pub fn validate_patch_entries(entries: &[ComponentPatchEntry]) -> Result<(), PatchValidationError> {
    for entry in entries {
        validate_entry(entry)?;
    }
    Ok(())
}

/// Apply validated network patch entries over `stack` (mirroring
/// `ItemStack#applyComponents(DataComponentPatch)`).
pub fn apply_patch_entries(
    stack: &mut ItemStack,
    entries: &[ComponentPatchEntry],
) -> Result<(), PatchValidationError> {
    validate_patch_entries(entries)?;
    for entry in entries {
        stack.set_component(entry.value.clone());
    }
    Ok(())
}

/// `ItemStack#validateStrict` invariants, including nested container sizes.
pub fn validate_stack(stack: &ItemStack) -> Result<(), PatchValidationError> {
    validate_stack_depth(stack, 0)
}

fn validate_stack_depth(stack: &ItemStack, depth: usize) -> Result<(), PatchValidationError> {
    if depth > MAX_CONTAINER_DEPTH {
        return Err(PatchValidationError::ContainerTooDeep);
    }
    for entry in patch_entries(stack.components()) {
        validate_entry(&entry)?;
        if let ComponentValue::Container(container) = &entry.value {
            for nested in container.slots.iter().flatten() {
                validate_stack_depth(nested, depth + 1)?;
            }
        }
    }
    // `ItemStack#validateComponents`: max_damage requires max_stack_size <= 1.
    if let Some(max_damage) = stack.max_damage() {
        let max_stack_size = stack.max_stack_size();
        if max_stack_size > 1 {
            return Err(PatchValidationError::DamageableWithStackSize { max_damage, max_stack_size });
        }
    }
    let max_stack_size = stack.max_stack_size();
    if stack.count() > max_stack_size {
        return Err(PatchValidationError::CountExceedsMaxStackSize {
            count: stack.count(),
            max_stack_size,
        });
    }
    if stack.is_broken() {
        return Err(PatchValidationError::BrokenStack);
    }
    Ok(())
}
