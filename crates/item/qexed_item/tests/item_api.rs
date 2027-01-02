//! API coverage and bytecode-derived golden vectors for 26.4.1 (protocol 779).
//!
//! Sources: `joined-26.4.1.jar` (`javap -c -p`), `data/minecraft/enchantment/*.json`,
//! `generated/779/*` and MC Wiki (Data component format / Durability / Food).

use qexed_item::behavior::armor::{
    compute_attribute_modifiers, modifiers_for_slot, slot_group, slot_matches_group,
};
use qexed_item::behavior::durability::{
    damage_item, damage_item_with_unbreaking, damage_item_with_unbreaking_rolls,
};
use qexed_item::behavior::enchantment::{
    ComponentEnchantments, EnchantmentModifier, ProtectionContext, armor_damage_multiplier, can_store_enchantments,
    damage_protection, efficiency_bonus, enchantment_component, equipment_damage_protection,
    is_enchantable, is_enchanted, magic_damage_multiplier, power_bonus, protection_bonus,
    sharpness_bonus, unbreaking_remove_chance, undead_bonus,
};
use qexed_item::behavior::food::{can_eat, eat, food_properties, nutrition, saturation};
use qexed_item::behavior::tool::{mining_speed, weapon_durability_damage};
use qexed_item::behavior::usage::{
    InteractionKind, ItemUseHandler, StaticItemUse, UseAction, UseOnAction, finish_using,
    static_use_item, static_use_on_block, use_action, use_animation, use_duration_ticks,
};
use qexed_item::components::{
    AttributeDisplay, AttributeModifierEntry, BlocksAttacksComponent, ComponentValue,
    ContainerComponent, CustomData, CustomModelDataComponent, CustomModelDataComponentMarker,
    DamageComponent,
    EnchantmentGlintOverrideComponent, FoodComponent, ItemAttributeModifiers, ItemComponents,
    ItemEnchantments, MaxDamageComponent, MaxStackSizeComponent, RarityComponent, TextComponent,
    TooltipDisplayComponent,
};
use qexed_item::generated::{
    AttributeKind, AttributeOperation, BlockTag, DATA_COMPONENT_TYPE_COUNT, DamageTypeTag,
    DataComponentType, EnchantmentKind, EquipmentSlot, EquipmentSlotGroup, ItemClass, ItemKind,
    ItemUseAnimation, Rarity, PROTOCOL_VERSION,
};
use qexed_item::net::{
    MAX_COMPONENT_ID, PatchValidationError, apply_patch_entries, component_by_id, component_id,
    component_ids, is_known_component_id, patch_entries, validate_entry, validate_patch_entries,
    validate_stack,
};
use qexed_item::{ItemStack, facts};

struct StoneTarget;

impl qexed_item::BlockTarget for StoneTarget {
    fn has_tag(&self, tag: BlockTag) -> bool {
        matches!(tag, BlockTag::MineablePickaxe)
    }

    fn block_path(&self) -> &str {
        "stone"
    }
}

const REPRESENTATIVE: &[ItemKind] = &[
    ItemKind::DiamondSword,
    ItemKind::DiamondPickaxe,
    ItemKind::DiamondChestplate,
    ItemKind::Apple,
    ItemKind::CookedBeef,
    ItemKind::Bow,
    ItemKind::Shield,
    ItemKind::Bucket,
    ItemKind::WaterBucket,
    ItemKind::EnchantingTable,
    ItemKind::TotemOfUndying,
    ItemKind::Elytra,
    ItemKind::EnchantedBook,
    ItemKind::HoneyBottle,
    ItemKind::NetheriteIngot,
    ItemKind::NetherStar,
];

