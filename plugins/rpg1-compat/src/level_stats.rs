//! `level_stats`：等级→属性/伤害缩放公式、饥饿池与食物/弓箭联动。
//!
//! 与 Java 原版一致，`player.enabled=false`（rpg1 实际配置）时玩家 MAX_HEALTH/ATTACK_DAMAGE
//! 由 Limiter 单写，本模块只输出饥饿池 KV、怪物属性与弓箭伤害补偿。
//! 宿主 `ExternalEvent` 缺少 `FoodLevelChange`/`PlayerItemConsume`/`EntityDeath`，
//! 食物联动通过 `qexed:level_stats_food` 入站消息驱动，击杀经验缩放以纯函数形式提供。

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use qexed_plugin_api::{ExternalAction, ExternalEvent, ExternalPlayer};

use crate::config::{Config, LootBand, META_NAMESPACE_STATS, MobProfile, ScaleCurve};
use crate::kv::{kv_int, kv_opt};
use crate::entity_model;
use crate::runtime::{EntityAttrs, Runtime, Target, parse_command};

pub const FOOD_CHANNEL: &str = "qexed:level_stats_food";
pub const HUNGER_POOL_KEY: &str = "hunger_pool";
pub const VANILLA_HUNGER: i64 = 20;
const EPS: f64 = 1e-6;

