//! Strongly typed 26.4.1 item data components.
//!
//! Every component is addressed by the generated [`DataComponentType`] enum and
//! stored as a typed [`ComponentValue`]. There is no string-keyed property bag
//! and no string concatenation anywhere in this layer.

use std::collections::BTreeMap;
use std::fmt;

use crate::generated::{
    AttributeDisplayKind as GenAttributeDisplayKind, AttributeKind, AttributeOperation, BlockTag,
    DamageTypeTag, DataComponentType, EnchantmentKind, EntityTypeTag, EquipmentSlot,
    EquipmentSlotGroup, ItemTag, ItemUseAnimation, PotionKind, Rarity,
};
use crate::stack::ItemStack;

/// Namespaced resource identifier (e.g. `minecraft:diamond_pickaxe`).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct ResourceId {
    pub namespace: String,
    pub path: String,
}

impl ResourceId {
    pub fn new(namespace: impl Into<String>, path: impl Into<String>) -> Self {
        Self { namespace: namespace.into(), path: path.into() }
    }

    pub fn minecraft(path: impl Into<String>) -> Self {
        Self::new("minecraft", path)
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.split_once(':') {
            Some((namespace, path)) if !namespace.is_empty() && !path.is_empty() => {
                Some(Self::new(namespace, path))
            }
            None if !raw.is_empty() => Some(Self::minecraft(raw)),
            _ => None,
        }
    }

    pub fn as_str(&self) -> String {
        format!("{}:{}", self.namespace, self.path)
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace, self.path)
    }
}

/// Named formatting colors used by text components.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TextColor {
    Black,
    DarkBlue,
    DarkGreen,
    DarkAqua,
    DarkRed,
    DarkPurple,
    Gold,
    Gray,
    DarkGray,
    Blue,
    Green,
    Aqua,
    Red,
    LightPurple,
    Yellow,
    White,
    Rgb(u32),
}

/// Typed text component used by custom names and lore.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TextComponent {
    pub text: String,
    pub color: Option<TextColor>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub strikethrough: Option<bool>,
    pub obfuscated: Option<bool>,
}

impl TextComponent {
    pub fn literal(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    pub fn plain(&self) -> &str {
        &self.text
    }

    pub fn with_color(mut self, color: TextColor) -> Self {
        self.color = Some(color);
        self
    }

    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = Some(bold);
        self
    }
}

/// Opaque NBT payload (`custom_data`, `block_entity_data`).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CustomData {
    pub bytes: Vec<u8>,
}

impl CustomData {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self { bytes: bytes.into() }
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

/// `minecraft:use_effects` component.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct UseEffectsComponent {
    pub can_sprint: bool,
    pub interact_vibrations: bool,
    pub speed_multiplier: f32,
}

impl Default for UseEffectsComponent {
    fn default() -> Self {
        Self { can_sprint: false, interact_vibrations: true, speed_multiplier: 0.2 }
    }
}

/// `minecraft:food` component.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FoodProperties {
    pub nutrition: u32,
    pub saturation: f32,
    pub can_always_eat: bool,
}

impl FoodProperties {
    pub const fn new(nutrition: u32, saturation: f32, can_always_eat: bool) -> Self {
        Self { nutrition, saturation, can_always_eat }
    }
}

/// `minecraft:consumable` component (effects are represented by count in the
/// static layer; runtime effect lists live in the fully typed `effect_count`).
#[derive(Clone, PartialEq, Debug)]
pub struct ConsumableComponent {
    pub consume_seconds: f32,
    pub animation: ItemUseAnimation,
    pub sound: Option<ResourceId>,
    pub has_consume_particles: bool,
    pub effect_count: u8,
}

/// Block predicate used by tool rules.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BlockSet {
    Tag(BlockTag),
    Blocks(Vec<ResourceId>),
}

impl BlockSet {
    pub fn contains_path(&self, block_path: &str) -> bool {
        match self {
            BlockSet::Tag(tag) => tag.as_str() == block_path,
            BlockSet::Blocks(list) => list.iter().any(|b| b.path == block_path),
        }
    }
}

/// One rule of the `minecraft:tool` component.
#[derive(Clone, PartialEq, Debug)]
pub struct ToolRule {
    pub blocks: BlockSet,
    pub speed: Option<f32>,
    pub correct_for_drops: Option<bool>,
}

/// `minecraft:tool` component.
#[derive(Clone, PartialEq, Debug)]
pub struct ToolComponent {
    pub rules: Vec<ToolRule>,
    pub default_mining_speed: f32,
    pub damage_per_block: u32,
    pub can_destroy_blocks_in_creative: bool,
}

