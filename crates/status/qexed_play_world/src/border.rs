//! 世界边界（`/worldborder`）：中心、尺寸/插值、警告与边界外伤害，持久化到
//! 管理目录 `qexed-border.json`。

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::codec::{PACKET_INITIALIZE_BORDER, initialize_border_payload};

/// 原版默认边界边长。
pub const DEFAULT_SIZE: f64 = 59_999_968.0;
/// 原版绝对最大坐标范围。
pub const ABSOLUTE_MAX_SIZE: i32 = 29_999_984;
pub const MIN_SIZE: f64 = 1.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorldBorder {
    pub center_x: f64,
    pub center_z: f64,
    /// 当前边长（插值过程中每 tick 更新）。
    pub size: f64,
    /// 插值起点边长。
    #[serde(default)]
    pub old_size: f64,
    /// 插值目标边长。
    #[serde(default)]
    pub target_size: f64,
    /// 插值已进行 tick 数。
    #[serde(default)]
    pub lerp_ticks: i64,
    /// 插值总 tick 数（0 表示无插值）。
    #[serde(default)]
    pub lerp_total: i64,
    pub warning_blocks: i32,
    pub warning_time: i32,
    pub damage_per_block: f32,
    pub damage_buffer: f64,
}

impl Default for WorldBorder {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_z: 0.0,
            size: DEFAULT_SIZE,
            old_size: DEFAULT_SIZE,
            target_size: DEFAULT_SIZE,
            lerp_ticks: 0,
            lerp_total: 0,
            warning_blocks: 5,
            warning_time: 15,
            damage_per_block: 0.2,
            damage_buffer: 5.0,
        }
    }
}