#[test]
fn representative_item_facts_match_vanilla_26_4_1() {
    assert_eq!(PROTOCOL_VERSION, 779);
    let f = facts();
    assert_eq!(f.max_stack_size(ItemKind::DiamondSword), 1);
    assert_eq!(f.max_damage(ItemKind::DiamondSword), Some(1561));
    assert_eq!(f.enchantability(ItemKind::DiamondSword), Some(10));
    assert!(f.is_enchantable(ItemKind::DiamondSword));
    assert_eq!(f.tool(ItemKind::DiamondSword).unwrap().damage_per_block, 2);
    assert_eq!(f.weapon(ItemKind::DiamondSword).unwrap().item_damage_per_attack, 1);
    assert_eq!(f.attribute_modifiers(ItemKind::DiamondSword).entries[0].amount, 6.0);
    assert!((f.attribute_modifiers(ItemKind::DiamondSword).entries[1].amount + 2.4).abs() < 1e-5);
    assert!(!f.is_stackable(ItemKind::DiamondSword));

    assert_eq!(f.max_damage(ItemKind::DiamondPickaxe), Some(1561));
    assert_eq!(f.default_mining_speed(ItemKind::DiamondPickaxe), 1.0);
    assert_eq!(f.damage_per_block(ItemKind::DiamondPickaxe), 1);
    assert_eq!(f.weapon(ItemKind::DiamondPickaxe).unwrap().item_damage_per_attack, 2);
    assert_eq!(mining_speed(&ItemStack::from(ItemKind::DiamondPickaxe), &StoneTarget), 8.0);

    assert_eq!(f.max_damage(ItemKind::DiamondChestplate), Some(528));
    assert_eq!(f.equipment_slot(ItemKind::DiamondChestplate), Some(EquipmentSlot::Chest));
    assert_eq!(f.armor_attributes(ItemKind::DiamondChestplate).defense, 8.0);
    assert_eq!(f.armor_attributes(ItemKind::DiamondChestplate).toughness, 2.0);
    assert_eq!(f.equippable(ItemKind::DiamondChestplate).unwrap().slot, EquipmentSlot::Chest);
    assert!(f.equippable(ItemKind::DiamondChestplate).unwrap().swappable);
    assert_eq!(f.enchantability(ItemKind::DiamondChestplate), Some(10));

    assert_eq!(f.max_stack_size(ItemKind::Apple), 64);
    assert_eq!(f.max_damage(ItemKind::Apple), None);
    assert!(f.is_stackable(ItemKind::Apple));
    assert_eq!(f.food(ItemKind::Apple).unwrap().nutrition, 4);
    assert_eq!(f.food(ItemKind::Apple).unwrap().saturation, 2.4);
    assert_eq!(f.consumable(ItemKind::Apple).unwrap().consume_seconds, 1.6);
    assert_eq!(f.consumable(ItemKind::Apple).unwrap().animation, ItemUseAnimation::Eat);
    assert!(!f.is_enchantable(ItemKind::Apple));

    assert_eq!(f.food(ItemKind::CookedBeef).unwrap().nutrition, 8);
    assert_eq!(f.food(ItemKind::CookedBeef).unwrap().saturation, 12.8);

    assert_eq!(f.max_damage(ItemKind::Bow), Some(384));
    assert_eq!(f.enchantability(ItemKind::Bow), Some(1));
    assert_eq!(f.burn_ticks(ItemKind::Bow), Some(300));
    assert_eq!(f.class_of(ItemKind::Bow), ItemClass::BowItem);

    assert_eq!(f.max_damage(ItemKind::Shield), Some(336));
    assert_eq!(f.equipment_slot(ItemKind::Shield), Some(EquipmentSlot::Offhand));
    assert_eq!(
        f.blocks_attacks(ItemKind::Shield).unwrap(),
        BlocksAttacksComponent { block_delay_seconds: 0.25, disable_cooldown_scale: 1.0, damage_reduction_count: 1 }
    );
    assert!(!f.equippable(ItemKind::Shield).unwrap().swappable);
    assert!(f.equippable(ItemKind::Shield).unwrap().damage_on_hurt);

    assert_eq!(f.max_stack_size(ItemKind::Bucket), 16);
    assert_eq!(f.max_stack_size(ItemKind::WaterBucket), 1);
    assert_eq!(f.class_of(ItemKind::WaterBucket), ItemClass::BucketItem);
    assert_eq!(f.burn_ticks(ItemKind::WaterBucket), None);

    assert_eq!(f.block_state_id(ItemKind::EnchantingTable), Some(11598));
    assert_eq!(f.class_of(ItemKind::EnchantingTable), ItemClass::BlockItem);

    assert_eq!(f.rarity(ItemKind::TotemOfUndying), Rarity::Uncommon);
    assert!(f.has_death_protection(ItemKind::TotemOfUndying));
    assert_eq!(f.max_stack_size(ItemKind::TotemOfUndying), 1);

    assert_eq!(f.max_damage(ItemKind::Elytra), Some(432));
    assert_eq!(f.rarity(ItemKind::Elytra), Rarity::Epic);
    assert!(f.is_glider(ItemKind::Elytra));
    assert_eq!(f.equipment_slot(ItemKind::Elytra), Some(EquipmentSlot::Chest));
    assert!(f.equippable(ItemKind::Elytra).unwrap().swappable);
    assert!(!f.equippable(ItemKind::Elytra).unwrap().damage_on_hurt);
    assert!(f.is_fire_resistant(ItemKind::NetheriteIngot));
    assert_eq!(f.damage_resistant_tags(ItemKind::NetherStar), &[DamageTypeTag::IsExplosion]);
    assert_eq!(f.use_remainder(ItemKind::HoneyBottle).unwrap().item, ItemKind::GlassBottle);
    assert!(f.default_component(ItemKind::EnchantedBook, DataComponentType::StoredEnchantments).is_some());

    // All representative items support every static query without panicking.
    for &item in REPRESENTATIVE {
        let stack = ItemStack::new(item, 1);
        let _ = (
            f.max_stack_size(item),
            f.max_damage(item),
            f.default_components(item),
            f.food(item),
            f.consumable(item),
            f.tool(item),
            f.weapon(item),
            f.armor_attributes(item),
            f.equipment_slot(item),
            f.rarity(item),
            f.is_enchantable(item),
            f.is_stackable(item),
            f.burn_ticks(item),
            f.component_count(item),
            stack.max_stack_size(),
            stack.max_damage(),
            stack.durability_bar_width(),
            stack.durability_bar_color(),
            stack.effective_rarity(),
            stack.has_foil(),
            use_action(&stack),
            use_animation(&stack),
            use_duration_ticks(&stack),
            static_use_on_block(&stack, &StoneTarget),
        );
    }
}