/// `minecraft:weapon` component.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WeaponComponent {
    pub item_damage_per_attack: u32,
    pub disable_blocking_for_seconds: f32,
}

/// Attribute modifier display mode.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum AttributeDisplay {
    Default,
    Hidden,
    Override(TextComponent),
}

impl AttributeDisplay {
    pub fn kind(&self) -> GenAttributeDisplayKind {
        match self {
            AttributeDisplay::Default => GenAttributeDisplayKind::Default,
            AttributeDisplay::Hidden => GenAttributeDisplayKind::Hidden,
            AttributeDisplay::Override(_) => GenAttributeDisplayKind::Override,
        }
    }
}

/// One entry of the `minecraft:attribute_modifiers` component.
#[derive(Clone, PartialEq, Debug)]
pub struct AttributeModifierEntry {
    pub attribute: AttributeKind,
    pub id: ResourceId,
    pub amount: f64,
    pub operation: AttributeOperation,
    pub slot: EquipmentSlotGroup,
    pub display: AttributeDisplay,
}

/// `minecraft:attribute_modifiers` component.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ItemAttributeModifiers {
    pub entries: Vec<AttributeModifierEntry>,
}

impl ItemAttributeModifiers {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, entry: AttributeModifierEntry) -> Self {
        self.entries.push(entry);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Entity predicate of the `minecraft:equippable` component.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EntitySet {
    Tag(EntityTypeTag),
    Entities(Vec<ResourceId>),
}

/// `minecraft:equippable` component (covers armor, elytra, shield, saddles,
/// harnesses, wolf/nautilus armor, ...).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EquippableComponent {
    pub slot: EquipmentSlot,
    pub equip_sound: Option<ResourceId>,
    pub asset_id: Option<ResourceId>,
    pub camera_overlay: Option<ResourceId>,
    pub allowed_entities: Option<EntitySet>,
    pub dispensable: bool,
    pub swappable: bool,
    pub damage_on_hurt: bool,
    pub equip_on_interact: bool,
    pub can_be_sheared: bool,
    pub shearing_sound: Option<ResourceId>,
}

/// One enchantment -> level entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EnchantmentEntry {
    pub kind: EnchantmentKind,
    pub level: u32,
}

/// `minecraft:enchantments` / `minecraft:stored_enchantments` component.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ItemEnchantments {
    pub entries: Vec<EnchantmentEntry>,
    pub show_tooltip: bool,
}

impl ItemEnchantments {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, kind: EnchantmentKind, level: u32) -> Self {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.kind == kind) {
            entry.level = level;
        } else {
            self.entries.push(EnchantmentEntry { kind, level });
        }
        self
    }

    pub fn level(&self, kind: EnchantmentKind) -> u32 {
        self.entries
            .iter()
            .find(|e| e.kind == kind)
            .map_or(0, |e| e.level)
    }

    pub fn with_show_tooltip(mut self, show_tooltip: bool) -> Self {
        self.show_tooltip = show_tooltip;
        self
    }
}

/// Repair ingredient predicate.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RepairItemSet {
    Tag(ItemTag),
    Items(Vec<crate::generated::ItemKind>),
}

/// `minecraft:repairable` component.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RepairableComponent {
    pub items: RepairItemSet,
}

/// `minecraft:use_remainder` component.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UseRemainderComponent {
    pub item: crate::generated::ItemKind,
    pub count: u16,
}

/// `minecraft:use_cooldown` component.
#[derive(Clone, PartialEq, Debug)]
pub struct UseCooldownComponent {
    pub seconds: f32,
    pub group: Option<ResourceId>,
}

/// Damage type predicate.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DamageTypeSet {
    Tag(DamageTypeTag),
    Types(Vec<ResourceId>),
}

/// `minecraft:damage_resistant` component.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DamageResistantComponent {
    pub types: DamageTypeSet,
}

/// `minecraft:blocks_attacks` component (shield-style blocking).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BlocksAttacksComponent {
    pub block_delay_seconds: f32,
    pub disable_cooldown_scale: f32,
    pub damage_reduction_count: u8,
}

/// One status effect instance (potion / consume effect payload).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MobEffectInstance {
    pub effect: ResourceId,
    pub duration: i32,
    pub amplifier: u8,
    pub ambient: bool,
    pub visible: bool,
    pub show_icon: bool,
}

impl MobEffectInstance {
    pub fn new(effect: ResourceId, duration: i32, amplifier: u8) -> Self {
        Self { effect, duration, amplifier, ambient: false, visible: true, show_icon: true }
    }
}

