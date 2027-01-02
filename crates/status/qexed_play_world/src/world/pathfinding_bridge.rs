//! `PlayWorld` → `qexed_pathfinding` 宿主桥接。
//!
//! - [`PlayWorldPathView`] 把真实 `PlayWorld` 的 `get_block_cached` / `get_block_in`
//!   / `Registry::block_state_name` / `ChunkData.blocks` 映射为 `PathWorldView` 节点查询。
//! - [`PlayWorld::pathfinding_ai_step`] 按 `EntityKind` 读取 `qexed_pathfinding::data`
//!   的 `navigation_for` / `mob_goals`，用 `GoalSelector` 做原版优先级与 4 位标志互斥选择，
//!   用 `PathNavigation` 沿 `Path` 计算受 `MovementSpeed` 约束的期望位置。
//! - 仅实现可考的 `Wander` / `LookAt` 类基础目标（鱼类 `FishSwimGoal` 作为水域漫游），
//!   其余静态注册行按 `GoalSpec::DataOnly` 如实标注；不改碰撞、击退、战斗时序。
//! - 默认关闭（`pathfinding_ai_enabled = false`），未启用时 `tick_natural_mob_ai_for`
//!   完全保留既有 `spawning::ai_step` 行为。

use std::cell::RefCell;
use std::collections::HashMap;

use qexed_entity::generated::registry::MobCategory;
use qexed_entity::{EntityKind, EntityTypeFacts};
use qexed_pathfinding::goal::GoalAction;
use qexed_pathfinding::{
    BlockPos, GoalContext, GoalFlags, GoalSelector, GoalSelectorKind, GoalSpec, Path,
    PathNavigation, PathWorldView, SimpleGoal, Vec3, data,
    generated::tables::MobGoalRow,
    types::{GoalCategory, NavigationKind},
};

use super::*;

/// 漫游目标重选间隔（tick）：与 `RandomStrollGoal` 的默认 120 tick 一致。
const WANDER_RETARGET_TICKS: u64 = 120;

/// 只读 26.4.1 方块状态视图，直接挂在 `PlayWorld` 与指定维度上。
///
/// `state_id` 走 `get_block_cached`（底层读取 `ChunkData.blocks`），未加载区块按
/// `PathWorldView` 契约返回 `0`（空气），避免 AI tick 触发同步区块生成；
/// 需要显式加载时可用 [`Self::state_id_generating`]（走 `get_block_in`）。
pub(super) struct PlayWorldPathView<'a> {
    world: &'a PlayWorld,
    dimension: &'a str,
    sea_level: i32,
}

impl<'a> PlayWorldPathView<'a> {
    pub(super) fn new(world: &'a PlayWorld, dimension: &'a str) -> Self {
        Self {
            world,
            dimension,
            sea_level: 63,
        }
    }

    /// 已缓存方块状态名（`Registry::block_state_name`）。
    pub(super) fn state_name(&self, pos: BlockPos) -> Option<&'static str> {
        let id = self.state_id(pos);
        self.world.registry().block_state_name(id)
    }

    /// 走 `get_block_in` 的加载型状态查询（供宿主/诊断显式触发区块加载）。
    pub(super) fn state_id_generating(&self, pos: BlockPos) -> u32 {
        self.world
            .get_block_in(self.dimension, pos.x, pos.y, pos.z)
            .unwrap_or(0)
    }
}

impl PathWorldView for PlayWorldPathView<'_> {
    fn state_id(&self, pos: BlockPos) -> u32 {
        self.world
            .get_block_cached(self.dimension, pos.x, pos.y, pos.z)
            .unwrap_or(0)
    }

    fn min_y(&self) -> i32 {
        MIN_Y
    }

    fn max_y(&self) -> i32 {
        319
    }

    fn sea_level(&self) -> i32 {
        self.sea_level
    }
}

/// 裸方块状态名是否为水（`minecraft:water[level=0]` 等）。
pub(super) fn is_water_state_name(name: &str) -> bool {
    let base = name.split('[').next().unwrap_or(name);
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    short == "water"
}

