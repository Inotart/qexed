//! 严格方块测试所需的最小世界观测/重置扩展（进程内、无网络）。
//!
//! 这些方法通过真实 `PlayWorld` 的公开扩展点读取/重置内部调度状态，
//! 不是并行测试世界，也不改变正常服务端行为。

use crate::block_entities::BlockEntity;
use crate::codec::{CHUNK_HEIGHT, MIN_Y};
use crate::world::PlayWorld;
use crate::OVERWORLD;
use std::collections::HashSet;

/// 计划刻可观测项（B2）：当前排队的红石中继器延迟刻。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledTickInfo {
    pub dimension: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// 相对当前 `world_tick` 还剩多少 tick（<=0 表示本 tick 到期）。
    pub remaining_ticks: i64,
    pub target_powered: bool,
}

/// 区块全量快照：每个坐标的 `block_state_id`（含空气）+ 全部 BlockEntity NBT。
#[derive(Debug, Clone, PartialEq)]
pub struct StrictChunkSnapshot {
    pub dimension: String,
    pub cx: i32,
    pub cz: i32,
    /// 按 `(y, lz, lx)` 展平的 `16 * CHUNK_HEIGHT * 16` 个 state ID，含空气。
    pub states: Vec<u32>,
    /// 全量状态哈希（FNV-1a 64，逐坐标 + state ID；空→空或 ID 互换都会改变哈希）。
    pub state_hash: u64,
    /// 区块内全部方块实体快照（按 `(x,y,z)` 排序）。
    pub block_entities: Vec<BlockEntitySnapshot>,
}

/// 单个 BlockEntity 快照（A2/A3：存在性、类型与完整 NBT 分开可断言）。
#[derive(Debug, Clone, PartialEq)]
pub struct BlockEntitySnapshot {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: String,
    pub entity_type: i32,
    pub nbt: qexed_nbt::Tag,
}

impl BlockEntitySnapshot {
    pub fn from(be: &BlockEntity) -> Self {
        Self {
            x: be.x,
            y: be.y,
            z: be.z,
            id: be.id.to_string(),
            entity_type: be.entity_type,
            nbt: be.to_nbt(),
        }
    }
}

fn fnv1a_update(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x100_0000_01b3);
    }
}

impl StrictChunkSnapshot {
    /// 从当前已缓存区块读取全量状态与 BlockEntity；区块未加载返回 `None`。
    pub fn capture(world: &PlayWorld, dimension: &str, cx: i32, cz: i32) -> Option<Self> {
        let chunk = world.chunk_arc(dimension, cx, cz)?;
        let air = u32::from(crate::registry::AIR_STATE_ID);
        let mut states = Vec::with_capacity(16 * CHUNK_HEIGHT as usize * 16);
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for y in MIN_Y..MIN_Y + CHUNK_HEIGHT {
            for lz in 0..16 {
                for lx in 0..16 {
                    let id = chunk.block(lx, y, lz).unwrap_or(air);
                    states.push(id);
                    fnv1a_update(&mut hash, &(cx * 16 + lx).to_le_bytes());
                    fnv1a_update(&mut hash, &y.to_le_bytes());
                    fnv1a_update(&mut hash, &(cz * 16 + lz).to_le_bytes());
                    fnv1a_update(&mut hash, &id.to_le_bytes());
                }
            }
        }
        let mut block_entities: Vec<BlockEntitySnapshot> = chunk
            .block_entities
            .iter()
            .map(BlockEntitySnapshot::from)
            .collect();
        block_entities.sort_by_key(|be| (be.x, be.y, be.z, be.id.clone()));
        Some(Self {
            dimension: dimension.to_string(),
            cx,
            cz,
            states,
            state_hash: hash,
            block_entities,
        })
    }

    /// 仅比较全量方块状态（A1）。
    pub fn states_equal(&self, other: &Self) -> bool {
        self.state_hash == other.state_hash && self.states == other.states
    }

    /// BE 存在性（A3①）：坐标集合一致。
    pub fn block_entity_positions(&self) -> Vec<(i32, i32, i32)> {
        self.block_entities.iter().map(|be| (be.x, be.y, be.z)).collect()
    }