/// Strongly typed consume / death-protection effect.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConsumeEffect {
    ClearAllStatusEffects,
    RemoveStatusEffects { effects: Vec<ResourceId> },
    ApplyStatusEffects { effects: Vec<MobEffectInstance>, probability: u32 },
    TeleportRandomly { diameter: u32 },
    PlaySound { sound: ResourceId },
    Other { kind: u16 },
}

/// `minecraft:potion_contents` component.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PotionContentsComponent {
    pub potion: Option<PotionKind>,
    pub custom_color: Option<i32>,
    pub custom_effects: Vec<MobEffectInstance>,
    pub custom_name: Option<String>,
}

/// `minecraft:instrument` component.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InstrumentComponent {
    pub instrument: ResourceId,
}

/// `minecraft:jukebox_playable` component.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct JukeboxPlayableComponent {
    pub song: ResourceId,
}

/// `minecraft:block_entity_data` component.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BlockEntityDataComponent {
    pub entity_type: ResourceId,
    pub data: CustomData,
}

/// One explicit `block_state` property entry.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BlockStateProperty {
    pub name: String,
    pub value: String,
}

/// `minecraft:block_state` component.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct BlockStateComponent {
    pub properties: Vec<BlockStateProperty>,
}

/// `minecraft:container` component (shulker boxes, bundles, custom containers).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ContainerComponent {
    pub slots: Vec<Option<ItemStack>>,
    pub lock: Option<String>,
    pub loot_table: Option<ResourceId>,
}

impl ContainerComponent {
    pub fn new(slots: Vec<Option<ItemStack>>) -> Self {
        Self { slots, lock: None, loot_table: None }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }
}

/// `minecraft:tooltip_display` component.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TooltipDisplayComponent {
    pub split_lines: bool,
    pub hide_tooltip: bool,
    pub hidden_components: Vec<DataComponentType>,
}

impl Default for TooltipDisplayComponent {
    fn default() -> Self {
        Self { split_lines: true, hide_tooltip: false, hidden_components: Vec::new() }
    }
}

/// `minecraft:custom_model_data` component.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CustomModelDataComponent {
    pub floats: Vec<f32>,
    pub flags: Vec<bool>,
    pub strings: Vec<String>,
    pub colors: Vec<i32>,
}

/// `minecraft:cooking_fuel` component with both the resolved vanilla values and
/// the original context provider keys.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CookingFuelComponent {
    pub burn_ticks: u32,
    pub speed_multiplier_bits: u32,
    pub burn_time_key: Option<ResourceId>,
    pub speed_key: Option<ResourceId>,
}

impl CookingFuelComponent {
    pub fn new(burn_ticks: u32, speed_multiplier: f32) -> Self {
        Self {
            burn_ticks,
            speed_multiplier_bits: speed_multiplier.to_bits(),
            burn_time_key: None,
            speed_key: None,
        }
    }

    pub fn speed_multiplier(&self) -> f32 {
        f32::from_bits(self.speed_multiplier_bits)
    }
}

/// `minecraft:death_protection` component (totem of undying).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DeathProtectionComponent {
    pub death_effects: Vec<ConsumeEffect>,
}

/// Strongly typed data component value.
#[derive(Clone, PartialEq, Debug)]
pub enum ComponentValue {
    CustomData(CustomData),
    MaxStackSize(u32),
    MaxDamage(u32),
    Damage(u32),
    Unbreakable(bool),
    UseEffects(UseEffectsComponent),
    CustomName(TextComponent),
    ItemName(TextComponent),
    ItemModel(ResourceId),
    Lore(Vec<TextComponent>),
    Rarity(Rarity),
    Enchantments(ItemEnchantments),
    AttributeModifiers(ItemAttributeModifiers),
    CustomModelData(CustomModelDataComponent),
    TooltipDisplay(TooltipDisplayComponent),
    RepairCost(i32),
    EnchantmentGlintOverride(bool),
    Food(FoodProperties),
    Consumable(ConsumableComponent),
    UseRemainder(UseRemainderComponent),
    UseCooldown(UseCooldownComponent),
    DamageResistant(DamageResistantComponent),
    Tool(ToolComponent),
    Weapon(WeaponComponent),
    Enchantable(u32),
    Equippable(EquippableComponent),
    Repairable(RepairableComponent),
    Glider(bool),
    DeathProtection(DeathProtectionComponent),
    BlocksAttacks(BlocksAttacksComponent),
    StoredEnchantments(ItemEnchantments),
    PotionContents(PotionContentsComponent),
    BlockEntityData(BlockEntityDataComponent),
    Container(ContainerComponent),
    BlockState(BlockStateComponent),
    Instrument(InstrumentComponent),
    JukeboxPlayable(JukeboxPlayableComponent),
    CookingFuel(CookingFuelComponent),
    PotionDurationScale(f32),
    MapId(i32),
    DyedColor(i32),
    Lock(String),
    AdditionalTradeCost(u32),
    /// Escape hatch for uncommon components; still keyed by typed enum.
    Other { kind: DataComponentType, payload: Vec<u8> },
}

