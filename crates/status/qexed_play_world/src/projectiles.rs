//! 原版投射物实体（弓箭/雪球/鸡蛋/末影珍珠）：重力弹道、碰撞与命中结算。

use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;

use uuid::Uuid;

use crate::codec::{add_entity_payload, PACKET_ADD_ENTITY};

/// 26.4.1 官方实体类型 ID（由 `entity_ids.tsv` 导出）。
pub const ENTITY_ARROW: i32 = 6;
pub const ENTITY_EGG: i32 = 40;
pub const ENTITY_ENDER_PEARL: i32 = 45;
pub const ENTITY_SNOWBALL: i32 = 125;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectileKind {
    Arrow,
    Snowball,
    Egg,
    EnderPearl,
}

impl ProjectileKind {
    pub fn from_item(item_name: &str) -> Option<Self> {
        match item_name {
            "minecraft:bow" | "minecraft:crossbow" | "minecraft:arrow" => Some(Self::Arrow),
            "minecraft:snowball" => Some(Self::Snowball),
            "minecraft:egg" => Some(Self::Egg),
            "minecraft:ender_pearl" => Some(Self::EnderPearl),
            _ => None,
        }
    }

    pub fn entity_type(self) -> i32 {
        match self {
            Self::Arrow => ENTITY_ARROW,
            Self::Snowball => ENTITY_SNOWBALL,
            Self::Egg => ENTITY_EGG,
            Self::EnderPearl => ENTITY_ENDER_PEARL,
        }
    }

    /// 原版 26.4.1 各类投射物 `getDefaultGravity()` 字节码常量：
    /// `AbstractArrow` 0.05d；`ThrowableProjectile`（雪球/鸡蛋/末影珍珠）0.03d。
    pub fn gravity(self) -> f64 {
        match self {
            Self::Arrow => 0.05,
            Self::Snowball | Self::Egg | Self::EnderPearl => 0.03,
        }
    }

    /// 原版空气阻力：`AbstractArrow.getAirDrag()` 与 `ThrowableProjectile.getAirDrag()` 均为 0.99f。
    pub fn air_drag(self) -> f64 {
        0.99
    }

    pub fn speed(self) -> f64 {
        match self {
            Self::Arrow => 1.8,
            Self::Snowball | Self::Egg => 1.2,
            Self::EnderPearl => 1.1,
        }
    }

    pub fn damage(self) -> f32 {
        match self {
            Self::Arrow => 6.0,
            Self::Snowball | Self::Egg | Self::EnderPearl => 0.0,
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
        let yaw = (yaw_degrees as f64).to_radians();
        let pitch = (pitch_degrees as f64).to_radians();
        let cos_pitch = pitch.cos();
        let speed = kind.speed();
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
        }
    }

    pub fn spawn_frames(&self) -> Vec<(&'static str, Vec<u8>)> {
        let yaw = self.vx.atan2(-self.vz).to_degrees() as f32;
        let pitch = self.vy.atan2(self.vx.hypot(self.vz)).to_degrees() as f32;
        vec![(
            PACKET_ADD_ENTITY,
            add_entity_payload(
                self.entity_id,
                &self.uuid,
                self.kind.entity_type(),
                self.x,
                self.y,
                self.z,
                0.0,
                yaw,
                pitch,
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
            ProjectileKind::Snowball | ProjectileKind::Egg | ProjectileKind::EnderPearl => {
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
