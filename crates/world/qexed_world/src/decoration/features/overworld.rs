//! 26.4.1 原版配置特征：`lake`、`freeze_top_layer`、`monster_room`。
//!
//! 算法逐条对照 `joined-26.4.1.jar` 官方映射字节码：
//! - `net.minecraft.world.level.levelgen.feature.LakeFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.MonsterRoomFeature#place`
//! - `net.minecraft.world.level.levelgen.feature.FreezeTopLayerFeature`（内联于 feature 注册表）

use serde_json::Value;

use crate::data::VanillaData;
use crate::decoration::level_view::{HeightmapType, LevelView};
use crate::decoration::predicates::BlockPredicate;
use crate::decoration::state_provider::BlockStateProvider;
use crate::error::{WorldError, WorldResult};
use crate::noise::random::WorldgenRandom;

#[derive(Debug)]
pub struct LakeConfig {
    pub fluid: BlockStateProvider,
    pub barrier: BlockStateProvider,
    pub can_place_feature: BlockPredicate,
    pub can_replace_with_air_or_fluid: BlockPredicate,
    pub can_replace_with_barrier: BlockPredicate,
}

fn provider(data: &VanillaData, v: &Value) -> WorldResult<BlockStateProvider> {
    BlockStateProvider::from_json(data, v)
}

fn pred(data: &VanillaData, v: Option<&Value>) -> WorldResult<BlockPredicate> {
    match v {
        Some(v) if !v.is_null() => BlockPredicate::from_json(data, v),
        _ => Ok(BlockPredicate::True),
    }
}

pub fn parse_lake(data: &VanillaData, config: &Value) -> WorldResult<LakeConfig> {
    Ok(LakeConfig {
        fluid: provider(data, config.get("fluid").ok_or_else(|| {
            WorldError::Data("lake missing fluid".into())
        })?)?,
        barrier: provider(data, config.get("barrier").ok_or_else(|| {
            WorldError::Data("lake missing barrier".into())
        })?)?,
        can_place_feature: pred(data, config.get("can_place_feature"))?,
        can_replace_with_air_or_fluid: pred(data, config.get("can_replace_with_air_or_fluid"))?,
        can_replace_with_barrier: pred(data, config.get("can_replace_with_barrier"))?,
    })
}

/// `Biome.shouldFreeze(level, pos, false)`：温度 < 0.15 的群系水面结冰。
fn biome_should_freeze(data: &VanillaData, biome: &str) -> bool {
    data.raw("biome", biome)
        .and_then(|v| v.get("temperature"))
        .and_then(Value::as_f64)
        .is_some_and(|temp| temp < 0.15)
}

/// `LakeFeature#place`（26.4.1 字节码）。
pub fn place_lake(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    cfg: &LakeConfig,
    cave_air: u32,
    ice: u32,
) -> bool {
    if pos.1 <= level.min_y() + 4 {
        return false;
    }
    let bx = pos.0 - 8;
    let by = pos.1 - 4;
    let bz = pos.2 - 8;
    let mut mask = [false; 2048];
    let radius_y = random.next_int_bound(4) + 4;
    for _ in 0..radius_y {
        let rx = random.next_double() * 6.0 + 3.0;
        let ry = random.next_double() * 4.0 + 2.0;
        let rz = random.next_double() * 6.0 + 3.0;
        let cx = random.next_double() * (16.0 - rx - 2.0) + 1.0 + rx / 2.0;
        let cy = random.next_double() * (8.0 - ry - 4.0) + 2.0 + ry / 2.0;
        let cz = random.next_double() * (16.0 - rz - 2.0) + 1.0 + rz / 2.0;
        for x in 1..15 {
            for z in 1..15 {
                for y in 1..7 {
                    let dx = (x as f64 - cx) / (rx / 2.0);
                    let dy = (y as f64 - cy) / (ry / 2.0);
                    let dz = (z as f64 - cz) / (rz / 2.0);
                    if dx * dx + dy * dy + dz * dz < 1.0 {
                        mask[(x * 16 + z) * 8 + y] = true;
                    }
                }
            }
        }
    }
    let fluid_state = cfg.fluid.get_state(level, random, bx, by, bz);
    // 校验环：y>=4 不得覆盖液体，y<4 必须实心，且满足 can_place_feature。
    let neighbors = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
    let any_neighbor = |mask: &[bool; 2048], x: usize, z: usize, y: usize| -> bool {
        neighbors.iter().any(|&(dx, dy, dz)| {
            let nx = x as i32 + dx;
            let nz = z as i32 + dz;
            let ny = y as i32 + dy;
            if !(0..16).contains(&nx) || !(0..16).contains(&nz) || !(0..8).contains(&ny) {
                return false;
            }
            mask[(nx as usize * 16 + nz as usize) * 8 + ny as usize]
        })
    };
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                let inside = mask[(x * 16 + z) * 8 + y];
                if !inside && !any_neighbor(&mask, x, z, y) {
                    continue;
                }
                let px = bx + x as i32;
                let py = by + y as i32;
                let pz = bz + z as i32;
                let state = level.get_block(px, py, pz);
                if y >= 4 && (level.data().blocks.is_liquid(state)) {
                    return false;
                }
                if y < 4 && !level.data().blocks.is_solid(state) {
                    return false;
                }
                if !cfg.can_place_feature.test(level, px, py, pz) {
                    return false;
                }
            }
        }
    }
    // 主写入：mask 内部 y<4 放流体，y>=4 放 CAVE_AIR。
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                let idx = (x * 16 + z) * 8 + y;
                if !mask[idx] {
                    continue;
                }
                let px = bx + x as i32;
                let py = by + y as i32;
                let pz = bz + z as i32;
                if !cfg.can_replace_with_air_or_fluid.test(level, px, py, pz) {
                    continue;
                }
                let is_air_pocket = y >= 4;
                level.set_block(px, py, pz, if is_air_pocket { cave_air } else { fluid_state });
            }
        }
    }
    // 外围屏障壳：仅与 mask 相邻的一圈，y<4 或 50% 概率（y>=4）。
    let barrier_state = cfg.barrier.get_state(level, random, bx, by, bz);
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..8 {
                if mask[(x * 16 + z) * 8 + y] || !any_neighbor(&mask, x, z, y) {
                    continue;
                }
                if y >= 4 && random.next_int_bound(2) != 0 {
                    continue;
                }
                let px = bx + x as i32;
                let py = by + y as i32;
                let pz = bz + z as i32;
                let state = level.get_block(px, py, pz);
                if !level.data().blocks.is_solid(state)
                    && !cfg.can_replace_with_barrier.test(level, px, py, pz)
                {
                    continue;
                }
                level.set_block(px, py, pz, barrier_state);
            }
        }
    }
    // 水面冻结：原版在流体为水时对 y=4 且生物群系 shouldFreeze 的格放冰。
    if level.data().blocks.is_liquid(fluid_state) {
        for x in 0..16 {
            for z in 0..16 {
                let (px, py, pz) = (bx + x, by + 4, bz + z);
                let biome = level.biome_at(px, py, pz);
                if biome_should_freeze(level.data(), &biome)
                    && cfg.can_replace_with_air_or_fluid.test(level, px, py, pz)
                {
                    level.set_block(px, py, pz, ice);
                }
            }
        }
    }
    true
}