/// 单只启用寻路 AI 的生物持久状态。
///
/// `GoalSelector` 内含 `Box<dyn Goal>`（非 `Send`），因此按现有 `HANGING_VIEWS` 模式
/// 置于线程局部并按 `(world_addr, entity_id)` 索引；`PathNavigation` 借用了视图，
/// 每 tick 在栈上构造，路径本身缓存于此处避免每 tick 重复 A*。
struct MobPathAiState {
    selector: GoalSelector,
    move_target: Option<Vec3>,
    path: Option<Path>,
    target_tick: u64,
    speed_mult: f64,
}

thread_local! {
    static MOB_PATH_AI_STATES: RefCell<HashMap<(usize, i32), MobPathAiState>> =
        RefCell::new(HashMap::new());
}

/// 仅把可考的 `Wander` / `LookAt` 类目标实例化；其余按 `DataOnly` 保留优先级/标志。
fn goal_spec_for_row(row: MobGoalRow) -> GoalSpec {
    match row.category {
        GoalCategory::Wander => GoalSpec::for_category(GoalCategory::Wander, row.class_name.contains("WaterAvoiding")),
        GoalCategory::LookAt => GoalSpec::for_category(GoalCategory::LookAt, false),
        // `AbstractFish$FishSwimGoal` 是鱼类的基础游动/漫游行为（MOVE 标志），
        // 作为 WaterBound 的 wander 实现；其余目标（含战斗/跟随/恐慌）均为 DataOnly。
        GoalCategory::Water if row.class_name.contains("FishSwimGoal") => GoalSpec::Wander {
            speed: 1.0,
            interval_ticks: 30,
            avoid_water: false,
        },
        _ => GoalSpec::DataOnly,
    }
}

/// 由 26.4.1 `registerGoals` 静态表构造 `goalSelector`，按表顺序保留优先级与 4 位互斥标志。
pub(super) fn action_goal_selector(kind: EntityKind) -> GoalSelector {
    let mut selector = GoalSelector::new();
    for row in data::mob_goals(kind) {
        if row.selector != GoalSelectorKind::Action {
            continue;
        }
        let mut goal = SimpleGoal::new(
            row.class_name,
            row.priority,
            GoalFlags::from_bits(row.flags),
            goal_spec_for_row(*row),
        );
        // 只有 `Wander` / `LookAt` 实现行为，DataOnly 不可中断也不可启动。
        goal.interruptable = true;
        selector.add_goal(row.priority, Box::new(goal));
    }
    selector
}

fn yaw_towards(from: Vec3, to: Vec3, fallback: f32) -> f32 {
    let dx = to.x - from.x;
    let dz = to.z - from.z;
    if dx.abs() < 1.0e-7 && dz.abs() < 1.0e-7 {
        return fallback;
    }
    (-dx).atan2(dz).to_degrees() as f32
}

fn look_around_point(mob: &spawning::NaturalMob, tick: u64, seed: i64) -> Vec3 {
    let angle = ((tick / 40) as f64 * 0.7
        + mob.entity_id as f64 * 0.31
        + seed as f64 * 0.001)
        % std::f64::consts::TAU;
    Vec3::new(
        mob.x + angle.cos() * 3.0,
        mob.y,
        mob.z + angle.sin() * 3.0,
    )
}

/// 在实体周围确定性挑选一个稳定的漫游目的地（地面取地表，水域取水节点）。
fn wander_target(
    view: &PlayWorldPathView<'_>,
    nav: &PathNavigation<'_>,
    mob: &spawning::NaturalMob,
    tick: u64,
    seed: i64,
) -> Option<Vec3> {
    let base_angle = ((tick / WANDER_RETARGET_TICKS) as f64 * 1.7
        + mob.entity_id as f64 * 0.618
        + seed as f64 * 0.001)
        % std::f64::consts::TAU;
    let base_y = mob.y.floor() as i32;
    for ring in 0..4 {
        let dist = 2 + ring * 2;
        for slot in 0..8 {
            let angle = base_angle + (slot as f64) * (std::f64::consts::TAU / 8.0);
            let x = (mob.x + angle.cos() * dist as f64).floor() as i32;
            let z = (mob.z + angle.sin() * dist as f64).floor() as i32;
            match nav.kind() {
                NavigationKind::WaterBound => {
                    for dy in [0, -1, 1, 2] {
                        let pos = BlockPos::new(x, base_y + dy, z);
                        if view.state_name(pos).is_some_and(is_water_state_name)
                            && nav.is_stable_destination(pos)
                        {
                            return Some(Vec3::new(
                                pos.x as f64 + 0.5,
                                pos.y as f64,
                                pos.z as f64 + 0.5,
                            ));
                        }
                    }
                }
                _ => {
                    for dy in [0, 1, -1] {
                        let probe = BlockPos::new(x, base_y + dy, z);
                        let pos = nav.surface_position(probe);
                        if (pos.y - base_y).abs() > 2 {
                            continue;
                        }
                        let Some(name) = view.state_name(pos) else {
                            continue;
                        };
                        if PlayWorld::mob_block_collides(name) || is_water_state_name(name) {
                            continue;
                        }
                        if nav.is_stable_destination(pos) {
                            return Some(Vec3::new(
                                pos.x as f64 + 0.5,
                                pos.y as f64,
                                pos.z as f64 + 0.5,
                            ));
                        }
                    }
                }
            }
        }
    }
    None
}

