//! Strongly typed item stack state (item id, count, damage, components).

use crate::components::{DataComponent, ItemComponents};
use crate::generated::{ItemKind, ItemMeta};

/// One item stack. `damage` mirrors vanilla's `minecraft:damage` component and
/// is kept as an explicit field so durability hot paths avoid map lookups.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemStack {
    item: ItemKind,
    count: u32,
    damage: u32,
    components: ItemComponents,
}

impl Default for ItemStack {
    fn default() -> Self {
        Self::empty()
    }
}

impl ItemStack {
    pub const fn empty() -> Self {
        Self {
            item: ItemKind::Air,
            count: 0,
            damage: 0,
            components: ItemComponents::new(),
        }
    }

    pub fn new(item: ItemKind, count: u32) -> Self {
        Self {
            item,
            count: if item == ItemKind::Air { 0 } else { count },
            damage: 0,
            components: ItemComponents::new(),
        }
    }

    pub fn from_id(id: u16, count: u32) -> Option<Self> {
        Some(Self::new(ItemKind::from_id(id)?, count))
    }

    pub const fn item(&self) -> ItemKind {
        self.item
    }

    pub const fn item_id(&self) -> u16 {
        self.item as u16
    }

    pub fn set_item(&mut self, item: ItemKind) {
        self.item = item;
        if item == ItemKind::Air {
            self.count = 0;
            self.damage = 0;
            self.components.clear();
        }
    }

    pub const fn count(&self) -> u32 {
        self.count
    }

    pub fn set_count(&mut self, count: u32) {
        self.count = if self.item == ItemKind::Air { 0 } else { count };
    }

    pub fn grow(&mut self, amount: u32) {
        if self.item != ItemKind::Air {
            self.count = self.count.saturating_add(amount);
        }
    }

    pub fn shrink(&mut self, amount: u32) {
        self.count = self.count.saturating_sub(amount);
        if self.count == 0 {
            self.damage = 0;
            self.components.clear();
            self.item = ItemKind::Air;
        }
    }

    /// Split `amount` items from the top of this stack (vanilla `ItemStack.split`).
    pub fn split(&mut self, amount: u32) -> Self {
        if amount == 0 || self.is_empty() {
            return Self::empty();
        }
        let taken = amount.min(self.count);
        let mut out = self.clone();
        out.count = taken;
        self.shrink(taken);
        out
    }

    pub const fn is_empty(&self) -> bool {
        self.count == 0 || matches!(self.item, ItemKind::Air)
    }

    pub const fn damage(&self) -> u32 {
        self.damage
    }

    pub const fn damage_value(&self) -> u32 {
        self.damage
    }

    pub fn set_damage(&mut self, damage: u32) {
        self.damage = damage.min(self.max_damage().unwrap_or(u32::MAX));
    }

    pub fn set_damage_value(&mut self, damage: u32) {
        self.set_damage(damage);
    }

    pub fn max_damage(&self) -> Option<u32> {
        self.components
            .max_damage()
            .or_else(|| self.meta().max_damage)
    }

    pub fn is_damageable(&self) -> bool {
        self.max_damage().is_some()
    }

    pub fn is_damaged(&self) -> bool {
        self.damage > 0
    }

    pub fn is_broken(&self) -> bool {
        self.max_damage().is_some_and(|max| self.damage >= max)
    }

    pub fn max_stack_size(&self) -> u32 {
        self.components
            .max_stack_size()
            .unwrap_or_else(|| u32::from(self.meta().stack_size))
    }

    pub fn meta(&self) -> ItemMeta {
        self.item.meta()
    }

    pub const fn components(&self) -> &ItemComponents {
        &self.components
    }

    pub fn components_mut(&mut self) -> &mut ItemComponents {
        &mut self.components
    }

    pub fn set_components(&mut self, components: ItemComponents) {
        self.components = components;
    }

    pub fn with_components(mut self, components: ItemComponents) -> Self {
        self.components = components;
        self
    }

    pub fn with_damage(mut self, damage: u32) -> Self {
        self.set_damage(damage);
        self
    }

    pub fn with_count(mut self, count: u32) -> Self {
        self.set_count(count);
        self
    }

    pub fn get<T: DataComponent>(&self) -> Option<&T::Value> {
        self.components.get_typed::<T>()
    }

    pub fn set<T: DataComponent>(&mut self, value: T::Value) {
        self.components.set::<T>(value);
    }

    /// Vanilla `ItemStack.isSameItemSameComponents`.
    pub fn is_same_item_same_components(&self, other: &Self) -> bool {
        self.item == other.item && self.damage == other.damage && self.components == other.components
    }
}

impl From<ItemKind> for ItemStack {
    fn from(item: ItemKind) -> Self {
        Self::new(item, 1)
    }
}
