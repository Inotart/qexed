use qexed_entity::{
    AttributeInstance, AttributeKind, AttributeMap, AttributeModifier, AttributeModifierScope,
    AttributeOperation, BLOCK_STATE_CARRIERS, COMBAT_ARMOR_PROTECTION_DIVIDER,
    COMBAT_BASE_ARMOR_TOUGHNESS, COMBAT_MAX_ARMOR, COMBAT_MIN_ARMOR_RATIO, DamageCalculationInput,
    DamageSource, DamageType, ENTITY_BASE_SLOTS, EntityDataSerializerKind, EntityFamily,
    EntityKind, EntityMeta, EntityRuntime, EntityTickContext, EquipmentSlot, LIVING_ENTITY_SLOTS,
    MOB_SLOTS, MetadataEntry, MetadataError, MetadataValue, MoveMode, RESISTANCE_BASE,
    SimpleEntityRuntime, SpawnReason, SpawnRequest, Vec3, VecMetadataWriter, compute_damage,
    damage_after_armor_absorb, damage_after_magic_absorb, encode_entry, meta, resistance_factor,
    slots_for,
};

fn near(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() < 1e-5
}

#[test]
fn representative_entities_match_generated_registry_and_default_attributes() {
    // (kind, id, category, width, height, eye_height, max_health, speed, armor, summonable, rideable, carries_block_state, family)
    let cases: &[(
        EntityKind,
        u16,
        qexed_entity::MobCategory,
        f32,
        f32,
        f32,
        f64,
        f64,
        f64,
        bool,
        bool,
        bool,
        EntityFamily,
    )] = &[
        (EntityKind::Player, 161, qexed_entity::MobCategory::Misc, 0.6, 1.8, 1.62, 20.0, 0.10000000149011612, 0.0, false, false, false, EntityFamily::Player),
        (EntityKind::Zombie, 156, qexed_entity::MobCategory::Monster, 0.6, 1.95, 1.74, 20.0, 0.23000000417232513, 2.0, true, false, false, EntityFamily::Undead),
        (EntityKind::Creeper, 32, qexed_entity::MobCategory::Monster, 0.6, 1.7, 1.445, 20.0, 0.25, 0.0, true, false, false, EntityFamily::Hostile),
        (EntityKind::Enderman, 42, qexed_entity::MobCategory::Monster, 0.6, 2.9, 2.55, 40.0, 0.30000001192092896, 0.0, true, false, false, EntityFamily::Hostile),
        (EntityKind::Wither, 151, qexed_entity::MobCategory::Monster, 0.9, 3.5, 2.975, 300.0, 0.6000000238418579, 4.0, true, false, false, EntityFamily::Boss),
        (EntityKind::EnderDragon, 44, qexed_entity::MobCategory::Monster, 16.0, 8.0, 6.8, 200.0, 0.7, 0.0, true, false, false, EntityFamily::Boss),
        (EntityKind::Villager, 145, qexed_entity::MobCategory::Misc, 0.6, 1.95, 1.62, 20.0, 0.5, 0.0, true, false, false, EntityFamily::Passive),
        (EntityKind::Item, 74, qexed_entity::MobCategory::Misc, 0.25, 0.25, 0.2125, 0.0, 0.0, 0.0, true, false, false, EntityFamily::Item),
        (EntityKind::Tnt, 138, qexed_entity::MobCategory::Misc, 0.98, 0.98, 0.15, 0.0, 0.0, 0.0, true, false, true, EntityFamily::NonLiving),
        (EntityKind::ArmorStand, 5, qexed_entity::MobCategory::Misc, 0.5, 1.975, 1.7775, 20.0, 0.7, 0.0, true, false, false, EntityFamily::Passive),
        (EntityKind::Horse, 68, qexed_entity::MobCategory::Creature, 1.3964844, 1.6, 1.52, 53.0, 0.22499999403953552, 0.0, true, true, false, EntityFamily::Mount),
        (EntityKind::FallingBlock, 52, qexed_entity::MobCategory::Misc, 0.98, 0.98, 0.833, 0.0, 0.0, 0.0, true, false, true, EntityFamily::NonLiving),
        (EntityKind::IronGolem, 73, qexed_entity::MobCategory::Misc, 1.4, 2.7, 2.295, 100.0, 0.25, 0.0, true, false, false, EntityFamily::Passive),
        (EntityKind::Armadillo, 4, qexed_entity::MobCategory::Creature, 0.7, 0.65, 0.26, 12.0, 0.14, 0.0, true, false, false, EntityFamily::Passive),
    ];

    for &(kind, id, category, width, height, eye, hp, speed, armor, summon, rideable, block_state, family) in cases {
        let facts = qexed_entity::EntityTypeFacts::new(kind);
        let m: &EntityMeta = meta(kind);
        assert_eq!(facts.id(), id, "{kind:?} id");
        assert_eq!(facts.type_id().id(), id, "{kind:?} type_id");
        assert_eq!(EntityKind::from_id(id), Some(kind), "{kind:?} from_id");
        assert_eq!(facts.name(), kind.name());
        assert_eq!(facts.key(), format!("minecraft:{}", kind.name()));
        assert_eq!(facts.spawn_group(), category, "{kind:?} category");
        assert_eq!(facts.dimensions().width, width, "{kind:?} width");
        assert_eq!(facts.height(), height, "{kind:?} height");
        assert_eq!(facts.eye_height(), eye, "{kind:?} eye");
        assert_eq!(facts.max_health(), hp, "{kind:?} max_health");
        assert_eq!(facts.is_summonable(), summon, "{kind:?} summonable");
        assert_eq!(facts.is_rideable(), rideable, "{kind:?} rideable");
        assert_eq!(facts.carries_block_state(), block_state, "{kind:?} block state");
        assert_eq!(facts.family(), family, "{kind:?} family");
        assert_eq!(m.max_health, hp);
        assert_eq!(facts.speed(), (speed > 0.0).then_some(speed), "{kind:?} speed");
        assert_eq!(facts.armor(), (hp > 0.0).then_some(armor), "{kind:?} armor");
        assert_eq!(facts.has_attributes(), hp > 0.0);
        assert_eq!(facts.default_attributes().is_empty(), hp == 0.0);

        // Every exact generated DefaultAttributes value must appear in the composed map.
        let composed = facts.default_attributes();
        for &(attr, value) in facts.exact_attribute_entries() {
            assert_eq!(composed.base_value(attr), Some(value), "{kind:?} {attr:?}");
            let m = attr.meta();
            let expected = if value.is_nan() { m.min } else { value.clamp(m.min, m.max) };
            assert_eq!(composed.value(attr), Some(expected), "{kind:?} {attr:?} sanitized");
        }
    }

    assert_eq!(BLOCK_STATE_CARRIERS, [EntityKind::BlockDisplay, EntityKind::FallingBlock, EntityKind::Tnt]);
    assert!(!qexed_entity::EntityTypeFacts::new(EntityKind::Player).is_summonable());
}