impl PlayWorld {
    /// 启用/关闭寻路 AI 接线（默认关闭，保证既有实体行为零回归）。
    pub fn set_pathfinding_ai_enabled(&self, enabled: bool) {
        self.pathfinding_ai_enabled.store(enabled, Ordering::Release);
    }

    pub fn pathfinding_ai_enabled(&self) -> bool {
        self.pathfinding_ai_enabled.load(Ordering::Acquire)
    }

    /// 测试/宿主接入用：向受管实体表插入指定 `EntityKind` 的生物，返回实体 ID。
    pub fn spawn_pathfinding_mob_for_tests(
        &self,
        kind: EntityKind,
        x: f64,
        y: f64,
        z: f64,
    ) -> Option<i32> {
        let facts = EntityTypeFacts::new(kind);
        let entity_id = self.natural_mobs.allocate_id();
        MOB_PATH_AI_STATES.with(|slot| {
            slot.borrow_mut()
                .remove(&(self.world_addr(), entity_id));
        });
        let mob = spawning::NaturalMob {
            entity_id,
            uuid: spawning::NaturalMobStore::stable_uuid(entity_id),
            dimension: OVERWORLD.to_string(),
            entity_type: facts.id() as i32,
            hostile: facts.category() == MobCategory::Monster,
            x,
            y,
            z,
            yaw: 0.0,
            pitch: 0.0,
            health: facts.max_health() as f32,
            max_health: facts.max_health() as f32,
            bucket: region_tick_bucket(OVERWORLD, x.floor() as i32, z.floor() as i32),
        };
        self.natural_mobs.insert(mob);
        Some(entity_id)
    }

    /// 测试/诊断用：受管实体当前位姿 `(x, y, z, yaw)`。
    pub fn natural_mob_pose_for_tests(&self, entity_id: i32) -> Option<(f64, f64, f64, f32)> {
        self.natural_mobs.snapshot_all().into_iter().find(|m| m.entity_id == entity_id)
            .map(|m| (m.x, m.y, m.z, m.yaw))
    }

    /// 测试/诊断用：当前活动路径节点数（`None` 表示无路径）。
    pub fn pathfinding_ai_path_len_for_tests(&self, entity_id: i32) -> Option<usize> {
        let addr = self.world_addr();
        MOB_PATH_AI_STATES.with(|slot| {
            slot.borrow()
                .get(&(addr, entity_id))
                .and_then(|s| s.path.as_ref())
                .map(Path::node_count)
        })
    }

    /// 测试/诊断用：读取寻路视图在指定格子的方块状态 ID。
    /// `generating = true` 走 `get_block_in`（可能加载区块），否则走 `get_block_cached`。
    pub fn pathfinding_state_probe_for_tests(
        &self,
        pos: (i32, i32, i32),
        generating: bool,
    ) -> u32 {
        let view = PlayWorldPathView::new(self, OVERWORLD);
        let block = BlockPos::new(pos.0, pos.1, pos.2);
        if generating {
            view.state_id_generating(block)
        } else {
            view.state_id(block)
        }
    }