#[derive(Debug, Clone, Default)]
pub struct LevelStatsState {
    pub pools: BTreeMap<String, i32>,
    pub orig_hp: BTreeMap<String, f64>,
    pub orig_atk: BTreeMap<String, f64>,
    pub attrs: BTreeMap<String, EntityAttrs>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoodOutcome {
    pub pool: i32,
    pub food: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MobAttrs {
    pub max_health: f32,
    pub health: Option<f32>,
    pub attack_damage: f32,
    pub armor: f32,
    pub heal_to_max: bool,
    pub keep_health_ratio: bool,
    pub custom_level: Option<i32>,
}

impl LevelStatsState {
    pub fn clear_caches(&mut self) {
        self.orig_hp.clear();
        self.orig_atk.clear();
    }

    pub fn get_pool(&self, uuid: &str) -> i32 {
        self.pools.get(uuid).copied().unwrap_or(0).max(0)
    }

    pub fn set_pool(&mut self, uuid: &str, value: i32, actions: &mut Vec<ExternalAction>) {
        let pool = value.max(0);
        self.pools.insert(uuid.to_string(), pool);
        actions.push(ExternalAction::SetPlayerMeta {
            player_uuid: uuid.to_string(),
            namespace: META_NAMESPACE_STATS.into(),
            key: HUNGER_POOL_KEY.into(),
            value: kv_opt(kv_int(i64::from(pool))),
        });
    }
}

// ---------------- 纯公式（对齐 Java LevelStatsPlugin / LootTable） ----------------

#[must_use]
pub fn max_health(level: i32, cfg: &Config) -> f64 {
    let c = cfg.level_stats.player_max_health;
    (c.base + c.per_level * (level.max(1) - 1) as f64).min(c.max)
}

#[must_use]
pub fn max_hunger(level: i32, cfg: &Config) -> i64 {
    let c = cfg.level_stats.player_hunger;
    (c.base + c.per_level * (level.max(1) - 1) as i64).min(c.max)
}

#[must_use]
pub fn attack_damage(level: i32, cfg: &Config) -> f64 {
    let c = cfg.level_stats.player_attack_damage;
    (c.base + c.per_level * (level.max(1) - 1) as f64).min(c.max)
}

#[must_use]
pub fn mob_scale_health(level: i32, base: f64, cfg: &Config) -> f64 {
    let s = cfg.level_stats.mob_scale_hp;
    let mult = (1.0 + s.per_level * (level.max(1) - 1) as f64).min(s.max_multiplier);
    (base * mult).max(1.0)
}

#[must_use]
pub fn mob_scale_attack(level: i32, base: f64, cfg: &Config) -> f64 {
    let s = cfg.level_stats.mob_scale_atk;
    let mult = (1.0 + s.per_level * (level.max(1) - 1) as f64).min(s.max_multiplier);
    (base * mult).max(0.5)
}

#[must_use]
pub fn grow(base: f64, level: i32, scale: ScaleCurve) -> f64 {
    let step = scale.per_level.max(0.0);
    let cap = scale.max_multiplier.max(1.0);
    (base * (1.0 + step * (level.max(1) - 1) as f64).min(cap)).max(1.0)
}

#[must_use]
pub fn enemy_armor(base: f64, level: i32, cfg: &Config) -> f64 {
    if !cfg.level_stats.mob_armor_enabled {
        return 0.0;
    }
    let s = cfg.level_stats.mob_scale_armor;
    (base + s.max_multiplier.min(s.per_level * (level.max(1) - 1) as f64)).max(0.0)
}

#[must_use]
pub fn bow_bonus(player_attack: f64, cfg: &Config) -> f64 {
    if !cfg.level_stats.bow_enabled || !cfg.level_stats.bow_use_attack_attribute {
        return 0.0;
    }
    (player_attack - cfg.level_stats.bow_base_attack).max(0.0)
}

#[must_use]
pub fn scaled_exp(base_exp: i32, level: i32, cfg: &Config) -> i32 {
    let s = &cfg.level_stats;
    if !s.exp_enabled || level <= 1 || base_exp <= 0 {
        return base_exp;
    }
    let mult = (s.exp_base_multiplier + s.exp_per_level * (level - 1) as f64).min(s.exp_max_multiplier);
    if mult <= 1.0 {
        return base_exp;
    }
    (base_exp as f64 * mult).round() as i32
}

/// Java `onFood`：仅处理下降、目标 < 20、池 > 0；消耗 1 点池顶住食物。
#[must_use]
pub fn on_food_change(
    level: i32,
    current_food: i64,
    target_food: i64,
    pool: i32,
    cfg: &Config,
) -> Option<FoodOutcome> {
    let bonus = max_hunger(level, cfg) - VANILLA_HUNGER;
    if bonus <= 0
        || target_food >= current_food
        || target_food >= VANILLA_HUNGER
        || pool <= 0
    {
        return None;
    }
    Some(FoodOutcome {
        pool: pool - 1,
        food: VANILLA_HUNGER,
    })
}

/// Java `onConsume`：仅在食物已满且池未满时 +1。
#[must_use]
pub fn on_consume(level: i32, current_food: i64, pool: i32, cfg: &Config) -> Option<FoodOutcome> {
    let bonus = max_hunger(level, cfg) - VANILLA_HUNGER;
    if bonus <= 0 || current_food < VANILLA_HUNGER || i64::from(pool) >= bonus {
        return None;
    }
    Some(FoodOutcome {
        pool: pool + 1,
        food: current_food,
    })
}

/// 常见原版实体默认属性（`MAX_HEALTH`, `ATTACK_DAMAGE`, `ARMOR`）；
/// 宿主 `registry.rs` 暂无默认属性表，未知类型回退 Java `defaultAttribute` 的兜底值。
#[must_use]
pub fn default_entity_attributes(entity_type: &str) -> (f64, f64, f64) {
    let key = entity_type.rsplit(':').next().unwrap_or(entity_type);
    match key {
        "zombie" | "husk" | "drowned" | "zombie_villager" | "skeleton" | "stray" => (20.0, 2.0, 0.0),
        "creeper" | "spider" | "cave_spider" | "enderman" | "slime" | "magma_cube" => (20.0, 2.0, 0.0),
        "wither_skeleton" | "pillager" | "vindicator" | "evoker" | "ravager" => (20.0, 2.0, 0.0),
        "iron_golem" => (100.0, 5.0, 0.0),
        "warden" => (500.0, 6.0, 0.0),
        "wither" => (300.0, 5.0, 0.0),
        "ender_dragon" => (200.0, 6.0, 0.0),
        "armor_stand" | "item_frame" | "painting" => (1.0, 0.0, 0.0),
        _ => (20.0, 2.0, 0.0),
    }
}

fn is_dummy(target: &Target, model_state: &entity_model::EntityModelState) -> bool {
    model_state
        .models
        .get(&target.id)
        .and_then(|m| m.model_id.as_deref())
        .is_some_and(|id| id == "qexed:dummy" || id == "dummy")
}

#[must_use]
pub fn custom_model(
    target: &Target,
    model_state: &entity_model::EntityModelState,
    cfg: &Config,
) -> Option<String> {
    let id = target.id.as_str();
    let raw = if target.is_player {
        None
    } else {
        Some(target.display_name.as_str())
    };
    let type_short = target.entity_type.rsplit(':').next().unwrap_or(&target.entity_type);
    let guard = model_state
        .models
        .get(id)
        .and_then(|m| m.model_id.as_deref())
        == Some("qexed:holy_guard")
        || type_short == "holy_guard";
    if guard {
        return Some("holy_guard".into());
    }
    let model = model_state.get_model(cfg, id, raw)?;
    let short = model.strip_prefix("qexed:").unwrap_or(&model);
    if short == "dummy" || short == "holy_guard" {
        return None;
    }
    Some(short.to_string())
}

/// Java `applyMob` / `applyCustomMob` 的纯计算部分。
#[must_use]
pub fn apply_mob(
    target: &Target,
    level: i32,
    level_state: &LevelStatsState,
    model_state: &entity_model::EntityModelState,
    cfg: &Config,
) -> Option<MobAttrs> {
    let s = &cfg.level_stats;
    if !s.mob_enabled || target.is_player {
        return None;
    }
    let type_upper = target.entity_type.to_uppercase();
    if s.mob_ignore_types.iter().any(|ignored| ignored.eq_ignore_ascii_case(&type_upper)) {
        return None;
    }
    let current = level_state.attrs.get(&target.id);
    let (default_hp, default_atk, default_armor) = default_entity_attributes(&target.entity_type);
    let orig_hp = level_state
        .orig_hp
        .get(&target.entity_type)
        .copied()
        .unwrap_or(default_hp);
    let orig_atk = level_state
        .orig_atk
        .get(&target.entity_type)
        .copied()
        .unwrap_or(default_atk);
    let lv = level.max(1);
    let mut attrs = MobAttrs {
        max_health: 20.0,
        health: None,
        attack_damage: 2.0,
        armor: 0.0,
        heal_to_max: false,
        keep_health_ratio: false,
        custom_level: None,
    };

    // 训练假人（模型标记 qexed:dummy）：血量/护甲写死。
    if is_dummy(target, model_state) {
        attrs.max_health = s.mob_dummy_max_health as f32;
        attrs.armor = s.mob_dummy_armor as f32;
        attrs.health = current.map(|c| c.health.min(attrs.max_health));
        return Some(attrs);
    }

    if let Some(model) = custom_model(target, model_state, cfg) {
        let profile: MobProfile = s
            .mob_custom_profiles
            .get(&model.to_lowercase())
            .cloned()
            .unwrap_or_default();
        let base_hp = profile.health.unwrap_or(orig_hp);
        let base_damage = profile.damage.unwrap_or(orig_atk);
        let base_armor = profile.armor.unwrap_or(default_armor).max(0.0);
        attrs.max_health = grow(base_hp, lv, s.mob_custom_scale_hp) as f32;
        attrs.attack_damage = grow(base_damage, lv, s.mob_custom_scale_atk) as f32;
        attrs.armor = enemy_armor(base_armor, lv, cfg) as f32;
        attrs.keep_health_ratio = true;
        attrs.custom_level = Some(lv);
        return Some(attrs);
    }

    let hp = if s.mob_health_mode == "scale" {
        mob_scale_health(lv, orig_hp, cfg)
    } else if s.mob_use_player_formula {
        max_health(lv, cfg)
    } else {
        (s.mob_max_health.base + s.mob_max_health.per_level * (lv - 1) as f64).min(s.mob_max_health.max)
    };
    let atk = if s.mob_attack_mode == "scale" {
        mob_scale_attack(lv, orig_atk, cfg)
    } else if s.mob_use_player_formula {
        attack_damage(lv, cfg)
    } else {
        (s.mob_attack_damage.base + s.mob_attack_damage.per_level * (lv - 1) as f64)
            .min(s.mob_attack_damage.max)
    };
    attrs.max_health = hp.max(1.0) as f32;
    attrs.attack_damage = atk.max(0.5) as f32;
    attrs.armor = enemy_armor(default_armor, lv, cfg) as f32;
    attrs.heal_to_max = current.is_none_or(|c| (c.max_health - attrs.max_health).abs() > f32::EPSILON);
    Some(attrs)
}

#[must_use]
pub fn loot_band_for(level: i32, cfg: &Config) -> Option<&LootBand> {
    let s = &cfg.level_stats;
    if !s.loot_enabled {
        return None;
    }
    s.loot_tables
        .iter()
        .find(|band| level >= band.min_level as i32 && level <= band.max_level as i32)
}

fn next_random(state: &mut u64) -> f64 {
    // xorshift64*，仅用于掉落表概率/数量，避免引入 rand 依赖。
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    let v = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
    (v >> 11) as f64 / ((1u64 << 53) as f64)
}

fn random_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
        | 1
}

#[must_use]
pub fn roll_loot_with<F>(band: &LootBand, stack_count: i32, cfg: &Config, mut rnd: F) -> Vec<(String, i32)>
where
    F: FnMut() -> f64,
{
    let mul = if cfg.level_stats.loot_multiply_by_stack {
        stack_count.max(1)
    } else {
        1
    };
    let mut out = Vec::new();
    for drop in &band.drops {
        if drop.chance < 1.0 && rnd() > drop.chance {
            continue;
        }
        let span = (drop.max - drop.min + 1).max(1);
        let roll = (rnd() * span as f64) as i64;
        let amount = (drop.min + roll) * i64::from(mul);
        let mut remaining = amount.max(0);
        while remaining > 0 {
            let take = remaining.min(64);
            out.push((drop.item.clone(), take as i32));
            remaining -= take;
        }
    }
    out
}

#[must_use]
pub fn roll_loot(band: &LootBand, stack_count: i32, cfg: &Config) -> Vec<(String, i32)> {
    let mut seed = random_seed();
    roll_loot_with(band, stack_count, cfg, || next_random(&mut seed))
}

fn emit_mob_attrs(actions: &mut Vec<ExternalAction>, target: &Target, attrs: &MobAttrs) {
    actions.push(ExternalAction::SetEntityAttributes {
        entity_uuid: target.id.clone(),
        max_health: Some(attrs.max_health),
        health: attrs.health,
        attack_damage: Some(attrs.attack_damage),
        armor: Some(attrs.armor),
        heal_to_max: attrs.heal_to_max,
        keep_health_ratio: attrs.keep_health_ratio,
    });
    if let Some(level) = attrs.custom_level {
        actions.push(ExternalAction::SetEntityMeta {
            entity_uuid: target.id.clone(),
            namespace: "qexed".into(),
            key: "custom_mob_level".into(),
            value: kv_opt(kv_int(i64::from(level))),
        });
    }
}

fn refresh_player(runtime: &mut Runtime, player: &ExternalPlayer, actions: &mut Vec<ExternalAction>) {
    let target = Target::from_player(player);
    let level = runtime
        .entity_level
        .get_level(&runtime.config, &target);
    if runtime.config.level_stats.player_enabled {
        let want_hp = max_health(level, &runtime.config) as f32;
        let want_atk = attack_damage(level, &runtime.config) as f32;
        let current = runtime.level_stats.attrs.get(&target.id);
        let old_max = current.map(|c| c.max_health).unwrap_or(20.0);
        let ratio = if old_max > 0.0 {
            current.map(|c| c.health).unwrap_or(20.0) / old_max
        } else {
            1.0
        };
        let should_update = current.is_none_or(|c| {
            (c.max_health - want_hp).abs() > EPS as f32
                || (c.attack_damage - want_atk).abs() > EPS as f32
        });
        runtime.level_stats.attrs.insert(
            target.id.clone(),
            EntityAttrs {
                max_health: want_hp,
                health: want_hp.min((want_hp * ratio.min(1.0)).max(1.0)),
                attack_damage: want_atk,
                armor: 0.0,
            },
        );
        if should_update {
            actions.push(ExternalAction::SetPlayerAttributes {
                player_uuid: target.id.clone(),
                max_health: Some(want_hp),
                attack_damage: Some(want_atk),
                health: None,
                keep_health_ratio: true,
            });
        }
    }
    // 饥饿池 KV 与 player.enabled 无关，始终与等级同步。
    let pool = runtime.level_stats.get_pool(&player.uuid);
    let bonus = (max_hunger(level, &runtime.config) - VANILLA_HUNGER).max(0) as i32;
    if pool > bonus {
        runtime.level_stats.set_pool(&player.uuid, bonus, actions);
    } else {
        actions.push(ExternalAction::SetPlayerMeta {
            player_uuid: player.uuid.clone(),
            namespace: META_NAMESPACE_STATS.into(),
            key: HUNGER_POOL_KEY.into(),
            value: kv_opt(kv_int(i64::from(pool))),
        });
    }
}

fn apply_mob_for_target(runtime: &mut Runtime, target: &Target, actions: &mut Vec<ExternalAction>) {
    let level = runtime.entity_level.get_level(&runtime.config, target);
    if let Some(attrs) = apply_mob(
        target,
        level,
        &runtime.level_stats,
        &runtime.entity_model,
        &runtime.config,
    ) {
        runtime.level_stats.attrs.insert(
            target.id.clone(),
            EntityAttrs {
                max_health: attrs.max_health,
                health: attrs.health.unwrap_or(attrs.max_health),
                attack_damage: attrs.attack_damage,
                armor: attrs.armor,
            },
        );
        emit_mob_attrs(actions, target, &attrs);
    }
}

pub fn handle(runtime: &mut Runtime, event: &ExternalEvent, actions: &mut Vec<ExternalAction>) {
    // 等级变化联动（entity_level 在同一批次中先写入 pending_level_changes）。
    let changes = runtime.pending_level_changes.clone();
    for change in &changes {
        if change.is_player
            && let Some(player) = runtime.online.get(&change.id).cloned()
        {
            refresh_player(runtime, &player, actions);
        }
    }

    match event {
        ExternalEvent::PlayerJoin { player } => {
            runtime.online.insert(player.uuid.clone(), player.clone());
            refresh_player(runtime, player, actions);
        }
        ExternalEvent::PlayerTick { tick, player } => {
            runtime.online.insert(player.uuid.clone(), player.clone());
            if *tick > 0 && tick % 20 == 0 {
                refresh_player(runtime, player, actions);
            }
        }
        ExternalEvent::PlayerAttack {
            player,
            target,
            target_entity_id,
            damage,
            weapon_item,
            ..
        } => {
            let lv = runtime.entity_level.get_level(&runtime.config, &Target::from_player(player));
            let player_atk = attack_damage(lv, &runtime.config);
            let bonus = bow_bonus(player_atk, &runtime.config);
            let is_bow = weapon_item.to_ascii_lowercase().contains("bow")
                || weapon_item.to_ascii_lowercase().contains("crossbow");
            if bonus > 0.0 && is_bow {
                actions.push(ExternalAction::EntityAttackResult {
                    entity_id: *target_entity_id,
                    cancel: false,
                    damage: Some(damage + bonus as f32),
                    knockback: None,
                    fire_ticks: None,
                });
            }
            let target_id = runtime
                .last_target
                .get(&player.uuid)
                .cloned()
                .unwrap_or_else(|| target.clone());
            if let Some(entity) = runtime.known_entities.get(&target_id).cloned() {
                apply_mob_for_target(runtime, &entity, actions);
            }
        }
        ExternalEvent::NpcInteract { key, .. } => {
            if let Some(entity) = runtime.known_entities.get(key).cloned() {
                apply_mob_for_target(runtime, &entity, actions);
            }
        }
        ExternalEvent::PluginMessage { player, channel, data } => {
            if channel == FOOD_CHANNEL
                && let Ok(value) = serde_json::from_slice::<serde_json::Value>(data)
            {
                let level = runtime
                    .entity_level
                    .get_level(&runtime.config, &Target::from_player(player));
                let pool = runtime.level_stats.get_pool(&player.uuid);
                let current_food = value.get("food").and_then(serde_json::Value::as_i64).unwrap_or(VANILLA_HUNGER);
                let consume = value.get("consume").and_then(serde_json::Value::as_bool).unwrap_or(false);
                let outcome = if consume {
                    on_consume(level, current_food, pool, &runtime.config)
                } else {
                    let target_food = value
                        .get("target_food")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(current_food - 1);
                    on_food_change(level, current_food, target_food, pool, &runtime.config)
                };
                if let Some(outcome) = outcome {
                    runtime.level_stats.set_pool(&player.uuid, outcome.pool, actions);
                }
            }
        }
        ExternalEvent::Command { player, command } => {
            let (name, args) = parse_command(command);
            if !matches!(name.as_str(), "levelstats" | "lstats") {
                return;
            }
            handle_command(runtime, player, &args, actions);
        }
        _ => {}
    }

    // 非玩家等级变化：套用怪物属性。
    let changes = runtime.pending_level_changes.clone();
    for change in &changes {
        if !change.is_player
            && let Some(entity) = runtime.known_entities.get(&change.id).cloned()
        {
            apply_mob_for_target(runtime, &entity, actions);
        }
    }
}

fn handle_command(
    runtime: &mut Runtime,
    player: &ExternalPlayer,
    args: &[String],
    actions: &mut Vec<ExternalAction>,
) {
    if args.first().is_some_and(|s| s.eq_ignore_ascii_case("reload")) {
        let fresh = Config::load(&Config::qexed_root()).level_stats;
        runtime.config.level_stats = fresh;
        runtime.level_stats.clear_caches();
        actions.push(ExternalAction::SystemMessage("§6[LStats] §f已重载".into()));
        return;
    }
    if !runtime.config.permissions.can_admin(player) {
        actions.push(ExternalAction::SystemMessage("§c你没有权限".into()));
        return;
    }
    let target = Target::from_player(player);
    let lv = runtime.entity_level.get_level(&runtime.config, &target);
    let pool = runtime.level_stats.get_pool(&player.uuid);
    actions.push(ExternalAction::SystemMessage(format!("§6[LStats] §f等级={lv}")));
    actions.push(ExternalAction::SystemMessage(format!(
        "§7 生命上限={} 攻击力={}",
        max_health(lv, &runtime.config),
        attack_damage(lv, &runtime.config)
    )));
    actions.push(ExternalAction::SystemMessage(format!(
        "§7 饥饿上限={} (原版20 + 虚拟池 {pool})",
        max_hunger(lv, &runtime.config)
    )));
    actions.push(ExternalAction::SystemMessage("§7 食物=20/20".into()));
    if let Some(attrs) = runtime.level_stats.attrs.get(&player.uuid) {
        // 宿主不提供食物查询，命令 info 以已同步的属性值表示当前状态。
        log::debug!("[lstats] info player={} hp={}", player.username, attrs.max_health);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Curve, IntCurve};

    #[test]
    fn player_formulas_match_spec() {
        let cfg = Config::default_rpg1();
        assert_eq!(max_health(1, &cfg), 20.0);
        assert_eq!(max_health(2, &cfg), 22.0);
        assert_eq!(max_health(91, &cfg), 200.0);
        assert_eq!(max_hunger(1, &cfg), 20);
        assert_eq!(max_hunger(2, &cfg), 21);
        assert_eq!(max_hunger(21, &cfg), 40);
        assert_eq!(attack_damage(1, &cfg), 1.0);
        assert_eq!(attack_damage(2, &cfg), 1.5);
        assert_eq!(attack_damage(99, &cfg), 50.0);
    }

    #[test]
    fn mob_scale_custom_armor_and_exp_formulas() {
        let mut cfg = Config::default_rpg1();
        cfg.level_stats.mob_custom_profiles.insert(
            "holy_guard".into(),
            MobProfile { health: Some(500.0), damage: Some(14.0), armor: None },
        );
        assert_eq!(mob_scale_health(1, 20.0, &cfg), 20.0);
        assert!((mob_scale_health(90, 20.0, &cfg) - 215.8).abs() < 0.01);
        assert_eq!(mob_scale_health(101, 20.0, &cfg), 240.0);
        assert_eq!(mob_scale_attack(90, 2.0, &cfg), 10.0);
        assert_eq!(grow(500.0, 90, cfg.level_stats.mob_custom_scale_hp), 6000.0);
        assert_eq!(grow(14.0, 90, cfg.level_stats.mob_custom_scale_atk), 70.0);
        assert!((enemy_armor(0.0, 91, &cfg) - 9.9).abs() < 1e-9);
        assert!((enemy_armor(0.0, 120, &cfg) - 12.0).abs() < 1e-9);
        cfg.level_stats.mob_armor_enabled = false;
        assert_eq!(enemy_armor(0.0, 91, &cfg), 0.0);
        assert_eq!(scaled_exp(5, 1, &cfg), 5);
        assert_eq!(scaled_exp(5, 90, &cfg), 54);
    }

    #[test]
    fn virtual_hunger_pool_boundaries() {
        let mut cfg = Config::default_rpg1();
        cfg.level_stats.player_hunger = IntCurve { base: 20, per_level: 1, max: 40 };
        assert_eq!(on_food_change(1, 20, 19, 5, &cfg), None);
        assert_eq!(on_food_change(21, 20, 19, 0, &cfg), None);
        assert_eq!(
            on_food_change(21, 20, 19, 3, &cfg),
            Some(FoodOutcome { pool: 2, food: 20 })
        );
        assert_eq!(on_consume(21, 19, 0, &cfg), None);
        assert_eq!(on_consume(21, 20, 1, &cfg), Some(FoodOutcome { pool: 2, food: 20 }));
        assert_eq!(on_consume(21, 20, 20, &cfg), None);
    }

    #[test]
    fn bow_bonus_and_loot_roll() {
        let cfg = Config::default_rpg1();
        assert_eq!(bow_bonus(1.0, &cfg), 0.0);
        assert_eq!(bow_bonus(6.5, &cfg), 5.5);
        let band = LootBand {
            min_level: 1,
            max_level: 30,
            drops: vec![crate::config::LootDrop {
                item: "DIAMOND".into(),
                min: 1,
                max: 2,
                chance: 1.0,
            }],
        };
        let mut cfg = cfg;
        cfg.level_stats.loot_enabled = true;
        cfg.level_stats.loot_tables.push(band.clone());
        assert_eq!(loot_band_for(15, &cfg).map(|b| b.min_level), Some(1));
        assert!(loot_band_for(99, &cfg).is_none());
        let drops = roll_loot_with(&band, 100, &cfg, || 0.0);
        assert!((100..=200).contains(&drops.iter().map(|(_, c)| c).sum::<i32>()));
        assert!(drops.iter().all(|(_, c)| *c <= 64));
    }

    #[test]
    fn player_curve_constants_are_used() {
        let mut cfg = Config::default_rpg1();
        cfg.level_stats.player_max_health = Curve { base: 20.0, per_level: 2.0, max: 200.0 };
        assert_eq!(max_health(10, &cfg), 38.0);
    }
}