impl ComponentValue {
    pub fn component_type(&self) -> DataComponentType {
        match self {
            ComponentValue::CustomData(_) => DataComponentType::CustomData,
            ComponentValue::MaxStackSize(_) => DataComponentType::MaxStackSize,
            ComponentValue::MaxDamage(_) => DataComponentType::MaxDamage,
            ComponentValue::Damage(_) => DataComponentType::Damage,
            ComponentValue::Unbreakable(_) => DataComponentType::Unbreakable,
            ComponentValue::UseEffects(_) => DataComponentType::UseEffects,
            ComponentValue::CustomName(_) => DataComponentType::CustomName,
            ComponentValue::ItemName(_) => DataComponentType::ItemName,
            ComponentValue::ItemModel(_) => DataComponentType::ItemModel,
            ComponentValue::Lore(_) => DataComponentType::Lore,
            ComponentValue::Rarity(_) => DataComponentType::Rarity,
            ComponentValue::Enchantments(_) => DataComponentType::Enchantments,
            ComponentValue::AttributeModifiers(_) => DataComponentType::AttributeModifiers,
            ComponentValue::CustomModelData(_) => DataComponentType::CustomModelData,
            ComponentValue::TooltipDisplay(_) => DataComponentType::TooltipDisplay,
            ComponentValue::RepairCost(_) => DataComponentType::RepairCost,
            ComponentValue::EnchantmentGlintOverride(_) => DataComponentType::EnchantmentGlintOverride,
            ComponentValue::Food(_) => DataComponentType::Food,
            ComponentValue::Consumable(_) => DataComponentType::Consumable,
            ComponentValue::UseRemainder(_) => DataComponentType::UseRemainder,
            ComponentValue::UseCooldown(_) => DataComponentType::UseCooldown,
            ComponentValue::DamageResistant(_) => DataComponentType::DamageResistant,
            ComponentValue::Tool(_) => DataComponentType::Tool,
            ComponentValue::Weapon(_) => DataComponentType::Weapon,
            ComponentValue::Enchantable(_) => DataComponentType::Enchantable,
            ComponentValue::Equippable(_) => DataComponentType::Equippable,
            ComponentValue::Repairable(_) => DataComponentType::Repairable,
            ComponentValue::Glider(_) => DataComponentType::Glider,
            ComponentValue::DeathProtection(_) => DataComponentType::DeathProtection,
            ComponentValue::BlocksAttacks(_) => DataComponentType::BlocksAttacks,
            ComponentValue::StoredEnchantments(_) => DataComponentType::StoredEnchantments,
            ComponentValue::PotionContents(_) => DataComponentType::PotionContents,
            ComponentValue::BlockEntityData(_) => DataComponentType::BlockEntityData,
            ComponentValue::Container(_) => DataComponentType::Container,
            ComponentValue::BlockState(_) => DataComponentType::BlockState,
            ComponentValue::Instrument(_) => DataComponentType::Instrument,
            ComponentValue::JukeboxPlayable(_) => DataComponentType::JukeboxPlayable,
            ComponentValue::CookingFuel(_) => DataComponentType::CookingFuel,
            ComponentValue::PotionDurationScale(_) => DataComponentType::PotionDurationScale,
            ComponentValue::MapId(_) => DataComponentType::MapId,
            ComponentValue::DyedColor(_) => DataComponentType::DyedColor,
            ComponentValue::Lock(_) => DataComponentType::Lock,
            ComponentValue::AdditionalTradeCost(_) => DataComponentType::AdditionalTradeCost,
            ComponentValue::Other { kind, .. } => *kind,
        }
    }
}

/// Marker trait for strongly typed component get/set operations.
pub trait DataComponent {
    const TYPE: DataComponentType;
    type Value: Clone + PartialEq + fmt::Debug;

    fn wrap(value: Self::Value) -> ComponentValue;
    fn unwrap(value: &ComponentValue) -> Option<&Self::Value>;
}