    /// 测试/诊断用：在真实 `PlayWorld` 上按 `EntityTypeFacts` 导航类型直接求路，
    /// 返回 `(路径节点数, 是否可达)`。
    pub fn pathfinding_probe_for_tests(
        &self,
        kind: EntityKind,
        start: (f64, f64, f64),
        target: (i32, i32, i32),
    ) -> Option<(usize, bool)> {
        let facts = EntityTypeFacts::new(kind);
        let view = PlayWorldPathView::new(self, OVERWORLD);
        let mut nav = PathNavigation::from_facts(&view, facts);
        let start_block = BlockPos::new(
            start.0.floor() as i32,
            start.1.floor() as i32,
            start.2.floor() as i32,
        );
        let path = nav.create_path(start_block, &[BlockPos::new(target.0, target.1, target.2)])?;
        Some((path.node_count(), path.can_reach()))
    }

    /// 测试/诊断用：某生物 `goalSelector` 中已实现行为的静态注册行 `(priority, flags, class_name)`。
    pub fn pathfinding_ai_implemented_goals_for_tests(
        kind: EntityKind,
    ) -> Vec<(u8, u8, &'static str)> {
        data::mob_goals(kind)
            .iter()
            .filter(|r| {
                r.selector == GoalSelectorKind::Action
                    && !matches!(goal_spec_for_row(**r), GoalSpec::DataOnly)
            })
            .map(|r| (r.priority, r.flags, r.class_name))
            .collect()
    }

    /// 测试/诊断用：用真实 `GoalContext` 推进生产 `action_goal_selector`，
    /// 返回运行目标的 `(priority, flags)`（按注册顺序）。
    pub fn pathfinding_ai_selector_tick_for_tests(
        kind: EntityKind,
        ctx: &GoalContext,
    ) -> Vec<(u8, u8)> {
        let mut selector = action_goal_selector(kind);
        selector.tick(ctx);
        selector
            .running_goals()
            .map(|(priority, goal)| (priority, goal.flags().bits()))
            .collect()
    }

    /// 清理已死亡实体的寻路 AI 状态，按 `(world_addr, entity_id)` 隔离多世界。
    pub(super) fn prune_pathfinding_ai_states(&self, alive_ids: &HashSet<i32>) {
        let addr = self.world_addr();
        MOB_PATH_AI_STATES.with(|slot| {
            slot.borrow_mut().retain(|(world_addr, entity_id), _| {
                *world_addr != addr || alive_ids.contains(entity_id)
            });
        });
    }