    /// BE 类型（A3②）：`(坐标 -> id/entity_type)` 一致。
    pub fn block_entity_types(&self) -> Vec<((i32, i32, i32), String, i32)> {
        self.block_entities
            .iter()
            .map(|be| ((be.x, be.y, be.z), be.id.clone(), be.entity_type))
            .collect()
    }

    /// BE 完整 NBT（A2）：逐字段一致。
    pub fn block_entities_equal(&self, other: &Self) -> bool {
        self.block_entities == other.block_entities
    }

    /// 严格全量相等：状态 + BE 存在性 + BE 类型 + BE NBT。
    pub fn strict_equal(&self, other: &Self) -> bool {
        self.dimension == other.dimension
            && self.cx == other.cx
            && self.cz == other.cz
            && self.states_equal(other)
            && self.block_entity_positions() == other.block_entity_positions()
            && self.block_entity_types() == other.block_entity_types()
            && self.block_entities_equal(other)
    }
}

/// 实体（非方块实体）快照（A4）：由运行时真实实体存储读取。
#[derive(Debug, Clone, PartialEq)]
pub struct EntitySnapshot {
    pub entity_id: i32,
    /// `primed_tnt` / `natural_mob` / `dropped_item` / `xp_orb` / `projectile`。
    pub category: &'static str,
    pub dimension: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// 自然生物/投射物的原版实体类型 ID；其他类别为 `None`。
    pub entity_type: Option<i32>,
    /// 引信剩余 tick（仅 `primed_tnt`）。
    pub fuse_ticks: Option<u64>,
}

impl PlayWorld {
    /// 观测当前世界中的全部实体（TNT / 自然生物 / 掉落物 / 经验球 / 投射物）。
    pub fn entity_snapshots_for_tests(&self) -> Vec<EntitySnapshot> {
        let mut out = Vec::new();
        let addr = self.world_addr();
        {
            for ((world_addr, entity_id), tnt) in super::tick_living::PRIMED_TNT_ENTITIES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .iter()
            {
                if *world_addr == addr {
                    out.push(EntitySnapshot {
                        entity_id: *entity_id,
                        category: "primed_tnt",
                        dimension: tnt.dimension.clone(),
                        x: tnt.x as f64 + 0.5,
                        y: tnt.center_y,
                        z: tnt.z as f64 + 0.5,
                        entity_type: None,
                        fuse_ticks: Some(tnt.fuse),
                    });
                }
            }
        }
        for mob in self.natural_mobs.alive_snapshot_all() {
            out.push(EntitySnapshot {
                entity_id: mob.entity_id,
                category: "natural_mob",
                dimension: mob.dimension.clone(),
                x: mob.x,
                y: mob.y,
                z: mob.z,
                entity_type: Some(mob.entity_type),
                fuse_ticks: None,
            });
        }
        for drop in self.dropped_items.snapshot() {
            out.push(EntitySnapshot {
                entity_id: drop.entity_id,
                category: "dropped_item",
                dimension: drop.dimension.clone(),
                x: drop.x,
                y: drop.y,
                z: drop.z,
                entity_type: None,
                fuse_ticks: None,
            });
        }
        for orb in self.xp_orbs.snapshot() {
            out.push(EntitySnapshot {
                entity_id: orb.entity_id,
                category: "xp_orb",
                dimension: orb.dimension.clone(),
                x: orb.x,
                y: orb.y,
                z: orb.z,
                entity_type: None,
                fuse_ticks: None,
            });
        }
        for proj in self.projectiles.snapshot() {
            out.push(EntitySnapshot {
                entity_id: proj.entity_id,
                category: "projectile",
                dimension: proj.dimension.clone(),
                x: proj.x,
                y: proj.y,
                z: proj.z,
                entity_type: None,
                fuse_ticks: None,
            });
        }
        out.sort_by_key(|e| (e.category, e.entity_id));
        out
    }

    /// C2：读取确定性随机种子（构造时由 `MicroWorld::with_seed` 注入）。
    pub fn seed_for_tests(&self) -> i64 {
        self.seed
    }

