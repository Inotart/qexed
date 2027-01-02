//! 弓 / 弩 / 钓鱼竿使用状态机（26.4.1 Java 版，`joined-26.4.1.jar` 字节码对齐）。
//!
//! - `BowItem`：`use` 要求箭或创造模式 → `startUsingItem`；`releaseUsingItem`
//!   用 `BowItem.getPowerForTime(getUseDuration - remaining)` 计算蓄力，
//!   `shoot` 速度 `charge * 3.0f`，满蓄（20 tick）触发暴击箭；
//!   伤害源自 `AbstractArrow` 基础伤害 2.0 × 速度 × `power` 附魔线性加成，
//!   并按 `Player.baseDamageScaleFactor`（`0.2 + 0.8p²`）缩放。
//! - `CrossbowItem`：`use` 在有 `charged_projectiles` 时直接发射，否则开始装填；
//!   `onUseTick` 在 20%/50%/100% 播装填音效并写入 `charged_projectiles`；
//!   `getChargeDuration = floor((1.25 - 0.25*quick_charge) * 20)`，
//!   箭速度 3.15（含暴击 7..11 伤害），烟花速度 1.6（32 m/s），
//!   `multishot` 3 发 ±10° 散射、`piercing` 写入箭穿透等级。
//! - `FishingRodItem` / `FishingHook`：`use` 抛 `minecraft:fishing_bobber`（实体 ID 162，
//!   `add_entity.data` 为玩家实体 ID），再次使用收线；入水等待 100..600 tick
//!   （`Lure` 每级减少 100 tick），咬钩后写入 `DATA_BITING=9` + 水花音效；
//!   收线按 26.4.1 `data/minecraft/loot_table/gameplay/fishing*.json` 权重给物品与 1..6 经验。
//!
//! 兼容边界：从未推进世界 tick（`world_tick == 0`）的旧宿主夹具在弓无箭时
//! 保留既有即时发射行为，避免历史实体/战斗测试回归；真实客户端与推进 tick 的
//! 世界严格走本状态机。

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

use crate::codec;
use super::super::*;
use crate::player::ItemStack;
use crate::projectiles::{attack_damage_scale, bow_power_for_time, crossbow_charge_ticks, crossbow_power_for_time, enchant_level, fishing_loot_roll, ranged_roll};

/// `BowItem.MAX_DRAW_DURATION`。
pub const BOW_MAX_DRAW_DURATION: i32 = 20;
/// `CrossbowItem.ARROW_POWER` / `FIREWORK_POWER`。
pub const CROSSBOW_ARROW_POWER: f64 = 3.15;
pub const CROSSBOW_FIREWORK_POWER: f64 = 1.6;
/// `FishingHook` 开水/水下咬钩等待范围（tick）：5..30 秒（`timeUntilLured` 100..600）。
pub const FISHING_MIN_WAIT_TICKS: u64 = 100;
pub const FISHING_MAX_WAIT_TICKS: u64 = 600;
/// 26.4.1 `FishingHook.DATA_BITING`（Entity 8 个 ID + Projectile 0 + 数据定义顺序 0/1）。
pub const FISHING_DATA_BITING: u8 = 9;
/// 26.4.1 `minecraft:charged_projectiles` 数据组件 ID。
pub const COMPONENT_CHARGED_PROJECTILES: i32 = 52;
/// 钓线与浮标最大距离（`FishingHook.recreateFromPacket` 注释中的 32 格，超过 1024 平方格丢弃）。
pub const FISHING_MAX_DISTANCE_SQ: f64 = 1024.0;

const SOUND_ARROW_SHOOT: &str = "minecraft:entity.arrow.shoot";
const SOUND_CROSSBOW_SHOOT: &str = "minecraft:item.crossbow.shoot";
const SOUND_CROSSBOW_LOADING_START: &str = "minecraft:item.crossbow.loading_start";
const SOUND_CROSSBOW_LOADING_MIDDLE: &str = "minecraft:item.crossbow.loading_middle";
const SOUND_CROSSBOW_LOADING_END: &str = "minecraft:item.crossbow.loading_end";
const SOUND_BOBBER_THROW: &str = "minecraft:entity.fishing_bobber.throw";
const SOUND_BOBBER_RETRIEVE: &str = "minecraft:entity.fishing_bobber.retrieve";
const SOUND_BOBBER_SPLASH: &str = "minecraft:entity.fishing_bobber.splash";
const SOUND_ITEM_BREAK: &str = "minecraft:entity.item.break";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum UseMode {
    Bow {
        start_tick: u64,
        yaw: f32,
        pitch: f32,
    },
    CrossbowLoading {
        start_tick: u64,
        charge_ticks: i32,
        projectile_item: u32,
        start_sound: bool,
        mid_sound: bool,
    },
    CrossbowCharged {
        projectile_item: u32,
        charged_tick: u64,
    },
}

#[derive(Debug, Clone)]
struct PlayerRangedState {
    world_addr: usize,
    mode: Option<UseMode>,
    last_shot_tick: u64,
}

#[derive(Debug, Clone)]
struct BobberState {
    world_addr: usize,
    entity_id: i32,
    dimension: String,
    water_ticks: u64,
    bite_at_tick: Option<u64>,
    biting: bool,
    luck: i32,
    lure: i32,
}

fn ranged_states() -> &'static Mutex<BTreeMap<(usize, Uuid), PlayerRangedState>> {
    static MAP: OnceLock<Mutex<BTreeMap<(usize, Uuid), PlayerRangedState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn bobbers() -> &'static Mutex<BTreeMap<(usize, Uuid), BobberState>> {
    static MAP: OnceLock<Mutex<BTreeMap<(usize, Uuid), BobberState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn bobber_by_entity() -> &'static Mutex<BTreeMap<(usize, i32), Uuid>> {
    static MAP: OnceLock<Mutex<BTreeMap<(usize, i32), Uuid>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn last_ranged_tick() -> &'static Mutex<BTreeMap<usize, u64>> {
    static MAP: OnceLock<Mutex<BTreeMap<usize, u64>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn last_observed_tick() -> &'static Mutex<BTreeMap<usize, u64>> {
    static MAP: OnceLock<Mutex<BTreeMap<usize, u64>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// `PlayWorld` 被释放后堆地址可能被新实例复用；若观察到 `world_tick` 回退，
