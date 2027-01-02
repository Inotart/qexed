//! 原版生物自然生成与掉落（26.4.1 官方实体类型 ID，按 Folia 区域桶分摊）。
//!
//! 生成条件对齐原版核心规则：`doMobSpawning`、和平难度禁敌对、昼夜/天气、
//! 固体支撑面与上方空气、区域生物上限；仅在主世界自然生成。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::Mutex;

use qexed_entity::{AttributeKind, EntityKind, EntityTypeFacts};

use crate::codec::{add_entity_payload, entity_health_payload};
use crate::mob_attributes;
use crate::player::ItemStack;
use crate::registry::Registry;
use crate::rules::ServerRules;
use crate::weather::Weather;

/// 26.4.1 官方 `BuiltInRegistries.ENTITY_TYPE` ID（由 `qexed_entity` 779 生成注册表提供）。
pub const ENTITY_ITEM: i32 = EntityKind::Item.id() as i32;
pub const ENTITY_EXPERIENCE_ORB: i32 = EntityKind::ExperienceOrb.id() as i32;
pub const ENTITY_PIG: i32 = EntityKind::Pig.id() as i32;
pub const ENTITY_COW: i32 = EntityKind::Cow.id() as i32;
pub const ENTITY_SHEEP: i32 = EntityKind::Sheep.id() as i32;
pub const ENTITY_CHICKEN: i32 = EntityKind::Chicken.id() as i32;
pub const ENTITY_GOAT: i32 = EntityKind::Goat.id() as i32;
pub const ENTITY_HORSE: i32 = EntityKind::Horse.id() as i32;
pub const ENTITY_WOLF: i32 = EntityKind::Wolf.id() as i32;
pub const ENTITY_RABBIT: i32 = EntityKind::Rabbit.id() as i32;
pub const ENTITY_ZOMBIE: i32 = EntityKind::Zombie.id() as i32;
pub const ENTITY_SKELETON: i32 = EntityKind::Skeleton.id() as i32;
pub const ENTITY_SPIDER: i32 = EntityKind::Spider.id() as i32;
pub const ENTITY_CREEPER: i32 = EntityKind::Creeper.id() as i32;
pub const ENTITY_ENDERMAN: i32 = EntityKind::Enderman.id() as i32;
pub const ENTITY_SLIME: i32 = EntityKind::Slime.id() as i32;
pub const ENTITY_DROWNED: i32 = EntityKind::Drowned.id() as i32;
pub const ENTITY_HUSK: i32 = EntityKind::Husk.id() as i32;
pub const ENTITY_STRAY: i32 = EntityKind::Stray.id() as i32;

/// 自然生成尝试间隔（tick，10 秒）。
pub const SPAWN_INTERVAL_TICKS: u64 = 200;
/// 每个区域桶内活跃自然生物上限。
pub const MAX_MOBS_PER_BUCKET: usize = 8;
/// 26.4.1 `LivingEntity.tickDeath`：`deathTime` 累计到 20 tick 时广播 event 60 并 `remove(KILLED)`。
pub const DEATH_TIME_TICKS: u32 = 20;

/// 原版 `Attributes.GRAVITY` 默认值 0.08（26.4.1 字节码 `ldc2_w 0.08d`）。
pub const LIVING_GRAVITY: f64 = 0.08;
/// 原版 `LivingEntity.getAirDrag()` / `travelInAir` 垂直阻力 0.98（`float 0.98f`）。
pub const LIVING_VERTICAL_DRAG: f64 = 0.98;
/// 原版 `LivingEntity` 空中终端速度：`0.08×0.98/(1-0.98) = 3.92` 格/tick（向下为负）。
pub const LIVING_TERMINAL_VELOCITY: f64 =
    -(LIVING_GRAVITY * LIVING_VERTICAL_DRAG / (1.0 - LIVING_VERTICAL_DRAG));

/// 原版 `Mob.getDeathSound`（委托 26.4.1 实体音效映射表；含通用回退）。
pub fn death_sound(entity_type: i32) -> &'static str {
    crate::entity_sounds::mob_sound_profile(entity_type).death
}

/// 原版 `Mob.getHurtSound`（委托 26.4.1 实体音效映射表；含通用回退）。
pub fn hurt_sound(entity_type: i32) -> &'static str {
    crate::entity_sounds::mob_sound_profile(entity_type).hurt
}

#[derive(Debug, Clone)]
pub struct NaturalMob {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub dimension: String,
    pub entity_type: i32,
    pub hostile: bool,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub max_health: f32,
    pub bucket: usize,
}

