//! `qexed_play_world` ↔ `qexed_item` / `qexed_entity` / `qexed_entity_packet` 事实接入回归测试。
//!
//! 覆盖：
//! - 手写实体类型 ID / 尺寸 / 最大生命 / 属性 / 敌对 / 灼烧查询与权威 779 生成表逐项等价；
//! - 玩家默认堆叠 / 生命 / 安全摔落距离 / 攻击伤害与权威 crate 等价；
//! - 物品组件 ID、食物 / 堆叠 / 耐久 / 附魔事实查询；
//! - 元数据槽位与 44 个序列化器 ID 表校验；
//! - 779 `add_entity` / `set_entity_data` 帧字节零回归与权威编解码器交叉验证。

use qexed_entity::{
    ATTRIBUTE_COUNT, AttributeKind, ENTITY_COUNT, ENTITY_METAS as AUTHORITATIVE_ENTITY_METAS,
    EntityDataSerializerKind, EntityKind, EntityTypeFacts, slots_for,
};
use qexed_entity_packet::{
    AddEntityPacket, LpVec3, METADATA_EOF, MetadataValue, decode_add_entity, decode_set_entity_data,
    encode_add_entity, validate_entity_type_id,
};
use qexed_entity_packet::generated::{SERIALIZERS, SERIALIZER_COUNT};
use qexed_item::{
    ComponentValue, DATA_COMPONENT_TYPE_COUNT, DataComponentType, ITEM_COUNT, ItemFacts, ItemKind,
    MAX_COMPONENT_ID, component_id, global_default_component,
};
use qexed_play_world::{
    codec, entity_sounds, mob_attributes, player, registry, spawning,
};

fn expected_living_attribute(meta: &mob_attributes::MobMeta, attribute: AttributeKind) -> f32 {
    if !meta.has_attributes {
        return 0.0;
    }
    match attribute {
        AttributeKind::AttackDamage => meta.attack_damage,
        AttributeKind::Armor => meta.armor,
        AttributeKind::ArmorToughness => meta.armor_toughness,
        AttributeKind::KnockbackResistance => meta.knockback_resistance,
        AttributeKind::MovementSpeed => meta.movement_speed,
        AttributeKind::FollowRange => meta.follow_range,
        AttributeKind::EntityInteractionRange => meta.entity_interaction_range,
        _ => 0.0,
    }
}

#[test]
fn entity_type_ids_match_authoritative_registry() {
    assert_eq!(ENTITY_COUNT, 163);
    assert_eq!(qexed_entity_packet::generated::ENTITY_TYPE_COUNT, 163);
    assert_eq!(ATTRIBUTE_COUNT, 40);

    for (actual, (kind, dumped)) in [
        (spawning::ENTITY_ITEM, (EntityKind::Item, 74)),
        (spawning::ENTITY_EXPERIENCE_ORB, (EntityKind::ExperienceOrb, 50)),
        (spawning::ENTITY_PIG, (EntityKind::Pig, 103)),
        (spawning::ENTITY_COW, (EntityKind::Cow, 30)),
        (spawning::ENTITY_SHEEP, (EntityKind::Sheep, 116)),
        (spawning::ENTITY_CHICKEN, (EntityKind::Chicken, 26)),
        (spawning::ENTITY_GOAT, (EntityKind::Goat, 64)),
        (spawning::ENTITY_HORSE, (EntityKind::Horse, 68)),
        (spawning::ENTITY_WOLF, (EntityKind::Wolf, 154)),
        (spawning::ENTITY_RABBIT, (EntityKind::Rabbit, 113)),
        (spawning::ENTITY_ZOMBIE, (EntityKind::Zombie, 156)),
        (spawning::ENTITY_SKELETON, (EntityKind::Skeleton, 120)),
        (spawning::ENTITY_SPIDER, (EntityKind::Spider, 129)),
        (spawning::ENTITY_CREEPER, (EntityKind::Creeper, 32)),
        (spawning::ENTITY_ENDERMAN, (EntityKind::Enderman, 42)),
        (spawning::ENTITY_SLIME, (EntityKind::Slime, 122)),
        (spawning::ENTITY_DROWNED, (EntityKind::Drowned, 39)),
        (spawning::ENTITY_HUSK, (EntityKind::Husk, 69)),
        (spawning::ENTITY_STRAY, (EntityKind::Stray, 133)),
    ] {
        assert_eq!(actual, kind.id() as i32, "{}", kind.name());
        assert_eq!(actual, dumped, "dumped 26.4.1 id for {}", kind.name());
    }
}

