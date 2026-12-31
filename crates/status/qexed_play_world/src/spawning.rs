//! 原版生物自然生成与掉落（26.4.1 官方实体类型 ID，按 Folia 区域桶分摊）。
//!
//! 生成条件对齐原版核心规则：`doMobSpawning`、和平难度禁敌对、昼夜/天气、
//! 固体支撑面与上方空气、区域生物上限；仅在主世界自然生成。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::Mutex;

use crate::codec::{add_entity_payload, entity_health_payload};
use crate::player::ItemStack;
use crate::registry::Registry;
use crate::rules::ServerRules;
use crate::weather::Weather;

/// 26.4.1 官方 `BuiltInRegistries.ENTITY_TYPE` ID（由 `joined-26.4.1.jar` 静态注册序离线导出）。
pub const ENTITY_ITEM: i32 = 74;
pub const ENTITY_EXPERIENCE_ORB: i32 = 50;
pub const ENTITY_PIG: i32 = 103;
pub const ENTITY_COW: i32 = 30;
pub const ENTITY_SHEEP: i32 = 116;
pub const ENTITY_CHICKEN: i32 = 26;
pub const ENTITY_GOAT: i32 = 64;
pub const ENTITY_HORSE: i32 = 68;
pub const ENTITY_WOLF: i32 = 154;
pub const ENTITY_RABBIT: i32 = 113;
pub const ENTITY_ZOMBIE: i32 = 156;
pub const ENTITY_SKELETON: i32 = 120;
pub const ENTITY_SPIDER: i32 = 129;
pub const ENTITY_CREEPER: i32 = 32;
pub const ENTITY_ENDERMAN: i32 = 42;
pub const ENTITY_SLIME: i32 = 122;
pub const ENTITY_DROWNED: i32 = 39;
pub const ENTITY_HUSK: i32 = 69;
pub const ENTITY_STRAY: i32 = 133;

/// 自然生成尝试间隔（tick，10 秒）。
pub const SPAWN_INTERVAL_TICKS: u64 = 200;
/// 每个区域桶内活跃自然生物上限。
pub const MAX_MOBS_PER_BUCKET: usize = 8;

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

/// 被动/敌对生物表：`(entity_type, hostile, max_health, 掉落物名, 最小掉落, 最大掉落, XP)`。
pub const MOB_KINDS: [(i32, bool, f32, &str, i32, i32, i32); 15] = [
    (ENTITY_PIG, false, 10.0, "minecraft:porkchop", 1, 3, 2),
    (ENTITY_COW, false, 10.0, "minecraft:beef", 1, 3, 2),
    (ENTITY_SHEEP, false, 8.0, "minecraft:white_wool", 1, 1, 2),
    (ENTITY_CHICKEN, false, 4.0, "minecraft:feather", 0, 2, 2),
    (ENTITY_GOAT, false, 10.0, "minecraft:leather", 1, 2, 2),
    (ENTITY_HORSE, false, 22.0, "minecraft:leather", 0, 2, 3),
    (ENTITY_WOLF, false, 8.0, "minecraft:bone", 0, 2, 2),
    (ENTITY_RABBIT, false, 3.0, "minecraft:rabbit", 1, 1, 2),
    (ENTITY_ZOMBIE, true, 20.0, "minecraft:rotten_flesh", 0, 2, 5),
    (ENTITY_SKELETON, true, 20.0, "minecraft:bone", 0, 2, 5),
    (ENTITY_SPIDER, true, 16.0, "minecraft:string", 0, 2, 5),
    (ENTITY_CREEPER, true, 20.0, "minecraft:gunpowder", 0, 2, 5),
    (ENTITY_ENDERMAN, true, 40.0, "minecraft:ender_pearl", 0, 1, 5),
    (ENTITY_SLIME, true, 8.0, "minecraft:slime_ball", 0, 2, 2),
    (ENTITY_DROWNED, true, 20.0, "minecraft:rotten_flesh", 0, 2, 5),
];

pub fn mob_kind(entity_type: i32) -> Option<(bool, f32, &'static str, i32, i32, i32)> {
    MOB_KINDS
        .iter()
        .find(|kind| kind.0 == entity_type)
        .map(|k| (k.1, k.2, k.3, k.4, k.5, k.6))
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
    let item_id = registry.item_id(item_name)?;
    if max_count <= 0 {
        return None;
    }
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
    next_id: AtomicI32,
    last_spawn_tick: AtomicU64,
    last_ai_tick: Vec<AtomicU64>,
}