#[test]
fn attribute_modifier_golden_vectors_follow_bytecode_order() {
    let op = AttributeOperation::from_name;
    assert_eq!(op("add_value"), Some(AttributeOperation::AddValue));
    assert_eq!(op("add_multiplied_base"), Some(AttributeOperation::AddMultipliedBase));
    assert_eq!(op("add_multiplied_total"), Some(AttributeOperation::AddMultipliedTotal));
    assert_eq!(AttributeOperation::AddValue.id(), 0);
    assert_eq!(AttributeOperation::AddMultipliedBase.id(), 1);
    assert_eq!(AttributeOperation::AddMultipliedTotal.id(), 2);

    // ADD_VALUE only: ((10 + 4 - 2)) = 12
    let mut inst = AttributeInstance::with_base(AttributeKind::MaxHealth, 10.0);
    inst.add_modifier(AttributeModifier::new("a", 4.0, AttributeOperation::AddValue));
    inst.add_modifier(AttributeModifier::new("b", -2.0, AttributeOperation::AddValue));
    assert_eq!(inst.raw_value(), 12.0);
    assert_eq!(inst.value(), 12.0);

    // ADD_MULTIPLIED_BASE only: 10 * (1 + 0.5 + 0.25) = 17.5
    let mut inst = AttributeInstance::with_base(AttributeKind::MaxHealth, 10.0);
    inst.add_modifier(AttributeModifier::new("a", 0.5, AttributeOperation::AddMultipliedBase));
    inst.add_modifier(AttributeModifier::new("b", 0.25, AttributeOperation::AddMultipliedBase));
    assert_eq!(inst.value(), 17.5);

    // ADD_MULTIPLIED_TOTAL only: 10 * 1.5 * 1.25 = 18.75
    let mut inst = AttributeInstance::with_base(AttributeKind::MaxHealth, 10.0);
    inst.add_modifier(AttributeModifier::new("a", 0.5, AttributeOperation::AddMultipliedTotal));
    inst.add_modifier(AttributeModifier::new("b", 0.25, AttributeOperation::AddMultipliedTotal));
    assert_eq!(inst.value(), 18.75);

    // All three operations (AttributeInstance#calculateValue golden vector):
    // ((10 + 4) * (1 + 0.5)) * (1 + 0.25) = 26.25
    let mut inst = AttributeInstance::with_base(AttributeKind::MaxHealth, 10.0);
    inst.add_modifier(AttributeModifier::new("total", 0.25, AttributeOperation::AddMultipliedTotal));
    inst.add_modifier(AttributeModifier::new("base", 0.5, AttributeOperation::AddMultipliedBase));
    inst.add_modifier(AttributeModifier::new("add", 4.0, AttributeOperation::AddValue));
    assert_eq!(inst.modifiers_by_operation(AttributeOperation::AddValue).len(), 1);
    assert_eq!(inst.value(), 26.25);

    // Clamping happens only at the end (RangedAttribute#sanitizeValue).
    inst.set_base_value(2000.0);
    assert_eq!(inst.base_value(), 2000.0);
    assert!(inst.raw_value() > 1024.0);
    assert_eq!(inst.value(), 1024.0);
    inst.set_base_value(f64::NAN);
    assert_eq!(inst.value(), AttributeKind::MaxHealth.min_value()); // NaN -> minValue

    // Real Zombie default attributes + permanent/transient scopes.
    let mut attrs: AttributeMap = qexed_entity::default_attributes(EntityKind::Zombie);
    assert_eq!(attrs.value(AttributeKind::Armor), Some(2.0));
    assert_eq!(attrs.value(AttributeKind::AttackDamage), Some(3.0));
    assert_eq!(attrs.value(AttributeKind::FollowRange), Some(35.0));
    let zombie_armor = attrs.get_mut(AttributeKind::Armor).unwrap();
    zombie_armor.add_or_replace_permanent_modifier(AttributeModifier::new(
        "permanent", 0.5, AttributeOperation::AddMultipliedBase,
    ));
    zombie_armor.add_or_update_transient_modifier(AttributeModifier::new(
        "permanent", 99.0, AttributeOperation::AddValue,
    ));
    assert_eq!(zombie_armor.permanent_modifiers().len(), 1);
    assert_eq!(zombie_armor.transient_modifiers().len(), 0);
    assert_eq!(zombie_armor.value(), 3.0); // 2 * (1 + 0.5)
    assert!(zombie_armor.has_modifier("permanent"));
    assert!(zombie_armor.remove_modifier("permanent"));
    assert_eq!(zombie_armor.value(), 2.0);

    let mut copy = AttributeInstance::new(AttributeKind::Armor);
    copy.replace_from(attrs.get(AttributeKind::Armor).unwrap());
    assert_eq!(copy.base_value(), 2.0);
    assert_eq!(AttributeModifierScope::Permanent, AttributeModifierScope::Permanent);
}

