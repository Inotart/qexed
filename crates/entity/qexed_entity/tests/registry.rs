use std::path::{Path, PathBuf};
use std::process::Command;

use qexed_entity::{
    AI_FLAG_AQUATIC, AI_FLAG_BURN_IN_DAYLIGHT, AI_FLAG_DISPLAY, AI_FLAG_EXPERIENCE_ORB,
    AI_FLAG_HOSTILE, AI_FLAG_ITEM, AI_FLAG_MINECART, AI_FLAG_PROJECTILE, ATTRIBUTE_COUNT,
    ATTRIBUTE_NAMES, AiFlags, AttributeInstance, AttributeKind, AttributeMap, AttributeModifier,
    AttributeOperation, AttributeSentiment, DAMAGE_TYPE_COUNT, DAMAGE_TYPE_NAMES, DamageInstance,
    DamageModifier, DamageResolver, DamageType, ENTITY_COUNT, ENTITY_TYPE_NAMES, EntityFamily,
    EntityKind, EntityMeta, EntityTypeId, MobCategory, NO_UPDATE_INTERVAL, PROTOCOL_VERSION,
    ai_flags, default_attributes, default_attribute_values, family_of, meta, meta_by_id,
    meta_for_id, profile_for,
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

#[test]
fn entity_registry_779_names_and_ids_roundtrip() {
    let path = workspace_root().join("crates/status/qexed_play_world/data/779/entity_types.tsv");
    let text = std::fs::read_to_string(path).expect("entity_types.tsv");
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let id: u16 = cols[0].parse().unwrap();
        let name = cols[1].strip_prefix("minecraft:").unwrap_or(cols[1]);
        rows.push((id, name.to_string()));
    }

    assert_eq!(PROTOCOL_VERSION, 779);
    assert_eq!(ENTITY_COUNT, 163);
    assert_eq!(rows.len(), ENTITY_COUNT);
    assert_eq!(ENTITY_TYPE_NAMES.len(), ENTITY_COUNT);
    assert_eq!(EntityKind::ALL.len(), ENTITY_COUNT);

    let mut seen = std::collections::HashSet::new();
    for (id, name) in &rows {
        assert_eq!(ENTITY_TYPE_NAMES[*id as usize], name.as_str());
        let kind = EntityKind::from_id(*id).expect("id in range");
        assert_eq!(kind.id(), *id);
        assert_eq!(kind.name(), name.as_str());
        assert_eq!(kind.key(), format!("minecraft:{name}"));
        assert_eq!(EntityKind::from_name(name), Some(kind));
        assert_eq!(EntityKind::from_name(&format!("minecraft:{name}")), Some(kind));
        assert_eq!(EntityTypeId::from_id(*id).unwrap().kind(), kind);
        assert_eq!(EntityTypeId::from_kind(kind).id(), *id);
        assert_eq!(u16::from(EntityTypeId::try_from(*id).unwrap()), *id);
        let m = meta(kind);
        assert_eq!(m.kind, kind);
        assert_eq!(m.id.kind(), kind);
        assert_eq!(m.id.id(), *id);
        assert_eq!(m.name(), name.as_str());
        assert_eq!(meta_by_id(m.id).kind, kind);
        assert_eq!(meta_for_id(*id).unwrap().kind, kind);
        assert!(seen.insert(kind));
    }
    assert_eq!(EntityKind::from_id(ENTITY_COUNT as u16), None);
    assert_eq!(EntityTypeId::from_id(ENTITY_COUNT as u16), None);
    assert_eq!(meta_for_id(ENTITY_COUNT as u16), None);
    assert_eq!(EntityKind::from_name("not_an_entity"), None);
}

