//! Strongly typed item stack state (item id, count, damage, component patch).
//!
//! Presence/default semantics follow vanilla `ItemStack` + `PatchedDataComponentMap`
//! and MC Wiki "Data component format": `ItemStack` stores only a patch of
//! non-default components, while the item type supplies implicit defaults.
//! - [`Self::has_non_default`] / [`Self::get`] / [`Self::set`] / [`Self::remove`]
//!   operate on the explicit patch (`ItemStack#hasNonDefault`, `DataComponentPatch`).
//! - [`Self::has_component`] / [`Self::get_component`] / [`Self::get_or_default`]
//!   resolve through patch -> item defaults (`DataComponentGetter#get` /
//!   `getOrDefault`).

use crate::components::{
    BlocksAttacksComponent, ComponentValue, CustomData, CustomModelDataComponent,
    DamageResistantComponent, DataComponent, EnchantmentGlintOverrideComponent, ItemComponents,
    ItemEnchantments, ItemAttributeModifiers, RarityComponent, TextComponent,
    TooltipDisplayComponent, UseRemainderComponent,
};
use crate::generated::{DataComponentType, ItemKind, ItemMeta, Rarity};
use crate::item::{default_component, global_default_component};

/// One item stack. `damage` mirrors vanilla's `minecraft:damage` component and
/// is kept as an explicit field so durability hot paths avoid map lookups;
/// [`Self::set_damage`] and [`Self::set`] keep the two in sync.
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
        self.damage = 0;
        self.components.clear();
        if item == ItemKind::Air {
            self.count = 0;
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

    /// Vanilla `ItemStack#setDamageValue`: clamps to `[0, getMaxDamage()]` and
    /// writes the `minecraft:damage` component.
    pub fn set_damage(&mut self, damage: u32) {
        let max = self.max_damage().unwrap_or(0);
        let clamped = damage.min(max);
        self.damage = clamped;
        if max > 0 {
            self.components.set_damage(clamped);
        } else {
            self.components.remove(DataComponentType::Damage);
        }
    }

    pub fn set_damage_value(&mut self, damage: u32) {
        self.set_damage(damage);
    }

    /// Vanilla `ItemStack#getMaxDamage` (`getOrDefault(MAX_DAMAGE, 0)`), with
    /// `0` represented as `None`.
    pub fn max_damage(&self) -> Option<u32> {
        match self.components.max_damage().or_else(|| self.meta().max_damage) {
            Some(0) | None => None,
            Some(v) => Some(v),
        }
    }

    /// Vanilla `ItemStack#isDamageableItem`: `MAX_DAMAGE` present, no
    /// `UNBREAKABLE`, and `DAMAGE` present.
    pub fn is_damageable(&self) -> bool {
        self.max_damage().is_some() && !self.components.is_unbreakable()
    }

    /// Vanilla `ItemStack#isDamaged` (`isDamageableItem() && getDamageValue() > 0`).
    pub fn is_damaged(&self) -> bool {
        self.is_damageable() && self.damage > 0
    }

    /// Vanilla `ItemStack#isBroken` (`isDamageableItem() && damage >= max_damage`).
    pub fn is_broken(&self) -> bool {
        self.is_damageable() && self.max_damage().is_some_and(|max| self.damage >= max)
    }

    /// Vanilla `ItemStack#nextDamageWillBreak`.
    pub fn next_damage_will_break(&self) -> bool {
        self.is_damageable()
            && self.max_damage().is_some_and(|max| self.damage >= max.saturating_sub(1))
    }

    /// Remaining durability (`max_damage - damage`), or `None` if not damageable.
    pub fn remaining_durability(&self) -> Option<u32> {
        self.max_damage().map(|max| max.saturating_sub(self.damage))
    }

    /// Vanilla `Item#isBarVisible` -> `stack.isDamaged()`.
    pub fn durability_bar_visible(&self) -> bool {
        self.is_damaged()
    }

    /// Vanilla `Item#getBarWidth`: `clamp(round(13 - 13 * damage / max), 0, 13)`.
    pub fn durability_bar_width(&self) -> i32 {
        let Some(max) = self.max_damage() else {
            return 0;
        };
        let remaining = 13.0 - 13.0 * (self.damage as f32) / (max as f32);
        remaining.round() as i32
    }

    /// Vanilla `Item#getBarColor`: `Mth.hsvToRgb(max(0, (max - damage)/max) / 3, 1, 1)`.
    pub fn durability_bar_color(&self) -> u32 {
        let Some(max) = self.max_damage() else {
            return 0x00ff_ff00;
        };
        let ratio = ((max.saturating_sub(self.damage) as f32) / (max as f32)).max(0.0);
        hsv_to_rgb(ratio / 3.0, 1.0, 1.0)
    }

    pub fn max_stack_size(&self) -> u32 {
        self.components
            .max_stack_size()
            .unwrap_or_else(|| u32::from(self.meta().stack_size))
    }

    /// Vanilla `ItemStack#isStackable`: max stack size > 1 and not a damaged
    /// damageable item.
    pub fn is_stackable(&self) -> bool {
        self.max_stack_size() > 1 && !(self.is_damageable() && self.is_damaged())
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
        self.sync_cache();
    }

    pub fn with_components(mut self, components: ItemComponents) -> Self {
        self.set_components(components);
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

    // ---- Component presence / default semantics -------------------------

    /// Effective presence in `prototype + patch` (vanilla `ItemStack#has`,
    /// `DataComponentGetter#has`).
    pub fn has_component(&self, ty: DataComponentType) -> bool {
        self.components.contains(ty) || default_component(self.item, ty).is_some()
    }

    /// Presence of an explicit override (vanilla `ItemStack#hasNonDefault`).
    pub fn has_non_default(&self, ty: DataComponentType) -> bool {
        self.components.contains(ty)
    }

    /// Effective component value (patch wins over item prototype defaults).
    pub fn get_component(&self, ty: DataComponentType) -> Option<ComponentValue> {
        self.components
            .get(ty)
            .cloned()
            .or_else(|| default_component(self.item, ty))
    }

    /// Item-type default value for `ty` (ignoring the stack's patch).
    pub fn default_component(&self, ty: DataComponentType) -> Option<ComponentValue> {
        default_component(self.item, ty)
    }

    /// Global `DataComponents.COMMON_ITEM_COMPONENTS` value for `ty`.
    pub fn global_default_component(ty: DataComponentType) -> Option<ComponentValue> {
        global_default_component(ty)
    }

    /// Typed effective default value: patch first, then item defaults.
    pub fn get_or_default<T: DataComponent>(&self) -> Option<T::Value> {
        match self.components.get_typed::<T>() {
            Some(value) => Some(value.clone()),
            None => default_component(self.item, T::TYPE).and_then(|v| T::unwrap(&v).cloned()),
        }
    }

    /// Generic typed patch getter (vanilla `ItemStack#get`).
    pub fn get<T: DataComponent>(&self) -> Option<&T::Value> {
        self.components.get_typed::<T>()
    }

    /// Generic typed patch setter, keeping cached durability in sync.
    pub fn set<T: DataComponent>(&mut self, value: T::Value) {
        let wrapped = T::wrap(value);
        let ty = wrapped.component_type();
        self.components.insert(wrapped);
        if ty == DataComponentType::Damage || ty == DataComponentType::MaxDamage {
            self.sync_cache();
        }
    }

    /// Insert a [`ComponentValue`] into the patch, keeping cached durability in sync.
    pub fn set_component(&mut self, value: ComponentValue) -> Option<ComponentValue> {
        let ty = value.component_type();
        let old = self.components.insert(value);
        if ty == DataComponentType::Damage
            || ty == DataComponentType::MaxDamage
            || ty == DataComponentType::Unbreakable
        {
            self.sync_cache();
        }
        old
    }

    /// Remove a typed component from the patch (vanilla `ItemStack#remove`).
    pub fn remove<T: DataComponent>(&mut self) -> Option<ComponentValue> {
        self.remove_component(T::TYPE)
    }

    /// Remove a component from the patch by ID; returns the previous patch value.
    pub fn remove_component(&mut self, ty: DataComponentType) -> Option<ComponentValue> {
        let old = self.components.remove(ty);
        if matches!(
            ty,
            DataComponentType::Damage
                | DataComponentType::MaxDamage
                | DataComponentType::Unbreakable
        ) {
            self.sync_cache();
        }
        old
    }

    /// Apply a component patch over existing overrides (vanilla
    /// `ItemStack#applyComponents(DataComponentPatch)`).
    pub fn merge_components(&mut self, patch: &ItemComponents) {
        self.components.merge_from(patch);
        self.sync_cache();
    }

    /// Clear all overrides and cached damage, returning to the item's defaults.
    pub fn reset_components(&mut self) {
        self.components.clear();
        self.damage = 0;
    }

    fn sync_cache(&mut self) {
        let max = self.max_damage().unwrap_or(0);
        let raw = self.components.damage().unwrap_or(0);
        self.damage = raw.min(max);
    }

    // ---- Common typed component convenience accessors -------------------

    pub fn custom_name(&self) -> Option<&TextComponent> {
        self.components.custom_name()
    }

    pub fn set_custom_name(&mut self, name: TextComponent) {
        self.components.set_custom_name(name);
    }

    pub fn lore(&self) -> Option<&Vec<TextComponent>> {
        self.components.lore()
    }

    pub fn set_lore(&mut self, lore: Vec<TextComponent>) {
        self.components.set_lore(lore);
    }

    pub fn max_stack_size_component(&self) -> Option<u32> {
        self.components.max_stack_size()
    }

    pub fn max_damage_component(&self) -> Option<u32> {
        self.components.max_damage()
    }

    pub fn damage_component(&self) -> Option<u32> {
        self.components.damage()
    }

    pub fn is_unbreakable(&self) -> bool {
        self.components.is_unbreakable()
    }

    pub fn set_unbreakable(&mut self, value: bool) {
        self.components.set_unbreakable(value);
        self.sync_cache();
    }

    pub fn enchantments(&self) -> Option<&ItemEnchantments> {
        self.components.enchantments()
    }

    pub fn set_enchantments(&mut self, value: ItemEnchantments) {
        self.components.set_enchantments(value);
    }

    pub fn stored_enchantments(&self) -> Option<&ItemEnchantments> {
        self.components.stored_enchantments()
    }

    pub fn set_stored_enchantments(&mut self, value: ItemEnchantments) {
        self.components.set_stored_enchantments(value);
    }

    /// Vanilla `ItemStack#isEnchanted`: `ENCHANTMENTS` component non-empty.
    pub fn is_enchanted(&self) -> bool {
        self.enchantments().is_some_and(|e| !e.entries.is_empty())
    }

    /// Vanilla `ItemStack#hasFoil`: `ENCHANTMENT_GLINT_OVERRIDE` if present,
    /// else `isEnchanted()`.
    pub fn has_foil(&self) -> bool {
        self.get_or_default::<EnchantmentGlintOverrideComponent>()
            .unwrap_or_else(|| self.is_enchanted())
    }

    /// Vanilla `ItemStack#getRarity`: `RARITY` default, upgraded to `RARE`
    /// (from COMMON/UNCOMMON) or `EPIC` (from RARE) when enchanted.
    pub fn effective_rarity(&self) -> Rarity {
        let rarity = self.get_or_default::<RarityComponent>().unwrap_or(self.meta().rarity);
        if !self.is_enchanted() {
            return rarity;
        }
        match rarity {
            Rarity::Common | Rarity::Uncommon => Rarity::Rare,
            Rarity::Rare | Rarity::Epic => Rarity::Epic,
        }
    }

    pub fn custom_model_data(&self) -> Option<&CustomModelDataComponent> {
        self.components.custom_model_data()
    }

    pub fn set_custom_model_data(&mut self, value: CustomModelDataComponent) {
        self.components.set_custom_model_data(value);
    }

    pub fn tooltip_display(&self) -> Option<&TooltipDisplayComponent> {
        self.components.tooltip_display()
    }

    pub fn set_tooltip_display(&mut self, value: TooltipDisplayComponent) {
        self.components.set_tooltip_display(value);
    }

    pub fn food(&self) -> Option<&crate::components::FoodProperties> {
        self.components.food()
    }

    pub fn set_food(&mut self, value: crate::components::FoodProperties) {
        self.components.set_food(value);
    }

    pub fn attribute_modifiers(&self) -> Option<&ItemAttributeModifiers> {
        self.components.attribute_modifiers()
    }

    pub fn set_attribute_modifiers(&mut self, value: ItemAttributeModifiers) {
        self.components.set_attribute_modifiers(value);
    }

    pub fn blocks_attacks(&self) -> Option<&BlocksAttacksComponent> {
        self.components.blocks_attacks()
    }

    pub fn set_blocks_attacks(&mut self, value: BlocksAttacksComponent) {
        self.components.set_blocks_attacks(value);
    }

    pub fn damage_resistant(&self) -> Option<&DamageResistantComponent> {
        self.components.damage_resistant()
    }

    pub fn set_damage_resistant(&mut self, value: DamageResistantComponent) {
        self.components.set_damage_resistant(value);
    }

    pub fn rarity(&self) -> Option<Rarity> {
        self.components.rarity()
    }

    pub fn set_rarity(&mut self, value: Rarity) {
        self.components.set_rarity(value);
    }

    pub fn enchantment_glint_override(&self) -> Option<bool> {
        self.components.enchantment_glint_override()
    }

    pub fn set_enchantment_glint_override(&mut self, value: bool) {
        self.components.set_enchantment_glint_override(value);
    }

    pub fn custom_data(&self) -> Option<&CustomData> {
        self.components.custom_data()
    }

    pub fn set_custom_data(&mut self, value: CustomData) {
        self.components.set_custom_data(value);
    }

    pub fn use_remainder(&self) -> Option<&UseRemainderComponent> {
        self.components.use_remainder()
    }

    pub fn set_use_remainder(&mut self, value: UseRemainderComponent) {
        self.components.set_use_remainder(value);
    }

    /// Vanilla `ItemStack#isSameItem`.
    pub fn is_same_item(&self, other: &Self) -> bool {
        self.item == other.item
    }

    /// Vanilla `ItemStack#isSameItemSameComponents`.
    pub fn is_same_item_same_components(&self, other: &Self) -> bool {
        self.item == other.item && self.damage == other.damage && self.components == other.components
    }

    /// Vanilla `ItemStack#matches`: same item, components, and `self.count <= other.count`.
    pub fn matches(&self, other: &Self) -> bool {
        self.is_same_item_same_components(other) && self.count <= other.count
    }
}

/// Vanilla `Mth.hsvToRgb` (used by `Item#getBarColor`).
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> u32 {
    let sector = ((h * 6.0) as i32).rem_euclid(6);
    let f = h * 6.0 - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match sector {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let channel = |c: f32| (c.clamp(0.0, 1.0) * 255.0) as u32;
    (channel(r) << 16) | (channel(g) << 8) | channel(b)
}

impl From<ItemKind> for ItemStack {
    fn from(item: ItemKind) -> Self {
        Self::new(item, 1)
    }
}