#[test]
fn component_presence_vs_default_semantics() {
    let mut apple = ItemStack::new(ItemKind::Apple, 1);
    assert!(apple.has_component(DataComponentType::MaxStackSize));
    assert!(!apple.has_non_default(DataComponentType::MaxStackSize));
    assert_eq!(apple.get::<MaxStackSizeComponent>(), None);
    assert_eq!(apple.get_or_default::<MaxStackSizeComponent>(), Some(64));
    assert_eq!(apple.max_stack_size_component(), None);
    assert_eq!(apple.max_stack_size(), 64);
    assert_eq!(
        apple.default_component(DataComponentType::MaxStackSize),
        Some(ComponentValue::MaxStackSize(64))
    );
    assert_eq!(
        ItemStack::global_default_component(DataComponentType::MaxStackSize),
        Some(ComponentValue::MaxStackSize(64))
    );
    assert!(apple.has_component(DataComponentType::Rarity));
    assert_eq!(apple.get_or_default::<RarityComponent>(), Some(Rarity::Common));
    assert_eq!(apple.effective_rarity(), Rarity::Common);

    apple.set::<MaxStackSizeComponent>(16);
    assert!(apple.has_non_default(DataComponentType::MaxStackSize));
    assert_eq!(apple.get::<MaxStackSizeComponent>(), Some(&16));
    assert_eq!(apple.get_or_default::<MaxStackSizeComponent>(), Some(16));
    assert_eq!(apple.max_stack_size(), 16);
    assert!(apple.remove::<MaxStackSizeComponent>().is_some());
    assert!(!apple.has_non_default(DataComponentType::MaxStackSize));
    assert_eq!(apple.get_or_default::<MaxStackSizeComponent>(), Some(64));

    let mut patch = ItemComponents::new();
    patch.set_custom_name(TextComponent::literal("Golden Apple"));
    patch.set_lore(vec![TextComponent::literal("Line 1")]);
    patch.set::<CustomModelDataComponentMarker>(CustomModelDataComponent {
        strings: vec!["custom".into()],
        ..CustomModelDataComponent::default()
    });
    patch.set_tooltip_display(TooltipDisplayComponent { hide_tooltip: false, ..Default::default() });
    apple.merge_components(&patch);
    assert_eq!(apple.custom_name().unwrap().plain(), "Golden Apple");
    assert_eq!(apple.lore().unwrap().len(), 1);
    assert_eq!(apple.custom_model_data().unwrap().strings, vec!["custom".to_string()]);
    assert!(apple.tooltip_display().is_some());
    assert_eq!(apple.components().len(), 4);
    apple.reset_components();
    assert_eq!(apple.components().len(), 0);
    assert_eq!(apple.custom_name(), None);

    // Damage component and cached damage stay in sync in either direction.
    let mut pick = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    assert_eq!(pick.damage_component(), None);
    assert_eq!(pick.get_or_default::<DamageComponent>(), Some(0));
    assert_eq!(pick.get_or_default::<MaxDamageComponent>(), Some(1561));
    pick.set_damage(1560);
    assert_eq!(pick.damage_component(), Some(1560));
    assert_eq!(pick.get::<DamageComponent>(), Some(&1560));
    assert_eq!(pick.remaining_durability(), Some(1));
    assert!(pick.next_damage_will_break());
    assert!(pick.durability_bar_visible());
    assert_eq!(pick.durability_bar_width(), 0);
    assert!((pick.durability_bar_color() >> 16) & 0xff > 200); // red-ish
    pick.set::<DamageComponent>(10);
    assert_eq!(pick.damage(), 10);
    assert_eq!(pick.durability_bar_width(), 13);
    assert_eq!(
        pick.default_component(DataComponentType::Food),
        None,
        "diamond pickaxe has no default food component"
    );
}