#[test]
fn entity_kind_discriminant_macros_work() {
    assert!(qexed_entity::is_hostile_kind!(EntityKind::Zombie));
    assert!(!qexed_entity::is_hostile_kind!(EntityKind::Cow));
    assert!(qexed_entity::is_passive_kind!(EntityKind::Pig));
    assert!(qexed_entity::is_aquatic_kind!(EntityKind::Axolotl));
    assert!(qexed_entity::is_aquatic_kind!(EntityKind::Squid));
    assert!(qexed_entity::is_flying_kind!(EntityKind::Ghast));
    assert!(qexed_entity::is_flying_kind!(EntityKind::Parrot));
    assert!(qexed_entity::is_projectile_kind!(EntityKind::Arrow));
    assert!(qexed_entity::is_minecart_kind!(EntityKind::TntMinecart));
    assert!(qexed_entity::is_boat_kind!(EntityKind::OakBoat));
    assert!(qexed_entity::is_item_kind!(EntityKind::Item));
    assert!(qexed_entity::is_experience_orb_kind!(EntityKind::ExperienceOrb));
    assert!(qexed_entity::is_display_kind!(EntityKind::TextDisplay));
    assert!(qexed_entity::is_living_kind!(EntityKind::Player));
    assert!(qexed_entity::is_burn_in_daylight_kind!(EntityKind::Zombie));
    assert!(!qexed_entity::is_burn_in_daylight_kind!(EntityKind::Creeper));

    let zombie = profile_for(EntityKind::Zombie);
    assert!(zombie.is_hostile());
    assert!(zombie.is_living());
    assert!(zombie.is_undead());
    assert_eq!(family_of(EntityKind::Zombie), EntityFamily::Undead);
    assert_eq!(family_of(EntityKind::Arrow), EntityFamily::Projectile);
    assert_eq!(family_of(EntityKind::OakBoat), EntityFamily::Boat);
    assert_eq!(family_of(EntityKind::TextDisplay), EntityFamily::Display);
    assert_eq!(family_of(EntityKind::Item), EntityFamily::Item);
    assert_eq!(family_of(EntityKind::Cow), EntityFamily::Passive);
    assert_eq!(family_of(EntityKind::Marker), EntityFamily::NonLiving);

    assert!(ai_flags(EntityKind::Zombie) & AI_FLAG_HOSTILE != 0);
    assert!(ai_flags(EntityKind::Axolotl) & AI_FLAG_AQUATIC != 0);
    assert!(ai_flags(EntityKind::Arrow) & AI_FLAG_PROJECTILE != 0);
    assert!(!(ai_flags(EntityKind::OakChestBoat) & AI_FLAG_MINECART != 0));
    assert!(ai_flags(EntityKind::TntMinecart) & AI_FLAG_MINECART != 0);
    assert!(ai_flags(EntityKind::Item) & AI_FLAG_ITEM != 0);
    assert!(ai_flags(EntityKind::ExperienceOrb) & AI_FLAG_EXPERIENCE_ORB != 0);
    assert!(ai_flags(EntityKind::BlockDisplay) & AI_FLAG_DISPLAY != 0);
    assert!(AiFlags::from_kind(EntityKind::Zombie).contains(AI_FLAG_BURN_IN_DAYLIGHT));
    assert!(EntityKind::Zombie.meta().burns_in_daylight);
}

