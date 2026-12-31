//! Stack merging extension point.

use crate::generated::{ItemKind, meta};
use crate::stack::ItemStack;

/// Maximum stack size for an item kind, from its `minecraft:max_stack_size`
/// default component (captured in generated [`crate::ItemMeta::stack_size`]).
pub fn max_stack_size(item: ItemKind) -> u32 {
    u32::from(meta(item).stack_size)
}

/// Vanilla-like merge check: same item, identical components and damage state,
/// and at least one free slot in the stack limit.
pub fn can_merge(into: &ItemStack, from: &ItemStack) -> bool {
    if into.is_empty() || from.is_empty() {
        return false;
    }
    if into.item() != from.item() {
        return false;
    }
    if into.damage() != from.damage() || into.components() != from.components() {
        return false;
    }
    let limit = into.max_stack_size().min(from.max_stack_size());
    limit > 1 && into.count() < limit
}

/// Merge as many items as possible from `from` into `into`.
/// Returns the number of moved items; `from` becomes empty if fully consumed.
pub fn merge_stacks(into: &mut ItemStack, from: &mut ItemStack) -> u32 {
    if !can_merge(into, from) {
        return 0;
    }
    let limit = into.max_stack_size().min(from.max_stack_size());
    let space = limit.saturating_sub(into.count());
    let moved = space.min(from.count());
    into.grow(moved);
    from.shrink(moved);
    moved
}