#[test]
fn durability_and_unbreaking_golden_vectors() {
    assert_eq!(unbreaking_remove_chance(0, false), 0.0);
    assert!((unbreaking_remove_chance(3, false) - 0.75).abs() < 1e-6);
    assert!((unbreaking_remove_chance(3, true) - 0.3).abs() < 1e-6);

    let mut pick = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    pick.set_enchantments(ItemEnchantments::new().with(EnchantmentKind::Unbreaking, 3));
    let ench = ComponentEnchantments;
    // 26.4.1: 75% of damage points negated for non-armor tools.
    assert_eq!(damage_item_with_unbreaking(&mut pick, 1, 0.70, &ench),
        qexed_item::DamageResult::Unchanged);
    assert_eq!(damage_item_with_unbreaking(&mut pick, 1, 0.80, &ench),
        qexed_item::DamageResult::Damaged { damage: 1, remaining: 1560 });
    assert_eq!(damage_item_with_unbreaking_rolls(&mut pick, 2, [0.70, 0.80], &ench),
        qexed_item::DamageResult::Damaged { damage: 2, remaining: 1559 });
    pick.set_damage(1560);
    assert_eq!(damage_item(&mut pick, 1),
        qexed_item::DamageResult::Broken { item: ItemKind::DiamondPickaxe });
    assert!(pick.is_empty());

    // Armor uses the `unbreaking.json` `#minecraft:enchantable/armor` branch.
    let mut chest = ItemStack::new(ItemKind::DiamondChestplate, 1);
    chest.set_enchantments(ItemEnchantments::new().with(EnchantmentKind::Unbreaking, 3));
    assert_eq!(damage_item_with_unbreaking(&mut chest, 1, 0.50, &ench),
        qexed_item::DamageResult::Damaged { damage: 1, remaining: 527 });
}