#[test]
fn combat_rules_armor_and_magic_golden_vectors() {
    assert_eq!(COMBAT_BASE_ARMOR_TOUGHNESS, 2.0);
    assert_eq!(COMBAT_ARMOR_PROTECTION_DIVIDER, 25.0);
    assert_eq!(COMBAT_MAX_ARMOR, 20.0);
    assert_eq!(COMBAT_MIN_ARMOR_RATIO, 0.2);

    // CombatRules.getDamageAfterAbsorb: f = 2 + armor/4, g = clamp(d - d/f, 0.2*d, 20)
    assert_eq!(damage_after_armor_absorb(10.0, 0.0, 0.0), 8.0);
    assert!(near(damage_after_armor_absorb(10.0, 20.0, 0.0), 6.571_429));
    assert!(near(damage_after_armor_absorb(10.0, 30.0, 20.0), 6.421_052));
    assert!(near(damage_after_armor_absorb(100.0, 0.0, 0.0), 20.0)); // g capped at 20
    assert!(near(damage_after_armor_absorb(1.0, 0.0, 0.0), 0.98)); // g >= 0.2 * damage
    // 26.4.1 bytecode does not read toughness inside getDamageAfterAbsorb.
    assert_eq!(damage_after_armor_absorb(10.0, 20.0, 0.0), damage_after_armor_absorb(10.0, 20.0, 20.0));

    // CombatRules.getDamageAfterMagicAbsorb: clamp(protection, 0, 20) / 25
    assert!(near(damage_after_magic_absorb(10.0, 20.0), 2.0));
    assert!(near(damage_after_magic_absorb(10.0, 10.0), 6.0));
    assert!(near(damage_after_magic_absorb(10.0, 30.0), 2.0));
    assert_eq!(damage_after_magic_absorb(10.0, -5.0), 10.0);
    assert_eq!(RESISTANCE_BASE, 25.0);
    assert_eq!(resistance_factor(0), 0.8);
    assert_eq!(resistance_factor(1), 0.6);

    // Full LivingEntity#actuallyHurt order: armor -> resistance -> enchantment protection -> absorption.
    let input = DamageCalculationInput::new(DamageSource::new(DamageType::PlayerAttack), 10.0)
        .with_armor(0.0, 0.0)
        .with_absorption(1.0)
        .with_protection(10.0)
        .with_resistance(0);
    let calc = compute_damage(&input);
    assert_eq!(calc.after_armor, 8.0);
    assert!(near(calc.after_magic, 3.84)); // 8 * 0.8 * (1 - 10/25)
    assert!(near(calc.absorbed_by_absorption, 1.0));
    assert!(near(calc.health_damage, 2.84));
    assert_eq!(calc.remaining_absorption, 0.0);

    // BYPASSES_ARMOR (fall) skips armor entirely.
    let fall = DamageCalculationInput::new(DamageSource::new(DamageType::Fall), 10.0)
        .with_armor(30.0, 20.0);
    assert_eq!(compute_damage(&fall).after_armor, 10.0);

    // BYPASSES_EFFECTS (starve) skips both resistance and enchantment protection.
    let starve = DamageCalculationInput::new(DamageSource::new(DamageType::Starve), 10.0)
        .with_absorption(0.0)
        .with_protection(20.0)
        .with_resistance(3);
    assert_eq!(compute_damage(&starve).after_magic, 10.0);

    // hurtServer sanitization of NaN / infinite / negative amounts.
    assert_eq!(compute_damage(&DamageCalculationInput::new(DamageSource::new(DamageType::Magic), -5.0)).after_armor, 0.0);
    assert_eq!(compute_damage(&DamageCalculationInput::new(DamageSource::new(DamageType::Magic), f32::NAN)).after_armor, f32::MAX);
    assert_eq!(compute_damage(&DamageCalculationInput::new(DamageSource::new(DamageType::Magic), f32::INFINITY)).after_armor, f32::MAX);
}