    /// 为一只启用寻路 AI 的受管实体计算单步 `(nx, nz, yaw, attack)`。
    ///
    /// 返回 `None` 表示寻路未启用（由既有 `spawning::ai_step` 接管）；
    /// 返回 `Some` 时只提供期望位置与朝向，碰撞/重力/广播仍由 `tick_natural_mob_ai_for` 原链路处理，
    /// `attack` 恒为 `false`，不触碰战斗时序。
    pub(super) fn pathfinding_ai_step(
        &self,
        mob: &spawning::NaturalMob,
        tick: u64,
        target: Option<(f64, f64, f64)>,
    ) -> Option<(f64, f64, f32, bool)> {
        if !self.pathfinding_ai_enabled() {
            return None;
        }
        // 敌对近身追击/攻击仍走既有战斗时序，避免寻路接管后丢失攻击判定。
        if mob.hostile
            && let Some((tx, ty, tz)) = target
            && (tx - mob.x).powi(2) + (ty - mob.y).powi(2) + (tz - mob.z).powi(2) <= 4.0
        {
            return None;
        }
        let facts = EntityTypeFacts::from_id(mob.entity_type as u16)?;
        let nav_kind = data::navigation_for(facts.kind());
        let static_pose = (mob.x, mob.z, mob.yaw, false);
        if !matches!(
            nav_kind,
            NavigationKind::Ground | NavigationKind::WaterBound | NavigationKind::Amphibious
        ) || data::movement_speed(facts).unwrap_or(0.0) <= 0.0
        {
            return Some(static_pose);
        }

        let view = PlayWorldPathView::new(self, &mob.dimension);
        let mut nav = PathNavigation::from_facts(&view, facts);
        let mob_pos = Vec3::new(mob.x, mob.y, mob.z);
        let start = BlockPos::new(
            mob.x.floor() as i32,
            mob.y.floor() as i32,
            mob.z.floor() as i32,
        );
        let in_water = view
            .state_name(start)
            .is_some_and(is_water_state_name);
        let on_ground = self.mob_on_ground(mob);
        let attack_target = target
            .filter(|(tx, ty, tz)| {
                let d2 = (tx - mob.x).powi(2) + (ty - mob.y).powi(2) + (tz - mob.z).powi(2);
                d2 <= 64.0
            })
            .map(|(tx, ty, tz)| Vec3::new(tx, ty, tz));
        let look_around = look_around_point(mob, tick, self.seed);
        let key = (self.world_addr(), mob.entity_id);

        MOB_PATH_AI_STATES.with(|slot| {
            let mut states = slot.borrow_mut();
            let state = states.entry(key).or_insert_with(|| MobPathAiState {
                selector: action_goal_selector(facts.kind()),
                move_target: None,
                path: None,
                target_tick: 0,
                speed_mult: 1.0,
            });
            let stale = state.move_target.is_none()
                || tick.saturating_sub(state.target_tick) >= WANDER_RETARGET_TICKS;
            if stale || state.path.as_ref().is_some_and(Path::is_done) {
                state.move_target = wander_target(&view, &nav, mob, tick, self.seed);
                state.target_tick = tick;
                state.path = None;
            }
            let ctx = GoalContext {
                pos: mob_pos,
                move_target: state.move_target,
                attack_target,
                owner_pos: Some(look_around),
                avoid_target: None,
                in_water,
                on_ground,
                in_sun: spawning::is_daytime(tick) && view.can_see_sky(start),
                tick: tick as i64,
                no_action_time: 0,
            };
            let actions = state.selector.tick(&ctx);
            let look_yaw = actions
                .iter()
                .find_map(|a| match a {
                    GoalAction::LookAt(p) => Some(yaw_towards(mob_pos, *p, mob.yaw)),
                    _ => None,
                })
                .unwrap_or(mob.yaw);
            let move_action = actions.iter().find_map(|a| match a {
                GoalAction::MoveTo(block, speed) => Some((*block, *speed)),
                _ => None,
            });
            // `SimpleGoal::Wander` 只在重选间隔发出 MoveTo；只要 MOVE 目标仍在运行，
            // 中间 tick 继续沿已缓存的 Path 前进，不因无新动作而停下。
            let (wanted_target, speed_mult) = match move_action {
                Some((block, speed)) => {
                    state.speed_mult = speed;
                    (block, speed)
                }
                None
                    if state
                        .selector
                        .running_goals()
                        .any(|(_, goal)| goal.flags().contains(GoalFlags::MOVE))
                        && state.path.as_ref().is_some_and(|p| !p.is_done()) =>
                {
                    let target = state.path.as_ref().map(Path::target).unwrap_or(start);
                    (target, state.speed_mult)
                }
                None => {
                    nav.stop();
                    state.path = None;
                    return Some((mob.x, mob.z, look_yaw, false));
                }
            };
            let need_repath = state
                .path
                .as_ref()
                .is_none_or(|p| p.target() != wanted_target || p.is_done());
            if need_repath {
                let Some(path) = nav.create_path(start, &[wanted_target]) else {
                    return Some((mob.x, mob.z, look_yaw, false));
                };
                // 原版 `PathFinder` 不可达时返回最佳部分路径；生产移动层拒绝该路径以避免撞墙/掉虚空。
                if !path.can_reach() {
                    nav.stop();
                    state.path = None;
                    return Some((mob.x, mob.z, look_yaw, false));
                }
                state.path = Some(path.clone());
                nav.move_to(Some(path), speed_mult);
            } else if let Some(path) = state.path.clone() {
                nav.move_to(Some(path), speed_mult);
            }
            // `PathNavigation::tick` 内部 `speed = effective_speed * delta_ticks * 20`；
            // 传 `1/20` 使单 tick 步长严格等于 `MovementSpeed * speed_modifier`。
            let Some(wanted) = nav.tick(mob_pos, 1.0 / 20.0) else {
                state.path = None;
                return Some((mob.x, mob.z, look_yaw, false));
            };
            let yaw = yaw_towards(mob_pos, wanted, look_yaw);
            Some((wanted.x, wanted.z, yaw, false))
        })
    }
}