#[test]
fn enchantment_protection_and_attribute_vectors() {
    assert_eq!(enchantment_component(ItemKind::EnchantedBook), DataComponentType::StoredEnchantments);
    assert_eq!(enchantment_component(ItemKind::DiamondSword), DataComponentType::Enchantments);
    let mut book = ItemStack::new(ItemKind::EnchantedBook, 1);
    assert!(can_store_enchantments(&book));
    assert!(!is_enchanted(&book));
    book.set_stored_enchantments(ItemEnchantments::new().with(EnchantmentKind::Mending, 1));
    assert!(is_enchanted(&book));
    assert_eq!(ComponentEnchantments.level(&book, EnchantmentKind::Mending), 1);
    // `COMMON_ITEM_COMPONENTS` supplies `enchantments` to every item, so
    // `EnchantmentHelper#canStoreEnchantments` (component presence) is true;
    // actual enchantability is gated by `ItemFacts::is_enchantable` and
    // `Enchantment#canEnchant` (enchantment definitions, not in this crate).
    assert!(can_store_enchantments(&ItemStack::new(ItemKind::Apple, 1)));

    let mut pick = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    assert!(is_enchantable(&pick));
    pick.set_enchantments(ItemEnchantments::new().with(EnchantmentKind::Efficiency, 3));
    assert!(!is_enchantable(&pick));
    assert_eq!(efficiency_bonus(3), 10.0);
    assert_eq!(sharpness_bonus(5), 3.0);
    assert_eq!(undead_bonus(5), 12.5);
    assert_eq!(power_bonus(3), 2.0);
    assert!(pick.has_foil());
    assert_eq!(pick.effective_rarity(), Rarity::Rare); // Common + enchantment -> Rare
    pick.set_enchantments(ItemEnchantments::new());
    pick.set_enchantment_glint_override(true);
    assert!(pick.get_or_default::<EnchantmentGlintOverrideComponent>() == Some(true));
    assert!(pick.has_foil());

    let generic = ProtectionContext::new(&[], false);
    let fire = ProtectionContext::new(&[DamageTypeTag::IsFire], false);
    assert_eq!(protection_bonus(EnchantmentKind::Protection, 4, &generic), 4.0);
    assert_eq!(protection_bonus(EnchantmentKind::FireProtection, 4, &fire), 8.0);
    assert_eq!(protection_bonus(EnchantmentKind::FireProtection, 4, &generic), 0.0);
    assert_eq!(protection_bonus(EnchantmentKind::Protection, 4, &ProtectionContext::new(&[], true)), 0.0);
    assert!((magic_damage_multiplier(20.0) - 0.2).abs() < 1e-6);
    assert!((armor_damage_multiplier(10.0, 20.0, 0.0) - 0.4).abs() < 1e-6);

    let mut chest = ItemStack::new(ItemKind::DiamondChestplate, 1);
    chest.set_enchantments(ItemEnchantments::new().with(EnchantmentKind::FireProtection, 2));
    assert_eq!(damage_protection(&chest, &fire), 4.0);
    assert_eq!(equipment_damage_protection([&chest], &fire), 4.0);

    // `ItemAttributeModifiers#compute`: sequential, AddMultipliedBase uses base.
    assert_eq!(
        compute_attribute_modifiers(&ItemStack::from(ItemKind::DiamondChestplate),
            AttributeKind::Armor, 0.0, EquipmentSlot::Chest),
        8.0
    );
    assert!(slot_matches_group(EquipmentSlot::Chest, EquipmentSlotGroup::Armor));
    assert!(slot_matches_group(EquipmentSlot::Body, EquipmentSlotGroup::Armor));
    assert!(!slot_matches_group(EquipmentSlot::Saddle, EquipmentSlotGroup::Armor));
    assert!(slot_matches_group(EquipmentSlot::Offhand, EquipmentSlotGroup::Hand));
    assert_eq!(slot_group(EquipmentSlot::Saddle), EquipmentSlotGroup::Saddle);

    let mut custom = ItemStack::new(ItemKind::DiamondSword, 1);
    custom.set_attribute_modifiers(ItemAttributeModifiers::new()
        .with(AttributeModifierEntry {
            attribute: AttributeKind::AttackDamage,
            id: qexed_item::ResourceId::minecraft("multiply_first"),
            amount: 0.5,
            operation: AttributeOperation::AddMultipliedTotal,
            slot: EquipmentSlotGroup::Mainhand,
            display: AttributeDisplay::Default,
        })
        .with(AttributeModifierEntry {
            attribute: AttributeKind::AttackDamage,
            id: qexed_item::ResourceId::minecraft("add_after"),
            amount: 4.0,
            operation: AttributeOperation::AddValue,
            slot: EquipmentSlotGroup::Mainhand,
            display: AttributeDisplay::Default,
        }));
    assert_eq!(compute_attribute_modifiers(&custom, AttributeKind::AttackDamage, 0.0, EquipmentSlot::Mainhand), 4.0);
    assert_eq!(modifiers_for_slot(custom.attribute_modifiers().unwrap(), EquipmentSlot::Mainhand).count(), 2);
    assert_eq!(weapon_durability_damage(&ItemStack::from(ItemKind::DiamondSword)), 1);
}

