use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use flate2::read::GzDecoder;
use qexed_item::behavior::armor::{
    ArmorAttributes, armor_attributes, attribute_modifier_total, equipment_slot, is_armor,
};
use qexed_item::behavior::durability::{DamageResult, damage_item, damage_item_with_unbreaking};
use qexed_item::behavior::enchantment::ComponentEnchantments;
use qexed_item::behavior::food::{can_eat, eat, nutrition, saturation};
use qexed_item::behavior::stacking::{can_merge, max_stack_size, merge_stacks};
use qexed_item::behavior::tool::{
    BlockTarget, attack_damage, correct_for_drops, mining_speed, mining_speed_with_enchantments,
};
use qexed_item::components::{
    AttributeDisplay, AttributeModifierEntry, BlockEntityDataComponent, ContainerComponent,
    CustomData, CustomNameComponent, DamageComponent, ItemAttributeModifiers, ItemEnchantments,
    LoreComponent, MaxDamageComponent, RepairItemSet, ResourceId, TextColor, TextComponent,
    UseRemainderComponent,
};
use qexed_item::generated::{
    AttributeKind, AttributeOperation, BlockTag, BlockSetMeta, DATA_COMPONENT_TYPE_COUNT,
    DATA_COMPONENT_TYPES, DamageTypeTag, DataComponentType, EnchantmentKind, EntityTypeTag,
    EquipmentSlot, EquipmentSlotGroup, ITEM_COUNT, ITEM_NAMES, ItemClass, ItemKind, ItemTag,
    ItemUseAnimation, PROTOCOL_VERSION, PotionKind, Rarity, fuel_ticks, meta,
};
use qexed_item::{
    ComponentValue, EquippableComponent, FoodProperties, ItemStack, ToolComponent, ToolRule,
    ToolRuleMeta, WeaponComponent as WeaponComp,
};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn registry_items() -> Vec<(u32, String, i32)> {
    let path = workspace_root().join("crates/status/qexed_play_world/data/779/registry_779.gz");
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).expect("registry_779.gz"))
        .read_to_string(&mut text)
        .expect("read registry_779.gz");
    let mut section = "";
    let mut items = Vec::new();
    for line in text.lines() {
        if let Some(s) = line.strip_prefix('#') {
            section = s;
            continue;
        }
        if section != "items" {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        items.push((
            cols[0].parse().unwrap(),
            cols[1].to_string(),
            cols[2].parse().unwrap(),
        ));
    }
    items
}

#[test]
fn item_registry_779_full_roundtrip() {
    let items = registry_items();
    assert_eq!(items.len(), ITEM_COUNT);
    assert_eq!(ITEM_COUNT, 1686);
    assert_eq!(PROTOCOL_VERSION, 779);
    assert_eq!(ItemKind::Air.to_id(), 0);
    assert_eq!(ItemKind::Air.as_str(), "air");
    let mut seen = HashMap::new();
    for (id, full_name, block_state_id) in &items {
        let short = full_name.strip_prefix("minecraft:").unwrap();
        let kind = ItemKind::from_id(*id as u16).expect("valid item id");
        assert_eq!(kind.to_id(), *id as u16);
        assert_eq!(kind.as_str(), short, "ITEM_NAMES[{id}]");
        assert_eq!(ITEM_NAMES[*id as usize], short);
        assert_eq!(ItemKind::from_name(full_name), Some(kind));
        assert_eq!(ItemKind::from_name(short), Some(kind));
        let m = meta(kind);
        assert_eq!(m.id, *id as u16);
        assert_eq!(qexed_item::meta_by_id(*id as u16), Some(m));
        assert_eq!(kind.meta(), m);
        assert_eq!(
            m.block_state_id,
            if *block_state_id < 0 { None } else { Some(*block_state_id as u32) }
        );
        assert!(m.stack_size > 0);
        assert!(m.component_count > 0);
        seen.insert(kind, *id);
    }
    assert_eq!(seen.len(), ITEM_COUNT);
    assert_eq!(ItemKind::from_id(ITEM_COUNT as u16), None);
    assert_eq!(ItemKind::from_name("minecraft:not_an_item"), None);
}

