//! Static item facts queried by [`ItemKind`] / [`ItemMeta`].
//!
//! All values come from generated 779 facts (`src/generated/779/meta.rs`), which
//! were extracted from `joined-26.4.1.jar` via `tools/ItemDump.java`.  Vanilla
//! 26.4.1 moved armor/tool attributes into data components (`equippable`,
//! `tool`, `attribute_modifiers`); the legacy `ArmorItem` / `DiggerItem` classes
//! no longer exist in `joined-26.4.1.jar`, so these queries read the component
//! facts instead.
//!
//! Presence semantics follow MC Wiki "Data component format": an item type has
//! a set of *default* components (`DataComponents.COMMON_ITEM_COMPONENTS` plus
//! per-item prototype components); an [`ItemStack`](crate::ItemStack) stores only
//! a patch of non-default overrides.

use crate::behavior::armor::ArmorAttributes;
use crate::components::{
    AttributeDisplay, AttributeModifierEntry, BlocksAttacksComponent, ConsumableComponent,
    DamageResistantComponent, DamageTypeSet, DataComponent,
    EquippableComponent, FoodProperties, ItemAttributeModifiers, ItemComponents,
    ItemEnchantments, RepairItemSet, RepairableComponent, ResourceId, ToolComponent, ToolRule,
    UseCooldownComponent, UseRemainderComponent, WeaponComponent,
};
use crate::generated::{
    AttributeModifierMeta, BlockSetMeta, ConsumableMeta, DATA_COMPONENT_TYPE_COUNT,
    DamageTypeTag, DataComponentType, EntitySetMeta, EquippableMeta, FoodMeta, ITEM_META,
    ItemKind, ItemMeta, RepairableMeta, Rarity, ToolMeta, WeaponMeta, meta,
};

/// Global default component values from `DataComponents.COMMON_ITEM_COMPONENTS`
/// (`javap -c -p ... net.minecraft.core.component.DataComponents`).
///
/// Vanilla defines 11 common components; the two swing animations
/// (`attack_animation`, `interact_animation`) are not modelled in
/// [`crate::ComponentValue`], so 9 values are returned here.
pub fn global_default_component(ty: DataComponentType) -> Option<crate::ComponentValue> {
    use crate::ComponentValue as V;
    Some(match ty {
        DataComponentType::MaxStackSize => V::MaxStackSize(64),
        DataComponentType::Lore => V::Lore(Vec::new()),
        DataComponentType::Enchantments => V::Enchantments(ItemEnchantments::new()),
        DataComponentType::RepairCost => V::RepairCost(0),
        DataComponentType::UseEffects => V::UseEffects(crate::UseEffectsComponent::default()),
        DataComponentType::AttributeModifiers => {
            V::AttributeModifiers(ItemAttributeModifiers::new())
        }
        DataComponentType::Rarity => V::Rarity(Rarity::Common),
        DataComponentType::TooltipDisplay => {
            V::TooltipDisplay(crate::TooltipDisplayComponent::default())
        }
        _ => return None,
    })
}

fn resource_opt(raw: Option<&'static str>) -> Option<ResourceId> {
    raw.and_then(ResourceId::parse)
}

/// Convert generated static [`FoodMeta`] into the typed component value.
pub fn food_from_meta(food: FoodMeta) -> FoodProperties {
    FoodProperties::new(food.nutrition, food.saturation, food.can_always_eat)
}

/// Convert generated static [`ToolMeta`] into the typed component value.
pub fn tool_from_meta(tool: ToolMeta) -> ToolComponent {
    ToolComponent {
        rules: tool
            .rules
            .iter()
            .map(|r| ToolRule {
                blocks: match r.blocks {
                    BlockSetMeta::Tag(tag) => crate::BlockSet::Tag(tag),
                    BlockSetMeta::Blocks(blocks) => crate::BlockSet::Blocks(
                        blocks.iter().map(|p| ResourceId::minecraft(*p)).collect(),
                    ),
                },
                speed: r.speed,
                correct_for_drops: r.correct_for_drops,
            })
            .collect(),
        default_mining_speed: tool.default_mining_speed,
        damage_per_block: tool.damage_per_block,
        can_destroy_blocks_in_creative: tool.can_destroy_blocks_in_creative,
    }
}

/// Convert generated static [`WeaponMeta`] into the typed component value.
pub fn weapon_from_meta(weapon: WeaponMeta) -> WeaponComponent {
    WeaponComponent {
        item_damage_per_attack: weapon.item_damage_per_attack,
        disable_blocking_for_seconds: weapon.disable_blocking_for_seconds,
    }
}