#[test]
fn mob_attributes_table_equals_authoritative_entity_facts_for_all_163() {
    assert_eq!(mob_attributes::ENTITY_COUNT, ENTITY_COUNT);
    for id in 0..ENTITY_COUNT as u16 {
        let local = mob_attributes::meta(id as i32).expect("local meta");
        let facts = EntityTypeFacts::from_id(id).expect("authoritative facts");
        let auth = &AUTHORITATIVE_ENTITY_METAS[id as usize];

        assert_eq!(facts.name(), local.name, "name {id}");
        assert_eq!(facts.width(), local.width, "width {id}");
        assert_eq!(facts.height(), local.height, "height {id}");
        assert_eq!(facts.eye_height(), local.eye_height, "eye_height {id}");
        assert_eq!(facts.max_health() as f32, local.max_health, "max_health {id}");
        assert_eq!(facts.has_attributes(), local.has_attributes, "has_attributes {id}");
        assert_eq!(facts.burns_in_daylight(), local.burns_in_daylight, "burns {id}");
        assert_eq!(facts.is_fire_immune(), local.fire_immune, "fire_immune {id}");
        assert_eq!(facts.is_hostile(), local.hostile, "hostile {id}");
        assert_eq!(facts.is_mob(), local.is_mob, "is_mob {id}");
        let norm = |s: &str| s.replace('_', "").to_ascii_lowercase();
        assert_eq!(
            norm(facts.category().name()),
            norm(local.category),
            "category {id}"
        );
        assert_eq!(facts.id() as i32, local.entity_type, "id {id}");

        for (attribute, field) in [
            (AttributeKind::AttackDamage, local.attack_damage),
            (AttributeKind::Armor, local.armor),
            (AttributeKind::ArmorToughness, local.armor_toughness),
            (AttributeKind::KnockbackResistance, local.knockback_resistance),
            (AttributeKind::MovementSpeed, local.movement_speed),
            (AttributeKind::FollowRange, local.follow_range),
            (AttributeKind::EntityInteractionRange, local.entity_interaction_range),
        ] {
            let effective = if facts.has_attributes() {
                facts
                    .attribute(attribute)
                    .unwrap_or_else(|| attribute.default_value())
            } else {
                0.0
            };
            assert_eq!(effective as f32, expected_living_attribute(local, attribute), "{attribute:?} {id}");
            assert_eq!(field, expected_living_attribute(local, attribute), "local {attribute:?} {id}");
        }
        assert_eq!(auth.kind, facts.kind());
    }
    let living_count = AUTHORITATIVE_ENTITY_METAS
        .iter()
        .filter(|m| m.has_attributes)
        .count();
    assert_eq!(mob_attributes::LIVING_NAME_IDS.len(), living_count);
    assert_eq!(living_count, 94);
    for &(name, id) in mob_attributes::LIVING_NAME_IDS {
        let facts = EntityTypeFacts::from_id(id as u16).expect("living id");
        assert_eq!(facts.name(), name);
        assert!(facts.has_attributes());
    }
}