impl NaturalMob {
    /// 官方 `ClientboundAddEntityPacket` + `SetEntityData(health index=9)` 同步帧。
    pub fn spawn_frames(&self) -> Vec<(&'static str, Vec<u8>)> {
        vec![
            (
                crate::codec::PACKET_ADD_ENTITY,
                add_entity_payload(
                    self.entity_id,
                    &self.uuid,
                    self.entity_type,
                    self.x,
                    self.y,
                    self.z,
                    self.yaw,
                    self.pitch,
                    self.yaw,
                ),
            ),
            (
                crate::codec::PACKET_SET_ENTITY_DATA,
                entity_health_payload(self.entity_id, self.health),
            ),
        ]
    }
}

/// 自然刷怪池（主世界 15 种）：`(entity_type, hostile, max_health, 掉落物名, 最小掉落, 最大掉落, XP)`。
/// 每种生物的主属性/预览值均由 `mob_attributes`（26.4.1 `DefaultAttributes`）核对。
pub const MOB_KINDS: [(i32, bool, f32, &str, i32, i32, i32); 15] = [
    (ENTITY_PIG, false, 10.0, "minecraft:porkchop", 1, 3, 2),
    (ENTITY_COW, false, 10.0, "minecraft:beef", 1, 3, 2),
    (ENTITY_SHEEP, false, 8.0, "minecraft:white_wool", 1, 1, 2),
    (ENTITY_CHICKEN, false, 4.0, "minecraft:feather", 0, 2, 2),
    (ENTITY_GOAT, false, 10.0, "minecraft:leather", 1, 2, 2),
    (ENTITY_HORSE, false, 53.0, "minecraft:leather", 0, 2, 3),
    (ENTITY_WOLF, false, 8.0, "minecraft:bone", 0, 2, 2),
    (ENTITY_RABBIT, false, 3.0, "minecraft:rabbit", 1, 1, 2),
    (ENTITY_ZOMBIE, true, 20.0, "minecraft:rotten_flesh", 0, 2, 5),
    (ENTITY_SKELETON, true, 20.0, "minecraft:bone", 0, 2, 5),
    (ENTITY_SPIDER, true, 16.0, "minecraft:string", 0, 2, 5),
    (ENTITY_CREEPER, true, 20.0, "minecraft:gunpowder", 0, 2, 5),
    (ENTITY_ENDERMAN, true, 40.0, "minecraft:ender_pearl", 0, 1, 5),
    (ENTITY_SLIME, true, 16.0, "minecraft:slime_ball", 0, 2, 2),
    (ENTITY_DROWNED, true, 20.0, "minecraft:rotten_flesh", 0, 2, 5),
];