#[test]
fn damage_source_queries_align_with_2641_tags() {
    let arrow = DamageSource::new(DamageType::Arrow).with_attacker(EntityKind::Skeleton);
    assert!(arrow.is_projectile());
    assert!(arrow.always_kills_armor_stands());
    assert!(arrow.cannot_hurt_perching_ender_dragon());
    assert!(!arrow.bypasses_armor());
    assert!(arrow.is_direct()); // with_attacker sets both causing and direct
    assert_eq!(arrow.food_exhaustion(), 0.1);
    assert!(arrow.scales_with_difficulty()); // living non-player attacker

    let fire = DamageSource::new(DamageType::InFire);
    assert!(fire.is_fire());
    assert!(fire.ignites_armor_stands());
    assert!(!fire.bypasses_armor());
    assert!(fire.is_direct());
    assert!(!fire.scales_with_difficulty());

    let player_hit = DamageSource::new(DamageType::PlayerAttack).with_attacker(EntityKind::Player);
    assert!(player_hit.is_player_attack());
    assert!(player_hit.can_break_armor_stand());
    assert!(!player_hit.scales_with_difficulty()); // player attacker excluded

    let indirect = DamageSource::new(DamageType::IndirectMagic)
        .with_attacker(EntityKind::Zombie)
        .with_direct_attacker(EntityKind::Arrow);
    assert!(indirect.bypasses_armor());
    assert!(indirect.witch_resistant_to());
    assert!(!indirect.is_direct());
    assert_eq!(indirect.causing_entity(), Some(EntityKind::Zombie));
    assert_eq!(indirect.direct_entity(), Some(EntityKind::Arrow));
    assert_eq!(indirect.source_position(), None);
    assert!(indirect.with_position(1.0, 2.0, 3.0).source_position().is_some());

    assert!(DamageSource::new(DamageType::Fall).bypasses_armor());
    assert!(DamageSource::new(DamageType::Fall).is_fall());
    assert!(DamageSource::new(DamageType::OutOfWorld).bypasses_invulnerability());
    assert!(DamageSource::new(DamageType::SonicBoom).bypasses_enchantments());
    assert!(DamageSource::new(DamageType::Drown).is_drowning());
    assert!(DamageSource::new(DamageType::Freeze).is_freezing());
    assert!(DamageSource::new(DamageType::LightningBolt).is_lightning());
    assert!(DamageSource::new(DamageType::Explosion).is_explosion());
    assert!(DamageSource::new(DamageType::Drown).wither_immune_to());
    assert!(DamageSource::new(DamageType::MaceSmash).is_mace_smash());
    assert_eq!(DamageSource::new(DamageType::GenericKill).meta().name, "generic_kill");
}