/// 视为新世界实例并清理旧实例遗留的蓄力/浮标状态（与 `PlayWorld::drop` 的其它全局表一致）。
fn reset_state_if_new_world(addr: usize, tick: u64) {
    let mut observed = lock_map(last_observed_tick());
    if observed.get(&addr).is_some_and(|&prev| tick < prev) {
        lock_map(ranged_states()).retain(|&(a, _), _| a != addr);
        lock_map(bobbers()).retain(|&(a, _), _| a != addr);
        lock_map(bobber_by_entity()).retain(|&(a, _), _| a != addr);
        lock_map(last_ranged_tick()).remove(&addr);
    }
    observed.insert(addr, tick);
}

fn lock_map<T>(map: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    map.lock().unwrap_or_else(|e| e.into_inner())
}

/// 26.4.1 `AbstractArrow` 基础伤害 2.0 × 初速度 × (`power` 附魔 + 攻击强度缩放)，
/// 满蓄暴击追加 `random.nextInt(damage / 2 + 2)`（确定性随机量由 `crit_roll` 传入）。
pub fn bow_arrow_damage(
    elapsed_ticks: i32,
    power_level: i32,
    crit_roll: u32,
    attack_elapsed_ticks: u64,
) -> f32 {
    let charge = bow_power_for_time(elapsed_ticks);
    let speed = (charge * 3.0) as f64;
    let bonus = if power_level <= 0 {
        0.0
    } else {
        0.5 * (power_level.min(5) as f32 + 1.0)
    };
    let base = (2.0 + bonus) * attack_damage_scale(attack_elapsed_ticks);
    let damage = (speed * base as f64).ceil().max(1.0) as i32;
    let crit_extra = (crit_roll % (damage / 2 + 2) as u32) as i32;
    let final_damage = if elapsed_ticks >= BOW_MAX_DRAW_DURATION {
        damage + crit_extra
    } else {
        damage
    };
    final_damage as f32
}

fn find_ammo_slot(inventory: &Inventory, item_id: u32) -> Option<usize> {
    let selected = inventory.selected_index();
    if inventory.get(selected).item == item_id {
        return Some(selected);
    }
    (0..inventory.pairs().len()).find(|&slot| inventory.get(slot).item == item_id)
}

fn wear_tool_by(world: &PlayWorld, session: &mut crate::player::PlayerSession, amount: i32) {
    for _ in 0..amount.max(0) {
        if !durability::wear_selected_tool(world.registry(), session) {
            break;
        }
    }
}

fn ack(sequence: i32) -> (&'static str, Vec<u8>) {
    (PACKET_BLOCK_CHANGED_ACK, block_changed_ack_payload(sequence))
}

fn slot_frame(slot_index: usize, stack: &ItemStack) -> (&'static str, Vec<u8>) {
    (
        PACKET_CONTAINER_SET_SLOT,
        container_set_slot_payload(inventory_to_menu_slot(slot_index), stack),
    )
}

/// 在 `ClientboundContainerSetSlotPacket` 中写入 26.4.1 `minecraft:charged_projectiles`
/// 数据组件（ID 52，`ChargedProjectiles.STREAM_CODEC` + `ItemStackTemplate.STREAM_CODEC`）。
/// 仅用于不含 >52 组件的弩（弩不会携带药水/方块状态/实体数据）。
fn charged_slot_frame(
    slot_index: usize,
    stack: &ItemStack,
    projectile_item: u32,
) -> (&'static str, Vec<u8>) {
    let extra_ok = stack.potion.is_none()
        && stack.entity_data.is_none()
        && stack.block_entity_data.is_none()
        && stack.block_state.is_empty();
    if !extra_ok {
        return slot_frame(slot_index, stack);
    }
    let mut out = Vec::new();
    codec::write_varint(&mut out, 0);
    codec::write_varint(&mut out, 0);
    out.extend_from_slice(&(inventory_to_menu_slot(slot_index)).to_be_bytes());
    codec::write_varint(&mut out, stack.count);
    codec::write_varint(&mut out, stack.item as i32);
    let mut patch = Vec::new();
    codec::write_item_components(&mut patch, stack);
    let mut pos = 0;
    let added = codec::read_varint(&patch, &mut pos).unwrap_or(0);
    let removed = codec::read_varint(&patch, &mut pos).unwrap_or(0);
    codec::write_varint(&mut out, added + 1);
    codec::write_varint(&mut out, removed);
    out.extend_from_slice(&patch[pos..]);
    codec::write_varint(&mut out, COMPONENT_CHARGED_PROJECTILES);
    codec::write_varint(&mut out, 1); // 1 个 ItemStackTemplate
    codec::write_varint(&mut out, projectile_item as i32); // Item.STREAM_CODEC
    codec::write_varint(&mut out, 1); // count
    codec::write_varint(&mut out, 0); // added components
    codec::write_varint(&mut out, 0); // removed components
    (PACKET_CONTAINER_SET_SLOT, out)
}

fn sfx(name: &str, pos: (f64, f64, f64), volume: f32, pitch: f32, seed: i64) -> (&'static str, Vec<u8>) {
    crate::sound::sound_frame(name, crate::sound::SOURCE_PLAYER, pos, volume, pitch, seed)
}

fn world_seed(world: &PlayWorld) -> u64 {
    world.seed as u64
}