/// Convert generated static [`ConsumableMeta`] into the typed component value.
pub fn consumable_from_meta(consumable: ConsumableMeta) -> ConsumableComponent {
    ConsumableComponent {
        consume_seconds: consumable.consume_seconds,
        animation: consumable.animation,
        sound: resource_opt(consumable.sound),
        has_consume_particles: consumable.has_consume_particles,
        effect_count: consumable.effect_count,
    }
}

/// Convert generated static [`EquippableMeta`] into the typed component value.
pub fn equippable_from_meta(equippable: EquippableMeta) -> EquippableComponent {
    EquippableComponent {
        slot: equippable.slot,
        equip_sound: resource_opt(equippable.equip_sound),
        asset_id: resource_opt(equippable.asset_id),
        camera_overlay: resource_opt(equippable.camera_overlay),
        allowed_entities: equippable.allowed_entities.map(|set| match set {
            EntitySetMeta::Tag(tag) => crate::EntitySet::Tag(tag),
            EntitySetMeta::Entities(entities) => crate::EntitySet::Entities(
                entities.iter().filter_map(|e| ResourceId::parse(e)).collect(),
            ),
        }),
        dispensable: equippable.dispensable,
        swappable: equippable.swappable,
        damage_on_hurt: equippable.damage_on_hurt,
        equip_on_interact: equippable.equip_on_interact,
        can_be_sheared: equippable.can_be_sheared,
        shearing_sound: resource_opt(equippable.shearing_sound),
    }
}

/// Convert generated static [`RepairableMeta`] into the typed component value.
pub fn repairable_from_meta(repairable: RepairableMeta) -> RepairableComponent {
    RepairableComponent {
        items: match repairable {
            RepairableMeta::Tag(tag) => RepairItemSet::Tag(tag),
            RepairableMeta::Items(items) => RepairItemSet::Items(items.to_vec()),
        },
    }
}

fn attribute_entries(m: &ItemMeta) -> Vec<AttributeModifierEntry> {
    m.attribute_modifiers
        .iter()
        .map(|a: &AttributeModifierMeta| AttributeModifierEntry {
            attribute: a.attribute,
            id: ResourceId::parse(a.id).unwrap_or_else(|| ResourceId::minecraft(a.id)),
            amount: a.amount,
            operation: a.operation,
            slot: a.slot,
            display: AttributeDisplay::Default,
        })
        .collect()
}

/// Item-type-specific default component value (excluding the global common
/// defaults in [`global_default_component`]).
pub fn item_default_component(item: ItemKind, ty: DataComponentType) -> Option<crate::ComponentValue> {
    use crate::ComponentValue as V;
    let m = meta(item);
    Some(match ty {
        DataComponentType::MaxStackSize => V::MaxStackSize(u32::from(m.stack_size)),
        DataComponentType::MaxDamage => V::MaxDamage(m.max_damage?),
        DataComponentType::Damage if m.max_damage.is_some() => V::Damage(0),
        DataComponentType::Rarity if m.rarity != Rarity::Common => V::Rarity(m.rarity),
        DataComponentType::RepairCost => V::RepairCost(m.repair_cost.unwrap_or(0)),
        DataComponentType::Food => V::Food(food_from_meta(m.food?)),
        DataComponentType::Consumable => V::Consumable(consumable_from_meta(m.consumable?)),
        DataComponentType::Tool => V::Tool(tool_from_meta(m.tool?)),
        DataComponentType::Weapon => V::Weapon(weapon_from_meta(m.weapon?)),
        DataComponentType::Equippable => V::Equippable(equippable_from_meta(m.equippable?)),
        DataComponentType::AttributeModifiers => {
            V::AttributeModifiers(ItemAttributeModifiers { entries: attribute_entries(&m) })
        }
        DataComponentType::Enchantable => V::Enchantable(u32::from(m.enchantability?)),
        DataComponentType::Repairable => V::Repairable(repairable_from_meta(m.repairable?)),
        DataComponentType::Glider if m.glider => V::Glider(true),
        DataComponentType::DeathProtection if m.death_protection => {
            V::DeathProtection(crate::DeathProtectionComponent::default())
        }
        DataComponentType::StoredEnchantments if m.stored_enchantments => {
            V::StoredEnchantments(ItemEnchantments::new())
        }
        DataComponentType::EnchantmentGlintOverride => {
            V::EnchantmentGlintOverride(m.enchantment_glint_override?)
        }
        DataComponentType::UseRemainder => {
            let r = m.use_remainder?;
            V::UseRemainder(UseRemainderComponent { item: r.item, count: r.count })
        }
        DataComponentType::UseCooldown => V::UseCooldown(UseCooldownComponent {
            seconds: m.use_cooldown_seconds?,
            group: resource_opt(m.use_cooldown_group),
        }),
        DataComponentType::BlocksAttacks => {
            let b = m.blocks_attacks?;
            V::BlocksAttacks(BlocksAttacksComponent {
                block_delay_seconds: b.block_delay_seconds,
                disable_cooldown_scale: b.disable_cooldown_scale,
                damage_reduction_count: b.damage_reduction_count,
            })
        }
        DataComponentType::DamageResistant if !m.damage_resistant_tags.is_empty() => {
            V::DamageResistant(DamageResistantComponent {
                types: DamageTypeSet::Tag(m.damage_resistant_tags[0]),
            })
        }
        DataComponentType::PotionContents if m.has_potion_contents => {
            V::PotionContents(crate::PotionContentsComponent::default())
        }
        DataComponentType::Instrument => {
            V::Instrument(crate::InstrumentComponent { instrument: ResourceId::minecraft(m.instrument?) })
        }
        DataComponentType::JukeboxPlayable => V::JukeboxPlayable(crate::JukeboxPlayableComponent {
            song: ResourceId::minecraft(m.jukebox_song?),
        }),
        DataComponentType::CookingFuel => {
            V::CookingFuel(crate::CookingFuelComponent::new(
                m.fuel_ticks?,
                m.fuel_speed_multiplier.unwrap_or(1.0),
            ))
        }
        _ => return None,
    })
}