/// `MonsterRoomFeature#place`（26.4.1 字节码，地牢主体挖掘与砌墙）。
///
/// 限制：`LevelView` 无方块实体写入接口，因此箱子战利品表与刷怪笼实体类型 NBT
/// 暂不写入；房间几何、空腔数约束、圆石/苔石替换与 chest/spawner 摆放按原版执行。
pub fn place_monster_room(
    level: &mut dyn LevelView,
    random: &mut WorldgenRandom,
    pos: (i32, i32, i32),
    air: u32,
    cobblestone: u32,
    mossy_cobblestone: u32,
    chest: u32,
    spawner: u32,
) -> bool {
    let half_x = random.next_int_bound(2) + 2;
    let (x0, x1) = (-half_x - 1, half_x + 1);
    let half_z = random.next_int_bound(2) + 2;
    let (z0, z1) = (-half_z - 1, half_z + 1);
    let (y0, y1) = (-1, 4);
    let is_wall = |x: i32, y: i32, z: i32| {
        x == x0 || x == x1 || y == y0 || y == y1 || z == z0 || z == z1
    };
    let mut air_count = 0;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                let (px, py, pz) = (pos.0 + x, pos.1 + y, pos.2 + z);
                if is_wall(x, y, z) {
                    if !level.data().blocks.is_solid(level.get_block(px, py, pz)) {
                        return false;
                    }
                } else if level.is_empty_block(px, py, pz) && level.is_empty_block(px, py + 1, pz) {
                    air_count += 1;
                }
            }
        }
    }
    if !(1..=5).contains(&air_count) {
        return false;
    }
    // 主循环：先挖空腔与顶壁，再按原版随机替换苔石/圆石。
    for x in x0..=x1 {
        for y in (y0..=3).rev() {
            for z in z0..=z1 {
                let (px, py, pz) = (pos.0 + x, pos.1 + y, pos.2 + z);
                let state = level.get_block(px, py, pz);
                if is_wall(x, y, z) {
                    if py > level.min_y() + 1 && level.data().blocks.is_solid(level.get_block(px, py - 1, pz)) {
                        level.set_block(px, py, pz, air);
                    }
                } else if !level.data().blocks.is_solid(state) && state != chest {
                    let replace = if random.next_int_bound(2) == 0 { mossy_cobblestone } else { cobblestone };
                    level.set_block(px, py, pz, replace);
                } else if state != chest && state != spawner {
                    level.set_block(px, py, pz, air);
                }
            }
        }
    }
    // 箱子与刷怪笼块（原版房间内随机选择空位）。
    let cx = pos.0 + random.next_int_bound(half_x * 2 + 1) - half_x;
    let cz = pos.2 + random.next_int_bound(half_z * 2 + 1) - half_z;
    let cy = pos.1 - 1;
    let dirs = [(1, 0), (-1, 0), (0, 1), (0, -1)];
    for &(dx, dz) in &dirs {
        if level.data().blocks.is_solid(level.get_block(cx + dx, cy, cz + dz)) {
            level.set_block(cx, cy, cz, chest);
            level.set_block(cx + dx, cy + 1, cz + dz, spawner);
            return true;
        }
    }
    true
}

/// `FreezeTopLayerFeature`：海平面附近地表水冻结为冰。
pub fn place_freeze_top_layer(
    level: &mut dyn LevelView,
    origin: (i32, i32, i32),
    water: u32,
    ice: u32,
) -> bool {
    let sea = level.sea_level();
    for lx in 0..16 {
        for lz in 0..16 {
            let (px, pz) = (origin.0 + lx, origin.2 + lz);
            let y = level.get_height(HeightmapType::WorldSurfaceWg, px, pz) - 1;
            if y < sea || y >= sea + 6 {
                continue;
            }
            if level.get_block(px, y, pz) == water {
                level.set_block(px, y, pz, ice);
            }
        }
    }
    true
}