#[test]
fn spawning_fact_queries_preserve_pre_migration_baseline() {
    let cube = mob_attributes::CUBE_DEFAULT_SIZE;
    for id in -2..=164 {
        let local = mob_attributes::meta(id);
        let expected_max_health = local
            .filter(|m| m.has_attributes)
            .map(|m| match id {
                122 | 83 => mob_attributes::cube_max_health(cube),
                _ => m.max_health,
            });
        assert_eq!(spawning::mob_max_health(id), expected_max_health, "max_health {id}");

        let expected_dims = if matches!(id, 122 | 83) {
            local.map(|m| (m.width * cube as f32, m.height * cube as f32))
                .map(|(w, h)| (f64::from(w), f64::from(h)))
                .unwrap_or((0.6, 1.8))
        } else {
            local
                .map(|m| (f64::from(m.width), f64::from(m.height)))
                .unwrap_or((0.6, 1.8))
        };
        assert_eq!(spawning::mob_dimensions(id), expected_dims, "dimensions {id}");

        let expected_eye = if matches!(id, 122 | 83) {
            local
                .map(|m| f64::from(m.eye_height * cube as f32))
                .unwrap_or(1.53)
        } else {
            local.map(|m| f64::from(m.eye_height)).unwrap_or(1.53)
        };
        assert_eq!(spawning::mob_eye_height(id), expected_eye, "eye_height {id}");

        assert_eq!(
            spawning::is_hostile(id),
            local.is_some_and(|m| m.has_attributes && m.hostile),
            "is_hostile {id}"
        );
        assert_eq!(
            spawning::burns_in_daylight(id),
            local.is_some_and(|m| m.burns_in_daylight),
            "burns_in_daylight {id}"
        );
        assert_eq!(
            spawning::mob_armor(id),
            match id {
                122 | 83 => mob_attributes::cube_armor(id, cube),
                _ => local.filter(|m| m.has_attributes).map(|m| m.armor).unwrap_or(0.0),
            },
            "armor {id}"
        );
        assert_eq!(
            spawning::mob_armor_toughness(id),
            local.filter(|m| m.has_attributes).map(|m| m.armor_toughness).unwrap_or(0.0),
            "armor_toughness {id}"
        );
        assert_eq!(
            spawning::mob_knockback_resistance(id),
            local.filter(|m| m.has_attributes).map(|m| m.knockback_resistance).unwrap_or(0.0),
            "knockback_resistance {id}"
        );
        assert_eq!(
            spawning::mob_movement_speed(id),
            if matches!(id, 122 | 83) {
                mob_attributes::cube_movement_speed(cube)
            } else {
                local.filter(|m| m.has_attributes).map(|m| m.movement_speed).unwrap_or(0.0)
            },
            "movement_speed {id}"
        );
        assert_eq!(
            spawning::mob_attack_damage(id),
            match id {
                122 | 83 => mob_attributes::cube_attack_damage(id, cube),
                spawning::ENTITY_CREEPER => 0.0,
                _ => local.filter(|m| m.has_attributes).map(|m| m.attack_damage).unwrap_or(0.0),
            },
            "attack_damage {id}"
        );
        let expected_kind = expected_max_health
            .map(|max_health| (local.is_some_and(|m| m.hostile), max_health));
        assert_eq!(
            spawning::mob_kind(id).map(|(hostile, max_health, ..)| (hostile, max_health)),
            expected_kind,
            "mob_kind {id}"
        );
    }
}

#[test]
fn player_facts_and_item_component_ids_match_authoritative_crates() {
    assert_eq!(player::MAX_STACK, 64);
    assert_eq!(
        global_default_component(DataComponentType::MaxStackSize),
        Some(ComponentValue::MaxStackSize(player::MAX_STACK as u32))
    );
    assert_eq!(ItemFacts.max_stack_size(ItemKind::Stone), player::MAX_STACK as u32);
    assert_eq!(DATA_COMPONENT_TYPE_COUNT, 123);
    assert_eq!(MAX_COMPONENT_ID, 122);

    let player_facts = EntityTypeFacts::new(EntityKind::Player);
    assert_eq!(player::MAX_HEALTH, 20.0);
    assert_eq!(player::MAX_HEALTH, player_facts.max_health() as f32);
    assert_eq!(
        player::SAFE_FALL_DISTANCE,
        player_facts.attribute(AttributeKind::SafeFallDistance).unwrap()
    );
    assert_eq!(player::SAFE_FALL_DISTANCE, 3.0);
    let session = player::PlayerSession::new("facts", registry::Registry::get());
    assert_eq!(session.attack_damage, player_facts.attack_damage().unwrap() as f32);
    assert_eq!(session.attack_damage, 1.0);
    assert_eq!(session.survival.max_health, player::MAX_HEALTH);
    assert_eq!(session.survival.health, player::MAX_HEALTH);

    for (local, ty) in [
        (codec::COMPONENT_DAMAGE, DataComponentType::Damage),
        (codec::COMPONENT_CUSTOM_NAME, DataComponentType::CustomName),
        (codec::COMPONENT_ITEM_NAME, DataComponentType::ItemName),
        (codec::COMPONENT_LORE, DataComponentType::Lore),
        (codec::COMPONENT_ENCHANTMENTS, DataComponentType::Enchantments),
        (codec::COMPONENT_CUSTOM_MODEL_DATA, DataComponentType::CustomModelData),
        (codec::COMPONENT_POTION_CONTENTS, DataComponentType::PotionContents),
        (codec::COMPONENT_ENTITY_DATA, DataComponentType::EntityData),
        (codec::COMPONENT_BLOCK_ENTITY_DATA, DataComponentType::BlockEntityData),
        (codec::COMPONENT_BLOCK_STATE, DataComponentType::BlockState),
    ] {
        assert_eq!(local, component_id(ty) as i32, "{ty:?}");
    }
}

