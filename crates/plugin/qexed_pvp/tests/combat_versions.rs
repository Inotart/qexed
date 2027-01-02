//! 逐版本黄金向量与配置/hook 顶替验证。
//!
//! 依据：MC Wiki（Damage / Melee_attack / Armor / Armor/Old / Shield / Sword_blocking /
//! Combat#History / Java_Edition_1.9 / Java_Edition_Indev / Java_Edition_Beta）与
//! 26.4.1 字节码（`Player` / `LivingEntity` / `CombatRules` / `BlocksAttacks` / `Attributes`）。

use std::sync::{Arc, Mutex, RwLock};

use qexed_kernel::{EventBus, EventPriority, PluginConfigRead, PluginId};
use qexed_pvp::{
    ArmorEnchantments, AttackDamage, CombatEngine, CombatVersion, ConfigError, DamageEffects,
    DamageType, DefaultPvpHook, PvpHook, PvpHookRegistry, PvpConfig, QexedPvpPlugin,
    UnknownCombatVersion, attack_cooldown_ticks, attack_damage, attack_damage_with_charge,
    block_damage, can_attack, can_special_attack, final_damage, knockback,
    publish_config_save, subscribe_config_read,
};

fn approx(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= 1e-4,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn t01_default_config_is_now_with_strict_version_enum() {
    assert_eq!(CombatVersion::default(), CombatVersion::Now);
    assert_eq!(PvpConfig::default().combat_version, "Now");
    assert_eq!(PvpConfig::default().combat_version(), Ok(CombatVersion::Now));
    assert_eq!(CombatVersion::VALID_KEYS, &["Now", "1.9", "1.8", "Beta 1.8", "Indev"]);
    assert_eq!(attack_cooldown_ticks(CombatVersion::default(), 1.6), 12.5);
}

#[test]
fn t02_unknown_version_is_rejected_with_valid_values_list_and_falls_back_to_now() {
    for bad in ["now", "NOW", "1.9.1", "1.8.9", "beta 1.8", "Alpha", "Classic", "CustomRPG", ""] {
        let json = format!(r#"{{"combat_version":"{bad}"}}"#);
        let err = PvpConfig::from_json(&json).unwrap_err();
        let msg = err.to_string();
        assert_eq!(
            err,
            ConfigError::UnknownCombatVersion(UnknownCombatVersion {
                input: bad.to_string()
            })
        );
        for key in CombatVersion::VALID_KEYS {
            assert!(msg.contains(key), "error must list valid key {key}: {msg}");
        }
        // 安全回退：非法配置不生效，effective_version 返回默认 Now。
        let config = PvpConfig {
            combat_version: bad.to_string(),
            ..PvpConfig::default()
        };
        assert_eq!(config.effective_version(), CombatVersion::Now);
    }
}

#[test]
fn t03_unknown_version_config_read_event_keeps_default_now_and_warns() {
    let events = EventBus::new();
    let shared = Arc::new(RwLock::new(PvpConfig::default()));
    let sub = subscribe_config_read(&events, "qexed.pvp", shared.clone());

    let mut bad = PluginConfigRead {
        plugin_id: "qexed.pvp".to_string(),
        name: "pvp".to_string(),
        content: Some(r#"{"combat_version":"UnknownVersion"}"#.to_string()),
        error: None,
    };
    assert_eq!(events.publish_to_plugin("qexed.pvp", &mut bad), 1);
    assert_eq!(shared.read().unwrap().combat_version, "Now");
    assert_eq!(shared.read().unwrap().combat_version(), Ok(CombatVersion::Now));

    // 有效版本热更新后再推非法值，也不覆盖上一份有效配置。
    let mut good = PluginConfigRead {
        plugin_id: "qexed.pvp".to_string(),
        name: "pvp".to_string(),
        content: Some(r#"{"combat_version":"1.8"}"#.to_string()),
        error: None,
    };
    events.publish_to_plugin("qexed.pvp", &mut good);
    assert_eq!(shared.read().unwrap().combat_version(), Ok(CombatVersion::V18));
    events.publish_to_plugin("qexed.pvp", &mut bad);
    assert_eq!(shared.read().unwrap().combat_version, "1.8");

    assert!(events.unsubscribe(sub));
}

#[test]
fn t04_now_attack_cooldown_matches_26_4_1_bytecode_20_over_speed() {
    approx(attack_cooldown_ticks(CombatVersion::Now, 4.0), 5.0);
    approx(attack_cooldown_ticks(CombatVersion::Now, 1.6), 12.5); // 剑 1.6 → 0.625s
    approx(attack_cooldown_ticks(CombatVersion::Now, 1.2), 20.0 / 1.2); // 镐
    approx(attack_cooldown_ticks(CombatVersion::Now, 0.8), 25.0); // 木/石斧
    approx(attack_cooldown_ticks(CombatVersion::Now, 0.6), 20.0 / 0.6); // 钉锤
    approx(attack_cooldown_ticks(CombatVersion::V19, 1.6), 12.5);
}

#[test]
fn t05_legacy_versions_have_no_attack_cooldown() {
    for version in [CombatVersion::V18, CombatVersion::Beta18, CombatVersion::Indev] {
        approx(attack_cooldown_ticks(version, 1.6), 0.0);
        approx(attack_cooldown_ticks(version, 0.0), 0.0);
        assert!(can_attack(version, 999.0));
        assert!(can_special_attack(version, 0.0));
    }
    assert!(can_attack(CombatVersion::Now, 0.0));
    assert!(!can_attack(CombatVersion::Now, 0.1));
    assert!(!can_attack(CombatVersion::Now, f32::NAN));
    assert!(can_special_attack(CombatVersion::Now, 0.95));
    assert!(!can_special_attack(CombatVersion::Now, 0.9));
    assert!(can_special_attack(CombatVersion::V19, 0.848));
    assert!(!can_special_attack(CombatVersion::V19, 0.847));
}

#[test]
fn t06_now_damage_critical_strength_weakness_and_sweeping_anchors() {
    // 钻石剑 7.0（含裸手 1.0）+ 暴击 1.5× = 10.5；无 Sweeping Edge 时横扫 1.0。
    assert_eq!(
        attack_damage(CombatVersion::Now, 7.0, 0, 0, true, 0),
        AttackDamage { primary: 10.5, sweep: 1.0 }
    );
    // 力量 II +6、虚弱 I -4。
    assert_eq!(
        attack_damage(CombatVersion::Now, 7.0, 2, 0, true, 3),
        AttackDamage { primary: 19.5, sweep: 10.75 } // 1 + 0.75 * 13
    );
    approx(attack_damage(CombatVersion::Now, 7.0, 0, 1, false, 0).primary, 3.0);
    // 下界合金剑 8.0 + 力量 I(+3) → 11.0，暴击 16.5（Wiki Sword 表）。
    approx(attack_damage(CombatVersion::Now, 8.0, 1, 0, true, 0).primary, 16.5);
    // Sweeping Edge I / II / III 比例 0.5 / 2/3 / 0.75（基础伤害 4.0 木剑）。
    approx(attack_damage(CombatVersion::Now, 4.0, 0, 0, false, 1).sweep, 3.0);
    approx(attack_damage(CombatVersion::Now, 4.0, 0, 0, false, 2).sweep, 1.0 + 8.0 / 3.0);
    approx(attack_damage(CombatVersion::Now, 4.0, 0, 0, false, 3).sweep, 4.0);
}

#[test]
fn t07_26_4_1_bytecode_charge_formula_and_strong_attack_gate() {
    // baseDamageScaleFactor = 0.2 + 0.8*p²；附魔增伤乘 p；强攻击门控 p > 0.9。
    let weak = attack_damage_with_charge(CombatVersion::Now, 7.0, 0, 0, true, 3, 0.5, 2.0);
    approx(weak.primary, 7.0 * (0.2 + 0.8 * 0.25) + 2.0 * 0.5); // 3.8
    approx(weak.sweep, (1.0 + 0.75 * (7.0 * 0.4) + 2.0) * 0.5); // 2.55

    let strong = attack_damage_with_charge(CombatVersion::Now, 7.0, 0, 0, true, 3, 0.95, 0.0);
    let scaled = 7.0 * (0.2 + 0.8 * 0.95 * 0.95);
    approx(strong.primary, scaled * 1.5); // 9.681
    approx(strong.sweep, (1.0 + 0.75 * scaled) * 0.95); // 5.548475

    // 1.9 的 84.8% 门槛同时允许暴击。
    let v19 = attack_damage_with_charge(CombatVersion::V19, 6.0, 0, 0, true, 0, 0.85, 0.0);
    approx(v19.primary, 6.0 * (0.2 + 0.8 * 0.85 * 0.85) * 1.5);
    assert_eq!(CombatEngine::attack_damage(CombatVersion::Now, 6.0, 0, 0, false, 0), attack_damage(CombatVersion::Now, 6.0, 0, 0, false, 0));
}

#[test]
fn t08_legacy_fixed_weapon_damage_jump_crit_and_no_sweep() {
    // 1.8 固定武器表：木 4、铁 6、钻石 7，跳落暴击 +50%，无横扫。
    assert_eq!(attack_damage(CombatVersion::V18, 4.0, 0, 0, false, 3), AttackDamage { primary: 4.0, sweep: 0.0 });
    assert_eq!(attack_damage(CombatVersion::V18, 4.0, 0, 0, true, 3), AttackDamage { primary: 6.0, sweep: 0.0 });
    approx(attack_damage(CombatVersion::V18, 7.0, 0, 0, true, 0).primary, 10.5);
    approx(attack_damage(CombatVersion::V18, 6.0, 2, 1, false, 0).primary, 8.0);

    // Beta 1.8（无药水效果，按 1.8 稳定版 +50% 暴击口径）；Indev 无暴击/无横扫。
    assert_eq!(attack_damage(CombatVersion::Beta18, 4.0, 3, 0, true, 2).primary, 6.0);
    assert_eq!(attack_damage(CombatVersion::Indev, 4.0, 0, 0, true, 0).primary, 4.0);
}

#[test]
fn t09_shield_vs_sword_block_per_version() {
    let melee = DamageType::player_attack();
    let fall = DamageType::fall();
    let bypass = DamageType::bypasses_all();

    approx(block_damage(CombatVersion::Now, melee, true, false), 0.0);
    approx(block_damage(CombatVersion::Now, DamageType::explosion(), true, false), 0.0);
    approx(block_damage(CombatVersion::Now, fall, true, false), 1.0);
    approx(block_damage(CombatVersion::Now, melee, false, true), 1.0); // 剑格挡已移除
    approx(block_damage(CombatVersion::Now, bypass, true, false), 1.0);
    approx(block_damage(CombatVersion::V19, melee, true, false), 0.0);

    approx(block_damage(CombatVersion::V18, melee, false, true), 0.5);
    approx(block_damage(CombatVersion::V18, DamageType::projectile(), false, true), 0.5);
    approx(block_damage(CombatVersion::V18, melee, true, false), 1.0); // 1.9 前无盾牌
    approx(block_damage(CombatVersion::Beta18, melee, false, true), 0.5);
    approx(block_damage(CombatVersion::Indev, melee, false, true), 1.0); // Indev 无剑格挡
    assert_eq!(qexed_pvp::shield_disable_ticks(CombatVersion::Now, true), 100);
    assert_eq!(qexed_pvp::shield_disable_ticks(CombatVersion::V18, true), 0);
}

#[test]
fn t10_knockback_charge_and_enchantment_per_version() {
    // 26.4.1: (attack_knockback + 2*level)/2 = level，冲刺击退 +0.5（p > 0.9）。
    approx(knockback(CombatVersion::Now, 1.0, 2), 2.5);
    approx(knockback(CombatVersion::Now, 0.5, 2), 2.0);
    approx(knockback(CombatVersion::Now, 1.0, 0), 0.5);
    approx(knockback(CombatVersion::V19, 0.848, 1), 1.5);
    approx(knockback(CombatVersion::V19, 0.847, 1), 1.0);
    // 旧战斗固定击退，不随充能变化；附魔仅 1.0+ 引入。
    approx(knockback(CombatVersion::V18, 0.0, 2), 1.4);
    approx(knockback(CombatVersion::V18, 1.0, 2), 1.4);
    approx(knockback(CombatVersion::Beta18, 1.0, 2), 0.4);
    approx(knockback(CombatVersion::Indev, 1.0, 2), 0.4);
}

#[test]
fn t11_now_final_damage_matches_combatrules_armor_anchors() {
    let none = ArmorEnchantments::default();
    let effects = DamageEffects::default();
    let melee = DamageType::player_attack();
    // 钻石套 20 护甲 / 8 韧性，10 点伤害 → 16% 减伤 → 8.4。
    approx(final_damage(CombatVersion::Now, melee, 10.0, 20.0, 8.0, none, effects), 8.4);
    // 同套上限 80% 减伤（低伤害时达到），下限 16%（高伤害时）。
    approx(final_damage(CombatVersion::Now, melee, 1.0, 20.0, 8.0, none, effects), 0.84);
    approx(final_damage(CombatVersion::Now, melee, 64.0, 20.0, 8.0, none, effects), 64.0 * 0.84);
    // 铁套 15 护甲 / 0 韧性：最小减伤 12%。
    approx(final_damage(CombatVersion::Now, melee, 10.0, 15.0, 0.0, none, effects), 8.8);
    // 下界合金套 20 护甲 / 12 韧性，80 点伤害才触及 16% 下限。
    approx(final_damage(CombatVersion::Now, melee, 20.0, 20.0, 12.0, none, effects), 20.0 * (1.0 - 4.0 / 25.0));
    // 1.9 与 Now 共享 CombatRules 护甲曲线。
    approx(final_damage(CombatVersion::V19, melee, 10.0, 20.0, 8.0, none, effects), 8.4);
    // 魔法伤害绕过护甲。
    approx(final_damage(CombatVersion::Now, DamageType::magic(), 10.0, 20.0, 8.0, none, effects), 10.0);
}

#[test]
fn t12_now_protection_resistance_and_absorption_chain() {
    let melee = DamageType::player_attack();
    let eff = DamageEffects::default();
    // 保护 IV ×4 = 16 级 → 16*4% = 64% 减伤。
    let prot = ArmorEnchantments { protection: 16, ..ArmorEnchantments::default() };
    approx(final_damage(CombatVersion::Now, melee, 10.0, 0.0, 0.0, prot, eff), 3.6);
    // 抗性 I 再减 20%。
    let with_res = DamageEffects { resistance: 1, ..DamageEffects::default() };
    approx(final_damage(CombatVersion::Now, melee, 10.0, 0.0, 0.0, prot, with_res), 2.88);
    // 吸收值先扣。
    let with_abs = DamageEffects { resistance: 1, absorption: 1.0, ..DamageEffects::default() };
    approx(final_damage(CombatVersion::Now, melee, 10.0, 0.0, 0.0, prot, with_abs), 1.88);
    // 火焰保护 IV ×2 对燃烧伤害（bypasses_armor）：护甲无效，专精减伤 64%。
    let fire = DamageType::fire();
    let fp = ArmorEnchantments { fire_protection: 8, ..ArmorEnchantments::default() };
    approx(final_damage(CombatVersion::Now, fire, 10.0, 20.0, 8.0, fp, eff), 3.6);
    // 熔岩/岩浆块/烈焰弹：护甲生效，保护与火焰保护叠加。
    let lava = DamageType { bypasses_armor: false, ..DamageType::fire() };
    approx(final_damage(CombatVersion::Now, lava, 10.0, 20.0, 8.0, fp, eff), 8.4 * 0.36);
    // bypasses_effects 跳过保护与抗性。
    let bypass_effects = DamageType { bypasses_effects: true, ..DamageType::player_attack() };
    approx(final_damage(CombatVersion::Now, bypass_effects, 10.0, 0.0, 0.0, prot, with_res), 10.0);
}

#[test]
fn t13_legacy_armor_epf_and_pre_1_0_durability_formula() {
    let melee = DamageType::player_attack();
    let eff = DamageEffects::default();
    let none = ArmorEnchantments::default();
    // 1.8：每点护甲 4%，满 20 点 = 80% 减伤。
    approx(final_damage(CombatVersion::V18, melee, 10.0, 20.0, 0.0, none, eff), 2.0);
    // 1.8 保护 IV：EPF = floor((6+16)*0.75/3) = 5；期望随机 0.75 → ceil(3.75)=4 → 16%。
    let prot4 = ArmorEnchantments { protection: 4, ..ArmorEnchantments::default() };
    approx(final_damage(CombatVersion::V18, melee, 10.0, 0.0, 0.0, prot4, eff), 8.4);
    // Beta 1.8 / Indev：早期护甲耐久衰减公式 1 - 0.04 * armor * durability_ratio。
    let half = DamageEffects { armor_durability_ratio: 0.5, ..DamageEffects::default() };
    approx(final_damage(CombatVersion::Beta18, melee, 10.0, 20.0, 0.0, prot4, half), 6.0);
    approx(final_damage(CombatVersion::Indev, melee, 10.0, 20.0, 0.0, prot4, eff), 2.0);
    let broken = DamageEffects { armor_durability_ratio: 0.0, ..DamageEffects::default() };
    approx(final_damage(CombatVersion::Beta18, melee, 10.0, 20.0, 0.0, none, broken), 10.0);
}

#[test]
fn t14_default_hook_config_switches_take_effect_without_reregister() {
    let config = Arc::new(RwLock::new(PvpConfig::default()));
    let hook = DefaultPvpHook::new(config.clone());
    assert_eq!(hook.combat_version(), CombatVersion::Now);
    assert_eq!(hook.attack_damage(7.0, 0, 0, true, 3).sweep, 6.25);
    approx(hook.block_damage(DamageType::player_attack(), true, false), 0.0);
    assert!(!hook.can_attack(5.0));

    // 通过共享句柄热更新（核心 PluginConfigRead 的语义）。
    *config.write().unwrap() = PvpConfig {
        combat_version: "1.8".to_string(),
        enable_sweeping: false,
        enable_shield: false,
        enable_critical: false,
        legacy_click_attack: true,
    };
    assert_eq!(hook.combat_version(), CombatVersion::V18);
    assert_eq!(hook.attack_damage(7.0, 0, 0, true, 3), AttackDamage { primary: 7.0, sweep: 0.0 });
    approx(hook.block_damage(DamageType::player_attack(), false, true), 0.5);
    approx(hook.block_damage(DamageType::player_attack(), true, false), 1.0);
    assert!(hook.can_attack(5.0));
}

#[derive(Debug)]
struct CustomPvpHook {
    cooldown: f32,
    damage: f32,
    knockback: f32,
    block: f32,
}

impl PvpHook for CustomPvpHook {
    fn combat_version(&self) -> CombatVersion {
        CombatVersion::V18
    }
    fn version_name(&self) -> String {
        "custom.pvp".to_string()
    }
    fn attack_cooldown_ticks(&self, _attack_speed: f32) -> f32 {
        self.cooldown
    }
    fn attack_damage(
        &self,
        _base: f32,
        _strength: i32,
        _weakness: i32,
        _crit: bool,
        _sweeping: u32,
    ) -> AttackDamage {
        AttackDamage { primary: self.damage, sweep: 0.0 }
    }
    fn knockback(&self, _charge: f32, _enchantment: u32) -> f32 {
        self.knockback
    }
    fn block_damage(&self, _source: DamageType, _shield: bool, _sword_block: bool) -> f32 {
        self.block
    }
}

#[test]
fn t15_hook_override_short_circuits_default_and_restores_on_unregister() {
    let registry = PvpHookRegistry::default();
    let default = Arc::new(DefaultPvpHook::new(Arc::new(RwLock::new(PvpConfig::default()))));
    registry.register_default(PluginId::new("qexed.pvp"), default);
    assert_eq!(registry.active_provider().unwrap().as_str(), "qexed.pvp");
    assert!(!registry.is_overridden());
    approx(registry.attack_damage(7.0, 0, 0, false, 0).primary, 7.0);
    approx(registry.attack_cooldown_ticks(1.6), 12.5);

    let custom = Arc::new(CustomPvpHook {
        cooldown: 3.0,
        damage: 42.0,
        knockback: 9.0,
        block: 0.25,
    });
    let custom_id = PluginId::new("third.party.pvp");
    registry.register(custom_id.clone(), custom);
    assert!(registry.is_overridden());
    assert_eq!(registry.active_provider(), Some(custom_id.clone()));
    assert_eq!(registry.active_version_name(), "custom.pvp");
    approx(registry.attack_cooldown_ticks(1.6), 3.0);
    approx(registry.attack_damage(7.0, 0, 0, false, 0).primary, 42.0);
    approx(registry.knockback(1.0, 0), 9.0);
    approx(registry.block_damage(DamageType::player_attack(), true, true), 0.25);

    // 卸载第三方后默认实现自动恢复（无需重启）。
    assert!(registry.unregister(&custom_id));
    assert!(!registry.is_overridden());
    assert_eq!(registry.active_provider().unwrap().as_str(), "qexed.pvp");
    approx(registry.attack_damage(7.0, 0, 0, false, 0).primary, 7.0);
    approx(registry.attack_cooldown_ticks(1.6), 12.5);
}

#[test]
fn t16_hook_priority_ordering_and_empty_registry_fallback() {
    let registry = PvpHookRegistry::default();
    assert_eq!(registry.active_version(), CombatVersion::Now);
    assert_eq!(registry.active_provider(), None);
    approx(registry.attack_damage(7.0, 0, 0, false, 0).primary, 7.0);

    let low = Arc::new(CustomPvpHook { cooldown: 1.0, damage: 11.0, knockback: 1.0, block: 1.0 });
    let high = Arc::new(CustomPvpHook { cooldown: 2.0, damage: 22.0, knockback: 2.0, block: 1.0 });
    let low_id = PluginId::new("low.pvp");
    let high_id = PluginId::new("high.pvp");
    registry.register_with_priority(low_id.clone(), 0, low.clone());
    registry.register_with_priority(high_id.clone(), 10, high);
    assert_eq!(registry.active_provider(), Some(high_id.clone()));
    approx(registry.attack_damage(0.0, 0, 0, false, 0).primary, 22.0);
    // 同优先级后注册优先。
    registry.register_with_priority(low_id.clone(), 10, low);
    assert_eq!(registry.active_provider(), Some(low_id.clone()));
    approx(registry.attack_damage(0.0, 0, 0, false, 0).primary, 11.0);
    registry.clear();
    assert_eq!(registry.hook_count(), 0);
    assert_eq!(registry.active_provider(), None);
}

#[test]
fn t17_plugin_config_save_round_trip_and_live_version_switch() {
    let events = EventBus::new();
    let config = Arc::new(RwLock::new(PvpConfig::default()));
    let sub = subscribe_config_read(&events, "qexed.pvp", config.clone());
    let seen: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let seen_clone = seen.clone();
    let _save_sub = events.subscribe::<qexed_kernel::PluginConfigSave, _>(
        EventPriority::Normal,
        move |event| {
            *seen_clone.lock().unwrap_or_else(|err| err.into_inner()) =
                Some(event.content.clone());
        },
    );

    let target = PvpConfig {
        combat_version: "Beta 1.8".to_string(),
        enable_sweeping: false,
        enable_shield: false,
        enable_critical: true,
        legacy_click_attack: true,
    };
    publish_config_save(&events, "qexed.pvp", &target);
    let json = seen.lock().unwrap_or_else(|err| err.into_inner()).take().unwrap();
    // 核心回执 PluginConfigRead 后热更新生效。
    let mut read = PluginConfigRead {
        plugin_id: "qexed.pvp".to_string(),
        name: "pvp".to_string(),
        content: Some(json),
        error: None,
    };
    events.publish_to_plugin("qexed.pvp", &mut read);
    assert_eq!(config.read().unwrap().combat_version(), Ok(CombatVersion::Beta18));
    assert_eq!(QexedPvpPlugin::manifest().provides.services, vec!["qexed:pvp_hook"]);
    assert!(events.unsubscribe(sub));
}

#[test]
fn t18_invalid_inputs_are_clamped_and_never_panic_or_produce_nan() {
    for version in CombatVersion::VALID_KEYS.iter().map(|k| CombatVersion::parse(k).unwrap()) {
        let ticks = attack_cooldown_ticks(version, f32::NAN);
        assert!(ticks.is_finite() && ticks >= 0.0);
        assert!(attack_cooldown_ticks(version, -5.0).is_finite());
        assert!(attack_cooldown_ticks(version, f32::INFINITY).is_finite());

        let dmg = attack_damage_with_charge(version, f32::NAN, i32::MIN, i32::MAX, true, u32::MAX, f32::NAN, f32::INFINITY);
        assert!(dmg.primary.is_finite() && dmg.primary >= 0.0);
        assert!(dmg.sweep.is_finite() && dmg.sweep >= 0.0);

        let kb = knockback(version, f32::NAN, u32::MAX);
        assert!(kb.is_finite() && kb >= 0.0);

        let final_dmg = final_damage(
            version,
            DamageType::player_attack(),
            f32::NAN,
            f32::INFINITY,
            -100.0,
            ArmorEnchantments { protection: u32::MAX, ..ArmorEnchantments::default() },
            DamageEffects { resistance: i32::MIN, absorption: f32::NAN, armor_durability_ratio: f32::NAN },
        );
        assert!(final_dmg.is_finite() && final_dmg >= 0.0);
        assert_eq!(final_damage(version, DamageType::player_attack(), -10.0, 0.0, 0.0, ArmorEnchantments::default(), DamageEffects::default()), 0.0);
    }
}