/// 主掉落/经验元数据（空物品名表示无简单主掉落）；数值按 26.4.1 原版基础掉落整理。
fn mob_drop_meta(entity_type: i32) -> Option<(&'static str, i32, i32, i32)> {
    let entry = match entity_type {
        ENTITY_PIG => ("minecraft:porkchop", 1, 3, 2),
        ENTITY_COW => ("minecraft:beef", 1, 3, 2),
        ENTITY_SHEEP => ("minecraft:white_wool", 1, 1, 2),
        ENTITY_CHICKEN => ("minecraft:feather", 0, 2, 2),
        ENTITY_GOAT => ("minecraft:leather", 1, 2, 2),
        ENTITY_HORSE => ("minecraft:leather", 0, 2, 3),
        ENTITY_WOLF => ("minecraft:bone", 0, 2, 2),
        ENTITY_RABBIT => ("minecraft:rabbit", 1, 1, 2),
        ENTITY_ZOMBIE | ENTITY_HUSK | ENTITY_DROWNED => ("minecraft:rotten_flesh", 0, 2, 5),
        ENTITY_SKELETON | ENTITY_STRAY => ("minecraft:bone", 0, 2, 5),
        ENTITY_SPIDER => ("minecraft:string", 0, 2, 5),
        ENTITY_CREEPER => ("minecraft:gunpowder", 0, 2, 5),
        ENTITY_ENDERMAN => ("minecraft:ender_pearl", 0, 1, 5),
        ENTITY_SLIME => ("minecraft:slime_ball", 0, 2, 2),
        // 26.4.1 新增/补全常见自然与首领生物。
        16 => ("minecraft:arrow", 0, 2, 5),                 // bogged
        17 => ("minecraft:wind_charge", 1, 2, 5),           // breeze
        14 => ("minecraft:blaze_rod", 0, 1, 10),            // blaze
        21 => ("", 0, 0, 2),                                // cat
        22 => ("minecraft:string", 0, 2, 5),                // cave_spider
        28 => ("minecraft:copper_ingot", 1, 3, 5),          // copper_golem
        31 => ("", 0, 0, 5),                                // creaking
        41 => ("minecraft:prismarine_crystals", 0, 2, 10),  // elder_guardian
        43 => ("", 0, 0, 3),                                // endermite
        44 => ("minecraft:dragon_egg", 1, 1, 12_000),       // ender_dragon
        47 => ("minecraft:totem_of_undying", 1, 1, 10),     // evoker
        55 => ("", 0, 0, 1),                                // fox
        56 => ("", 0, 0, 1),                                // frog
        57 => ("", 0, 0, 5),                                // frostbite
        59 => ("minecraft:ghast_tear", 0, 1, 5),            // ghast
        60 => ("", 0, 0, 1),                                // happy_ghast
        65 => ("minecraft:prismarine_shard", 0, 2, 10),     // guardian
        66 => ("minecraft:porkchop", 2, 4, 5),              // hoglin
        73 => ("minecraft:iron_ingot", 3, 5, 5),            // iron_golem
        83 => ("minecraft:magma_cream", 0, 1, 2),           // magma_cube
        89 => ("minecraft:beef", 1, 3, 2),                  // mooshroom
        99 => ("", 0, 0, 1),                                // panda
        100 => ("", 0, 0, 5),                               // parched
        102 => ("minecraft:phantom_membrane", 0, 2, 5),     // phantom
        104 => ("minecraft:gold_ingot", 0, 1, 5),           // piglin
        105 => ("", 0, 0, 10),                              // piglin_brute
        106 => ("minecraft:arrow", 0, 2, 5),                // pillager
        107 => ("minecraft:cod", 0, 2, 1),                  // polar_bear
        114 => ("minecraft:saddle", 0, 1, 5),               // ravager
        119 => ("", 0, 0, 5),                               // silverfish
        124 => ("", 0, 0, 1),                               // sniffer
        126 => ("minecraft:snowball", 0, 15, 0),            // snow_golem
        134 => ("minecraft:string", 2, 4, 2),               // strider
        135 => ("", 0, 0, 1),                               // sulfur_cube
        143 => ("minecraft:scute", 0, 1, 1),                // turtle
        144 => ("", 0, 0, 5),                               // vex
        145 => ("", 0, 0, 0),                               // villager
        146 => ("minecraft:emerald", 0, 1, 5),              // vindicator
        148 => ("minecraft:sculk_catalyst", 1, 1, 5),       // warden
        150 => ("minecraft:glowstone_dust", 0, 2, 5),       // witch
        151 => ("minecraft:nether_star", 1, 1, 50),         // wither
        152 => ("minecraft:coal", 0, 1, 5),                 // wither_skeleton
        155 => ("minecraft:rotten_flesh", 1, 3, 5),         // zoglin
        158 => ("minecraft:nautilus_shell", 0, 1, 3),       // zombie_nautilus
        159 => ("minecraft:rotten_flesh", 0, 2, 5),         // zombie_villager
        4 => ("minecraft:armadillo_scute", 1, 1, 2),        // armadillo
        7 => ("", 0, 0, 1),                                 // axolotl
        11 => ("", 0, 0, 1),                                // bee
        19 => ("", 0, 0, 2),                                // camel
        20 => ("", 0, 0, 5),                                // camel_husk
        91 => ("minecraft:nautilus_shell", 0, 1, 1),        // nautilus
        136 => ("", 0, 0, 0),                               // tadpole
        _ => return None,
    };
    Some(entry)
}

/// 由 `qexed_entity` 779 注册表查询实体事实；非法/越界 ID 返回 `None`。
fn entity_facts(entity_type: i32) -> Option<EntityTypeFacts> {
    EntityTypeFacts::from_id(u16::try_from(entity_type).ok()?)
}

/// 活体默认属性查询；非活体返回 `None`，生成表缺失的属性回退全局默认值。
fn living_attribute(entity_type: i32, attribute: AttributeKind) -> Option<f64> {
    let facts = entity_facts(entity_type)?;
    if !facts.has_attributes() {
        return None;
    }
    Some(facts.attribute(attribute).unwrap_or_else(|| attribute.default_value()))
}

/// 26.4.1 精确最大生命：史莱姆/岩浆怪按默认大型（size=4，16 HP）；其余查 `EntityTypeFacts`。
pub fn mob_max_health(entity_type: i32) -> Option<f32> {
    let facts = entity_facts(entity_type)?;
    if !facts.has_attributes() {
        return None;
    }
    Some(match facts.kind() {
        EntityKind::Slime | EntityKind::MagmaCube => {
            mob_attributes::cube_max_health(mob_attributes::CUBE_DEFAULT_SIZE)
        }
        _ => facts.max_health() as f32,
    })
}