#[test]
fn item_facts_cover_food_stack_durability_and_enchantment_queries() {
    assert_eq!(ITEM_COUNT, 1686);
    let reg = registry::Registry::get();
    assert_eq!(reg.item_count(), ITEM_COUNT);
    for id in 0..ITEM_COUNT as u16 {
        let kind = ItemKind::from_id(id).expect("item kind");
        assert_eq!(reg.item(id as u32).expect("registry item").name, format!("minecraft:{}", kind.as_str()));
        assert_eq!(reg.item_id(&format!("minecraft:{}", kind.as_str())), Some(id as u32));
    }

    assert!(ItemFacts.food(ItemKind::Apple).is_some_and(|f| f.nutrition == 4));
    assert!(ItemFacts.food(ItemKind::CookedBeef).is_some_and(|f| f.nutrition == 8));
    assert!(ItemFacts.food(ItemKind::Stone).is_none());
    assert!(ItemFacts.consumable(ItemKind::Apple).is_some());
    assert!(ItemFacts.is_stackable(ItemKind::Stone));
    assert!(!ItemFacts.is_stackable(ItemKind::DiamondSword));
    assert_eq!(ItemFacts.max_stack_size(ItemKind::DiamondSword), 1);
    assert!(ItemFacts.max_damage(ItemKind::DiamondSword).is_some());
    assert!(ItemFacts.max_damage(ItemKind::Stone).is_none());
    assert!(ItemFacts.tool(ItemKind::DiamondSword).is_some());
    assert!(ItemFacts.weapon(ItemKind::DiamondSword).is_some());
    assert!(ItemFacts.is_enchantable(ItemKind::DiamondSword));
    assert!(ItemFacts.enchantability(ItemKind::DiamondSword).is_some());
    assert!(ItemFacts.is_enchantable(ItemKind::EnchantedBook));
    assert!(!ItemFacts.is_enchantable(ItemKind::Stone));
    assert!(ItemFacts.default_component(ItemKind::DiamondSword, DataComponentType::MaxDamage).is_some());
    assert_eq!(
        ItemFacts.default_component(ItemKind::Stone, DataComponentType::MaxStackSize),
        Some(ComponentValue::MaxStackSize(64))
    );
}

#[test]
fn metadata_serializer_and_slot_tables_match_authoritative_crates() {
    assert_eq!(SERIALIZER_COUNT, 44);
    assert_eq!(SERIALIZER_COUNT, EntityDataSerializerKind::ALL.len());
    for def in SERIALIZERS {
        let kind = EntityDataSerializerKind::from_id(def.id).expect("serializer kind");
        assert_eq!(kind.id(), def.id);
        assert_eq!(kind as u8, def.id);
    }
    for (local, kind) in [
        (codec::ENTITY_DATA_BYTE, EntityDataSerializerKind::Byte),
        (codec::ENTITY_DATA_INT, EntityDataSerializerKind::Int),
        (codec::ENTITY_DATA_LONG, EntityDataSerializerKind::Long),
        (codec::ENTITY_DATA_FLOAT, EntityDataSerializerKind::Float),
        (codec::ENTITY_DATA_STRING, EntityDataSerializerKind::String),
        (codec::ENTITY_DATA_COMPONENT, EntityDataSerializerKind::Component),
        (
            codec::ENTITY_DATA_OPTIONAL_COMPONENT,
            EntityDataSerializerKind::OptionalComponent,
        ),
        (codec::ENTITY_DATA_ITEM_STACK, EntityDataSerializerKind::ItemStack),
        (codec::ENTITY_DATA_BOOLEAN, EntityDataSerializerKind::Boolean),
    ] {
        assert_eq!(local, kind.id() as i32, "{kind:?}");
    }

    assert_eq!(slots_for(EntityKind::Zombie)[0].id, 0);
    assert_eq!(slots_for(EntityKind::Zombie)[9].serializer, EntityDataSerializerKind::Float);
    assert_eq!(slots_for(EntityKind::Zombie)[15].serializer, EntityDataSerializerKind::Byte);
    assert_eq!(slots_for(EntityKind::Item)[8].serializer, EntityDataSerializerKind::ItemStack);
    assert_eq!(
        slots_for(EntityKind::Player)[2].serializer,
        EntityDataSerializerKind::OptionalComponent
    );
    assert_eq!(slots_for(EntityKind::Player)[3].serializer, EntityDataSerializerKind::Boolean);
    assert_eq!(slots_for(EntityKind::Creeper)[16].serializer, EntityDataSerializerKind::Int);

    for id in 0..ENTITY_COUNT as i32 {
        assert!(validate_entity_type_id(id, None).is_ok());
    }
    for id in [-1, ENTITY_COUNT as i32, 9999] {
        assert!(validate_entity_type_id(id, None).is_err());
        assert!(EntityTypeFacts::from_id(u16::try_from(id).ok().unwrap_or(u16::MAX)).is_none());
    }
}