/// Effective default component for an item type: per-item default first, then
/// `DataComponents.COMMON_ITEM_COMPONENTS`.
pub fn default_component(item: ItemKind, ty: DataComponentType) -> Option<crate::ComponentValue> {
    item_default_component(item, ty).or_else(|| global_default_component(ty))
}

/// Per-item default components as a typed patch (all fields present on the
/// item's prototype beyond the global common defaults).
///
/// This is derived from generated [`ItemMeta`]; no synthetic or unknown
/// components are invented.
pub fn default_components(item: ItemKind) -> ItemComponents {
    let mut out = ItemComponents::new();
    for ty in (0..DATA_COMPONENT_TYPE_COUNT as u16).filter_map(DataComponentType::from_id) {
        if let Some(value) = item_default_component(item, ty) {
            out.insert(value);
        }
    }
    out
}

/// Typed accessor for a default component of an item type.
pub fn default_value<T: DataComponent>(item: ItemKind) -> Option<T::Value> {
    default_component(item, T::TYPE).and_then(|v| T::unwrap(&v).cloned())
}

/// Static item facts facade.
#[derive(Clone, Copy, Debug, Default)]
pub struct ItemFacts;

impl ItemFacts {
    pub const fn meta(self, item: ItemKind) -> ItemMeta {
        ITEM_META[item as usize]
    }

    pub const fn class_of(self, item: ItemKind) -> crate::generated::ItemClass {
        ITEM_META[item as usize].class
    }

    pub const fn block_state_id(self, item: ItemKind) -> Option<u32> {
        ITEM_META[item as usize].block_state_id
    }

    /// `Item#getDefaultMaxStackSize` / `minecraft:max_stack_size` default.
    pub const fn max_stack_size(self, item: ItemKind) -> u32 {
        ITEM_META[item as usize].stack_size as u32
    }

    /// `minecraft:max_damage` default (`None` if not damageable).
    pub const fn max_damage(self, item: ItemKind) -> Option<u32> {
        ITEM_META[item as usize].max_damage
    }

    /// Default components of the item type.
    pub fn default_components(self, item: ItemKind) -> ItemComponents {
        default_components(item)
    }

    /// Effective default for one component type.
    pub fn default_component(self, item: ItemKind, ty: DataComponentType) -> Option<crate::ComponentValue> {
        default_component(item, ty)
    }

    pub fn food(self, item: ItemKind) -> Option<FoodProperties> {
        meta(item).food.map(food_from_meta)
    }

    pub fn consumable(self, item: ItemKind) -> Option<ConsumableComponent> {
        meta(item).consumable.map(consumable_from_meta)
    }

    /// Static `minecraft:tool` facts.
    pub fn tool(self, item: ItemKind) -> Option<ToolComponent> {
        meta(item).tool.map(tool_from_meta)
    }

    /// `minecraft:tool#default_mining_speed` (1.0 is the bare-hand speed).
    pub fn default_mining_speed(self, item: ItemKind) -> f32 {
        meta(item).tool.map_or(1.0, |t| t.default_mining_speed)
    }