pub fn mob_kind(entity_type: i32) -> Option<(bool, f32, &'static str, i32, i32, i32)> {
    let max_health = mob_max_health(entity_type)?;
    let hostile = entity_facts(entity_type).is_some_and(EntityTypeFacts::is_hostile);
    let (drop, min, max, xp) = mob_drop_meta(entity_type).unwrap_or(("", 0, 0, 0));
    Some((hostile, max_health, drop, min, max, xp))
}

/// 确定性伪随机（0..1000），按 tick/种子/区域桶生成，不依赖全局 RNG。
pub fn roll(tick: u64, seed: i64, bucket: usize, salt: u32) -> u64 {
    let mut h = tick
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((seed as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add((bucket as u64).wrapping_mul(0x517C_C1B7_2722_0A95))
        .wrapping_add((salt as u64).wrapping_mul(0x7FEB_352D_EA4B_2C1B));
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h.wrapping_mul(0x94D0_49BB_1331_11EB) >> 54
}

/// 判断是否允许敌对/被动生物在当前世界时间、天气与难度生成。
pub fn spawn_allowed(hostile: bool, tick: u64, raining: bool, rules: &ServerRules) -> bool {
    if !rules.do_mob_spawning {
        return false;
    }
    if hostile && rules.is_peaceful() {
        return false;
    }
    if !hostile {
        return true;
    }
    let day_tick = tick % 24_000;
    (13_000..23_000).contains(&day_tick) || raining
}

/// 生成掉落物栈（按确定性 roll，在最小..最大之间）。
pub fn mob_drop(
    registry: &Registry,
    entity_type: i32,
    tick: u64,
    seed: i64,
) -> Option<(ItemStack, i32)> {
    let (_, _, item_name, min_count, max_count, xp) = mob_kind(entity_type)?;
    if item_name.is_empty() || max_count <= 0 {
        return None;
    }
    let item_id = registry.item_id(item_name)?;
    let span = (max_count - min_count + 1) as u64;
    let count = min_count + (roll(tick, seed, entity_type as usize, 77) % span) as i32;
    if count <= 0 {
        return None;
    }
    Some((ItemStack::new(item_id, count), xp))
}

/// 自然生物集合与稳定 ID 分配（与玩家/受管实体 ID 段隔离）。
#[derive(Default)]
pub struct NaturalMobStore {
    mobs: Mutex<HashMap<(String, i32), NaturalMob>>,
    /// 死亡动画状态：`(dimension, entity_id) -> deathTime`（尸体仍保留在 `mobs` 中直到 20 tick）。
    deaths: Mutex<HashMap<(String, i32), u32>>,
    /// 垂直速度（格/tick）：按原版 `LivingEntity.travelInAir` 每 tick `(vy - 0.08) * 0.98` 积分。
    velocities: Mutex<HashMap<(String, i32), f64>>,
    /// 水平击退速度（格/tick，`(vx, vz)`）：原版 `setDeltaMovement` 击退后逐 tick 摩擦衰减。
    horizontal_velocities: Mutex<HashMap<(String, i32), (f64, f64)>>,
    next_id: AtomicI32,
    last_spawn_tick: AtomicU64,
    last_ai_tick: Vec<AtomicU64>,
}

impl NaturalMobStore {
    pub fn new() -> Self {
        Self {
            mobs: Mutex::new(HashMap::new()),
            deaths: Mutex::new(HashMap::new()),
            velocities: Mutex::new(HashMap::new()),
            horizontal_velocities: Mutex::new(HashMap::new()),
            next_id: AtomicI32::new(0x5000_0000),
            last_spawn_tick: AtomicU64::new(u64::MAX),
            last_ai_tick: (0..crate::world::TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
        }
    }

    pub fn claim_ai_tick(&self, bucket: usize, tick: u64) -> bool {
        self.last_ai_tick[bucket].swap(tick, Ordering::Relaxed) != tick
    }

    pub fn last_spawn_tick(&self) -> u64 {
        self.last_spawn_tick.load(Ordering::Relaxed)
    }

    pub fn set_last_spawn_tick(&self, tick: u64) {
        self.last_spawn_tick.store(tick, Ordering::Relaxed);
    }

    pub fn allocate_id(&self) -> i32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    /// 当前垂直速度（格/tick）。新生成/传送/击退重置后为 0。
    pub fn vertical_velocity(&self, dimension: &str, entity_id: i32) -> f64 {
        self.velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(dimension.to_string(), entity_id))
            .copied()
            .unwrap_or(0.0)
    }

    pub fn set_vertical_velocity(&self, dimension: &str, entity_id: i32, vy: f64) {
        self.velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((dimension.to_string(), entity_id), vy);
    }

    /// 当前水平击退速度（格/tick）；未受击时为 `(0, 0)`。
    pub fn horizontal_velocity(&self, dimension: &str, entity_id: i32) -> (f64, f64) {
        self.horizontal_velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(dimension.to_string(), entity_id))
            .copied()
            .unwrap_or((0.0, 0.0))
    }

    pub fn set_horizontal_velocity(&self, dimension: &str, entity_id: i32, vx: f64, vz: f64) {
        let key = (dimension.to_string(), entity_id);
        let mut guard = self
            .horizontal_velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if vx.abs() < 1e-6 && vz.abs() < 1e-6 {
            guard.remove(&key);
        } else {
            guard.insert(key, (vx, vz));
        }
    }

    /// 出生/传送/击退重置：清空垂直与水平速度。
    pub fn reset_velocity(&self, dimension: &str, entity_id: i32) {
        let key = (dimension.to_string(), entity_id);
        self.velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        self.horizontal_velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
    }

    pub fn snapshot_all(&self) -> Vec<NaturalMob> {
        let guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().cloned().collect()
    }

    /// 仅存活（未进入死亡动画）的自然生物快照。
    pub fn alive_snapshot_all(&self) -> Vec<NaturalMob> {
        let deaths = self.deaths.lock().unwrap_or_else(|e| e.into_inner());
        let guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .iter()
            .filter(|(key, _)| !deaths.contains_key(*key))
            .map(|(_, mob)| mob.clone())
            .collect()
    }

    /// 进入死亡动画：幂等；仅首次从存活转为死亡时返回 true，并将服务端血量置 0。
    pub fn mark_dead(&self, dimension: &str, entity_id: i32) -> bool {
        let key = (dimension.to_string(), entity_id);
        let mut deaths = self.deaths.lock().unwrap_or_else(|e| e.into_inner());
        if deaths.contains_key(&key) {
            return false;
        }
        let mut mobs = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        let Some(mob) = mobs.get_mut(&key) else {
            return false;
        };
        mob.health = 0.0;
        deaths.insert(key, 0);
        true
    }

    pub fn is_dead(&self, dimension: &str, entity_id: i32) -> bool {
        self.deaths
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&(dimension.to_string(), entity_id))
    }

    pub fn death_time(&self, dimension: &str, entity_id: i32) -> Option<u32> {
        self.deaths
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(dimension.to_string(), entity_id))
            .copied()
    }

    /// 推进一 tick 的 `LivingEntity.tickDeath` 计数并返回新值；未处于死亡动画返回 None。
    pub fn advance_death(&self, dimension: &str, entity_id: i32) -> Option<u32> {
        let mut deaths = self.deaths.lock().unwrap_or_else(|e| e.into_inner());
        let time = deaths.get_mut(&(dimension.to_string(), entity_id))?;
        *time = time.saturating_add(1);
        Some(*time)
    }

    /// 持锁原地只读遍历（与 `snapshot_all` 相同顺序），供按坐标过滤时避免全量克隆。
    /// 回调不得重入本 store 的任何加锁方法。
    pub(crate) fn for_each<F: FnMut(&NaturalMob)>(&self, mut f: F) {
        let guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        for mob in guard.values() {
            f(mob);
        }
    }

    pub fn snapshot(&self, bucket: usize) -> Vec<NaturalMob> {
        let guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .values()
            .filter(|mob| mob.bucket == bucket)
            .cloned()
            .collect()
    }

    pub fn count_in_bucket(&self, bucket: usize) -> usize {
        let guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().filter(|mob| mob.bucket == bucket).count()
    }

    pub fn insert(&self, mob: NaturalMob) {
        let mut guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert((mob.dimension.clone(), mob.entity_id), mob);
    }

    pub fn get(&self, dimension: &str, entity_id: i32) -> Option<NaturalMob> {
        let guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(&(dimension.to_string(), entity_id)).cloned()
    }

    pub fn remove(&self, dimension: &str, entity_id: i32) -> Option<NaturalMob> {
        let key = (dimension.to_string(), entity_id);
        let removed = {
            let mut guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&key)
        };
        self.deaths
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        self.velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        self.horizontal_velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
        removed
    }

    pub fn clear_dimension(&self, dimension: &str) -> Vec<NaturalMob> {
        let removed = {
            let mut guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
            let keys: Vec<(String, i32)> = guard
                .keys()
                .filter(|(dim, _)| dim == dimension)
                .cloned()
                .collect();
            keys.into_iter()
                .filter_map(|key| guard.remove(&key))
                .collect::<Vec<_>>()
        };
        let mut deaths = self.deaths.lock().unwrap_or_else(|e| e.into_inner());
        deaths.retain(|(dim, _), _| dim != dimension);
        let mut velocities = self.velocities.lock().unwrap_or_else(|e| e.into_inner());
        velocities.retain(|(dim, _), _| dim != dimension);
        let mut horizontal = self
            .horizontal_velocities
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        horizontal.retain(|(dim, _), _| dim != dimension);
        removed
    }

    /// 生成 UUID：实体 ID 的确定性 16 字节表示（非登录档案）。
    pub fn stable_uuid(entity_id: i32) -> [u8; 16] {
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&entity_id.to_be_bytes());
        bytes[4..8].copy_from_slice(&0x51A7_4E1B_u32.to_be_bytes());
        bytes[15] = 0x01;
        bytes
    }
}