#[test]
fn sampled_vanilla_2641_values_are_exact() {
    // (kind, width, height, eye_height, max_health, armor, tracking, fire_immune)
    let samples: &[(EntityKind, f32, f32, f32, f64, f64, u8, bool)] = &[
        (EntityKind::Zombie, 0.6, 1.95, 1.74, 20.0, 2.0, 8, false),
        (EntityKind::Creeper, 0.6, 1.7, 1.445, 20.0, 0.0, 8, false),
        (EntityKind::EnderDragon, 16.0, 8.0, 6.8, 200.0, 0.0, 10, true),
        (EntityKind::Player, 0.6, 1.8, 1.62, 20.0, 0.0, 32, false),
        (EntityKind::Wolf, 0.6, 0.85, 0.68, 8.0, 0.0, 10, false),
        (EntityKind::IronGolem, 1.4, 2.7, 2.295, 100.0, 0.0, 10, false),
        (EntityKind::Bat, 0.5, 0.9, 0.45, 6.0, 0.0, 5, false),
        (EntityKind::Ghast, 4.0, 4.0, 2.6, 10.0, 0.0, 10, true),
        (EntityKind::Enderman, 0.6, 2.9, 2.55, 40.0, 0.0, 8, false),
        (EntityKind::Wither, 0.9, 3.5, 2.975, 300.0, 4.0, 10, true),
        (EntityKind::Axolotl, 0.75, 0.42, 0.2751, 14.0, 0.0, 10, false),
        (EntityKind::Camel, 1.7, 2.375, 2.275, 32.0, 0.0, 10, false),
        (EntityKind::Sniffer, 1.9, 1.75, 1.05, 14.0, 0.0, 10, false),
        (EntityKind::Armadillo, 0.7, 0.65, 0.26, 12.0, 0.0, 10, false),
        (EntityKind::Creaking, 0.9, 2.7, 2.3, 1.0, 0.0, 8, false),
    ];
    for &(kind, w, h, eye, hp, armor, tracking, fire_immune) in samples {
        let m: &EntityMeta = meta(kind);
        assert_eq!(m.width, w, "width {:?}", kind);
        assert_eq!(m.height, h, "height {:?}", kind);
        assert_eq!(m.eye_height, eye, "eye {:?}", kind);
        assert_eq!(m.max_health, hp, "health {:?}", kind);
        assert_eq!(m.tracking_range, tracking, "tracking {:?}", kind);
        assert_eq!(m.client_tracking_range, tracking, "client tracking {:?}", kind);
        assert_eq!(m.fire_immune, fire_immune, "fire {:?}", kind);
        let attrs = default_attributes(kind);
        assert_eq!(attrs.value(AttributeKind::MaxHealth), Some(hp));
        assert_eq!(attrs.value(AttributeKind::Armor), Some(armor));
        assert!(m.has_attributes);
        assert_eq!(m.immune_to, if kind == EntityKind::Wither { "minecraft:wither_immune_to" } else { "minecraft:default_immune_to" });
    }

    // Movement speed exact doubles from DefaultAttributes bytecode.
    let speed = |k| default_attributes(k).base_value(AttributeKind::MovementSpeed).unwrap();
    assert_eq!(speed(EntityKind::Zombie), 0.23000000417232513);
    assert_eq!(speed(EntityKind::Creeper), 0.25);
    assert_eq!(speed(EntityKind::EnderDragon), 0.7);
    assert_eq!(speed(EntityKind::Player), 0.10000000149011612);
    assert_eq!(speed(EntityKind::Wolf), 0.30000001192092896);
    assert_eq!(speed(EntityKind::IronGolem), 0.25);
    assert_eq!(speed(EntityKind::Bat), 0.7);
    assert_eq!(speed(EntityKind::Camel), 0.09000000357627869);
    assert_eq!(speed(EntityKind::Armadillo), 0.14);
    assert_eq!(speed(EntityKind::Creaking), 0.4000000059604645);

    assert_eq!(EntityKind::Zombie.meta().category, MobCategory::Monster);
    assert_eq!(EntityKind::Axolotl.meta().category, MobCategory::Axolotls);
    assert_eq!(EntityKind::Bat.meta().category, MobCategory::Ambient);
    assert_eq!(EntityKind::Player.meta().category, MobCategory::Misc);
    assert_eq!(EntityKind::Player.meta().update_interval, 2);
    assert_eq!(EntityKind::Zombie.meta().update_interval, 1);
    assert_eq!(EntityKind::AreaEffectCloud.meta().update_interval, NO_UPDATE_INTERVAL);
    assert!(!EntityKind::AreaEffectCloud.meta().has_update_interval);
    assert!(EntityKind::Zombie.meta().burns_in_daylight);
    assert!(EntityKind::Skeleton.meta().burns_in_daylight);
    assert!(!(EntityKind::Creeper.meta().burns_in_daylight));
    assert_eq!(EntityKind::SnowGolem.meta().immune_to, "minecraft:snow_golem_immune_to");
}