macro_rules! data_component {
    ($marker:ident, $ty:ty, $type:ident, $variant:ident) => {
        pub struct $marker;

        impl DataComponent for $marker {
            const TYPE: DataComponentType = DataComponentType::$type;
            type Value = $ty;

            fn wrap(value: Self::Value) -> ComponentValue {
                ComponentValue::$variant(value)
            }

            fn unwrap(value: &ComponentValue) -> Option<&Self::Value> {
                match value {
                    ComponentValue::$variant(inner) => Some(inner),
                    _ => None,
                }
            }
        }
    };
}

data_component!(CustomDataComponent, CustomData, CustomData, CustomData);
data_component!(MaxStackSizeComponent, u32, MaxStackSize, MaxStackSize);
data_component!(MaxDamageComponent, u32, MaxDamage, MaxDamage);
data_component!(DamageComponent, u32, Damage, Damage);
data_component!(UnbreakableComponent, bool, Unbreakable, Unbreakable);
data_component!(UseEffectsComponentMarker, UseEffectsComponent, UseEffects, UseEffects);
data_component!(CustomNameComponent, TextComponent, CustomName, CustomName);
data_component!(ItemNameComponent, TextComponent, ItemName, ItemName);
data_component!(ItemModelComponent, ResourceId, ItemModel, ItemModel);
data_component!(LoreComponent, Vec<TextComponent>, Lore, Lore);
data_component!(RarityComponent, Rarity, Rarity, Rarity);
data_component!(EnchantmentsComponent, ItemEnchantments, Enchantments, Enchantments);
data_component!(AttributeModifiersComponent, ItemAttributeModifiers, AttributeModifiers, AttributeModifiers);
data_component!(CustomModelDataComponentMarker, CustomModelDataComponent, CustomModelData, CustomModelData);
data_component!(TooltipDisplayComponentMarker, TooltipDisplayComponent, TooltipDisplay, TooltipDisplay);
data_component!(RepairCostComponent, i32, RepairCost, RepairCost);
data_component!(EnchantmentGlintOverrideComponent, bool, EnchantmentGlintOverride, EnchantmentGlintOverride);
data_component!(FoodComponent, FoodProperties, Food, Food);
data_component!(ConsumableComponentMarker, ConsumableComponent, Consumable, Consumable);
data_component!(UseRemainderComponentMarker, UseRemainderComponent, UseRemainder, UseRemainder);
data_component!(UseCooldownComponentMarker, UseCooldownComponent, UseCooldown, UseCooldown);
data_component!(DamageResistantComponentMarker, DamageResistantComponent, DamageResistant, DamageResistant);
data_component!(ToolComponentMarker, ToolComponent, Tool, Tool);
data_component!(WeaponComponentMarker, WeaponComponent, Weapon, Weapon);
data_component!(EnchantableComponent, u32, Enchantable, Enchantable);
data_component!(EquippableComponentMarker, EquippableComponent, Equippable, Equippable);
data_component!(RepairableComponentMarker, RepairableComponent, Repairable, Repairable);
data_component!(GliderComponent, bool, Glider, Glider);
data_component!(DeathProtectionComponentMarker, DeathProtectionComponent, DeathProtection, DeathProtection);
data_component!(BlocksAttacksComponentMarker, BlocksAttacksComponent, BlocksAttacks, BlocksAttacks);
data_component!(StoredEnchantmentsComponent, ItemEnchantments, StoredEnchantments, StoredEnchantments);
data_component!(PotionContentsComponentMarker, PotionContentsComponent, PotionContents, PotionContents);
data_component!(BlockEntityDataComponentMarker, BlockEntityDataComponent, BlockEntityData, BlockEntityData);
data_component!(ContainerComponentMarker, ContainerComponent, Container, Container);
data_component!(BlockStateComponentMarker, BlockStateComponent, BlockState, BlockState);
data_component!(InstrumentComponentMarker, InstrumentComponent, Instrument, Instrument);
data_component!(JukeboxPlayableComponentMarker, JukeboxPlayableComponent, JukeboxPlayable, JukeboxPlayable);
data_component!(CookingFuelComponentMarker, CookingFuelComponent, CookingFuel, CookingFuel);
data_component!(PotionDurationScaleComponent, f32, PotionDurationScale, PotionDurationScale);
data_component!(MapIdComponent, i32, MapId, MapId);
data_component!(DyedColorComponent, i32, DyedColor, DyedColor);
data_component!(LockComponent, String, Lock, Lock);
data_component!(AdditionalTradeCostComponent, u32, AdditionalTradeCost, AdditionalTradeCost);

/// Strongly typed component patch map for an [`ItemStack`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemComponents {
    entries: BTreeMap<DataComponentType, ComponentValue>,
}