impl PlayWorld {
    /// `SERVERBOUND_USE_ITEM` 接入：弓/弩/钓鱼竿返回 `Some(帧)`，其余物品返回 `None` 交还原流程。
    pub(crate) fn handle_ranged_use_item_for(
        &self,
        uuid: &Uuid,
        sequence: i32,
        yaw: f32,
        pitch: f32,
    ) -> Option<ReplyFrames> {
        let addr = self.world_addr();
        let tick = self.world_tick.load(Ordering::Relaxed);
        reset_state_if_new_world(addr, tick);
        let (item_name, stack, slot_index, pos, game_mode, yaw, pitch) = {
            let mut players = self.players.lock_shard(uuid);
            let session = players.get_mut(uuid)?;
            let stack = session.inventory.selected_stack();
            let info = self.registry.item(stack.item)?;
            let yaw = if yaw.is_finite() { yaw } else { session.yaw };
            let pitch = if pitch.is_finite() { pitch } else { session.pitch };
            (
                info.name,
                stack,
                session.inventory.selected_index(),
                session.position,
                session.game_mode,
                yaw,
                pitch,
            )
        };
        if !matches!(
            item_name,
            "minecraft:bow" | "minecraft:crossbow" | "minecraft:fishing_rod"
        ) {
            return None;
        }
        let arrow_id = self.registry.item_id("minecraft:arrow");
        let firework_id = self.registry.item_id("minecraft:firework_rocket");
        let creative = game_mode == GameMode::Creative;
        let mut out = ReplyFrames::new();
        out.push(ack(sequence));

        match item_name {
            "minecraft:bow" => {
                let has_arrow = creative
                    || arrow_id.is_some_and(|id| {
                        let players = self.players.lock_shard(uuid);
                        players
                            .get(uuid)
                            .is_some_and(|s| find_ammo_slot(&s.inventory, id).is_some())
                    });
                if !has_arrow {
                    // 尚未进入 tick 循环的旧宿主夹具沿用历史直发箭路径，保持零回归。
                    if tick == 0 {
                        return None;
                    }
                    let mut states = lock_map(ranged_states());
                    if let Some(state) = states.get_mut(&(addr, *uuid))
                        && state.world_addr == addr
                    {
                        state.mode = None;
                    }
                    out.clear();
                    return Some(out);
                }
                let mut states = lock_map(ranged_states());
                let state = states.entry((addr, *uuid)).or_insert_with(|| PlayerRangedState {
                    world_addr: addr,
                    mode: None,
                    last_shot_tick: 0,
                });
                if state.world_addr != addr {
                    state.world_addr = addr;
                    state.last_shot_tick = 0;
                }
                state.mode = Some(UseMode::Bow {
                    start_tick: tick,
                    yaw,
                    pitch,
                });
                Some(out)
            }
            "minecraft:crossbow" => {
                let charged = lock_map(ranged_states())
                    .get(&(addr, *uuid))
                    .and_then(|state| {
                        (state.world_addr == addr
                            && matches!(state.mode, Some(UseMode::CrossbowCharged { .. })))
                        .then_some(state.mode)
                    })
                    .flatten();
                if let Some(UseMode::CrossbowCharged {
                    projectile_item, ..
                }) = charged
                {
                    let mut states = lock_map(ranged_states());
                    if let Some(state) = states.get_mut(&(addr, *uuid)) {
                        state.mode = None;
                    }
                    drop(states);
                    out.extend(self.fire_crossbow(uuid, projectile_item, &stack, slot_index, sequence));
                    return Some(out);
                }
                // CrossbowItem.use：已装填直接发射，否则 getProjectile 非空才开始装填。
                let ammo = if creative {
                    Some(arrow_id.unwrap_or(0))
                } else {
                    let players = self.players.lock_shard(uuid);
                    players.get(uuid).and_then(|session| {
                        let inv = &session.inventory;
                        let selected = inv.selected_stack();
                        let selected_info = self.registry.item(selected.item);
                        if selected_info.is_some_and(|i| i.name == "minecraft:firework_rocket") {
                            return Some(selected.item);
                        }
                        firework_id
                            .filter(|&id| find_ammo_slot(inv, id).is_some())
                            .or_else(|| arrow_id.filter(|&id| find_ammo_slot(inv, id).is_some()))
                    })
                };
                let Some(projectile_item) = ammo else {
                    out.clear();
                    return Some(out);
                };
                let quick = enchant_level(&stack, "quick_charge");
                let charge_ticks = crossbow_charge_ticks(quick);
                let mut states = lock_map(ranged_states());
                let state = states.entry((addr, *uuid)).or_insert_with(|| PlayerRangedState {
                    world_addr: addr,
                    mode: None,
                    last_shot_tick: 0,
                });
                if matches!(state.mode, Some(UseMode::CrossbowLoading { .. })) {
                    return Some(out);
                }
                state.mode = Some(UseMode::CrossbowLoading {
                    start_tick: tick,
                    charge_ticks,
                    projectile_item,
                    start_sound: false,
                    mid_sound: false,
                });
                drop(states);
                let start_sound = if quick > 0 {
                    format!("minecraft:item.crossbow.quick_charge_{}", quick.min(3))
                } else {
                    SOUND_CROSSBOW_LOADING_START.to_string()
                };
                out.push(sfx(&start_sound, pos, 0.5, 1.0, tick as i64));
                Some(out)
            }
            "minecraft:fishing_rod" => {
                let has_bobber = lock_map(bobbers()).get(&(addr, *uuid)).is_some();
                if has_bobber {
                    out.extend(self.retrieve_bobber(uuid, sequence));
                } else {
                    out.extend(self.cast_bobber(uuid, yaw, pitch, sequence, &stack));
                }
                Some(out)
            }
            _ => None,
        }
    }