#[test]
fn food_and_item_usage_vectors() {
    let mut apple = ItemStack::new(ItemKind::Apple, 2);
    assert_eq!(nutrition(&apple), 4);
    assert_eq!(saturation(&apple), 2.4);
    assert!(can_eat(&apple, 10, 20));
    let food = food_properties(&apple).unwrap();
    assert_eq!((food.nutrition, food.saturation), (4, 2.4));

    assert_eq!(use_action(&apple),
        UseAction::Consume { consume_ticks: 32, animation: ItemUseAnimation::Eat, remainder: None });
    assert_eq!(use_duration_ticks(&apple), 32);
    assert_eq!(use_animation(&apple), ItemUseAnimation::Eat);
    assert_eq!(static_use_item(&apple).kind, InteractionKind::Consume);
    let completion = finish_using(&mut apple, 32, 10, 20).expect("apple consumed");
    assert_eq!((completion.nutrition, completion.saturation), (4, 2.4));
    assert_eq!(apple.count(), 1);

    // `FoodData#add`: saturation clamped to the new food level (14), not 20.
    let mut full_sat_apple = ItemStack::new(ItemKind::Apple, 1);
    let settlement = eat(&mut full_sat_apple, 10, 19.0, 20).expect("eaten");
    assert_eq!(settlement.new_hunger, 14);
    assert_eq!(settlement.new_saturation, 14.0);

    let mut steak = ItemStack::new(ItemKind::CookedBeef, 1);
    let steak_done = finish_using(&mut steak, 32, 10, 20).expect("steak consumed");
    assert_eq!((steak_done.nutrition, steak_done.saturation), (8, 12.8));
    assert!(steak.is_empty());

    let mut honey = ItemStack::new(ItemKind::HoneyBottle, 1);
    let honey_ticks = use_duration_ticks(&honey);
    assert!(honey_ticks > 0);
    let honey_done = finish_using(&mut honey, honey_ticks, 10, 20).expect("honey consumed");
    assert_eq!(honey_done.remainder, Some(ItemKind::GlassBottle));
    assert_eq!(honey.item(), ItemKind::GlassBottle);

    let shield = ItemStack::from(ItemKind::Shield);
    assert_eq!(use_action(&shield), UseAction::Block);
    assert_eq!(use_animation(&shield), ItemUseAnimation::Block);
    assert_eq!(use_duration_ticks(&shield), 72000);

    let chest = ItemStack::from(ItemKind::DiamondChestplate);
    assert_eq!(use_action(&chest), UseAction::SwapEquipment { slot: EquipmentSlot::Chest });
    assert_eq!(static_use_item(&chest).kind, InteractionKind::Success);

    assert!(matches!(
        static_use_on_block(&ItemStack::from(ItemKind::EnchantingTable), &StoneTarget),
        UseOnAction::PlaceBlock { block_state_id: 11598 }
    ));
    assert_eq!(static_use_on_block(&ItemStack::from(ItemKind::DiamondSword), &StoneTarget),
        UseOnAction::Pass);

    assert_eq!(use_action(&ItemStack::from(ItemKind::Elytra)),
        UseAction::SwapEquipment { slot: EquipmentSlot::Chest });
    for &item in &[ItemKind::Bucket, ItemKind::WaterBucket, ItemKind::TotemOfUndying] {
        let stack = ItemStack::from(item);
        assert_eq!(use_action(&stack), UseAction::None);
        assert_eq!(use_duration_ticks(&stack), 0);
        assert_eq!(use_animation(&stack), ItemUseAnimation::None);
    }

    let handler = StaticItemUse;
    let mut sword = ItemStack::from(ItemKind::DiamondSword);
    assert_eq!(handler.use_item(&mut sword).kind, InteractionKind::Pass);
    assert_eq!(handler.use_on_block(&mut sword, &StoneTarget), UseOnAction::Pass);
    assert_eq!(handler.on_hurt(&mut sword, 1, 0.5, &ComponentEnchantments),
        qexed_item::DamageResult::Damaged { damage: 1, remaining: 1560 });
    assert_eq!(sword.damage(), 1);
    apple.set::<FoodComponent>(qexed_item::FoodProperties::new(6, 1.0, false));
    assert_eq!(nutrition(&apple), 6);
}