#[test]
fn attributes_metadata_and_instances_are_exact() {
    assert_eq!(ATTRIBUTE_COUNT, 40);
    assert_eq!(AttributeKind::ALL.len(), 40);
    assert_eq!(ATTRIBUTE_NAMES.len(), 40);
    for kind in AttributeKind::ALL {
        assert_eq!(AttributeKind::from_name(kind.name()), Some(kind));
        assert_eq!(kind.meta().name, kind.name());
        assert!(kind.meta().syncable || !kind.meta().syncable);
    }
    let hp = AttributeKind::MaxHealth;
    assert_eq!(hp.default_value(), 20.0);
    assert_eq!(hp.min_value(), 1.0);
    assert_eq!(hp.max_value(), 1024.0);
    assert!(hp.syncable());
    assert_eq!(AttributeKind::MovementSpeed.default_value(), 0.7);
    assert_eq!(AttributeKind::AttackDamage.default_value(), 2.0);
    assert_eq!(AttributeKind::Armor.max_value(), 30.0);
    assert_eq!(AttributeKind::BurningTime.sentiment(), AttributeSentiment::Negative);
    assert_eq!(AttributeKind::Scale.sentiment(), AttributeSentiment::Neutral);

    let mut inst = AttributeInstance::new(hp);
    assert_eq!(inst.value(), 20.0);
    inst.set_base_value(2000.0);
    // AttributeInstance#setBaseValue stores raw; RangedAttribute#sanitizeValue clamps on getValue.
    assert_eq!(inst.base_value(), 2000.0);
    assert_eq!(inst.value(), 1024.0);
    inst.set_base_value(10.0);
    inst.add_modifier(AttributeModifier::new("add", 4.0, AttributeOperation::AddValue));
    inst.add_modifier(AttributeModifier::new("base", 0.5, AttributeOperation::AddMultipliedBase));
    inst.add_modifier(AttributeModifier::new("total", 0.25, AttributeOperation::AddMultipliedTotal));
    // ((10 + 4) * (1 + 0.5)) * 1.25 = 26.25 (AttributeInstance#calculateValue).
    assert_eq!(inst.raw_value(), 26.25);
    assert_eq!(inst.value(), 26.25);
    assert!(inst.remove_modifier("base"));
    assert_eq!(inst.modifiers().len(), 2);
    inst.clear_modifiers();

    // Non-living entities have no DefaultAttributes supplier.
    assert!(!EntityKind::Item.meta().has_attributes);
    assert!(default_attributes(EntityKind::Item).is_empty());
    assert!(default_attribute_values(EntityKind::Item).is_empty());
    assert_eq!(EntityKind::Zombie.meta().attributes().len(), profile_len(EntityKind::Zombie));

    let zombie = default_attributes(EntityKind::Zombie);
    assert_eq!(zombie.value(AttributeKind::FollowRange), Some(35.0));
    assert_eq!(zombie.value(AttributeKind::AttackDamage), Some(3.0));
    assert_eq!(zombie.value(AttributeKind::StepHeight), Some(0.6));
    let mut map = AttributeMap::new();
    assert!(map.insert(AttributeInstance::with_base(AttributeKind::Armor, 99.0)).is_none());
    assert_eq!(map.value(AttributeKind::Armor), Some(30.0));
    assert!(map.set_base_value(AttributeKind::Armor, 5.0));
    assert_eq!(map.value(AttributeKind::Armor), Some(5.0));
}

const fn profile_len(kind: EntityKind) -> usize {
    default_attribute_values(kind).len()
}

struct HalfDamage;

impl DamageModifier for HalfDamage {
    fn modify_damage(&self, damage: &mut DamageInstance) {
        damage.final_amount *= 0.5;
    }
}

#[test]
fn damage_types_and_modifiers_work() {
    assert_eq!(DAMAGE_TYPE_COUNT, 51);
    assert_eq!(DAMAGE_TYPE_NAMES.len(), 51);
    assert_eq!(DamageType::ALL.len(), 51);
    for t in DamageType::ALL {
        assert_eq!(DamageType::from_name(t.name()), Some(t));
        assert_eq!(t.meta().name, t.name());
        assert_eq!(t.meta().name, DAMAGE_TYPE_NAMES[t.id() as usize]);
        assert_eq!(DamageType::from_name(&format!("minecraft:{}", t.name())), Some(t));
    }
    assert!(DamageType::Arrow.is_projectile());
    assert!(DamageType::InFire.is_fire());
    assert!(DamageType::Fall.is_fall());
    assert!(DamageType::Fall.bypasses_armor());
    assert!(DamageType::OutOfWorld.bypasses_invulnerability());
    assert!(DamageType::Explosion.is_explosion());
    assert!(!DamageType::Drown.is_fire());
    assert_eq!(DamageType::Fall.meta().effects, None);
    assert_eq!(DamageType::Campfire.meta().effects, Some(qexed_entity::DamageEffects::Burning));
    assert_eq!(DamageType::Fall.meta().scaling, qexed_entity::DamageScaling::WhenCausedByLivingNonPlayer);

    let mut resolver = DamageResolver::new();
    resolver.push(HalfDamage);
    let event = DamageInstance::new(DamageType::MobAttack, 10.0).with_attacker(EntityKind::Zombie);
    let out = resolver.resolve(event);
    assert_eq!(out.final_amount, 5.0);
    assert_eq!(out.amount, 10.0);
    assert_eq!(out.attacker, Some(EntityKind::Zombie));
    assert!(!out.cancelled);
}

#[test]
fn generator_check_has_no_drift() {
    let script = workspace_root().join("crates/entity/qexed_entity/tools/gen_entities.py");
    let output = Command::new("python")
        .arg(&script)
        .arg("--check")
        .output()
        .expect("run gen_entities.py --check");
    if !output.status.success() {
        panic!(
            "generator drift: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert!(output.status.success());
}