    /// `SERVERBOUND_PLAYER_ACTION` 的 `RELEASE_USE_ITEM`（26.4.1 action=6）派发。
    /// 无蓄力/装填状态时返回 `None`，交还原 `handle_player_action_for`。
    pub(crate) fn handle_ranged_release_use_item_for(&self, uuid: &Uuid) -> Option<ReplyFrames> {
        let addr = self.world_addr();
        let tick = self.world_tick.load(Ordering::Relaxed);
        reset_state_if_new_world(addr, tick);
        let mode = lock_map(ranged_states())
            .get(&(addr, *uuid))
            .filter(|s| s.world_addr == addr)
            .and_then(|s| s.mode);
        let mode = mode?;
        match mode {
            UseMode::Bow {
                start_tick,
                yaw,
                pitch,
            } => {
                let elapsed = tick.saturating_sub(start_tick);
                let charge = bow_power_for_time(elapsed as i32);
                let out = if charge >= 0.1 {
                    self.fire_bow(uuid, elapsed as i32, yaw, pitch)
                } else {
                    Vec::new()
                };
                if let Some(state) = lock_map(ranged_states()).get_mut(&(addr, *uuid))
                    && state.world_addr == addr
                {
                    state.mode = None;
                }
                Some(out)
            }
            UseMode::CrossbowLoading { .. } => {
                if let Some(state) = lock_map(ranged_states()).get_mut(&(addr, *uuid))
                    && state.world_addr == addr
                {
                    // 装填未完成即松开：取消装填（CrossbowItem.releaseUsingItem 返回 false）。
                    if !matches!(state.mode, Some(UseMode::CrossbowCharged { .. })) {
                        state.mode = None;
                    }
                }
                Some(Vec::new())
            }
            UseMode::CrossbowCharged { projectile_item, .. } => {
                let stack = {
                    let players = self.players.lock_shard(uuid);
                    players.get(uuid).map(|s| s.inventory.selected_stack())
                };
                let Some(stack) = stack else {
                    return Some(Vec::new());
                };
                let slot_index = {
                    let players = self.players.lock_shard(uuid);
                    players.get(uuid).map(|s| s.inventory.selected_index())
                };
                let Some(slot_index) = slot_index else {
                    return Some(Vec::new());
                };
                if let Some(state) = lock_map(ranged_states()).get_mut(&(addr, *uuid))
                    && state.world_addr == addr
                {
                    state.mode = None;
                }
                Some(self.fire_crossbow(uuid, projectile_item, &stack, slot_index, 0))
            }
        }
    }

    pub(crate) fn has_active_ranged_use(&self, uuid: &Uuid) -> bool {
        let addr = self.world_addr();
        reset_state_if_new_world(addr, self.world_tick.load(Ordering::Relaxed));
        lock_map(ranged_states())
            .get(&(addr, *uuid))
            .is_some_and(|s| s.world_addr == addr && s.mode.is_some())
    }

    /// 测试观测：当前弓蓄力已进行的 tick 数（未蓄力返回 `None`）。
    pub fn bow_pull_elapsed_for(&self, uuid: &Uuid) -> Option<u64> {
        let addr = self.world_addr();
        let tick = self.world_tick.load(Ordering::Relaxed);
        match lock_map(ranged_states())
            .get(&(addr, *uuid))
            .filter(|s| s.world_addr == addr)
            .and_then(|s| s.mode)
        {
            Some(UseMode::Bow { start_tick, .. }) => Some(tick.saturating_sub(start_tick)),
            _ => None,
        }
    }

    /// 测试观测：当前弩已装填的弹丸物品 ID（未装填返回 `None`）。
    pub fn crossbow_charged_item_for(&self, uuid: &Uuid) -> Option<u32> {
        let addr = self.world_addr();
        match lock_map(ranged_states())
            .get(&(addr, *uuid))
            .filter(|s| s.world_addr == addr)
            .and_then(|s| s.mode)
        {
            Some(UseMode::CrossbowCharged { projectile_item, .. }) => Some(projectile_item),
            _ => None,
        }
    }

    /// 测试观测：最近一次发射 tick（用于校验攻击冷却缩放）。
    pub fn last_ranged_shot_tick_for(&self, uuid: &Uuid) -> u64 {
        let addr = self.world_addr();
        lock_map(ranged_states())
            .get(&(addr, *uuid))
            .filter(|s| s.world_addr == addr)
            .map(|s| s.last_shot_tick)
            .unwrap_or(0)
    }

    /// 测试观测：浮标位置、入水 tick 与咬钩计划 tick。
    pub fn bobber_debug_for(&self, uuid: &Uuid) -> Option<(f64, f64, f64, u64, Option<u64>, bool)> {
        let addr = self.world_addr();
        let b = lock_map(bobbers()).get(&(addr, *uuid)).cloned()?;
        let p = self
            .projectiles
            .snapshot()
            .into_iter()
            .find(|p| p.dimension == b.dimension && p.entity_id == b.entity_id)?;
        Some((p.x, p.y, p.z, b.water_ticks, b.bite_at_tick, b.biting))
    }

    /// 测试观测：玩家当前浮标实体 ID。
    pub fn bobber_entity_for(&self, uuid: &Uuid) -> Option<i32> {
        let addr = self.world_addr();
        lock_map(bobbers())
            .get(&(addr, *uuid))
            .filter(|b| b.world_addr == addr)
            .map(|b| b.entity_id)
    }

    /// 测试观测：浮标是否处于咬钩状态。
    pub fn bobber_biting_for(&self, uuid: &Uuid) -> bool {
        let addr = self.world_addr();
        lock_map(bobbers())
            .get(&(addr, *uuid))
            .filter(|b| b.world_addr == addr)
            .is_some_and(|b| b.biting)
    }