#[test]
fn equipment_slot_layout_matches_equipment_slot_clinit() {
    assert_eq!(EquipmentSlot::ALL.len(), 8);
    assert_eq!(EquipmentSlot::NO_COUNT_LIMIT, 0);
    assert_eq!(EquipmentSlot::by_name("mainhand"), Some(EquipmentSlot::Mainhand));
    assert_eq!(EquipmentSlot::by_name("saddle"), Some(EquipmentSlot::Saddle));
    assert_eq!(EquipmentSlot::by_name("unknown"), None);
    assert_eq!(EquipmentSlot::Head.index(), 3);
    assert_eq!(EquipmentSlot::Head.id(), 4);
    assert_eq!(EquipmentSlot::Offhand.count_limit(), 5);
    assert_eq!(EquipmentSlot::Mainhand.count_limit(), 0);
    assert_eq!(EquipmentSlot::Body.id(), 6);
    assert_eq!(EquipmentSlot::Saddle.id(), 7);
    assert!(EquipmentSlot::Chest.is_armor());
    assert!(EquipmentSlot::Body.is_armor());
    assert!(!EquipmentSlot::Saddle.is_armor());
    assert!(!EquipmentSlot::Saddle.can_increase_experience());
    assert!(EquipmentSlot::Mainhand.can_increase_experience());
    assert_eq!(EquipmentSlot::Legs.serialized_name(), "legs");
    assert_eq!(EquipmentSlot::Legs.ordinal(), 3);
}

#[test]
fn metadata_slots_and_encoder_match_779_accessors() {
    assert_eq!(ENTITY_BASE_SLOTS.len(), 8);
    assert_eq!(ENTITY_BASE_SLOTS[0].id, 0);
    assert_eq!(ENTITY_BASE_SLOTS[0].field, "DATA_SHARED_FLAGS_ID");
    assert_eq!(ENTITY_BASE_SLOTS[6].serializer, EntityDataSerializerKind::Pose);
    assert_eq!(LIVING_ENTITY_SLOTS[0].id, 8);
    assert_eq!(LIVING_ENTITY_SLOTS[1].id, 9);
    assert_eq!(LIVING_ENTITY_SLOTS[1].field, "DATA_HEALTH_ID");
    assert_eq!(MOB_SLOTS[0].id, 15);
    assert_eq!(EntityDataSerializerKind::ALL.len(), 44);
    assert_eq!(EntityDataSerializerKind::from_id(20), Some(EntityDataSerializerKind::Pose));
    assert_eq!(EntityDataSerializerKind::from_id(44), None);

    assert_eq!(slots_for(EntityKind::Player).len(), 21);
    assert_eq!(slots_for(EntityKind::Creeper).len(), 19);
    assert_eq!(slots_for(EntityKind::Creeper)[16].field, "DATA_SWELL_DIR");
    assert_eq!(slots_for(EntityKind::Enderman)[16].serializer, EntityDataSerializerKind::OptionalBlockState);
    assert_eq!(slots_for(EntityKind::Wither)[19].field, "DATA_ID_INV");
    assert_eq!(slots_for(EntityKind::EnderDragon)[16].field, "DATA_PHASE");
    assert_eq!(slots_for(EntityKind::Villager)[19].serializer, EntityDataSerializerKind::VillagerData);
    assert_eq!(slots_for(EntityKind::ArmorStand)[15].field, "DATA_CLIENT_FLAGS");
    assert_eq!(slots_for(EntityKind::Horse)[19].field, "DATA_ID_TYPE_VARIANT");
    assert_eq!(slots_for(EntityKind::Item)[8].serializer, EntityDataSerializerKind::ItemStack);
    assert_eq!(slots_for(EntityKind::Tnt)[9].serializer, EntityDataSerializerKind::BlockState);

    let mut writer = VecMetadataWriter::new();
    let health = MetadataEntry::new(9, MetadataValue::Float(20.0));
    assert!(health.validate_against(LIVING_ENTITY_SLOTS[1]).is_ok());
    encode_entry(&mut writer, &health).unwrap();
    // slot=9 (VarInt 9), serializer=Float id 3 (VarInt 3), 20.0f little endian
    assert_eq!(writer.bytes, [9, 3, 0, 0, 160, 65]);

    let mut bad = VecMetadataWriter::new();
    assert_eq!(
        encode_entry(&mut bad, &MetadataEntry::new(255, MetadataValue::Byte(0))),
        Err(MetadataError::SlotOutOfRange(255))
    );
    assert_eq!(
        health.validate_against(ENTITY_BASE_SLOTS[0]),
        Err(MetadataError::SlotOutOfRange(9))
    );
    assert_eq!(
        health.validate_against(qexed_entity::MetadataSlot {
            id: 9,
            owner: "Test",
            field: "DATA_TEST",
            serializer: EntityDataSerializerKind::Int,
        }),
        Err(MetadataError::SerializerMismatch(9))
    );
}