/// 生成位置是否适合生物站立：非流体固体支撑 + 上方两格空气。
pub fn is_spawn_position_valid(
    registry: &Registry,
    support_name: Option<&str>,
    above_name: Option<&str>,
    head_name: Option<&str>,
    hostile: bool,
) -> bool {
    let Some(support) = support_name else {
        return false;
    };
    let base = support.split('[').next().unwrap_or(support);
    if matches!(base, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
        || registry
            .block_state_name(registry.block_state_id(support).unwrap_or(u32::MAX))
            .is_some_and(|name| crate::fluid::fluid_at(name).is_some())
    {
        return false;
    }
    let air = |name: Option<&str>| {
        name.is_some_and(|n| {
            matches!(
                n.split('[').next().unwrap_or(n),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        })
    };
    if !air(above_name) || !air(head_name) {
        return false;
    }
    if hostile {
        return true;
    }
    matches!(
        base,
        "minecraft:grass_block"
            | "minecraft:dirt"
            | "minecraft:coarse_dirt"
            | "minecraft:sand"
            | "minecraft:red_sand"
            | "minecraft:snow_block"
            | "minecraft:podzol"
            | "minecraft:mycelium"
            | "minecraft:gravel"
            | "minecraft:stone"
    )
}

/// 从 `MOB_KINDS` 中按 roll 选出一种生物；敌对/被动分开。
pub fn pick_mob_kind(tick: u64, seed: i64, bucket: usize, hostile: bool) -> Option<(i32, bool, f32)> {
    let candidates: Vec<_> = MOB_KINDS.iter().filter(|kind| kind.1 == hostile).collect();
    if candidates.is_empty() {
        return None;
    }
    let pick = roll(tick, seed, bucket, 313) % candidates.len() as u64;
    let kind = candidates[pick as usize];
    Some((
        kind.0,
        kind.1,
        mob_max_health(kind.0).unwrap_or(kind.2),
    ))
}

/// 26.4.1 `NaturalSpawner.getRandomPosWithin` + `Entity.snapTo`：方块坐标转实体底面中心
/// `(x + 0.5, y, z + 0.5)`；`y` 为脚底所在方块底面（站立时等于支撑方块顶面）。
pub fn centered_spawn_position(block_x: i32, block_y: i32, block_z: i32) -> (f64, f64, f64) {
    (
        block_x as f64 + 0.5,
        block_y as f64,
        block_z as f64 + 0.5,
    )
}

/// 26.4.1 实体碰撞箱 `(width, height)`（由 `EntityTypeFacts::dimensions` 提供；
/// 史莱姆/岩浆怪按默认 size=4 缩放，尺寸公式另见 `mob_attributes::cube_width/cube_height`）。
pub fn mob_dimensions(entity_type: i32) -> (f64, f64) {
    let Some(facts) = entity_facts(entity_type) else {
        return (0.6, 1.8);
    };
    let dims = facts.dimensions();
    if matches!(facts.kind(), EntityKind::Slime | EntityKind::MagmaCube) {
        let scale = mob_attributes::CUBE_DEFAULT_SIZE as f32;
        return (f64::from(dims.width * scale), f64::from(dims.height * scale));
    }
    (f64::from(dims.width), f64::from(dims.height))
}

/// 实体视平线高度（精确 `EntityType.getDimensions().eyeHeight()`；史莱姆/岩浆怪按默认 size 缩放）。
pub fn mob_eye_height(entity_type: i32) -> f64 {
    let Some(facts) = entity_facts(entity_type) else {
        return 1.53;
    };
    let eye = facts.eye_height();
    if matches!(facts.kind(), EntityKind::Slime | EntityKind::MagmaCube) {
        return f64::from(eye * mob_attributes::CUBE_DEFAULT_SIZE as f32);
    }
    f64::from(eye)
}

/// 生物短名 → 26.4.1 实体类型 ID（全部有原版属性表的活体实体）。
pub const MOB_NAME_IDS: &[(&str, i32)] = mob_attributes::LIVING_NAME_IDS;

/// 按生物名（支持 `minecraft:` 前缀或短名）解析 26.4.1 实体类型与最大生命。
pub fn mob_kind_by_name(raw: &str) -> Option<(i32, bool, f32)> {
    let entity_type = mob_attributes::id_by_name(raw)?;
    mob_kind(entity_type).map(|(hostile, max_health, ..)| (entity_type, hostile, max_health))
}

pub fn is_hostile(entity_type: i32) -> bool {
    entity_facts(entity_type).is_some_and(|f| f.has_attributes() && f.is_hostile())
}

pub fn is_natural_mob(entity_type: i32) -> bool {
    mob_kind(entity_type).is_some()
}

/// 26.4.1 属性封装：护甲/韧性/击退抗性/移动速度（查 `EntityTypeFacts::default_attributes`）。
pub fn mob_armor(entity_type: i32) -> f32 {
    match entity_facts(entity_type).map(EntityTypeFacts::kind) {
        Some(EntityKind::Slime | EntityKind::MagmaCube) => {
            mob_attributes::cube_armor(entity_type, mob_attributes::CUBE_DEFAULT_SIZE)
        }
        _ => living_attribute(entity_type, AttributeKind::Armor).unwrap_or(0.0) as f32,
    }
}

pub fn mob_armor_toughness(entity_type: i32) -> f32 {
    living_attribute(entity_type, AttributeKind::ArmorToughness).unwrap_or(0.0) as f32
}

pub fn mob_knockback_resistance(entity_type: i32) -> f32 {
    living_attribute(entity_type, AttributeKind::KnockbackResistance).unwrap_or(0.0) as f32
}

pub fn mob_movement_speed(entity_type: i32) -> f32 {
    if matches!(
        entity_facts(entity_type).map(EntityTypeFacts::kind),
        Some(EntityKind::Slime | EntityKind::MagmaCube)
    ) {
        return mob_attributes::cube_movement_speed(mob_attributes::CUBE_DEFAULT_SIZE);
    }
    living_attribute(entity_type, AttributeKind::MovementSpeed).unwrap_or(0.0) as f32
}

pub fn is_raining(weather: Weather) -> bool {
    weather != Weather::Clear
}

/// 白天阳光下会灼烧的生物类型（26.4.1 `burns_in_daylight` 实体标签）。
pub fn burns_in_daylight(entity_type: i32) -> bool {
    entity_facts(entity_type).is_some_and(EntityTypeFacts::burns_in_daylight)
}

pub fn is_daytime(tick: u64) -> bool {
    !(13_000..23_000).contains(&(tick % 24_000))
}

/// 敌对生物近距离攻击伤害（26.4.1 `ATTACK_DAMAGE` 基础值；史莱姆/岩浆怪按默认 size=4）。
pub fn mob_attack_damage(entity_type: i32) -> f32 {
    match entity_facts(entity_type).map(EntityTypeFacts::kind) {
        Some(EntityKind::Slime | EntityKind::MagmaCube) => {
            mob_attributes::cube_attack_damage(entity_type, mob_attributes::CUBE_DEFAULT_SIZE)
        }
        Some(EntityKind::Creeper) => 0.0, // 苦力怕仅爆炸伤害，无近战攻击
        _ => living_attribute(entity_type, AttributeKind::AttackDamage).unwrap_or(0.0) as f32,
    }
}

/// 生物 AI 单步位移：敌对朝目标推进，被动沿自身朝向前进（yaw=0 面向 +Z）。
pub fn ai_step(
    mob: &NaturalMob,
    tick: u64,
    seed: i64,
    target: Option<(f64, f64, f64)>,
) -> (f64, f64, f32, bool) {
    let roll = roll(tick, seed, mob.bucket, mob.entity_id as u32);
    if mob.hostile {
        if let Some((tx, ty, tz)) = target {
            let dx = tx - mob.x;
            let dz = tz - mob.z;
            let dist = dx.hypot(dz);
            let yaw = (-dx).atan2(dz).to_degrees() as f32;
            if dist <= 1.8 && (ty - mob.y).abs() < 2.0 {
                return (mob.x, mob.z, yaw, true);
            }
            if dist > 0.001 {
                let step = 0.12_f64.min(dist - 0.8_f64.max(0.0));
                if step > 0.0 {
                    return (mob.x + dx / dist * step, mob.z + dz / dist * step, yaw, false);
                }
            }
        }
        return (mob.x, mob.z, mob.yaw, false);
    }
    if roll < 300 {
        let angle = (roll as f64 / 1000.0) * std::f64::consts::TAU;
        let yaw = angle.to_degrees() as f32;
        // 原版 yaw→水平朝向：look = (-sin(yaw), cos(yaw))；修复旧实现反向游荡。
        let nx = mob.x - angle.sin() * 0.06;
        let nz = mob.z + angle.cos() * 0.06;
        return (nx, nz, yaw, false);
    }
    (mob.x, mob.z, mob.yaw, false)
}

/// 原版 `LivingEntity.knockback` + `dealDefaultKnockback` 纯函数：
/// `strength *= 1 - KNOCKBACK_RESISTANCE`；水平方向 `normalize(source - target)`，
/// 新速度 `delta/2 - normalize(source-target)*strength`（即沿远离攻击者方向）；
/// 落地时垂直分量 `min(0.4, delta.y/2 + strength)`，空中保持不变。
pub fn knockback_velocity(
    current: (f64, f64, f64),
    target: (f64, f64, f64),
    source: Option<(f64, f64, f64)>,
    strength: f64,
    knockback_resistance: f64,
    on_ground: bool,
) -> (f64, f64, f64) {
    let strength = strength * (1.0 - knockback_resistance);
    if strength <= 0.0 {
        return current;
    }
    let (mut dx, mut dz) = source
        .map(|(sx, _, sz)| (sx - target.0, sz - target.2))
        .unwrap_or((0.0, 0.0));
    if dx * dx + dz * dz < 1.0e-6 {
        // 原版随机抖动 ±0.01；这里用目标坐标生成确定性非零方向。
        let hash = ((target.0 * 12.9898 + target.2 * 78.233).sin() * 43_758.545_3).fract();
        let angle = hash.abs() * std::f64::consts::TAU;
        dx = angle.cos() * 0.01;
        dz = angle.sin() * 0.01;
    }
    let len = (dx * dx + dz * dz).sqrt();
    let push_x = dx / len * strength;
    let push_z = dz / len * strength;
    let new_x = current.0 / 2.0 - push_x;
    let new_z = current.2 / 2.0 - push_z;
    let new_y = if on_ground {
        0.4_f64.min(current.1 / 2.0 + strength)
    } else {
        current.1
    };
    (new_x, new_y, new_z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dimension::OVERWORLD;

    #[test]
    fn official_26_4_1_entity_type_ids_match_dumped_registry() {
        assert_eq!(ENTITY_PIG, 103);
        assert_eq!(ENTITY_COW, 30);
        assert_eq!(ENTITY_SHEEP, 116);
        assert_eq!(ENTITY_ZOMBIE, 156);
        assert_eq!(ENTITY_SKELETON, 120);
        assert_eq!(ENTITY_ITEM, 74);
        assert_eq!(ENTITY_EXPERIENCE_ORB, 50);
        assert_eq!(MOB_KINDS.len(), 15);
    }

    #[test]
    fn spawn_rules_and_drops_respect_gamerules_and_difficulty() {
        let rules = ServerRules::default();
        assert!(spawn_allowed(true, 15_000, false, &rules));
        assert!(!spawn_allowed(true, 6_000, false, &rules));
        assert!(spawn_allowed(true, 6_000, true, &rules));
        assert!(!spawn_allowed(true, 15_000, false, &ServerRules {
            difficulty: "peaceful".into(),
            ..rules.clone()
        }));
        assert!(!spawn_allowed(false, 15_000, false, &ServerRules {
            do_mob_spawning: false,
            ..rules.clone()
        }));
        let registry = Registry::get();
        let (stack, xp) = mob_drop(registry, ENTITY_COW, 42, 12345).unwrap();
        assert_eq!(registry.item(stack.item).unwrap().name, "minecraft:beef");
        assert_eq!(xp, 2);
    }

    #[test]
    fn natural_mob_store_manages_ids_and_dimension_cleanup() {
        let store = NaturalMobStore::new();
        let id = store.allocate_id();
        let mob = NaturalMob {
            entity_id: id,
            uuid: NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: ENTITY_COW,
            hostile: false,
            x: 8.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 10.0,
            max_health: 10.0,
            bucket: 3,
        };
        store.insert(mob);
        assert_eq!(store.count_in_bucket(3), 1);
        assert_eq!(store.get(OVERWORLD, id).unwrap().entity_type, ENTITY_COW);
        assert_eq!(store.clear_dimension(OVERWORLD).len(), 1);
        assert!(store.get(OVERWORLD, id).is_none());
    }
}