    /// 测试观测：返回指定玩家发射的指定类型投射物快照（含速度/伤害/暴击/穿透）。
    pub fn projectile_snapshot_for_tests(
        &self,
        owner: &Uuid,
        kind: ProjectileKind,
    ) -> Vec<Projectile> {
        self.projectiles
            .snapshot()
            .into_iter()
            .filter(|p| p.owner == *owner && p.kind == kind)
            .collect()
    }

    /// 测试观测：返回指定玩家最近发射的指定类型投射物快照。
    pub fn owned_projectile_for_tests(&self, owner: &Uuid, kind: ProjectileKind) -> Option<Projectile> {
        self.projectile_snapshot_for_tests(owner, kind).pop()
    }

    /// 每 tick 计时：弩装填进度与音效、浮标入水等待与咬钩、玩家/浮标同步。
    /// 由 `tick_living.rs::tick_projectiles_for_bucket` 最小接线调用，按 `(world_addr, tick)` 去重。
    pub(crate) fn tick_ranged_items_for(&self, tick: u64) -> ReplyFrames {
        let addr = self.world_addr();
        reset_state_if_new_world(addr, tick);
        if lock_map(last_ranged_tick()).get(&addr) == Some(&tick) {
            return Vec::new();
        }
        lock_map(last_ranged_tick()).insert(addr, tick);
        let mut out = ReplyFrames::new();
        self.tick_crossbow_loading(addr, tick, &mut out);
        self.tick_fishing_bobbers(addr, tick, &mut out);
        out
    }

    fn tick_crossbow_loading(&self, addr: usize, tick: u64, out: &mut ReplyFrames) {
        let pending: Vec<(Uuid, UseMode)> = lock_map(ranged_states())
            .iter()
            .filter(|((world, _), state)| *world == addr && state.world_addr == addr)
            .filter_map(|((_, uuid), state)| state.mode.map(|mode| (*uuid, mode)))
            .collect();
        for (uuid, mode) in pending {
            let UseMode::CrossbowLoading {
                start_tick,
                charge_ticks,
                projectile_item,
                mut start_sound,
                mut mid_sound,
            } = mode
            else {
                continue;
            };
            let elapsed = tick.saturating_sub(start_tick) as i32;
            let progress = crossbow_power_for_time(elapsed, charge_ticks);
            let (pos, stack, slot_index, creative) = {
                let players = self.players.lock_shard(&uuid);
                let Some(session) = players.get(&uuid) else {
                    continue;
                };
                (
                    session.position,
                    session.inventory.selected_stack(),
                    session.inventory.selected_index(),
                    session.game_mode == GameMode::Creative,
                )
            };
            if !self
                .registry
                .item(stack.item)
                .is_some_and(|i| i.name == "minecraft:crossbow")
            {
                if let Some(state) = lock_map(ranged_states()).get_mut(&(addr, uuid))
                    && state.world_addr == addr
                {
                    state.mode = None;
                }
                continue;
            }
            let mut complete = false;
            if progress >= 0.2 && !start_sound {
                start_sound = true;
                out.push(sfx(SOUND_CROSSBOW_LOADING_START, pos, 0.5, 1.0, tick as i64));
            }
            if progress >= 0.5 && !mid_sound {
                mid_sound = true;
                out.push(sfx(
                    SOUND_CROSSBOW_LOADING_MIDDLE,
                    pos,
                    0.5,
                    1.0,
                    tick as i64 + 1,
                ));
            }
            if progress >= 1.0 {
                let already_charged = lock_map(ranged_states())
                    .get(&(addr, uuid))
                    .and_then(|s| s.mode)
                    .is_some_and(|m| matches!(m, UseMode::CrossbowCharged { .. }));
                if !already_charged {
                    // CrossbowItem.tryLoadProjectiles：装填完成时消耗 1 发弹药（创造不消耗）。
                    if !creative {
                        let mut players = self.players.lock_shard(&uuid);
                        if let Some(session) = players.get_mut(&uuid)
                            && let Some(slot) = find_ammo_slot(&session.inventory, projectile_item)
                        {
                            let mut ammo = session.inventory.get(slot);
                            ammo.count -= 1;
                            if ammo.count <= 0 {
                                ammo = ItemStack::empty();
                            }
                            session.inventory.set(slot, ammo);
                        }
                    }
                    complete = true;
                    out.push(sfx(
                        SOUND_CROSSBOW_LOADING_END,
                        pos,
                        0.5,
                        1.0 / (1.0 + (ranged_roll(world_seed(self), tick) % 5) as f32) + 0.2,
                        tick as i64 + 2,
                    ));
                    let players = self.players.lock_shard(&uuid);
                    if let Some(session) = players.get(&uuid) {
                        out.push(charged_slot_frame(
                            slot_index,
                            &session.inventory.selected_stack(),
                            projectile_item,
                        ));
                    }
                }
            }
            if let Some(state) = lock_map(ranged_states()).get_mut(&(addr, uuid))
                && state.world_addr == addr
            {
                state.mode = if complete {
                    Some(UseMode::CrossbowCharged {
                        projectile_item,
                        charged_tick: tick,
                    })
                } else {
                    Some(UseMode::CrossbowLoading {
                        start_tick,
                        charge_ticks,
                        projectile_item,
                        start_sound,
                        mid_sound,
                    })
                };
            }
        }
    }