impl ItemComponents {
    pub const fn new() -> Self {
        Self { entries: BTreeMap::new() }
    }

    pub fn from_values<I: IntoIterator<Item = ComponentValue>>(iter: I) -> Self {
        let mut out = Self::new();
        for value in iter {
            out.insert(value);
        }
        out
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains(&self, ty: DataComponentType) -> bool {
        self.entries.contains_key(&ty)
    }

    pub fn get(&self, ty: DataComponentType) -> Option<&ComponentValue> {
        self.entries.get(&ty)
    }

    pub fn get_mut(&mut self, ty: DataComponentType) -> Option<&mut ComponentValue> {
        self.entries.get_mut(&ty)
    }

    /// Insert a strongly typed component value, replacing any previous value
    /// of the same component type.
    pub fn insert(&mut self, value: ComponentValue) -> Option<ComponentValue> {
        self.entries.insert(value.component_type(), value)
    }

    pub fn set<T: DataComponent>(&mut self, value: T::Value) -> Option<ComponentValue> {
        self.entries.insert(T::TYPE, T::wrap(value))
    }

    pub fn get_typed<T: DataComponent>(&self) -> Option<&T::Value> {
        self.entries.get(&T::TYPE).and_then(T::unwrap)
    }

    pub fn remove(&mut self, ty: DataComponentType) -> Option<ComponentValue> {
        self.entries.remove(&ty)
    }

    pub fn remove_typed<T: DataComponent>(&mut self) -> Option<ComponentValue> {
        self.remove(T::TYPE)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn iter(&self) -> impl Iterator<Item = (DataComponentType, &ComponentValue)> {
        self.entries.iter().map(|(k, v)| (*k, v))
    }

    pub fn keys(&self) -> impl Iterator<Item = DataComponentType> + '_ {
        self.entries.keys().copied()
    }

    /// Merge another component patch over this one.
    pub fn merge_from(&mut self, other: &ItemComponents) {
        for (ty, value) in other.entries.iter() {
            self.entries.insert(*ty, value.clone());
        }
    }

    pub fn max_stack_size(&self) -> Option<u32> {
        self.get_typed::<MaxStackSizeComponent>().copied()
    }

    pub fn set_max_stack_size(&mut self, value: u32) -> Option<ComponentValue> {
        self.set::<MaxStackSizeComponent>(value)
    }

    pub fn max_damage(&self) -> Option<u32> {
        self.get_typed::<MaxDamageComponent>().copied()
    }

    pub fn set_max_damage(&mut self, value: u32) -> Option<ComponentValue> {
        self.set::<MaxDamageComponent>(value)
    }

    pub fn damage(&self) -> Option<u32> {
        self.get_typed::<DamageComponent>().copied()
    }

    pub fn set_damage(&mut self, value: u32) -> Option<ComponentValue> {
        self.set::<DamageComponent>(value)
    }

    pub fn is_unbreakable(&self) -> bool {
        self.get_typed::<UnbreakableComponent>().copied().unwrap_or(false)
    }

    pub fn set_unbreakable(&mut self, value: bool) -> Option<ComponentValue> {
        self.set::<UnbreakableComponent>(value)
    }

    pub fn custom_name(&self) -> Option<&TextComponent> {
        self.get_typed::<CustomNameComponent>()
    }

    pub fn set_custom_name(&mut self, name: TextComponent) -> Option<ComponentValue> {
        self.set::<CustomNameComponent>(name)
    }

    pub fn lore(&self) -> Option<&Vec<TextComponent>> {
        self.get_typed::<LoreComponent>()
    }

    pub fn set_lore(&mut self, lore: Vec<TextComponent>) -> Option<ComponentValue> {
        self.set::<LoreComponent>(lore)
    }

    pub fn enchantments(&self) -> Option<&ItemEnchantments> {
        self.get_typed::<EnchantmentsComponent>()
    }

    pub fn set_enchantments(&mut self, value: ItemEnchantments) -> Option<ComponentValue> {
        self.set::<EnchantmentsComponent>(value)
    }

    pub fn stored_enchantments(&self) -> Option<&ItemEnchantments> {
        self.get_typed::<StoredEnchantmentsComponent>()
    }

    pub fn set_stored_enchantments(&mut self, value: ItemEnchantments) -> Option<ComponentValue> {
        self.set::<StoredEnchantmentsComponent>(value)
    }

    pub fn food(&self) -> Option<&FoodProperties> {
        self.get_typed::<FoodComponent>()
    }

    pub fn set_food(&mut self, value: FoodProperties) -> Option<ComponentValue> {
        self.set::<FoodComponent>(value)
    }

    pub fn tool(&self) -> Option<&ToolComponent> {
        self.get_typed::<ToolComponentMarker>()
    }

    pub fn set_tool(&mut self, value: ToolComponent) -> Option<ComponentValue> {
        self.set::<ToolComponentMarker>(value)
    }

    pub fn weapon(&self) -> Option<&WeaponComponent> {
        self.get_typed::<WeaponComponentMarker>()
    }

    pub fn set_weapon(&mut self, value: WeaponComponent) -> Option<ComponentValue> {
        self.set::<WeaponComponentMarker>(value)
    }

    pub fn equippable(&self) -> Option<&EquippableComponent> {
        self.get_typed::<EquippableComponentMarker>()
    }

    pub fn set_equippable(&mut self, value: EquippableComponent) -> Option<ComponentValue> {
        self.set::<EquippableComponentMarker>(value)
    }

    pub fn attribute_modifiers(&self) -> Option<&ItemAttributeModifiers> {
        self.get_typed::<AttributeModifiersComponent>()
    }

    pub fn set_attribute_modifiers(&mut self, value: ItemAttributeModifiers) -> Option<ComponentValue> {
        self.set::<AttributeModifiersComponent>(value)
    }

    pub fn block_entity_data(&self) -> Option<&BlockEntityDataComponent> {
        self.get_typed::<BlockEntityDataComponentMarker>()
    }

    pub fn set_block_entity_data(&mut self, value: BlockEntityDataComponent) -> Option<ComponentValue> {
        self.set::<BlockEntityDataComponentMarker>(value)
    }

    pub fn container(&self) -> Option<&ContainerComponent> {
        self.get_typed::<ContainerComponentMarker>()
    }

    pub fn set_container(&mut self, value: ContainerComponent) -> Option<ComponentValue> {
        self.set::<ContainerComponentMarker>(value)
    }

    pub fn rarity(&self) -> Option<Rarity> {
        self.get_typed::<RarityComponent>().copied()
    }

    pub fn set_rarity(&mut self, value: Rarity) -> Option<ComponentValue> {
        self.set::<RarityComponent>(value)
    }

    pub fn repair_cost(&self) -> Option<i32> {
        self.get_typed::<RepairCostComponent>().copied()
    }

    pub fn set_repair_cost(&mut self, value: i32) -> Option<ComponentValue> {
        self.set::<RepairCostComponent>(value)
    }

    pub fn is_glider(&self) -> bool {
        self.get_typed::<GliderComponent>().copied().unwrap_or(false)
    }

    pub fn set_glider(&mut self, value: bool) -> Option<ComponentValue> {
        self.set::<GliderComponent>(value)
    }

    pub fn potion_contents(&self) -> Option<&PotionContentsComponent> {
        self.get_typed::<PotionContentsComponentMarker>()
    }

    pub fn set_potion_contents(&mut self, value: PotionContentsComponent) -> Option<ComponentValue> {
        self.set::<PotionContentsComponentMarker>(value)
    }

    pub fn death_protection(&self) -> Option<&DeathProtectionComponent> {
        self.get_typed::<DeathProtectionComponentMarker>()
    }

    pub fn set_death_protection(&mut self, value: DeathProtectionComponent) -> Option<ComponentValue> {
        self.set::<DeathProtectionComponentMarker>(value)
    }

    pub fn custom_data(&self) -> Option<&CustomData> {
        self.get_typed::<CustomDataComponent>()
    }

    pub fn set_custom_data(&mut self, value: CustomData) -> Option<ComponentValue> {
        self.set::<CustomDataComponent>(value)
    }

    pub fn item_name(&self) -> Option<&TextComponent> {
        self.get_typed::<ItemNameComponent>()
    }

    pub fn set_item_name(&mut self, value: TextComponent) -> Option<ComponentValue> {
        self.set::<ItemNameComponent>(value)
    }

    pub fn item_model(&self) -> Option<&ResourceId> {
        self.get_typed::<ItemModelComponent>()
    }

    pub fn set_item_model(&mut self, value: ResourceId) -> Option<ComponentValue> {
        self.set::<ItemModelComponent>(value)
    }

    pub fn custom_model_data(&self) -> Option<&CustomModelDataComponent> {
        self.get_typed::<CustomModelDataComponentMarker>()
    }

    pub fn set_custom_model_data(&mut self, value: CustomModelDataComponent) -> Option<ComponentValue> {
        self.set::<CustomModelDataComponentMarker>(value)
    }

    pub fn tooltip_display(&self) -> Option<&TooltipDisplayComponent> {
        self.get_typed::<TooltipDisplayComponentMarker>()
    }

    pub fn set_tooltip_display(&mut self, value: TooltipDisplayComponent) -> Option<ComponentValue> {
        self.set::<TooltipDisplayComponentMarker>(value)
    }

    pub fn enchantment_glint_override(&self) -> Option<bool> {
        self.get_typed::<EnchantmentGlintOverrideComponent>().copied()
    }

    pub fn set_enchantment_glint_override(&mut self, value: bool) -> Option<ComponentValue> {
        self.set::<EnchantmentGlintOverrideComponent>(value)
    }

    pub fn enchantable(&self) -> Option<u32> {
        self.get_typed::<EnchantableComponent>().copied()
    }

    pub fn set_enchantable(&mut self, value: u32) -> Option<ComponentValue> {
        self.set::<EnchantableComponent>(value)
    }

    pub fn consumable(&self) -> Option<&ConsumableComponent> {
        self.get_typed::<ConsumableComponentMarker>()
    }

    pub fn set_consumable(&mut self, value: ConsumableComponent) -> Option<ComponentValue> {
        self.set::<ConsumableComponentMarker>(value)
    }

    pub fn use_remainder(&self) -> Option<&UseRemainderComponent> {
        self.get_typed::<UseRemainderComponentMarker>()
    }

    pub fn set_use_remainder(&mut self, value: UseRemainderComponent) -> Option<ComponentValue> {
        self.set::<UseRemainderComponentMarker>(value)
    }

    pub fn use_cooldown(&self) -> Option<&UseCooldownComponent> {
        self.get_typed::<UseCooldownComponentMarker>()
    }

    pub fn set_use_cooldown(&mut self, value: UseCooldownComponent) -> Option<ComponentValue> {
        self.set::<UseCooldownComponentMarker>(value)
    }

    pub fn damage_resistant(&self) -> Option<&DamageResistantComponent> {
        self.get_typed::<DamageResistantComponentMarker>()
    }

    pub fn set_damage_resistant(&mut self, value: DamageResistantComponent) -> Option<ComponentValue> {
        self.set::<DamageResistantComponentMarker>(value)
    }

    pub fn blocks_attacks(&self) -> Option<&BlocksAttacksComponent> {
        self.get_typed::<BlocksAttacksComponentMarker>()
    }

    pub fn set_blocks_attacks(&mut self, value: BlocksAttacksComponent) -> Option<ComponentValue> {
        self.set::<BlocksAttacksComponentMarker>(value)
    }

    pub fn repairable(&self) -> Option<&RepairableComponent> {
        self.get_typed::<RepairableComponentMarker>()
    }

    pub fn set_repairable(&mut self, value: RepairableComponent) -> Option<ComponentValue> {
        self.set::<RepairableComponentMarker>(value)
    }

    pub fn cooking_fuel(&self) -> Option<&CookingFuelComponent> {
        self.get_typed::<CookingFuelComponentMarker>()
    }

    pub fn set_cooking_fuel(&mut self, value: CookingFuelComponent) -> Option<ComponentValue> {
        self.set::<CookingFuelComponentMarker>(value)
    }

    pub fn potion_duration_scale(&self) -> Option<f32> {
        self.get_typed::<PotionDurationScaleComponent>().copied()
    }

    pub fn set_potion_duration_scale(&mut self, value: f32) -> Option<ComponentValue> {
        self.set::<PotionDurationScaleComponent>(value)
    }

    pub fn map_id(&self) -> Option<i32> {
        self.get_typed::<MapIdComponent>().copied()
    }

    pub fn set_map_id(&mut self, value: i32) -> Option<ComponentValue> {
        self.set::<MapIdComponent>(value)
    }

    pub fn dyed_color(&self) -> Option<i32> {
        self.get_typed::<DyedColorComponent>().copied()
    }

    pub fn set_dyed_color(&mut self, value: i32) -> Option<ComponentValue> {
        self.set::<DyedColorComponent>(value)
    }

    pub fn lock(&self) -> Option<&str> {
        self.get_typed::<LockComponent>().map(String::as_str)
    }

    pub fn set_lock(&mut self, value: impl Into<String>) -> Option<ComponentValue> {
        self.set::<LockComponent>(value.into())
    }

    pub fn additional_trade_cost(&self) -> Option<u32> {
        self.get_typed::<AdditionalTradeCostComponent>().copied()
    }

    pub fn set_additional_trade_cost(&mut self, value: u32) -> Option<ComponentValue> {
        self.set::<AdditionalTradeCostComponent>(value)
    }
}