#[test]
fn sampled_vanilla_item_facts_match_26_4_1() {
    // Diamond pickaxe: speed 8 on mineable/pickaxe, durability 1561, attack damage 4.
    let pick = meta(ItemKind::DiamondPickaxe);
    assert_eq!(pick.stack_size, 1);
    assert_eq!(pick.max_damage, Some(1561));
    assert_eq!(pick.enchantability, Some(10));
    assert_eq!(pick.repair_cost, Some(0));
    let tool = pick.tool.expect("pickaxe tool component");
    assert_eq!(tool.default_mining_speed, 1.0);
    assert_eq!(tool.damage_per_block, 1);
    assert!(tool.can_destroy_blocks_in_creative);
    assert_eq!(tool.rules.len(), 2);
    assert_eq!(tool.rules[0].blocks, BlockSetMeta::Tag(BlockTag::IncorrectForDiamondTool));
    assert_eq!(tool.rules[0].correct_for_drops, Some(false));
    assert_eq!(tool.rules[1].blocks, BlockSetMeta::Tag(BlockTag::MineablePickaxe));
    assert_eq!(tool.rules[1].speed, Some(8.0));
    assert_eq!(tool.rules[1].correct_for_drops, Some(true));
    assert_eq!(pick.weapon.expect("weapon component").item_damage_per_attack, 2);
    assert_eq!(pick.attribute_modifiers.len(), 2);
    assert_eq!(pick.attribute_modifiers[0].attribute, AttributeKind::AttackDamage);
    assert_eq!(pick.attribute_modifiers[0].amount, 4.0);
    assert_eq!(pick.attribute_modifiers[1].attribute, AttributeKind::AttackSpeed);
    assert_eq!(pick.attribute_modifiers[1].slot, EquipmentSlotGroup::Mainhand);
    assert_eq!(pick.repairable, Some(qexed_item::RepairableMeta::Tag(ItemTag::DiamondToolMaterials)));
    assert_eq!(pick.block_state_id, None);

    // Apple: nutrition 4, saturation 2.4, eat animation.
    let apple = meta(ItemKind::Apple);
    assert_eq!(apple.stack_size, 64);
    let food = apple.food.expect("apple food");
    assert_eq!((food.nutrition, food.saturation, food.can_always_eat), (4, 2.4, false));
    assert_eq!(nutrition(&ItemStack::new(ItemKind::Apple, 1)), 4);
    assert_eq!(saturation(&ItemStack::new(ItemKind::Apple, 1)), 2.4);
    let consumable = apple.consumable.expect("apple consumable");
    assert_eq!(consumable.consume_seconds, 1.6);
    assert_eq!(consumable.animation, ItemUseAnimation::Eat);

    // Steak: nutrition 8, saturation 12.8 (26.4.1 FoodProperties stores actual saturation).
    let steak = meta(ItemKind::CookedBeef).food.expect("steak food");
    assert_eq!(steak.nutrition, 8);
    assert_eq!(steak.saturation, 12.8);

    // Shield: durability 336, offhand equippable, blocks_attacks component.
    let shield = meta(ItemKind::Shield);
    assert_eq!(shield.class, ItemClass::ShieldItem);
    assert_eq!(shield.max_damage, Some(336));
    assert_eq!(shield.equip_slot, Some(EquipmentSlot::Offhand));
    assert_eq!(shield.equippable.expect("shield equip").slot, EquipmentSlot::Offhand);
    assert!(!shield.equippable.expect("shield equip").swappable);
    assert!(shield.equippable.expect("shield equip").damage_on_hurt);
    let ba = shield.blocks_attacks.expect("shield blocking");
    assert_eq!(ba.block_delay_seconds, 0.25);
    assert_eq!(ba.disable_cooldown_scale, 1.0);
    assert_eq!(ba.damage_reduction_count, 1);
    assert_eq!(shield.repairable, Some(qexed_item::RepairableMeta::Tag(ItemTag::WoodenToolMaterials)));

    // Elytra: durability 432, epic, chest equippable, glider, repairs with phantom membrane.
    let elytra = meta(ItemKind::Elytra);
    assert_eq!(elytra.max_damage, Some(432));
    assert_eq!(elytra.rarity, Rarity::Epic);
    assert!(elytra.glider);
    let eq = elytra.equippable.expect("elytra equip");
    assert_eq!(eq.slot, EquipmentSlot::Chest);
    assert_eq!(eq.asset_id, Some("minecraft:elytra"));
    assert_eq!(eq.equip_sound, Some("minecraft:item.armor.equip_elytra"));
    assert!(eq.swappable);
    assert!(!eq.damage_on_hurt);
    assert_eq!(
        elytra.repairable,
        Some(qexed_item::RepairableMeta::Items(&[ItemKind::PhantomMembrane]))
    );

    // Ender pearl: stack size 16, use cooldown 1s.
    let pearl = meta(ItemKind::EnderPearl);
    assert_eq!(pearl.stack_size, 16);
    assert_eq!(pearl.class, ItemClass::EnderpearlItem);
    assert_eq!(pearl.use_cooldown_seconds, Some(1.0));
    assert_eq!(pearl.max_damage, None);
    assert_eq!(max_stack_size(ItemKind::EnderPearl), 16);
    assert_eq!(max_stack_size(ItemKind::Minecart), 1);

    // Potion: drinkable, glass bottle remainder, potion_contents component present.
    let potion = meta(ItemKind::Potion);
    assert_eq!(potion.class, ItemClass::PotionItem);
    assert_eq!(potion.stack_size, 1);
    assert_eq!(potion.consumable.expect("potion drink").animation, ItemUseAnimation::Drink);
    assert_eq!(
        potion.use_remainder,
        Some(qexed_item::UseRemainderMeta { item: ItemKind::GlassBottle, count: 1 })
    );
    assert!(potion.has_potion_contents);
    assert_eq!(PotionKind::from_name("night_vision"), Some(PotionKind::NightVision));

    // Totem of undying: death protection, uncommon, stack 1.
    let totem = meta(ItemKind::TotemOfUndying);
    assert!(totem.death_protection);
    assert_eq!(totem.rarity, Rarity::Uncommon);
    assert_eq!(totem.stack_size, 1);

    // Nether star: rare, glint override, explosion resistant (not fire resistant), stack 64.
    let star = meta(ItemKind::NetherStar);
    assert_eq!(star.rarity, Rarity::Rare);
    assert_eq!(star.enchantment_glint_override, Some(true));
    assert!(!star.fire_resistant);
    assert_eq!(star.damage_resistant_tags, &[DamageTypeTag::IsExplosion]);
    assert_eq!(star.stack_size, 64);

    // Netherite ingot: fire resistant via is_fire damage type tag.
    let ingot = meta(ItemKind::NetheriteIngot);
    assert!(ingot.fire_resistant);
    assert_eq!(ingot.damage_resistant_tags, &[DamageTypeTag::IsFire]);
    assert_eq!(ingot.stack_size, 64);

    // Enchanted book: rare, stored enchantments, glint override.
    let book = meta(ItemKind::EnchantedBook);
    assert_eq!(book.rarity, Rarity::Rare);
    assert!(book.stored_enchantments);
    assert_eq!(book.enchantment_glint_override, Some(true));
    assert_eq!(book.stack_size, 1);

    // Iron ingot / diamond block: plain item vs block item with linked block state.
    let iron = meta(ItemKind::IronIngot);
    assert_eq!(iron.class, ItemClass::Item);
    assert_eq!(iron.stack_size, 64);
    assert_eq!(iron.block_state_id, None);
    let diamond_block = meta(ItemKind::DiamondBlock);
    assert_eq!(diamond_block.class, ItemClass::BlockItem);
    assert_eq!(diamond_block.stack_size, 64);
    assert_eq!(diamond_block.block_state_id, Some(6865));
    assert_eq!(ItemKind::DiamondBlock.block_state_id(), Some(6865));

    // Fuel ticks resolved from vanilla cooking fuel definitions.
    assert_eq!(fuel_ticks(ItemKind::Coal), Some(1600));
    assert_eq!(fuel_ticks(ItemKind::Charcoal), Some(1600));
    assert_eq!(fuel_ticks(ItemKind::OakPlanks), Some(300));
    assert_eq!(fuel_ticks(ItemKind::Stick), Some(100));
    assert_eq!(fuel_ticks(ItemKind::LavaBucket), Some(20000));
    assert_eq!(fuel_ticks(ItemKind::BlazeRod), Some(2400));
    assert_eq!(fuel_ticks(ItemKind::Diamond), None);

    // Armor attributes and slots.
    let helmet = meta(ItemKind::DiamondHelmet);
    assert_eq!(helmet.max_damage, Some(363));
    assert_eq!(helmet.equip_slot, Some(EquipmentSlot::Head));
    let armor = helmet.armor.expect("diamond helmet armor");
    assert_eq!((armor.defense, armor.toughness, armor.knockback_resistance), (3.0, 2.0, 0.0));
    assert_eq!(meta(ItemKind::DiamondChestplate).armor.unwrap().defense, 8.0);
    assert_eq!(meta(ItemKind::DiamondBoots).armor.unwrap().defense, 3.0);
    assert_eq!(meta(ItemKind::DiamondChestplate).max_damage, Some(528));

    // Misc components: goat horn instrument, music disc jukebox song, horse armor entity tag.
    assert_eq!(meta(ItemKind::GoatHorn).instrument, Some("minecraft:ponder_goat_horn"));
    assert_eq!(meta(ItemKind::MusicDiscCat).jukebox_song, Some("minecraft:cat"));
    let horse = meta(ItemKind::IronHorseArmor).equippable.expect("horse armor");
    assert_eq!(horse.slot, EquipmentSlot::Body);
    assert_eq!(
        horse.allowed_entities,
        Some(qexed_item::EntitySetMeta::Tag(EntityTypeTag::CanWearHorseArmor))
    );
    assert_eq!(meta(ItemKind::DiamondSword).tool.unwrap().rules[0].blocks, BlockSetMeta::Blocks(&["cobweb"]));
    let sword_rules: &[ToolRuleMeta] = meta(ItemKind::DiamondSword).tool.unwrap().rules;
    assert_eq!(sword_rules[1].speed, Some(f32::MAX));
}