#[test]
fn entity_frames_are_byte_identical_and_decode_with_authoritative_codec() {
    let health = codec::entity_health_payload(7, 10.0);
    assert_eq!(health, vec![7, 9, 3, 0x41, 0x20, 0x00, 0x00, 0xFF]);
    let decoded = decode_set_entity_data(&health).expect("set_entity_data");
    assert_eq!(decoded.entity_id, 7);
    assert_eq!(decoded.packed_items.len(), 1);
    assert_eq!(decoded.packed_items[0].slot, slots_for(EntityKind::Zombie)[9].id as u8);
    assert_eq!(decoded.packed_items[0].serializer, EntityDataSerializerKind::Float.id());
    assert_eq!(decoded.packed_items[0].value, MetadataValue::Float(10.0));

    let custom_name = codec::entity_custom_name_payload(7, "A");
    assert_eq!(
        custom_name,
        vec![7, 2, 6, 0x01, 0x08, 0x00, 0x01, b'A', 3, 8, 0x01, METADATA_EOF]
    );

    let item = codec::entity_item_payload(7, &player::ItemStack::new(1, 3));
    assert_eq!(item, vec![7, 8, 7, 3, 1, 0, 0, METADATA_EOF]);
    assert_eq!(item[1], slots_for(EntityKind::Item)[8].id as u8);
    assert_eq!(i32::from(item[2]), codec::ENTITY_DATA_ITEM_STACK);

    let ints = codec::set_entity_data_payload(
        7,
        &[
            (6, codec::ENTITY_DATA_INT, codec::entity_data_int_value(5)),
            (128, codec::ENTITY_DATA_INT, codec::entity_data_int_value(5)),
        ],
    );
    assert_eq!(ints, vec![7, 6, 1, 5, 128, 1, 5, METADATA_EOF]);
    let decoded_ints = decode_set_entity_data(&ints).expect("int metadata");
    assert_eq!(decoded_ints.packed_items.len(), 2);
    assert_eq!(decoded_ints.packed_items[0].value, MetadataValue::Int(5));
    assert_eq!(decoded_ints.packed_items[1].slot, 128);
    assert_eq!(decoded_ints.packed_items[1].value, MetadataValue::Int(5));

    let uuid = spawning::NaturalMobStore::stable_uuid(7);
    let add = codec::add_entity_payload(
        7,
        &uuid,
        spawning::ENTITY_COW,
        8.5,
        64.0,
        8.5,
        0.0,
        0.0,
        0.0,
    );
    let authoritative = encode_add_entity(&AddEntityPacket {
        entity_id: 7,
        uuid,
        entity_type_id: EntityKind::Cow.id() as i32,
        x: 8.5,
        y: 64.0,
        z: 8.5,
        movement: LpVec3::default(),
        x_rot: 0,
        y_rot: 0,
        y_head_rot: 0,
        data: 0,
    })
    .expect("authoritative add_entity");
    assert_eq!(add, authoritative);
    assert_eq!(add.len(), 47);
    assert_eq!(add[17], spawning::ENTITY_COW as u8);
    let decoded_add = decode_add_entity(&add).expect("decode add_entity");
    assert_eq!(decoded_add.entity_type_id, spawning::ENTITY_COW);
    assert_eq!(decoded_add.x, 8.5);
    assert_eq!(decoded_add.y, 64.0);

    let mob = spawning::NaturalMob {
        entity_id: 7,
        uuid,
        dimension: "minecraft:overworld".into(),
        entity_type: spawning::ENTITY_COW,
        hostile: false,
        x: 8.5,
        y: 64.0,
        z: 8.5,
        yaw: 0.0,
        pitch: 0.0,
        health: 10.0,
        max_health: 10.0,
        bucket: 0,
    };
    assert_eq!(mob.spawn_frames(), vec![(codec::PACKET_ADD_ENTITY, add), (codec::PACKET_SET_ENTITY_DATA, health)]);
}