#[test]
fn runtime_interface_calls_do_not_panic() {
    let kinds = [
        EntityKind::Player,
        EntityKind::Zombie,
        EntityKind::Creeper,
        EntityKind::Enderman,
        EntityKind::Wither,
        EntityKind::EnderDragon,
        EntityKind::Villager,
        EntityKind::ArmorStand,
        EntityKind::Horse,
        EntityKind::Item,
        EntityKind::Tnt,
    ];

    for (index, kind) in kinds.into_iter().enumerate() {
        let request = SpawnRequest::new(kind, Vec3::new(1.0, 64.0, -2.0), SpawnReason::Command);
        let mut entity = SimpleEntityRuntime::spawn(request, index as u32 + 1);
        assert_eq!(entity.kind(), kind);
        assert_eq!(entity.entity_id(), index as u32 + 1);
        assert_eq!(entity.position(), Vec3::new(1.0, 64.0, -2.0));
        assert_eq!(entity.velocity(), Vec3::ZERO);
        assert_eq!(entity.attributes().is_empty(), !entity.facts().has_attributes());
        assert!(!entity.is_dead());
        assert_eq!(entity.tick_count(), 0);

        let ctx = EntityTickContext { tick: 42, on_ground: true, health: entity.health() };
        entity.tick(&ctx);
        assert_eq!(entity.tick_count(), 42);
        assert!(entity.on_ground());

        entity.move_by(Vec3::new(0.5, -0.25, 2.0), MoveMode::SelfMovement);
        assert_eq!(entity.position(), Vec3::new(1.5, 63.75, 0.0));
        assert_eq!(entity.velocity(), Vec3::new(0.5, -0.25, 2.0));
        assert!(MoveMode::Player.is_server_and_client_simulated());
        assert!(!MoveMode::Piston.is_server_and_client_simulated());

        let snapshot = entity.metadata_snapshot();
        assert!(!snapshot.is_empty());
        assert_eq!(snapshot[0].slot, 0);
        if entity.facts().has_attributes() {
            let health_entry = snapshot.iter().find(|e| e.slot == 9).unwrap();
            assert_eq!(*health_entry, MetadataEntry::new(9, MetadataValue::Float(entity.health())));
            let source = DamageSource::new(DamageType::PlayerAttack).with_attacker(EntityKind::Player);
            let dealt = entity.damage(&source, 5.0).unwrap();
            assert!(dealt >= 0.0);
            assert!(entity.health() <= entity.facts().max_health() as f32);
            let updated = entity.metadata_snapshot();
            assert_eq!(updated.iter().find(|e| e.slot == 9).unwrap().value, MetadataValue::Float(entity.health()));
            // Lethal damage must not underflow health.
            let _ = entity.damage(&source, 100_000.0);
            assert_eq!(entity.health(), 0.0);
            assert!(entity.is_dead());
        } else {
            let source = DamageSource::new(DamageType::PlayerAttack);
            assert_eq!(entity.damage(&source, 5.0), Err(qexed_entity::EntityRuntimeError::NonLiving));
        }
    }

    assert_eq!(SpawnReason::ALL.len(), 19);
    assert_eq!(SpawnReason::from_name("TRIAL_SPAWNER"), Some(SpawnReason::TrialSpawner));
    assert_eq!(SpawnReason::Command.name(), "COMMAND");
    assert_eq!(MoveMode::ALL.len(), 5);
    assert_eq!(MoveMode::ShulkerBox.name(), "SHULKER_BOX");
}
