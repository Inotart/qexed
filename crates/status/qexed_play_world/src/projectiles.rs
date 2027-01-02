//! 原版投射物实体（弓箭/雪球/鸡蛋/末影珍珠）：重力弹道、碰撞与命中结算。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

use uuid::Uuid;

use crate::codec::PACKET_ADD_ENTITY;


/// 26.4.1 官方实体类型 ID（由 `entity_ids.tsv` 导出）。
pub const ENTITY_ARROW: i32 = 6;
pub const ENTITY_EGG: i32 = 40;
pub const ENTITY_ENDER_PEARL: i32 = 45;
/// 26.4.1 `entity_types.tsv` 第 162 项为 `minecraft:fishing_bobber`。
pub const ENTITY_FISHING_BOBBER: i32 = 162;
pub const ENTITY_SNOWBALL: i32 = 125;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectileKind {
    Arrow,
    Snowball,
    Egg,
    EnderPearl,
    FishingBobber,
}

impl ProjectileKind {
    pub fn from_item(item_name: &str) -> Option<Self> {
        match item_name {
            "minecraft:bow" | "minecraft:crossbow" | "minecraft:arrow" => Some(Self::Arrow),
            "minecraft:snowball" => Some(Self::Snowball),
            "minecraft:egg" => Some(Self::Egg),
            "minecraft:ender_pearl" => Some(Self::EnderPearl),
            "minecraft:fishing_rod" => Some(Self::FishingBobber),
            _ => None,
        }
    }

    pub fn entity_type(self) -> i32 {
        match self {
            Self::Arrow => ENTITY_ARROW,
            Self::Snowball => ENTITY_SNOWBALL,
            Self::Egg => ENTITY_EGG,
            Self::EnderPearl => ENTITY_ENDER_PEARL,
            Self::FishingBobber => ENTITY_FISHING_BOBBER,
        }
    }

    /// 原版 26.4.1 各类投射物 `getDefaultGravity()` 字节码常量：
    /// `AbstractArrow` 0.05d；`ThrowableProjectile`（雪球/鸡蛋/末影珍珠）0.03d；
    /// `FishingHook.GRAVITY` 0.03f。
    pub fn gravity(self) -> f64 {
        match self {
            Self::Arrow => 0.05,
            Self::Snowball | Self::Egg | Self::EnderPearl | Self::FishingBobber => 0.03,
        }
    }

    /// 原版空气阻力：`AbstractArrow.getAirDrag()` 与 `ThrowableProjectile.getAirDrag()` 均为 0.99f。
    pub fn air_drag(self) -> f64 {
        0.99
    }

    /// 默认初速度（格/tick）；弓/弩/浮标实际速度由 `launch_with_speed` 覆盖。
    pub fn speed(self) -> f64 {
        match self {
            Self::Arrow => 1.8,
            Self::Snowball | Self::Egg => 1.2,
            Self::EnderPearl => 1.1,
            Self::FishingBobber => 3.0,
        }
    }