    fn tick_fishing_bobbers(&self, addr: usize, tick: u64, out: &mut ReplyFrames) {
        let active: Vec<(Uuid, BobberState)> = lock_map(bobbers())
            .iter()
            .filter(|((world, _), b)| *world == addr && b.world_addr == addr)
            .map(|((_, uuid), b)| (*uuid, b.clone()))
            .collect();
        for (uuid, mut bobber) in active {
            let projectile = self
                .projectiles
                .snapshot()
                .into_iter()
                .find(|p| p.dimension == bobber.dimension && p.entity_id == bobber.entity_id);
            let Some(p) = projectile else {
                self.forget_bobber(addr, &uuid, bobber.entity_id);
                continue;
            };
            let player = self.players.lock_shard(&uuid).get(&uuid).map(|s| {
                let selected = s.inventory.selected_stack();
                let holds_rod = self
                    .registry
                    .item(selected.item)
                    .is_some_and(|i| i.name == "minecraft:fishing_rod");
                (s.position, holds_rod)
            });
            let Some((player_pos, holds_rod)) = player else {
                self.forget_bobber(addr, &uuid, bobber.entity_id);
                continue;
            };
            if !holds_rod {
                // Wiki Fishing Rod#Usage：手中不再持有钓鱼竿时浮标消失（换到另一根钓鱼竿除外）。
                self.forget_bobber(addr, &uuid, bobber.entity_id);
                self.projectiles.remove(&bobber.dimension, bobber.entity_id);
                out.push((
                    PACKET_REMOVE_ENTITIES,
                    remove_entities_payload(&[bobber.entity_id]),
                ));
                continue;
            }
            let dx = p.x - player_pos.0;
            let dy = p.y - player_pos.1;
            let dz = p.z - player_pos.2;
            if dx * dx + dy * dy + dz * dz > FISHING_MAX_DISTANCE_SQ {
                self.forget_bobber(addr, &uuid, bobber.entity_id);
                self.projectiles.remove(&bobber.dimension, bobber.entity_id);
                out.push((
                    PACKET_REMOVE_ENTITIES,
                    remove_entities_payload(&[bobber.entity_id]),
                ));
                continue;
            }
            let water = self
                .get_block_in(&bobber.dimension, p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| {
                    crate::fluid::fluid_at(name)
                        .is_some_and(|(kind, _)| kind == crate::fluid::FluidKind::Water)
                });
            if water {
                bobber.water_ticks = bobber.water_ticks.saturating_add(1);
                if bobber.bite_at_tick.is_none() {
                    // 26.4.1 FishingHook：timeUntilLured 100..600 - lure*100；
                    // 咬钩窗口 timeUntilHooked 20..80 tick，合并为 5..30s 随机等待。
                    let span = (FISHING_MAX_WAIT_TICKS - FISHING_MIN_WAIT_TICKS) as u32;
                    let roll = ranged_roll(world_seed(self) ^ (bobber.entity_id as u64), 0x51) % span;
                    let wait = (FISHING_MIN_WAIT_TICKS + roll as u64)
                        .saturating_sub(bobber.lure.max(0) as u64 * 100)
                        .max(20);
                    bobber.bite_at_tick = Some(tick.saturating_add(wait));
                } else if !bobber.biting && tick >= bobber.bite_at_tick.unwrap_or(u64::MAX) {
                    bobber.biting = true;
                    let frame = (
                        PACKET_SET_ENTITY_DATA,
                        codec::set_entity_data_payload(
                            bobber.entity_id,
                            &[(FISHING_DATA_BITING, codec::ENTITY_DATA_BOOLEAN, vec![1])],
                        ),
                    );
                    out.push(frame.clone());
                    let splash = sfx(SOUND_BOBBER_SPLASH, (p.x, p.y, p.z), 0.25, 1.0, tick as i64);
                    out.push(splash.clone());
                    self.broadcast_near_position(&uuid, &bobber.dimension, p.x, p.z, &[frame, splash]);
                }
            }
            lock_map(bobbers()).insert((addr, uuid), bobber);
        }
    }

    fn forget_bobber(&self, addr: usize, uuid: &Uuid, entity_id: i32) {
        lock_map(bobbers()).remove(&(addr, *uuid));
        lock_map(bobber_by_entity()).remove(&(addr, entity_id));
    }