impl WorldBorder {
    pub fn load(dir: Option<&Path>) -> Self {
        let Some(dir) = dir else {
            return Self::default();
        };
        let path = dir.join("qexed-border.json");
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(mut border) => {
                border.sanitize();
                border
            }
            Err(err) => {
                log::warn!("failed to parse {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save(&self, dir: Option<&Path>) {
        let Some(dir) = dir else {
            return;
        };
        let _ = fs::create_dir_all(dir);
        let path = dir.join("qexed-border.json");
        match serde_json::to_string_pretty(self) {
            Ok(raw) => {
                if let Err(err) = fs::write(&path, raw) {
                    log::warn!("failed to write {}: {err}", path.display());
                }
            }
            Err(err) => log::warn!("failed to serialize border: {err}"),
        }
    }

    fn sanitize(&mut self) {
        if !self.center_x.is_finite() {
            self.center_x = 0.0;
        }
        if !self.center_z.is_finite() {
            self.center_z = 0.0;
        }
        if !self.size.is_finite() || self.size <= 0.0 {
            self.size = DEFAULT_SIZE;
        }
        self.size = self.size.clamp(MIN_SIZE, DEFAULT_SIZE);
        if !self.old_size.is_finite() || self.old_size <= 0.0 {
            self.old_size = self.size;
        }
        if !self.target_size.is_finite() || self.target_size <= 0.0 {
            self.target_size = self.size;
        }
        self.lerp_total = self.lerp_total.max(0);
        self.lerp_ticks = self.lerp_ticks.clamp(0, self.lerp_total);
        if self.lerp_total == 0 {
            self.old_size = self.size;
            self.target_size = self.size;
            self.lerp_ticks = 0;
        }
        self.warning_blocks = self.warning_blocks.clamp(0, 29_999_984);
        self.warning_time = self.warning_time.clamp(0, 15);
        if !self.damage_per_block.is_finite() || self.damage_per_block < 0.0 {
            self.damage_per_block = 0.2;
        }
        if !self.damage_buffer.is_finite() || self.damage_buffer < 0.0 {
            self.damage_buffer = 5.0;
        }
    }

    pub fn set_size(&mut self, size: f64, seconds: f64) {
        let size = size.clamp(MIN_SIZE, DEFAULT_SIZE);
        if !seconds.is_finite() || seconds <= 0.0 {
            self.size = size;
            self.old_size = size;
            self.target_size = size;
            self.lerp_ticks = 0;
            self.lerp_total = 0;
            return;
        }
        self.old_size = self.size;
        self.target_size = size;
        self.lerp_ticks = 0;
        self.lerp_total = (seconds * 20.0).round().max(1.0) as i64;
    }

    pub fn set_center(&mut self, x: f64, z: f64) {
        if x.is_finite() {
            self.center_x = x;
        }
        if z.is_finite() {
            self.center_z = z;
        }
    }

    pub fn set_damage(&mut self, amount: f32, buffer: f64) {
        if amount.is_finite() && amount >= 0.0 {
            self.damage_per_block = amount;
        }
        if buffer.is_finite() && buffer >= 0.0 {
            self.damage_buffer = buffer;
        }
    }

    pub fn set_warning(&mut self, distance: Option<i32>, time: Option<i32>) {
        if let Some(distance) = distance {
            self.warning_blocks = distance.clamp(0, 29_999_984);
        }
        if let Some(time) = time {
            self.warning_time = time.clamp(0, 15);
        }
    }

    /// 推进 1 tick 的尺寸插值；返回是否变化（客户端自行插值，无需逐 tick 发包）。
    pub fn tick(&mut self) -> bool {
        if self.lerp_total <= 0 || self.lerp_ticks >= self.lerp_total {
            return false;
        }
        self.lerp_ticks += 1;
        let fraction = self.lerp_ticks as f64 / self.lerp_total as f64;
        self.size = self.old_size + (self.target_size - self.old_size) * fraction;
        if self.lerp_ticks >= self.lerp_total {
            self.size = self.target_size;
            self.old_size = self.size;
            self.target_size = self.size;
            self.lerp_total = 0;
            self.lerp_ticks = 0;
        }
        true
    }

    /// 边界是否包含 `(x, z)`。
    pub fn contains(&self, x: f64, z: f64) -> bool {
        let half = self.size / 2.0;
        (x - self.center_x).abs() <= half && (z - self.center_z).abs() <= half
    }

    /// 距边界的超出距离（方块）；边界内返回 0。
    pub fn distance_outside(&self, x: f64, z: f64) -> f64 {
        let half = self.size / 2.0;
        let dx = ((x - self.center_x).abs() - half).max(0.0);
        let dz = ((z - self.center_z).abs() - half).max(0.0);
        dx.max(dz)
    }

    /// 单次边界伤害（已乘难度倍率）；在缓冲区外按每方块伤害线性计算。
    pub fn damage_at(&self, x: f64, z: f64, difficulty_multiplier: f32) -> f32 {
        let outside = self.distance_outside(x, z);
        if outside <= 0.0 {
            return 0.0;
        }
        let effective = (outside - self.damage_buffer).max(0.0);
        (effective * self.damage_per_block as f64 * difficulty_multiplier as f64) as f32
    }

    /// 完整 `initialize_border` 帧（客户端按 old/new/lerpTime 自行插值）。
    pub fn initialize_frame(&self) -> (&'static str, Vec<u8>) {
        let (old_size, new_size, lerp_time) = if self.lerp_total > 0 {
            (
                self.old_size,
                self.target_size,
                (self.lerp_total - self.lerp_ticks).max(1),
            )
        } else {
            (self.size, self.size, 0)
        };
        (
            PACKET_INITIALIZE_BORDER,
            initialize_border_payload(
                self.center_x,
                self.center_z,
                old_size,
                new_size,
                lerp_time,
                ABSOLUTE_MAX_SIZE,
                self.warning_blocks,
                self.warning_time,
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_lerp_interpolates_and_finishes() {
        let mut border = WorldBorder::default();
        border.set_size(100.0, 1.0);
        assert_eq!(border.size, DEFAULT_SIZE);
        assert_eq!(border.lerp_total, 20);
        for _ in 0..10 {
            assert!(border.tick());
        }
        let mid = border.size;
        assert!(mid < DEFAULT_SIZE && mid > 100.0);
        for _ in 0..10 {
            border.tick();
        }
        assert_eq!(border.size, 100.0);
        assert_eq!(border.lerp_total, 0);
        assert!(!border.tick());
    }

    #[test]
    fn contains_distance_and_damage_match_center_and_buffer() {
        let mut border = WorldBorder::default();
        border.set_size(100.0, 0.0);
        border.set_center(100.0, -50.0);
        border.set_damage(0.2, 5.0);
        assert!(border.contains(150.0, -50.0));
        assert!(!border.contains(151.0, -50.0));
        assert_eq!(border.distance_outside(150.0, -50.0), 0.0);
        assert_eq!(border.distance_outside(160.0, -50.0), 10.0);
        assert_eq!(border.damage_at(150.0, -50.0, 1.0), 0.0);
        assert_eq!(border.damage_at(160.0, -50.0, 2.0).to_bits(), 2.0_f32.to_bits());

        let frame = border.initialize_frame();
        assert_eq!(frame.0, PACKET_INITIALIZE_BORDER);
        assert_eq!(frame.1.len(), 39);
    }
}