impl NaturalMobStore {
    pub fn new() -> Self {
        Self {
            mobs: Mutex::new(HashMap::new()),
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

    pub fn snapshot_all(&self) -> Vec<NaturalMob> {
        let guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().cloned().collect()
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
        let mut guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&(dimension.to_string(), entity_id))
    }

    pub fn clear_dimension(&self, dimension: &str) -> Vec<NaturalMob> {
        let mut guard = self.mobs.lock().unwrap_or_else(|e| e.into_inner());
        let keys: Vec<(String, i32)> = guard
            .keys()
            .filter(|(dim, _)| dim == dimension)
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|key| guard.remove(&key))
            .collect()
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
    Some((kind.0, kind.1, kind.2))
}

/// 生物短名 → 26.4.1 实体类型 ID（与 `MOB_KINDS` 一一对应）。
pub const MOB_NAME_IDS: [(&str, i32); 15] = [
    ("pig", ENTITY_PIG),
    ("cow", ENTITY_COW),
    ("sheep", ENTITY_SHEEP),
    ("chicken", ENTITY_CHICKEN),
    ("goat", ENTITY_GOAT),
    ("horse", ENTITY_HORSE),
    ("wolf", ENTITY_WOLF),
    ("rabbit", ENTITY_RABBIT),
    ("zombie", ENTITY_ZOMBIE),
    ("skeleton", ENTITY_SKELETON),
    ("spider", ENTITY_SPIDER),
    ("creeper", ENTITY_CREEPER),
    ("enderman", ENTITY_ENDERMAN),
    ("slime", ENTITY_SLIME),
    ("drowned", ENTITY_DROWNED),
];

/// 按生物名（支持 `minecraft:` 前缀或短名）解析 26.4.1 实体类型与最大生命。
pub fn mob_kind_by_name(raw: &str) -> Option<(i32, bool, f32)> {
    let lowered = raw.trim().to_ascii_lowercase();
    let short = lowered.strip_prefix("minecraft:").unwrap_or(&lowered);
    let entity_type = MOB_NAME_IDS
        .iter()
        .find(|(name, _)| *name == short)
        .map(|(_, id)| *id)?;
    mob_kind(entity_type).map(|(hostile, max_health, ..)| (entity_type, hostile, max_health))
}

pub fn is_hostile(entity_type: i32) -> bool {
    mob_kind(entity_type).is_some_and(|(hostile, ..)| hostile)
}

pub fn is_natural_mob(entity_type: i32) -> bool {
    mob_kind(entity_type).is_some()
}

pub fn is_raining(weather: Weather) -> bool {
    weather != Weather::Clear
}

/// 白天阳光下会灼烧的生物类型（僵尸/骷髅/溺尸/尸壳/流浪者）。
pub fn burns_in_daylight(entity_type: i32) -> bool {
    matches!(
        entity_type,
        ENTITY_ZOMBIE | ENTITY_SKELETON | ENTITY_DROWNED | ENTITY_HUSK | ENTITY_STRAY
    )
}

pub fn is_daytime(tick: u64) -> bool {
    !(13_000..23_000).contains(&(tick % 24_000))
}

/// 敌对生物近距离攻击伤害（按类型）。
pub fn mob_attack_damage(entity_type: i32) -> f32 {
    match entity_type {
        ENTITY_ZOMBIE | ENTITY_HUSK | ENTITY_DROWNED => 3.0,
        ENTITY_SKELETON | ENTITY_STRAY => 3.0,
        ENTITY_SPIDER => 2.0,
        ENTITY_CREEPER => 0.0,
        ENTITY_ENDERMAN => 7.0,
        ENTITY_SLIME => 2.0,
        _ => 2.0,
    }
}

/// 生物 AI 单步位移：敌对朝目标推进，被动按确定性随机游荡。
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
        let nx = mob.x + angle.sin() * 0.06;
        let nz = mob.z - angle.cos() * 0.06;
        return (nx, nz, yaw, false);
    }
    (mob.x, mob.z, mob.yaw, false)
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