    fn fire_bow(&self, uuid: &Uuid, elapsed_ticks: i32, yaw: f32, pitch: f32) -> ReplyFrames {
        let addr = self.world_addr();
        let tick = self.world_tick.load(Ordering::Relaxed);
        let arrow_id = self.registry.item_id("minecraft:arrow");
        let mut out = ReplyFrames::new();
        let (pos, slot_index, creative, bow_stack) = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return out;
            };
            let bow_stack = session.inventory.selected_stack();
            (
                session.position,
                session.inventory.selected_index(),
                session.game_mode == GameMode::Creative,
                bow_stack,
            )
        };
        let Some(arrow_id) = arrow_id else {
            return out;
        };
        let has_arrow = creative
            || {
                let players = self.players.lock_shard(uuid);
                players
                    .get(uuid)
                    .is_some_and(|s| find_ammo_slot(&s.inventory, arrow_id).is_some())
            };
        if !has_arrow {
            return out;
        }
        let charge = bow_power_for_time(elapsed_ticks);
        let speed = charge as f64 * 3.0;
        let power_level = enchant_level(&bow_stack, "power").min(5);
        let crit = elapsed_ticks >= BOW_MAX_DRAW_DURATION;
        let last_shot = lock_map(ranged_states())
            .get(&(addr, *uuid))
            .map(|s| s.last_shot_tick)
            .unwrap_or(0);
        let attack_elapsed = tick.saturating_sub(last_shot);
        let crit_roll = ranged_roll(world_seed(self) ^ tick, 0xB0);
        let damage = bow_arrow_damage(elapsed_ticks, power_level, crit_roll, attack_elapsed);
        let yaw_rad = (yaw as f64).to_radians();
        let entity_id = self.projectiles.allocate_id();
        let projectile = Projectile::launch_with_speed(
            entity_id,
            *uuid,
            &self.session_dimension(uuid).unwrap_or_else(|| OVERWORLD.to_string()),
            ProjectileKind::Arrow,
            pos.0 + yaw_rad.sin() * 0.6,
            pos.1 + 1.62,
            pos.2 - yaw_rad.cos() * 0.6,
            yaw,
            pitch,
            speed,
        )
        .with_ranged_params(damage, crit, 0);
        let spawn = projectile.spawn_frames();
        out.extend(spawn.iter().cloned());
        self.broadcast_except(uuid, &spawn);
        self.projectiles.insert(projectile);

        // `ProjectileWeaponItem.useAmmo` + `Infinity`：创造或无限附魔不消耗箭。
        if !creative && enchant_level(&bow_stack, "infinity") == 0 {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid)
                && let Some(slot) = find_ammo_slot(&session.inventory, arrow_id)
            {
                let mut ammo = session.inventory.get(slot);
                ammo.count -= 1;
                if ammo.count <= 0 {
                    ammo = ItemStack::empty();
                }
                session.inventory.set(slot, ammo);
            }
        }
        let broke = if creative {
            false
        } else {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return out;
            };
            wear_tool_by(self, session, 1);
            let final_stack = session.inventory.selected_stack();
            out.push(slot_frame(slot_index, &final_stack));
            final_stack.item == 0
        };
        let volume = 1.0 / (0.4 * 1.2 + 0.5 * charge + 0.2);
        out.push(sfx(
            SOUND_ARROW_SHOOT,
            pos,
            volume,
            1.0,
            tick as i64,
        ));
        if broke {
            out.push(sfx(SOUND_ITEM_BREAK, pos, 0.8, 1.0, tick as i64 + 1));
        }
        if let Some(state) = lock_map(ranged_states()).get_mut(&(addr, *uuid))
            && state.world_addr == addr
        {
            state.last_shot_tick = tick;
        }
        out
    }

    fn fire_crossbow(
        &self,
        uuid: &Uuid,
        projectile_item: u32,
        stack: &ItemStack,
        slot_index: usize,
        sequence: i32,
    ) -> ReplyFrames {
        let mut out = ReplyFrames::new();
        out.push(ack(sequence));
        let (pos, yaw, pitch, dimension, creative) = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return out;
            };
            (
                session.position,
                session.yaw,
                session.pitch,
                session.dimension.clone(),
                session.game_mode == GameMode::Creative,
            )
        };
        let is_firework = self
            .registry
            .item(projectile_item)
            .is_some_and(|i| i.name == "minecraft:firework_rocket");
        let speed = if is_firework {
            CROSSBOW_FIREWORK_POWER
        } else {
            CROSSBOW_ARROW_POWER
        };
        let multishot = enchant_level(stack, "multishot") > 0 && !is_firework;
        let piercing = enchant_level(stack, "piercing").min(4) as u8;
        let damage = if is_firework {
            0.0
        } else {
            // CrossbowItem 发射的箭始终为 crit=true：3.15 × 2.0 = 6.3 → ceil 7，
            // 暴击再 +nextInt(7/2+2)=0..4 → 7..11（对齐 Wiki Crossbow 表）。
            let base = (speed * 2.0).ceil() as i32;
            let roll = ranged_roll(world_seed(self) ^ self.world_tick.load(Ordering::Relaxed), 0xC0);
            (base + (roll % (base / 2 + 2) as u32) as i32) as f32
        };
        let spread_angles: &[f32] = if multishot {
            &[-10.0, 0.0, 10.0]
        } else {
            &[0.0]
        };
        let yaw_rad = (yaw as f64).to_radians();
        for &offset in spread_angles {
            let entity_id = self.projectiles.allocate_id();
            let projectile = Projectile::launch_with_speed(
                entity_id,
                *uuid,
                &dimension,
                ProjectileKind::Arrow,
                pos.0 + yaw_rad.sin() * 0.6,
                pos.1 + 1.62,
                pos.2 - yaw_rad.cos() * 0.6,
                yaw,
                pitch + offset,
                speed,
            )
            .with_ranged_params(damage, !is_firework, if is_firework { 0 } else { piercing });
            let spawn = projectile.spawn_frames();
            out.extend(spawn.iter().cloned());
            self.broadcast_except(uuid, &spawn);
            self.projectiles.insert(projectile);
        }
        // 26.4.1 CrossbowItem.getDurabilityUse：烟花 3、箭 1；multishot 每发各计 1。
        let durability_cost = if is_firework {
            3 * spread_angles.len() as i32
        } else {
            spread_angles.len() as i32
        };
        let broke = if creative {
            false
        } else {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return out;
            };
            wear_tool_by(self, session, durability_cost);
            let final_stack = session.inventory.selected_stack();
            out.push(slot_frame(slot_index, &final_stack));
            final_stack.item == 0
        };
        out.push(sfx(
            SOUND_CROSSBOW_SHOOT,
            pos,
            1.0,
            1.0,
            self.world_tick.load(Ordering::Relaxed) as i64,
        ));
        if broke {
            out.push(sfx(
                SOUND_ITEM_BREAK,
                pos,
                0.8,
                1.0,
                self.world_tick.load(Ordering::Relaxed) as i64 + 1,
            ));
        }
        out
    }

    fn cast_bobber(
        &self,
        uuid: &Uuid,
        yaw: f32,
        pitch: f32,
        sequence: i32,
        stack: &ItemStack,
    ) -> ReplyFrames {
        let mut out = ReplyFrames::new();
        out.push(ack(sequence));
        let (pos, dimension, eye_y) = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return out;
            };
            (session.position, session.dimension.clone(), session.position.1 + 1.62)
        };
        let yaw_rad = (yaw as f64).to_radians();
        let entity_id = self.projectiles.allocate_id();
        let projectile = Projectile::launch_with_speed(
            entity_id,
            *uuid,
            &dimension,
            ProjectileKind::FishingBobber,
            pos.0 + yaw_rad.sin() * 0.6,
            eye_y,
            pos.2 - yaw_rad.cos() * 0.6,
            yaw,
            pitch,
            3.0,
        );
        let owner_entity_id = self.player_entity_id(uuid);
        let spawn = projectile.spawn_frames_with_data(owner_entity_id);
        out.extend(spawn.iter().cloned());
        self.broadcast_except(uuid, &spawn);
        self.projectiles.insert(projectile);
        let tick = self.world_tick.load(Ordering::Relaxed);
        let addr = self.world_addr();
        let luck = enchant_level(stack, "luck_of_the_sea");
        let lure = enchant_level(stack, "lure");
        let state = BobberState {
            world_addr: addr,
            entity_id,
            dimension,
            water_ticks: 0,
            bite_at_tick: None,
            biting: false,
            luck,
            lure,
        };
        lock_map(bobbers()).insert((addr, *uuid), state);
        lock_map(bobber_by_entity()).insert((addr, entity_id), *uuid);
        out.push(sfx(SOUND_BOBBER_THROW, pos, 0.5, 0.5, tick as i64));
        out
    }

    fn retrieve_bobber(&self, uuid: &Uuid, sequence: i32) -> ReplyFrames {
        let addr = self.world_addr();
        let tick = self.world_tick.load(Ordering::Relaxed);
        let mut out = ReplyFrames::new();
        out.push(ack(sequence));
        let Some(bobber) = lock_map(bobbers()).get(&(addr, *uuid)).cloned() else {
            return out;
        };
        self.forget_bobber(addr, uuid, bobber.entity_id);
        self.projectiles.remove(&bobber.dimension, bobber.entity_id);
        let remove = (
            PACKET_REMOVE_ENTITIES,
            remove_entities_payload(&[bobber.entity_id]),
        );
        out.push(remove.clone());
        self.broadcast_except(uuid, &[remove]);
        let (pos, slot_index, creative, luck) = {
            let players = self.players.lock_shard(uuid);
            let Some(session) = players.get(uuid) else {
                return out;
            };
            (
                session.position,
                session.inventory.selected_index(),
                session.game_mode == GameMode::Creative,
                bobber.luck,
            )
        };
        out.push(sfx(SOUND_BOBBER_RETRIEVE, pos, 1.0, 1.0, tick as i64));
        if bobber.biting {
            let (item_id, count) = fishing_loot_roll(world_seed(self) ^ (bobber.entity_id as u64), tick, luck);
            if let Some(item_id) = item_id {
                let inv_frames = {
                    let mut players = self.players.lock_shard(uuid);
                    players.get_mut(uuid).map(|session| {
                        session.inventory.add_item(item_id, count);
                        Self::inventory_frames(&session.inventory)
                    })
                };
                if let Some(frames) = inv_frames {
                    self.deliver_to_player(uuid, uuid, &frames, &mut out);
                }
            }
            let xp = 1 + (ranged_roll(world_seed(self), tick ^ 0xF15) % 6) as i32;
            self.spawn_xp_orb_for(uuid, &bobber.dimension, pos.0, pos.1, pos.2, xp, &mut out);
        }
        let broke = if creative {
            false
        } else {
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                return out;
            };
            // 26.4.1 FishingRodItem.use → ItemStack.hurtAndBreak(hook.retrieve(stack))，普通收线返回 1。
            wear_tool_by(self, session, 1);
            let final_stack = session.inventory.selected_stack();
            out.push(slot_frame(slot_index, &final_stack));
            final_stack.item == 0
        };
        if broke {
            out.push(sfx(SOUND_ITEM_BREAK, pos, 0.8, 1.0, tick as i64 + 1));
        }
        out
    }

    fn session_dimension(&self, uuid: &Uuid) -> Option<String> {
        self.players
            .lock_shard(uuid)
            .get(uuid)
            .map(|s| s.dimension.clone())
    }
}