    /// `minecraft:tool#damage_per_block` (0 when no tool component).
    pub fn damage_per_block(self, item: ItemKind) -> u32 {
        meta(item).tool.map_or(0, |t| t.damage_per_block)
    }

    pub fn weapon(self, item: ItemKind) -> Option<WeaponComponent> {
        meta(item).weapon.map(weapon_from_meta)
    }

    /// `ArmorAttributes` derived from `minecraft:attribute_modifiers`.
    pub fn armor_attributes(self, item: ItemKind) -> ArmorAttributes {
        let m = meta(item);
        if let Some(armor) = m.armor {
            return ArmorAttributes {
                defense: armor.defense,
                toughness: armor.toughness,
                knockback_resistance: armor.knockback_resistance,
            };
        }
        ArmorAttributes::default()
    }

    /// `minecraft:equippable#slot`, if equippable.
    pub fn equipment_slot(self, item: ItemKind) -> Option<crate::generated::EquipmentSlot> {
        meta(item).equippable.map(|e| e.slot).or(meta(item).equip_slot)
    }

    pub fn equippable(self, item: ItemKind) -> Option<EquippableComponent> {
        meta(item).equippable.map(equippable_from_meta)
    }

    pub fn attribute_modifiers(self, item: ItemKind) -> ItemAttributeModifiers {
        ItemAttributeModifiers { entries: attribute_entries(&meta(item)) }
    }

    /// Default rarity (`ItemStack#getRarity` may upgrade it when enchanted).
    pub fn rarity(self, item: ItemKind) -> Rarity {
        meta(item).rarity
    }

    /// `minecraft:enchantable` value, if present (`EnchantmentHelper` uses
    /// `STORED_ENCHANTMENTS` for enchanted books instead).
    pub fn enchantability(self, item: ItemKind) -> Option<u16> {
        meta(item).enchantability
    }

    /// Whether the item can store enchantments (`EnchantmentHelper.canStoreEnchantments`).
    pub fn is_enchantable(self, item: ItemKind) -> bool {
        let m = meta(item);
        m.enchantability.is_some() || m.stored_enchantments
    }

    /// Whether this item can stack in normal inventory handling
    /// (`ItemStack#isStackable` for an undamaged stack).
    pub fn is_stackable(self, item: ItemKind) -> bool {
        let m = meta(item);
        m.stack_size > 1 && m.max_damage.is_none()
    }

    /// Furnace burn time in ticks (`minecraft:cooking_fuel`), or `None`.
    pub fn burn_ticks(self, item: ItemKind) -> Option<u32> {
        meta(item).fuel_ticks
    }

    /// `minecraft:cooking_fuel#speed_multiplier`, or `1.0`.
    pub fn fuel_speed_multiplier(self, item: ItemKind) -> f32 {
        meta(item).fuel_speed_multiplier.unwrap_or(1.0)
    }

    pub fn is_fire_resistant(self, item: ItemKind) -> bool {
        meta(item).fire_resistant
    }

    pub fn damage_resistant(self, item: ItemKind) -> bool {
        !meta(item).damage_resistant_tags.is_empty()
    }

    pub fn damage_resistant_tags(self, item: ItemKind) -> &'static [DamageTypeTag] {
        meta(item).damage_resistant_tags
    }

    pub fn is_glider(self, item: ItemKind) -> bool {
        meta(item).glider
    }

    pub fn has_death_protection(self, item: ItemKind) -> bool {
        meta(item).death_protection
    }

    pub fn blocks_attacks(self, item: ItemKind) -> Option<BlocksAttacksComponent> {
        meta(item).blocks_attacks.map(|b| BlocksAttacksComponent {
            block_delay_seconds: b.block_delay_seconds,
            disable_cooldown_scale: b.disable_cooldown_scale,
            damage_reduction_count: b.damage_reduction_count,
        })
    }

    pub fn use_remainder(self, item: ItemKind) -> Option<UseRemainderComponent> {
        meta(item).use_remainder.map(|r| UseRemainderComponent { item: r.item, count: r.count })
    }

    pub fn use_cooldown(self, item: ItemKind) -> Option<UseCooldownComponent> {
        let m = meta(item);
        Some(UseCooldownComponent {
            seconds: m.use_cooldown_seconds?,
            group: resource_opt(m.use_cooldown_group),
        })
    }

    /// Number of default components recorded by `ItemDump.java` for this item.
    pub const fn component_count(self, item: ItemKind) -> u8 {
        ITEM_META[item as usize].component_count
    }
}

/// Convenience free-function form of [`ItemFacts`].
pub const fn facts() -> ItemFacts {
    ItemFacts
}