    /// 将指定区域方块导出为零依赖 `.rs` 结构文件（测试世界编辑器 `/testworld_export`）。
    pub fn export_test_world_rs(&self, args: &[&str]) -> Result<String, String> {
        let name = args.first().copied().ok_or("用法：/testworld_export <名称> [x1 y1 z1 x2 y2 z2]")?;
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err("结构名称仅允许字母数字、下划线和连字符".into());
        }
        let coords: [i32; 6] = if args.len() >= 7 {
            let mut vals = [0_i32; 6];
            for (i, raw) in args[1..7].iter().enumerate() {
                vals[i] = raw.parse().map_err(|_| format!("无效坐标：{raw}"))?;
            }
            vals
        } else {
            [0, 60, 0, 15, 80, 15]
        };
        let (min, max) = (
            (coords[0].min(coords[3]), coords[1].min(coords[4]), coords[2].min(coords[5])),
            (coords[0].max(coords[3]), coords[1].max(coords[4]), coords[2].max(coords[5])),
        );
        if (max.0 - min.0) as i64 * (max.1 - min.1) as i64 * (max.2 - min.2) as i64 > 1_000_000 {
            return Err("导出区域过大（上限 1,000,000 格）".into());
        }
        let mut editor = qexed_test_world_editer::BlockEditor::new(name);
        for x in min.0..=max.0 {
            for y in min.1..=max.1 {
                for z in min.2..=max.2 {
                    if let Some(id) = self.get_block_in("minecraft:overworld", x, y, z)
                        && let Some(state) = self.registry.block_state_name(id)
                        && state != "minecraft:air"
                    {
                        editor.set(x, y, z, state);
                    }
                }
            }
        }
        let dir = std::env::var_os("QEXED_TEST_WORLD_EXPORT_DIR")
            .map(std::path::PathBuf::from)
            .or_else(|| self.save_dir.as_ref().map(|s| s.join("test_structures")))
            .unwrap_or_else(|| std::path::PathBuf::from("test_structures"));
        let path = dir.join(format!("{name}.rs"));
        editor.write_rs(&path).map_err(|e| e.to_string())?;
        Ok(format!("已导出 {} 个方块到 {}", editor.len(), path.display()))
    }

    /// 测试用：打开/关闭测试世界编辑器模式。
    pub fn set_test_world_editor_mode_for_tests(&self, enabled: bool) {
        self.test_world_editor
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    /// 同步收敛一次红石队列（严格放置结构后调用，不推进 tick）。
    pub fn propagate_redstone_now_for_tests(&self) {
        self.propagate_redstone_now();
    }

    /// 调整每 tick 红石更新预算（严格测试世界默认 64，满足 3ms/tick）。
    pub fn set_redstone_budget_for_tests(&self, budget: usize) {
        self.redstone_budget
            .store(budget.max(1), std::sync::atomic::Ordering::Relaxed);
    }
    /// 全量区块快照（含空气与全部 BlockEntity NBT）。
    pub fn strict_chunk_snapshot_for_tests(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
    ) -> Option<StrictChunkSnapshot> {
        StrictChunkSnapshot::capture(self, dimension, cx, cz)
    }

    /// B2：查询中继器计划刻队列（相对当前 `world_tick` 的剩余 tick）。
    pub fn scheduled_ticks_for_tests(&self) -> Vec<ScheduledTickInfo> {
        let now = self.world_tick.load(std::sync::atomic::Ordering::Relaxed) as i64;
        self.repeater_schedule
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(at, dimension, x, y, z, powered)| ScheduledTickInfo {
                dimension: dimension.clone(),
                x: *x,
                y: *y,
                z: *z,
                remaining_ticks: *at as i64 - now,
                target_powered: *powered,
            })
            .collect()
    }

    /// B2：查询当前流体待处理坐标队列。
    pub fn fluid_queue_for_tests(&self) -> Vec<(String, i32, i32, i32)> {
        let mut out: Vec<_> = self
            .fluid_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();
        out.sort();
        out
    }

    /// B2：查询按钮自动释放计划刻。
    pub fn button_releases_for_tests(&self) -> Vec<(u64, String, i32, i32, i32)> {
        self.button_releases
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// B3：查询当前方块事件队列（红石 PP/NC 级联位置）。
    pub fn block_event_queue_for_tests(&self) -> Vec<(String, i32, i32, i32)> {
        self.redstone_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot()
    }

    /// C1：清除指定区域内的实体、计划刻、方块事件与流体队列项，
    /// 避免严格放置用例之间的残留更新互相污染。返回清除的队列项数量。
    pub fn clear_simulation_area_for_tests(
        &self,
        dimension: &str,
        min: (i32, i32, i32),
        max: (i32, i32, i32),
    ) -> usize {
        let in_box = |x: i32, y: i32, z: i32| {
            x >= min.0 && x <= max.0 && y >= min.1 && y <= max.1 && z >= min.2 && z <= max.2
        };
        let mut cleared = 0;
        {
            let mut schedule = self
                .repeater_schedule
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let before = schedule.len();
            schedule.retain(|(_, d, x, y, z, _)| d != dimension || !in_box(*x, *y, *z));
            cleared += before - schedule.len();
        }
        {
            let mut queue = self
                .redstone_queue
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let before = queue.len();
            queue.retain(|(d, x, y, z)| d != dimension || !in_box(*x, *y, *z));
            cleared += before - queue.len();
        }
        {
            let mut queue = self
                .fluid_queue
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            queue.retain(|(d, x, y, z)| d != dimension || !in_box(*x, *y, *z));
        }
        {
            let mut releases = self
                .button_releases
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let before = releases.len();
            releases.retain(|(_, d, x, y, z)| d != dimension || !in_box(*x, *y, *z));
            cleared += before - releases.len();
        }
        // 实体清理：仅移除区域自然生物/掉落物/经验球，不动玩家会话。
        let mobs: Vec<i32> = self
            .natural_mobs
            .alive_snapshot_all()
            .iter()
            .filter(|m| m.dimension == dimension && in_box(m.x.floor() as i32, m.y.floor() as i32, m.z.floor() as i32))
            .map(|m| m.entity_id)
            .collect();
        for id in mobs {
            self.natural_mobs.remove(OVERWORLD, id);
        }
        let drops: Vec<i32> = self
            .dropped_items
            .snapshot()
            .iter()
            .filter(|d| d.dimension == dimension && in_box(d.x.floor() as i32, d.y.floor() as i32, d.z.floor() as i32))
            .map(|d| d.entity_id)
            .collect();
        for id in drops {
            self.dropped_items.remove(dimension, id);
        }
        let orbs: Vec<i32> = self
            .xp_orbs
            .snapshot()
            .iter()
            .filter(|o| o.dimension == dimension && in_box(o.x.floor() as i32, o.y.floor() as i32, o.z.floor() as i32))
            .map(|o| o.entity_id)
            .collect();
        for id in orbs {
            self.xp_orbs.remove(dimension, id);
        }
        cleared
    }

    /// 区块从存档/注入源重新加载后，为区块内需要后续更新的红石/流体方块重新入队，
    /// 避免「重载后待更新方块不会再推进」（用户实测缺陷）。
    /// 区块重载后为区块内红石/流体方块重新入队（上限 64），供严格测试世界调用。
    pub fn requeue_updates_after_chunk_load(&self, dimension: &str, cx: i32, cz: i32) {
        let Some(chunk) = self.chunk_arc(dimension, cx, cz) else {
            return;
        };
        let mut redstone = self
            .redstone_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut fluid = self
            .fluid_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut touched: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut queued = 0_usize;
        for y in MIN_Y..MIN_Y + CHUNK_HEIGHT {
            for lz in 0..16 {
                for lx in 0..16 {
                    if queued >= 64 {
                        break;
                    }
                    let id = chunk.block(lx, y, lz).unwrap_or(0);
                    let Some(name) = self.registry.block_state_name(id) else {
                        continue;
                    };
                    let (base, props) = crate::redstone::parse_state_name(name);
                    let needs_redstone = crate::redstone::is_wire_or_source(base, &props)
                        || crate::redstone::is_powered_consumer(base);
                    let needs_fluid = crate::fluid::fluid_at(name).is_some();
                    if needs_redstone || needs_fluid {
                        let pos = (cx * 16 + lx, y, cz * 16 + lz);
                        if touched.insert(pos) {
                            queued += 1;
                            if needs_redstone {
                                redstone.enqueue(dimension, pos);
                            }
                            if needs_fluid {
                                fluid.insert((dimension.to_string(), pos.0, pos.1, pos.2));
                            }
                        }
                    }
                }
            }
        }
    }
}