    pub fn damage(self) -> f32 {
        match self {
            Self::Arrow => 6.0,
            Self::Snowball | Self::Egg | Self::EnderPearl | Self::FishingBobber => 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Projectile {
    pub entity_id: i32,
    pub uuid: [u8; 16],
    pub owner: Uuid,
    pub dimension: String,
    pub kind: ProjectileKind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub age_ticks: u64,
    /// 实际命中伤害（弓蓄力/力量附魔/弩暴击由 `with_ranged_params` 写入）。
    pub damage: f32,
    /// 穿透等级（弩 `piercing` 附魔，0 表示无穿透）。
    pub piercing: u8,
    /// 暴击箭（满蓄弓或弩箭，命中时追加原版 `AbstractArrow.onHitEntity` 暴击随机量）。
    pub crit: bool,
}

impl Projectile {
    /// 按俯仰/偏航初始化初速度（角度制，与玩家 `yaw`/`pitch` 约定一致）。
    pub fn launch(
        entity_id: i32,
        owner: Uuid,
        dimension: &str,
        kind: ProjectileKind,
        x: f64,
        y: f64,
        z: f64,
        yaw_degrees: f32,
        pitch_degrees: f32,
    ) -> Self {
        Self::launch_with_speed(
            entity_id,
            owner,
            dimension,
            kind,
            x,
            y,
            z,
            yaw_degrees,
            pitch_degrees,
            kind.speed(),
        )
    }

    /// 按显式初速度（格/tick）发射，供 26.4.1 弓 `charge*3`、弩 `3.15/1.6` 与鱼漂 `3.0` 使用。
    #[allow(clippy::too_many_arguments)]
    pub fn launch_with_speed(
        entity_id: i32,
        owner: Uuid,
        dimension: &str,
        kind: ProjectileKind,
        x: f64,
        y: f64,
        z: f64,
        yaw_degrees: f32,
        pitch_degrees: f32,
        speed: f64,
    ) -> Self {
        let yaw = (yaw_degrees as f64).to_radians();
        let pitch = (pitch_degrees as f64).to_radians();
        let cos_pitch = pitch.cos();
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&entity_id.to_be_bytes());
        bytes[4..8].copy_from_slice(&0x5A1B_3C4D_u32.to_be_bytes());
        bytes[15] = 0x03;
        Self {
            entity_id,
            uuid: bytes,
            owner,
            dimension: dimension.to_string(),
            kind,
            x,
            y,
            z,
            vx: yaw.sin() * cos_pitch * speed,
            vy: -pitch.sin() * speed,
            vz: -yaw.cos() * cos_pitch * speed,
            age_ticks: 0,
            damage: kind.damage(),
            piercing: 0,
            crit: false,
        }
    }

    /// 写入箭实体的蓄力/附魔伤害与暴击/穿透标记。
    pub fn with_ranged_params(mut self, damage: f32, crit: bool, piercing: u8) -> Self {
        self.damage = damage;
        self.crit = crit;
        self.piercing = piercing;
        self
    }

    pub fn spawn_frames(&self) -> Vec<(&'static str, Vec<u8>)> {
        self.spawn_frames_with_data(0)
    }

    /// `ClientboundAddEntityPacket.data`：26.4.1 `FishingHook.recreateFromPacket`
    /// 从该字段读取 `owner` 玩家实体 ID 以在客户端绘制钓线；其余投射物为 0。
    pub fn spawn_frames_with_data(&self, data: i32) -> Vec<(&'static str, Vec<u8>)> {
        let yaw = self.vx.atan2(-self.vz).to_degrees() as f32;
        let pitch = self.vy.atan2(self.vx.hypot(self.vz)).to_degrees() as f32;
        vec![(
            PACKET_ADD_ENTITY,
            add_entity_payload_with_data(
                self.entity_id,
                &self.uuid,
                self.kind.entity_type(),
                self.x,
                self.y,
                self.z,
                0.0,
                yaw,
                pitch,
                data,
            ),
        )]
    }

    /// 推进 1 tick 弹道；返回 `false` 表示超时需移除。
    ///
    /// 对齐 26.4.1 字节码顺序：
    /// - `AbstractArrow.tick`：先 `setPos(pos + delta)`，再 `applyInertia(0.99f)`，
    ///   最后 `applyGravity()`（`vy = vy × 0.99 - 0.05`）。
    /// - `ThrowableProjectile.tick`：先 `applyGravity()`，再 `applyInertia(0.99f)`
    ///   （`v = (v - g) × 0.99`），最后 `setPos(pos + delta)`。
    pub fn step(&mut self) -> bool {
        self.age_ticks += 1;
        let drag = self.kind.air_drag();
        let gravity = self.kind.gravity();
        match self.kind {
            ProjectileKind::Arrow => {
                self.x += self.vx;
                self.y += self.vy;
                self.z += self.vz;
                self.vx *= drag;
                self.vy = self.vy * drag - gravity;
                self.vz *= drag;
            }
            ProjectileKind::Snowball
            | ProjectileKind::Egg
            | ProjectileKind::EnderPearl
            | ProjectileKind::FishingBobber => {
                self.vx *= drag;
                self.vz *= drag;
                self.vy = (self.vy - gravity) * drag;
                self.x += self.vx;
                self.y += self.vy;
                self.z += self.vz;
            }
        }
        self.age_ticks < 200
    }
}

/// 与 [`crate::codec::add_entity_payload`] 完全一致，仅把 `data` 字段改为参数。
/// 26.4.1 `FishingHook.recreateFromPacket` 用该字段关联钓线所属玩家实体 ID。
fn add_entity_payload_with_data(
    entity_id: i32,
    uuid: &[u8; 16],
    type_id: i32,
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    head_yaw: f32,
    data: i32,
) -> Vec<u8> {
    use crate::codec::{pack_degrees, write_varint};
    let mut out = Vec::with_capacity(48);
    write_varint(&mut out, entity_id);
    out.extend_from_slice(uuid);
    write_varint(&mut out, type_id);
    out.extend_from_slice(&x.to_bits().to_be_bytes());
    out.extend_from_slice(&y.to_bits().to_be_bytes());
    out.extend_from_slice(&z.to_bits().to_be_bytes());
    out.push(0x00); // movement Vec3(0,0,0) 的 LP_STREAM_CODEC 单字节回退
    out.push(pack_degrees(pitch));
    out.push(pack_degrees(yaw));
    out.push(pack_degrees(head_yaw));
    write_varint(&mut out, data);
    out
}

#[derive(Default)]
pub struct ProjectileStore {
    items: Mutex<HashMap<(String, i32), Projectile>>,
    next_id: AtomicI32,
}

impl ProjectileStore {
    pub fn new() -> Self {
        Self {
            items: Mutex::new(HashMap::new()),
            next_id: AtomicI32::new(0x7000_0000),
        }
    }

    pub fn allocate_id(&self) -> i32 {
        self.next_id.fetch_add(1, Ordering::Relaxed)
    }

    pub fn insert(&self, p: Projectile) {
        let mut guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert((p.dimension.clone(), p.entity_id), p);
    }

    pub fn remove(&self, dimension: &str, entity_id: i32) -> Option<Projectile> {
        let mut guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&(dimension.to_string(), entity_id))
    }

    pub fn snapshot(&self) -> Vec<Projectile> {
        let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().cloned().collect()
    }

    /// 持锁原地只读遍历（与 `snapshot` 相同顺序），供按坐标过滤时避免全量克隆。
    /// 回调不得重入本 store 的任何加锁方法。
    pub(crate) fn for_each<F: FnMut(&Projectile)>(&self, mut f: F) {
        let guard = self.items.lock().unwrap_or_else(|e| e.into_inner());
        for p in guard.values() {
            f(p);
        }
    }
}

/// 弓箭伤害（力量附魔每级 +2.5）。
pub fn arrow_damage(power_level: i32) -> f32 {
    6.0 + power_level.max(0) as f32 * 2.5
}

/// 26.4.1 `BowItem.getPowerForTime(int)`：
/// `f = elapsed / 20f; f = f * (f * 2f + 1f) / 3f; return min(1f, f)`。
pub fn bow_power_for_time(elapsed_ticks: i32) -> f32 {
    let raw = elapsed_ticks.max(0) as f32 / 20.0;
    (raw * (raw * 2.0 + 1.0) / 3.0).clamp(0.0, 1.0)
}

/// 26.4.1 `Player.getAttackStrengthScale(0.5f)` + `baseDamageScaleFactor()`：
/// `p = clamp(ticks / 20f, 0, 1); 0.2f + 0.8f * p * p`。
pub fn attack_damage_scale(elapsed_ticks: u64) -> f32 {
    let p = (elapsed_ticks.min(20) as f32) / 20.0;
    0.2 + 0.8 * p * p
}

/// 26.4.1 `CrossbowItem.getChargeDuration`：`floor((1.25 - 0.25*quick_charge) * 20)`。
pub fn crossbow_charge_ticks(quick_charge_level: i32) -> i32 {
    let seconds = 1.25_f32 - 0.25 * quick_charge_level.clamp(0, 3) as f32;
    (seconds * 20.0).floor().max(1.0) as i32
}

pub fn crossbow_power_for_time(elapsed_ticks: i32, charge_ticks: i32) -> f32 {
    (elapsed_ticks.max(0) as f32 / charge_ticks.max(1) as f32).clamp(0.0, 1.0)
}

pub fn enchant_level(stack: &crate::player::ItemStack, id: &str) -> i32 {
    stack
        .enchantments
        .iter()
        .filter(|e| e.id.trim_start_matches("minecraft:") == id)
        .map(|e| e.level.max(1))
        .sum()
}

/// 确定性伪随机（仅用于弓暴击/浮标咬钩/战利品 rolls，不接入网络随机源）。
pub fn ranged_roll(seed: u64, salt: u64) -> u32 {
    crate::random_ticks::pseudo_rand(seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)) as u32
}