#[test]
fn network_component_ids_and_patch_validation() {
    assert_eq!(DATA_COMPONENT_TYPE_COUNT, 123);
    assert_eq!(MAX_COMPONENT_ID, 122);
    assert_eq!(component_id(DataComponentType::CustomData), 0);
    assert_eq!(component_id(DataComponentType::MaxStackSize), 1);
    assert_eq!(component_id(DataComponentType::CushionColor), 122);
    assert_eq!(component_by_id(122), Some(DataComponentType::CushionColor));
    assert_eq!(component_by_id(123), None);
    assert!(!is_known_component_id(123));
    assert_eq!(component_ids().count(), 123);
    assert_eq!(component_ids().last(), Some((122, "cushion/color")));

    let mut stack = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    let mut patch = ItemComponents::new();
    patch.set_custom_data(CustomData::new(vec![1, 2, 3]));
    patch.set_custom_name(TextComponent::literal("Named Pick"));
    patch.set_damage(5);
    let entries = patch_entries(&patch);
    assert!(entries.windows(2).all(|w| w[0].id < w[1].id));
    assert_eq!(validate_patch_entries(&entries), Ok(()));
    assert_eq!(apply_patch_entries(&mut stack, &entries), Ok(()));
    assert_eq!(stack.custom_data().unwrap().bytes, vec![1, 2, 3]);
    assert_eq!(stack.custom_name().unwrap().plain(), "Named Pick");
    assert_eq!(stack.damage(), 5);
    assert_eq!(validate_stack(&stack), Ok(()));

    let bad_id = qexed_item::ComponentPatchEntry::with_id(999, ComponentValue::Damage(1));
    assert_eq!(validate_entry(&bad_id), Err(PatchValidationError::UnknownComponentId(999)));
    let mismatch = qexed_item::ComponentPatchEntry::with_id(1, ComponentValue::Damage(1));
    assert_eq!(
        validate_entry(&mismatch),
        Err(PatchValidationError::TypeMismatch { id: 1, expected: DataComponentType::MaxStackSize })
    );
    assert_eq!(
        apply_patch_entries(&mut stack, &[mismatch]),
        Err(PatchValidationError::TypeMismatch { id: 1, expected: DataComponentType::MaxStackSize })
    );

    let mut bad_stack = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    bad_stack.set::<MaxStackSizeComponent>(2);
    assert_eq!(
        validate_stack(&bad_stack),
        Err(PatchValidationError::DamageableWithStackSize { max_damage: 1561, max_stack_size: 2 })
    );
    let too_many = ItemStack::new(ItemKind::Apple, 100);
    assert_eq!(
        validate_stack(&too_many),
        Err(PatchValidationError::CountExceedsMaxStackSize { count: 100, max_stack_size: 64 })
    );
    let mut broken = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    broken.set::<DamageComponent>(1561);
    assert!(broken.is_broken());
    assert_eq!(validate_stack(&broken), Err(PatchValidationError::BrokenStack));

    let mut container = ItemComponents::new();
    container.set_container(ContainerComponent::new(vec![Some(ItemStack::new(ItemKind::Apple, 64)), None]));
    let shulker = ItemStack::new(ItemKind::ShulkerBox, 1).with_components(container);
    assert_eq!(validate_stack(&shulker), Ok(()));
    let mut nested = ItemStack::new(ItemKind::ShulkerBox, 1);
    for _ in 0..10 {
        let mut c = ItemComponents::new();
        c.set_container(ContainerComponent::new(vec![Some(nested)]));
        nested = ItemStack::new(ItemKind::ShulkerBox, 1).with_components(c);
    }
    assert_eq!(validate_stack(&nested), Err(PatchValidationError::ContainerTooDeep));
}