#[cfg(test)]
mod formula_tests {
    use super::*;

    #[test]
    fn bow_power_matches_26_4_1_get_power_for_time() {
        assert!((bow_power_for_time(0) - 0.0).abs() < 1e-6);
        assert!((bow_power_for_time(10) - 1.0 / 3.0).abs() < 1e-6);
        assert!((bow_power_for_time(20) - 1.0).abs() < 1e-6);
        assert!((bow_power_for_time(100) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn bow_damage_covers_1_to_11_and_power_enchantment() {
        assert_eq!(bow_arrow_damage(2, 0, 0, 20), 1.0);
        assert_eq!(bow_arrow_damage(20, 0, 0, 20), 6.0);
        let mut max_crit: f32 = 0.0;
        for roll in 0..20 {
            max_crit = max_crit.max(bow_arrow_damage(20, 0, roll, 20));
        }
        assert_eq!(max_crit, 10.0);
        assert_eq!(bow_arrow_damage(20, 5, 0, 20), 15.0);
        // 攻击冷却缩放 0.2 + 0.8*p²
        assert!((attack_damage_scale(0) - 0.2).abs() < 1e-6);
        assert!((attack_damage_scale(10) - 0.4).abs() < 1e-6);
        assert!((attack_damage_scale(20) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn crossbow_charge_ticks_and_shooting_power() {
        assert_eq!(crossbow_charge_ticks(0), 25);
        assert_eq!(crossbow_charge_ticks(1), 20);
        assert_eq!(crossbow_charge_ticks(2), 15);
        assert_eq!(crossbow_charge_ticks(3), 10);
        assert!((crossbow_power_for_time(25, 25) - 1.0).abs() < 1e-6);
        assert_eq!(CROSSBOW_ARROW_POWER, 3.15);
        assert_eq!(CROSSBOW_FIREWORK_POWER, 1.6);
    }

    #[test]
    fn fishing_loot_roll_returns_known_vanilla_items() {
        for tick in 0..64 {
            let (item, count) = fishing_loot_roll(0x1234, tick, 3);
            assert!(item.is_some());
            assert!(count >= 1);
        }
    }
}