#[test]
fn component_types_roundtrip_official_registry() {
    assert_eq!(DATA_COMPONENT_TYPE_COUNT, 123);
    assert_eq!(DATA_COMPONENT_TYPES.len(), DATA_COMPONENT_TYPE_COUNT);
    for (id, ty) in DATA_COMPONENT_TYPES.iter().enumerate() {
        assert_eq!(ty.protocol_id() as usize, id);
        assert_eq!(DataComponentType::from_id(id as u16), Some(*ty));
        assert_eq!(DataComponentType::from_name(ty.as_str()), Some(*ty));
        assert_eq!(
            DataComponentType::from_name(&format!("minecraft:{}", ty.as_str())),
            Some(*ty)
        );
    }
    assert_eq!(DataComponentType::from_id(123), None);
    assert_eq!(DataComponentType::from_name("not_a_component"), None);
    assert_eq!(DataComponentType::MaxStackSize.as_str(), "max_stack_size");
    assert_eq!(DataComponentType::BlockEntityData.as_str(), "block_entity_data");
    assert_eq!(DataComponentType::Container.as_str(), "container");
    assert_eq!(DataComponentType::VillagerVariant.as_str(), "villager/variant");
}

#[test]
fn item_components_roundtrip_all_common_types() {
    let mut stack = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    assert!(!stack.is_empty());
    assert_eq!(stack.max_stack_size(), 1);
    assert_eq!(stack.max_damage(), Some(1561));

    stack.set_damage(12);
    assert_eq!(stack.damage(), 12);
    assert!(stack.is_damaged());
    assert!(!stack.is_broken());

    stack.components_mut().set_unbreakable(true);
    assert!(stack.components().is_unbreakable());
    assert!(matches!(
        stack.components().get(DataComponentType::Unbreakable),
        Some(ComponentValue::Unbreakable(true))
    ));

    let name = TextComponent::literal("Miner's Pick").with_color(TextColor::Gold).with_bold(true);
    stack.components_mut().set_custom_name(name.clone());
    assert_eq!(stack.components().custom_name(), Some(&name));
    assert_eq!(
        stack.components().get_typed::<CustomNameComponent>().map(TextComponent::plain),
        Some("Miner's Pick")
    );
    let lore = vec![TextComponent::literal("Line one"), TextComponent::literal("Line two")];
    stack.components_mut().set_lore(lore.clone());
    assert_eq!(stack.components().get_typed::<LoreComponent>(), Some(&lore));

    let enchants = ItemEnchantments::new()
        .with(EnchantmentKind::Efficiency, 5)
        .with(EnchantmentKind::Unbreaking, 3)
        .with_show_tooltip(false);
    stack.components_mut().set_enchantments(enchants.clone());
    assert_eq!(stack.components().enchantments(), Some(&enchants));
    assert_eq!(enchants.level(EnchantmentKind::Efficiency), 5);
    assert_eq!(enchants.level(EnchantmentKind::Sharpness), 0);
    let stored = ItemEnchantments::new().with(EnchantmentKind::Mending, 1);
    stack.components_mut().set_stored_enchantments(stored.clone());
    assert_eq!(stack.components().stored_enchantments(), Some(&stored));

    let modifiers = ItemAttributeModifiers::new().with(AttributeModifierEntry {
        attribute: AttributeKind::AttackDamage,
        id: ResourceId::minecraft("base_attack_damage"),
        amount: 4.0,
        operation: AttributeOperation::AddValue,
        slot: EquipmentSlotGroup::Mainhand,
        display: AttributeDisplay::Default,
    });
    stack.components_mut().set_attribute_modifiers(modifiers.clone());
    assert_eq!(stack.components().attribute_modifiers(), Some(&modifiers));

    let food = FoodProperties::new(4, 2.4, false);
    stack.components_mut().set_food(food);
    assert_eq!(stack.components().food(), Some(&food));

    let tool = ToolComponent {
        rules: vec![ToolRule {
            blocks: qexed_item::BlockSet::Tag(BlockTag::MineablePickaxe),
            speed: Some(8.0),
            correct_for_drops: Some(true),
        }],
        default_mining_speed: 1.0,
        damage_per_block: 1,
        can_destroy_blocks_in_creative: true,
    };
    stack.components_mut().set_tool(tool.clone());
    assert_eq!(stack.components().tool(), Some(&tool));

    let weapon = WeaponComp { item_damage_per_attack: 2, disable_blocking_for_seconds: 0.0 };
    stack.components_mut().set_weapon(weapon);
    assert_eq!(stack.components().get_typed::<qexed_item::WeaponComponentMarker>(), Some(&weapon));

    let equippable = EquippableComponent {
        slot: EquipmentSlot::Head,
        equip_sound: ResourceId::parse("minecraft:item.armor.equip_diamond"),
        asset_id: Some(ResourceId::minecraft("diamond")),
        camera_overlay: None,
        allowed_entities: None,
        dispensable: true,
        swappable: true,
        damage_on_hurt: true,
        equip_on_interact: false,
        can_be_sheared: false,
        shearing_sound: None,
    };
    stack.components_mut().set_equippable(equippable.clone());
    assert_eq!(stack.components().equippable(), Some(&equippable));
    assert_eq!(equipment_slot(&stack), Some(EquipmentSlot::Head));
    assert!(is_armor(&stack));

    let block_entity = BlockEntityDataComponent {
        entity_type: ResourceId::minecraft("chest"),
        data: CustomData::new(vec![0x0a, 0x00, 0x00, 0x00]),
    };
    stack.components_mut().set_block_entity_data(block_entity.clone());
    assert_eq!(stack.components().block_entity_data(), Some(&block_entity));
    assert!(matches!(
        stack.components().get(DataComponentType::BlockEntityData),
        Some(ComponentValue::BlockEntityData(_))
    ));

    let nested = ItemStack::new(ItemKind::Apple, 3);
    let container = ContainerComponent::new(vec![Some(nested.clone()), None]);
    stack.components_mut().set_container(container.clone());
    assert_eq!(stack.components().container(), Some(&container));
    assert_eq!(stack.components().container().unwrap().slots[0], Some(nested));

    stack.components_mut().set_rarity(Rarity::Epic);
    assert_eq!(stack.components().rarity(), Some(Rarity::Epic));
    stack.components_mut().set_repair_cost(3);
    assert_eq!(stack.components().repair_cost(), Some(3));
    stack.components_mut().set_glider(true);
    assert!(stack.components().is_glider());

    let cloned = stack.clone();
    assert_eq!(cloned, stack);
    assert_eq!(cloned.components().len(), stack.components().len());

    // Generic typed get/set/remove API.
    stack.components_mut().set::<DamageComponent>(20);
    assert_eq!(stack.components().get_typed::<DamageComponent>(), Some(&20));
    assert_eq!(stack.components().get_typed::<MaxDamageComponent>(), None);
    let removed = stack.components_mut().remove(DataComponentType::Lore);
    assert!(removed.is_some());
    assert!(!stack.components().contains(DataComponentType::Lore));
    assert!(stack.components_mut().remove_typed::<DamageComponent>().is_some());

    // ComponentValue -> type mapping is exact.
    let values = [
        ComponentValue::MaxStackSize(16),
        ComponentValue::MaxDamage(100),
        ComponentValue::Damage(1),
        ComponentValue::Unbreakable(true),
        ComponentValue::Glider(true),
        ComponentValue::Weapon(weapon),
        ComponentValue::Food(food),
        ComponentValue::Lore(lore),
        ComponentValue::Rarity(Rarity::Rare),
        ComponentValue::RepairCost(0),
    ];
    for value in values {
        let ty = value.component_type();
        let mut bag = qexed_item::ItemComponents::new();
        bag.insert(value.clone());
        assert_eq!(bag.get(ty), Some(&value.clone()));
    }
    let other = ComponentValue::Other { kind: DataComponentType::CustomData, payload: vec![1, 2] };
    assert_eq!(other.component_type(), DataComponentType::CustomData);

    // Stack split/shrink behavior.
    let mut apples = ItemStack::new(ItemKind::Apple, 10);
    let taken = apples.split(4);
    assert_eq!((taken.count(), apples.count()), (4, 6));
    apples.shrink(100);
    assert!(apples.is_empty());
    assert_eq!(apples.item(), ItemKind::Air);
}