#[test]
fn handwritten_durability_stack_and_entity_metadata_constants_match_authoritative_facts() {
    assert_eq!(qexed_play_world::drops::MAX_STACK_COUNT, player::MAX_STACK);
    assert_eq!(
        qexed_play_world::explosions::ENTITY_DATA_BLOCK_STATE as u8,
        EntityDataSerializerKind::BlockState.id()
    );
    assert_eq!(slots_for(EntityKind::Tnt)[9].serializer, EntityDataSerializerKind::BlockState);
    assert_eq!(slots_for(EntityKind::Tnt)[8].serializer, EntityDataSerializerKind::Int);
    assert_eq!(qexed_entity_packet::builtin_entity_type_count(), ENTITY_COUNT);

    let cases = [
        ("wooden_pickaxe", 59),
        ("stone_axe", 131),
        ("iron_shovel", 250),
        ("golden_hoe", 32),
        ("diamond_sword", 1561),
        ("netherite_pickaxe", 2031),
        ("shears", 238),
        ("flint_and_steel", 64),
        ("fishing_rod", 64),
        ("bow", 384),
        ("crossbow", 465),
        ("trident", 250),
        ("elytra", 432),
        ("shield", 336),
        ("brush", 64),
        ("mace", 500),
    ];
    for (name, expected) in cases {
        let kind = ItemKind::from_name(name).expect("item kind");
        assert_eq!(qexed_play_world::durability::tool_max_damage(name), Some(expected));
        assert_eq!(ItemFacts.max_damage(kind), Some(expected as u32), "{name}");
        assert_eq!(ItemFacts.max_stack_size(kind), 1, "{name}");
    }
    for name in ["stone", "diamond", "oak_button"] {
        let kind = ItemKind::from_name(name).expect("item kind");
        assert_eq!(qexed_play_world::durability::tool_max_damage(name), None);
        assert_eq!(ItemFacts.max_damage(kind), None, "{name}");
    }
}

#[test]
fn mob_sound_profiles_match_authoritative_hostile_flag() {
    for id in 0..ENTITY_COUNT as i32 {
        let profile = entity_sounds::mob_sound_profile(id);
        if entity_sounds::has_specific_mob_sound(id) {
            let expected_source = if EntityTypeFacts::from_id(id as u16).is_some_and(EntityTypeFacts::is_hostile) {
                entity_sounds::SOURCE_HOSTILE
            } else {
                entity_sounds::SOURCE_NEUTRAL
            };
            assert_eq!(profile.source, expected_source, "source {id}");
        } else {
            assert_eq!(profile.source, entity_sounds::SOURCE_NEUTRAL);
            assert_eq!(profile.hurt, entity_sounds::SOUND_GENERIC_HURT);
            assert_eq!(profile.death, entity_sounds::SOUND_GENERIC_DEATH);
        }
    }
    assert_eq!(spawning::hurt_sound(spawning::ENTITY_COW), "minecraft:entity.cow.hurt");
    assert_eq!(spawning::death_sound(spawning::ENTITY_ZOMBIE), "minecraft:entity.zombie.death");
    assert_eq!(entity_sounds::mob_sound_profile(spawning::ENTITY_WOLF).volume, 0.4);
    assert_eq!(entity_sounds::mob_sound_profile(spawning::ENTITY_SLIME).volume, 0.8);
    let frame = entity_sounds::mob_hurt_sound_frame(spawning::ENTITY_COW, (8.5, 64.0, 8.5), 42);
    assert_eq!(frame.0, codec::PACKET_SOUND);
    let name = b"minecraft:entity.cow.hurt";
    let mut expected = vec![0x00, name.len() as u8];
    expected.extend_from_slice(name);
    assert!(frame.1.starts_with(&expected));
}