/// 26.4.1 `data/minecraft/loot_table/gameplay/fishing*.json` 权重（不含生物群系限定竹、
/// 附魔宝藏物品及水药水的降级实现）。返回 `(物品 ID, 数量)`。
pub fn fishing_loot_roll(seed: u64, tick: u64, luck: i32) -> (Option<u32>, i32) {
    let registry = crate::registry::Registry::get();
    let luck = luck.clamp(0, 3);
    let junk_w = (10 - 2 * luck).max(1);
    let fish_w = (85 - luck).max(1);
    let treasure_w = (5 + 2 * luck).max(1);
    let total = (junk_w + fish_w + treasure_w) as u32;
    let roll = ranged_roll(seed, tick ^ 0xA11) % total;
    let table: &[(&str, u32)] = if roll < junk_w as u32 {
        &[
            ("minecraft:lily_pad", 17),
            ("minecraft:leather_boots", 10),
            ("minecraft:leather", 10),
            ("minecraft:bone", 10),
            ("minecraft:string", 5),
            ("minecraft:fishing_rod", 2),
            ("minecraft:bowl", 10),
            ("minecraft:stick", 5),
            ("minecraft:ink_sac", 10),
            ("minecraft:tripwire_hook", 10),
            ("minecraft:rotten_flesh", 10),
        ]
    } else if roll < (junk_w + fish_w) as u32 {
        &[
            ("minecraft:cod", 60),
            ("minecraft:salmon", 25),
            ("minecraft:tropical_fish", 2),
            ("minecraft:pufferfish", 13),
        ]
    } else {
        &[
            ("minecraft:name_tag", 1),
            ("minecraft:saddle", 1),
            ("minecraft:bow", 1),
            ("minecraft:fishing_rod", 1),
            ("minecraft:book", 1),
            ("minecraft:nautilus_shell", 1),
        ]
    };
    let sum: u32 = table.iter().map(|(_, w)| *w).sum();
    let pick = ranged_roll(seed, tick ^ 0xB22) % sum;
    let mut acc = 0;
    for &(name, weight) in table {
        acc += weight;
        if pick < acc {
            let count = if name == "minecraft:ink_sac" { 10 } else { 1 };
            return (registry.item_id(name), count);
        }
    }
    (None, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projectile_launch_and_trajectory_follow_vanilla_angles() {
        let mut p = Projectile::launch(
            1,
            Uuid::nil(),
            "minecraft:overworld",
            ProjectileKind::Arrow,
            8.5,
            64.0,
            8.5,
            0.0,
            0.0,
        );
        assert!(p.vz < -1.7);
        assert!(p.vx.abs() < 1e-9);
        assert_eq!(p.kind.entity_type(), ENTITY_ARROW);
        assert!(p.step());
        assert!(p.vy < 0.0);
        assert!(p.z < 8.5);
    }

    #[test]
    fn projectile_kind_from_held_item_matches() {
        assert_eq!(
            ProjectileKind::from_item("minecraft:bow"),
            Some(ProjectileKind::Arrow)
        );
        assert_eq!(
            ProjectileKind::from_item("minecraft:ender_pearl"),
            Some(ProjectileKind::EnderPearl)
        );
        assert_eq!(ProjectileKind::from_item("minecraft:stone"), None);
        assert_eq!(arrow_damage(2), 11.0);
    }
}