struct Target<'a> {
    path: &'a str,
    tags: &'a [BlockTag],
}

impl BlockTarget for Target<'_> {
    fn has_tag(&self, tag: BlockTag) -> bool {
        self.tags.contains(&tag)
    }

    fn block_path(&self) -> &str {
        self.path
    }
}

#[test]
fn behavior_stacking_durability_tool_food_armor_and_enchantments() {
    // Stacking.
    let mut a = ItemStack::new(ItemKind::Apple, 60);
    let mut b = ItemStack::new(ItemKind::Apple, 10);
    assert!(can_merge(&a, &b));
    assert_eq!(merge_stacks(&mut a, &mut b), 4);
    assert_eq!((a.count(), b.count()), (64, 6));
    assert!(!can_merge(&a, &b));
    let mut named = ItemStack::new(ItemKind::Apple, 1);
    named.components_mut().set_custom_name(TextComponent::literal("Different"));
    assert!(!can_merge(&ItemStack::new(ItemKind::Apple, 1), &named));
    assert!(!can_merge(&ItemStack::new(ItemKind::Apple, 1), &ItemStack::new(ItemKind::GoldenApple, 1)));
    let mut pearls_a = ItemStack::new(ItemKind::EnderPearl, 10);
    let mut pearls_b = ItemStack::new(ItemKind::EnderPearl, 10);
    assert_eq!(merge_stacks(&mut pearls_a, &mut pearls_b), 6);
    assert_eq!((pearls_a.count(), pearls_b.count()), (16, 4));
    let mut pick_a = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    let mut pick_b = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    assert!(!can_merge(&pick_a, &pick_b));
    assert_eq!(merge_stacks(&mut pick_a, &mut pick_b), 0);

    // Durability.
    let mut pick = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    assert_eq!(damage_item(&mut pick, 5), DamageResult::Damaged { damage: 5, remaining: 1556 });
    assert_eq!(pick.damage(), 5);
    assert_eq!(damage_item(&mut pick, 2000), DamageResult::Broken { item: ItemKind::DiamondPickaxe });
    assert!(pick.is_empty());
    let mut sword = ItemStack::new(ItemKind::DiamondSword, 2);
    assert_eq!(damage_item(&mut sword, 1561), DamageResult::Broken { item: ItemKind::DiamondSword });
    assert_eq!(sword.count(), 1);
    let mut unbreakable = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    unbreakable.components_mut().set_unbreakable(true);
    assert_eq!(damage_item(&mut unbreakable, 100), DamageResult::Unchanged);
    assert_eq!(unbreakable.damage(), 0);
    let mut enchanted = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    enchanted.components_mut().set_enchantments(
        ItemEnchantments::new().with(EnchantmentKind::Unbreaking, 3),
    );
    let ench = ComponentEnchantments;
    assert_eq!(damage_item_with_unbreaking(&mut enchanted, 1, 0.1, &ench), DamageResult::Unchanged);
    assert!(matches!(
        damage_item_with_unbreaking(&mut enchanted, 1, 0.9, &ench),
        DamageResult::Damaged { damage: 1, .. }
    ));
    let mut apple = ItemStack::new(ItemKind::Apple, 1);
    assert_eq!(damage_item(&mut apple, 1), DamageResult::Unchanged);

    // Tool speed / correct tool / efficiency / damage.
    let pick_stack = ItemStack::new(ItemKind::DiamondPickaxe, 1);
    let stone = Target { path: "stone", tags: &[BlockTag::MineablePickaxe] };
    let wrong = Target { path: "stone", tags: &[BlockTag::IncorrectForDiamondTool] };
    assert_eq!(mining_speed(&pick_stack, &stone), 8.0);
    assert_eq!(mining_speed(&pick_stack, &wrong), 1.0);
    assert!(correct_for_drops(&pick_stack, &stone));
    assert!(!correct_for_drops(&pick_stack, &wrong));
    assert_eq!(mining_speed_with_enchantments(&pick_stack, &stone, &ComponentEnchantments), 8.0);
    let mut eff_pick = pick_stack.clone();
    eff_pick.components_mut().set_enchantments(
        ItemEnchantments::new().with(EnchantmentKind::Efficiency, 3),
    );
    assert_eq!(mining_speed_with_enchantments(&eff_pick, &stone, &ComponentEnchantments), 18.0);

    let sword_stack = ItemStack::new(ItemKind::DiamondSword, 1);
    let cobweb = Target { path: "cobweb", tags: &[] };
    assert_eq!(mining_speed(&sword_stack, &cobweb), 15.0);
    assert!(correct_for_drops(&sword_stack, &cobweb));
    assert_eq!(attack_damage(&sword_stack, 1.0, &ComponentEnchantments), 7.0);
    let mut sharp_sword = sword_stack.clone();
    sharp_sword.components_mut().set_enchantments(
        ItemEnchantments::new().with(EnchantmentKind::Sharpness, 5),
    );
    assert_eq!(attack_damage(&sharp_sword, 1.0, &ComponentEnchantments), 10.0);

    // Food settlement.
    let mut apple = ItemStack::new(ItemKind::Apple, 2);
    assert!(can_eat(&apple, 10, 20));
    assert!(!can_eat(&apple, 20, 20));
    let settlement = eat(&mut apple, 10, 5.0, 20).expect("apple eaten");
    assert_eq!(settlement.nutrition, 4);
    assert_eq!(settlement.saturation, 2.4);
    assert_eq!(settlement.new_hunger, 14);
    assert!((settlement.new_saturation - 7.4).abs() < 1e-5);
    assert_eq!(apple.count(), 1);
    let mut always = ItemStack::new(ItemKind::GoldenApple, 1);
    assert!(can_eat(&always, 20, 20));
    let golden = eat(&mut always, 20, 20.0, 20).expect("golden apple");
    assert_eq!(golden.new_hunger, 20);
    assert_eq!(golden.new_saturation, 20.0);
    assert!(always.is_empty());
    let mut honey = ItemStack::new(ItemKind::HoneyBottle, 1);
    let honey_settlement = eat(&mut honey, 10, 0.0, 20).expect("honey bottle");
    assert_eq!(honey_settlement.remainder, Some(ItemKind::GlassBottle));
    assert_eq!(honey.item(), ItemKind::GlassBottle);
    assert_eq!(honey.count(), 1);
    let mut not_food = ItemStack::new(ItemKind::Stone, 1);
    assert_eq!(eat(&mut not_food, 0, 0.0, 20), None);

    // Armor attributes.
    let chest = ItemStack::new(ItemKind::DiamondChestplate, 1);
    let armor = armor_attributes(&chest);
    assert_eq!(armor, ArmorAttributes { defense: 8.0, toughness: 2.0, knockback_resistance: 0.0 });
    assert_eq!(equipment_slot(&chest), Some(EquipmentSlot::Chest));
    assert!(is_armor(&chest));
    assert_eq!(attribute_modifier_total(&chest, AttributeKind::Armor), 8.0);
    let shield = ItemStack::new(ItemKind::Shield, 1);
    assert_eq!(equipment_slot(&shield), Some(EquipmentSlot::Offhand));
    assert!(!is_armor(&shield));
    let helmet = ItemStack::new(ItemKind::DiamondHelmet, 1);
    assert_eq!(armor_attributes(&helmet).defense, 3.0);
    assert_eq!(armor_attributes(&helmet).toughness, 2.0);

    // Meta/food component override and UseRemainder component.
    let mut custom_apple = ItemStack::new(ItemKind::Apple, 1);
    custom_apple.components_mut().set_food(FoodProperties::new(10, 1.0, true));
    assert_eq!(nutrition(&custom_apple), 10);
    assert_eq!(saturation(&custom_apple), 1.0);
    let mut use_rem = ItemStack::new(ItemKind::Apple, 1);
    use_rem.components_mut().set::<qexed_item::UseRemainderComponentMarker>(UseRemainderComponent {
        item: ItemKind::Bowl,
        count: 1,
    });
    let res = eat(&mut use_rem, 0, 0.0, 20).expect("eaten with remainder");
    assert_eq!(res.remainder, Some(ItemKind::Bowl));
    assert_eq!(use_rem.item(), ItemKind::Bowl);

    // Repair set + slot facts in generated meta.
    assert_eq!(max_stack_size(ItemKind::DiamondPickaxe), 1);
    let _ = RepairItemSet::Tag(ItemTag::DiamondToolMaterials);
    let _ = FoodProperties::new(0, 0.0, false);
    let _ = ToolRuleMeta { blocks: BlockSetMeta::Tag(BlockTag::MineablePickaxe), speed: None, correct_for_drops: None };
    let _ = WeaponComp { item_damage_per_attack: 0, disable_blocking_for_seconds: 0.0 };
}

#[test]
fn generated_files_have_no_drift() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = crate_dir.join("tools/gen_items.py");
    let python = if cfg!(windows) { "python" } else { "python3" };
    let output = Command::new(python)
        .arg(&script)
        .arg("--check")
        .current_dir(crate_dir)
        .output()
        .expect("spawn python gen_items.py --check");
    assert!(
        output.status.success(),
        "gen_items.py --check failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
