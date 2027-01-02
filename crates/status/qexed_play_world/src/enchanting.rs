//! 附魔台菜单：物品槽/青金石槽、三个等级选项与服务端附魔结算。
//!
//! 槽位：0 物品、1 青金石、2..28 主背包、29..37 快捷栏；数据属性 0..2 为三档等级需求，
//! 3 为随机种子（供客户端呈现），4..6 为附魔注册表 ID，7..9 为附魔等级（1 起）。
//! 附魔结果复用 [`crate::enchantment`]。

use std::sync::{
    Arc, OnceLock, RwLock,
    atomic::{AtomicU64, Ordering},
};

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_DATA, PACKET_OPEN_SCREEN,
    container_set_content_window_payload, open_screen_payload,
};
use crate::enchantment;
use crate::enchantment::EnchantmentDef;
use crate::furnace::container_set_data_payload;
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

pub const ENCHANTING_WINDOW_ID: i32 = 25;
/// 26.4.1 `menus` 注册表顺序：14 = `enchantment`。
pub const ENCHANTING_MENU_TYPE: i32 = 14;
pub const OPTION_COUNT: usize = 3;

/// 无书架时三档选项：`(等级需求, 青金石消耗, 附魔台等级)`。
const OPTION_TABLE: [(i32, i32, i32); OPTION_COUNT] = [(5, 1, 10), (15, 2, 20), (25, 3, 30)];

/// 三档附魔台选项快照。
pub type EnchantOptions = [Option<EnchantOption>; OPTION_COUNT];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnchantOption {
    pub cost_levels: i32,
    pub lapis_cost: i32,
    pub table_level: i32,
}

#[derive(Debug, Clone, Default)]
pub struct EnchantingSession {
    pub dimension: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub item: ItemStack,
    pub lapis: ItemStack,
    pub seed: i64,
    pub bookshelves: i32,
    /// 本次放入的物品已完成一次附魔；在玩家更换槽 0 物品前禁止再次点击选项。
    pub used: bool,
    pub options: EnchantOptions,
}

impl EnchantingSession {
    pub fn new(dimension: String, x: i32, y: i32, z: i32, seed: i64) -> Self {
        Self {
            dimension,
            x,
            y,
            z,
            item: ItemStack::empty(),
            lapis: ItemStack::empty(),
            seed,
            bookshelves: 0,
            used: false,
            options: [None; OPTION_COUNT],
        }
    }

    /// 输入槽（0/1）内容变化：开启新一轮附魔选择（内置默认提供者）。
    pub fn on_input_changed(&mut self) {
        self.on_input_changed_with(&DefaultEnchantingProvider);
    }

    /// 输入槽（0/1）内容变化：按指定 provider 重新开启一轮附魔选择。
    pub fn on_input_changed_with(&mut self, provider: &dyn EnchantingProvider) {
        self.used = false;
        self.recompute_with(provider);
    }

    /// 成功结算一次附魔：清空三个选项，直到玩家取出/更换槽 0 物品。
    pub fn consume_option(&mut self) {
        self.used = true;
        self.options = [None; OPTION_COUNT];
    }

    /// 重新计算三个选项（内置默认提供者）。
    pub fn recompute(&mut self) {
        self.recompute_with(&DefaultEnchantingProvider);
    }

    /// 重新计算三个选项：仅在槽 0 为可附魔物品且本轮尚未附魔时可用。
    pub fn recompute_with(&mut self, provider: &dyn EnchantingProvider) {
        self.options = if self.used {
            [None; OPTION_COUNT]
        } else {
            provider.options_for(self)
        };
    }

    pub fn is_lapis(stack: &ItemStack) -> bool {
        Registry::get()
            .item(stack.item)
            .is_some_and(|info| info.name == "minecraft:lapis_lazuli")
    }

    /// 某档选项的提示：`(26.4.1 附魔注册表 ID, 1 起附魔等级)`；无选项返回 `None`。
    pub fn option_clue(&self, index: usize) -> Option<(i32, i32)> {
        self.option_clue_with(&DefaultEnchantingProvider, index)
    }

    /// 按指定 provider 计算某档选项的提示。
    pub fn option_clue_with(
        &self,
        provider: &dyn EnchantingProvider,
        index: usize,
    ) -> Option<(i32, i32)> {
        provider.clue_for_slot(self, index)
    }

    /// 生成某档选项的附魔后物品（内置默认提供者）。
    pub fn roll_option(&self, index: usize) -> Option<ItemStack> {
        self.roll_option_with(&DefaultEnchantingProvider, index)
    }

    /// 按指定 provider 生成某档选项的附魔后物品。
    pub fn roll_option_with(
        &self,
        provider: &dyn EnchantingProvider,
        index: usize,
    ) -> Option<ItemStack> {
        provider.roll_option(self, index)
    }
}

/// 26.4.1 内置默认三档选项计算（与 `EnchantmentMenu` 的原版等级/书架公式逐字节等价）。
pub fn default_options_for(session: &EnchantingSession) -> EnchantOptions {
    if session.used {
        return [None; OPTION_COUNT];
    }
    let item_name = Registry::get()
        .item(session.item.item)
        .map(|info| info.name.to_string())
        .unwrap_or_default();
    let eligible = !session.item.is_empty() && enchantment::has_table_enchantments(&item_name);
    let shelves = session.bookshelves.clamp(0, 15);
    if eligible {
        OPTION_TABLE.map(|(cost_levels, lapis_cost, table_level)| {
            let scaled_cost = match table_level {
                10 => cost_levels + shelves / 3,
                20 => cost_levels + shelves / 3,
                _ => (cost_levels + shelves / 2).min(30),
            };
            Some(EnchantOption {
                cost_levels: scaled_cost,
                lapis_cost,
                table_level: (table_level + shelves).min(30),
            })
        })
    } else {
        [None; OPTION_COUNT]
    }
}

/// 26.4.1 内置默认选项提示（确定性种子与附魔表完全一致）。
pub fn default_option_clue(session: &EnchantingSession, index: usize) -> Option<(i32, i32)> {
    if session.used {
        return None;
    }
    let option = (*session.options.get(index)?)?;
    if session.item.is_empty() {
        return None;
    }
    let item_name = Registry::get()
        .item(session.item.item)
        .map(|info| info.name.to_string())?;
    let seed = (session.seed as u64) ^ (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let rolled = enchantment::roll_table_enchantments(&item_name, option.table_level, seed);
    let first = rolled.first()?;
    let def = enchantment::enchantment_by_name(&first.id)?;
    Some((def.registry_id, first.level.clamp(1, def.max_level)))
}

/// 26.4.1 内置默认选项结算：通过给定物品附魔应用回调落地结果。
pub fn default_roll_option_with(
    session: &EnchantingSession,
    index: usize,
    mut apply: impl FnMut(&mut ItemStack, &str, i32) -> bool,
) -> Option<ItemStack> {
    if session.used {
        return None;
    }
    let option = (*session.options.get(index)?)?;
    if session.item.is_empty() {
        return None;
    }
    let item_name = Registry::get()
        .item(session.item.item)
        .map(|info| info.name.to_string())?;
    let seed = (session.seed as u64) ^ (index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let rolled = enchantment::roll_table_enchantments(&item_name, option.table_level, seed);
    let mut stack = session.item.clone();
    let mut applied = false;
    for e in rolled {
        if apply(&mut stack, &e.id, e.level) {
            applied = true;
        }
    }
    applied.then_some(stack)
}

/// 内置默认选项结算（使用 26.4.1 默认物品附魔应用）。
pub fn default_roll_option(session: &EnchantingSession, index: usize) -> Option<ItemStack> {
    default_roll_option_with(session, index, |stack, raw, level| {
        enchantment::apply_enchantment(stack, raw, level)
    })
}

/// 统计附魔台周围有效书架数（26.4.1 `EnchantingTableBlock.BOOKSHELF_OFFSETS`）。
///
/// 在 `x±2, z±2` 环带（两层 `y..=y+1`）寻找书架，并要求其与附魔台之间
/// `(dx/2, dy, dz/2)` 为空气/可替换方块；最多 15 个（返回 0..=15 中的偶数上限，
/// 实际游戏内常见 0/2/4/.../15）。
pub fn count_bookshelves(
    dimension: &str,
    x: i32,
    y: i32,
    z: i32,
    registry: &Registry,
    mut block_at: impl FnMut(&str, i32, i32, i32) -> Option<u32>,
) -> i32 {
    let Some(bookshelf) = registry.block_state_id("minecraft:bookshelf") else {
        return 0;
    };
    let air = crate::registry::AIR_STATE_ID as u32;
    let is_air = |state: u32| {
        state == air
            || registry
                .block_state_name(state)
                .is_some_and(|name| name == "minecraft:air" || name == "minecraft:cave_air")
    };
    let mut count = 0;
    for dy in 0..=1 {
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                if dx.abs() != 2 && dz.abs() != 2 {
                    continue;
                }
                if block_at(dimension, x + dx, y + dy, z + dz) != Some(bookshelf) {
                    continue;
                }
                if block_at(dimension, x + dx / 2, y + dy, z + dz / 2).is_some_and(is_air) {
                    count += 1;
                }
            }
        }
    }
    count.min(15)
}

pub fn enchanting_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(ENCHANTING_WINDOW_ID, ENCHANTING_MENU_TYPE, "Enchant"),
    )]
}

/// 附魔台 38 槽内容帧：0 物品、1 青金石、2..28 主背包、29..37 快捷栏。
pub fn enchanting_content_payload(session: &EnchantingSession, inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 38];
    slots[0] = session.item.clone();
    slots[1] = session.lapis.clone();
    for i in 0..27 {
        slots[2 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[29 + i] = inventory.get(i);
    }
    container_set_content_window_payload(ENCHANTING_WINDOW_ID, 0, &slots, &empty)
}

/// 数据属性帧（对齐 26.4.1 `EnchantmentMenu` 的 10 个 DataSlot）：
/// 0..2 三档等级需求、3 种子低 15 位、4..6 附魔注册表 ID（无则 -1）、
/// 7..9 附魔等级（1 起，无则 -1）。
pub fn enchanting_data_frames(session: &EnchantingSession) -> Vec<(&'static str, Vec<u8>)> {
    enchanting_data_frames_with(session, &DefaultEnchantingProvider)
}

/// 按指定 provider 生成数据属性帧（供 `PlayWorld` 接线生效 provider）。
pub fn enchanting_data_frames_with(
    session: &EnchantingSession,
    provider: &dyn EnchantingProvider,
) -> Vec<(&'static str, Vec<u8>)> {
    let mut frames = Vec::with_capacity(10);
    for index in 0..OPTION_COUNT {
        let cost = session.options[index].map(|o| o.cost_levels).unwrap_or(0);
        frames.push((
            PACKET_CONTAINER_SET_DATA,
            container_set_data_payload(ENCHANTING_WINDOW_ID, index as i32, cost as i16),
        ));
    }
    frames.push((
        PACKET_CONTAINER_SET_DATA,
        container_set_data_payload(ENCHANTING_WINDOW_ID, 3, (session.seed & 0x7fff) as i16),
    ));
    for index in 0..OPTION_COUNT {
        let clue = provider
            .clue_for_slot(session, index)
            .map(|(id, _)| id)
            .unwrap_or(-1);
        frames.push((
            PACKET_CONTAINER_SET_DATA,
            container_set_data_payload(ENCHANTING_WINDOW_ID, 4 + index as i32, clue as i16),
        ));
    }
    for index in 0..OPTION_COUNT {
        let clue = provider
            .clue_for_slot(session, index)
            .map(|(_, level)| level)
            .unwrap_or(-1);
        frames.push((
            PACKET_CONTAINER_SET_DATA,
            container_set_data_payload(ENCHANTING_WINDOW_ID, 7 + index as i32, clue as i16),
        ));
    }
    frames
}

pub fn enchanting_content_frame(
    session: &EnchantingSession,
    inventory: &Inventory,
) -> (&'static str, Vec<u8>) {
    (
        PACKET_CONTAINER_SET_CONTENT,
        enchanting_content_payload(session, inventory),
    )
}

/// 附魔共享接口契约：按「附魔台选项/结算」与「物品附魔应用」两组能力划分。
///
/// 所有方法均提供 26.4.1 内置默认实现，第三方插件只需覆写关心的能力：
/// - 能力组 A（`options_for` / `option_for_slot` / `clue_for_slot` / `roll_option`）：
///   对应 `EnchantmentMenu` 的三档选项、提示与结算；
/// - 能力组 B（`apply_enchantment` / `enchantment_for_item` / `enchantments_conflict` /
///   `enchantment_registry_id`）：对应 `EnchantmentHelper` 的物品适用/互斥/等级。
///
/// 默认 `roll_option` 通过 `self.apply_enchantment` 落地，因此仅覆写能力组 B 也会
/// 同步影响默认结算；仅覆写能力组 A 则完全接管选项与结算。
pub trait EnchantingProvider: Send + Sync + 'static {
    // ── 能力组 A：附魔台选项 / 结算 ──
    fn options_for(&self, session: &EnchantingSession) -> EnchantOptions {
        default_options_for(session)
    }

    fn option_for_slot(&self, session: &EnchantingSession, index: usize) -> Option<EnchantOption> {
        self.options_for(session).get(index).copied().flatten()
    }

    fn clue_for_slot(&self, session: &EnchantingSession, index: usize) -> Option<(i32, i32)> {
        default_option_clue(session, index)
    }

    fn roll_option(&self, session: &EnchantingSession, index: usize) -> Option<ItemStack> {
        default_roll_option_with(session, index, |stack, raw, level| {
            self.apply_enchantment(stack, raw, level)
        })
    }

    // ── 能力组 B：物品附魔应用 ──
    fn apply_enchantment(&self, stack: &mut ItemStack, raw: &str, level: i32) -> bool {
        enchantment::apply_enchantment(stack, raw, level)
    }

    fn enchantment_for_item(&self, raw: &str, item_name: &str) -> Option<&'static EnchantmentDef> {
        enchantment::enchantment_for_item(raw, item_name)
    }

    fn enchantments_conflict(&self, a: &str, b: &str) -> bool {
        enchantment::enchantments_conflict(a, b)
    }

    fn enchantment_registry_id(&self, raw: &str) -> Option<i32> {
        enchantment::enchantment_registry_id(raw)
    }
}

/// 26.4.1 内置默认附魔提供者（零配置、逐字节等价既有附魔台与应用逻辑）。
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultEnchantingProvider;

impl EnchantingProvider for DefaultEnchantingProvider {}

/// 无注册 provider 时的共享兜底实例。
pub fn fallback_provider() -> Arc<dyn EnchantingProvider> {
    static FALLBACK: OnceLock<Arc<dyn EnchantingProvider>> = OnceLock::new();
    FALLBACK
        .get_or_init(|| Arc::new(DefaultEnchantingProvider))
        .clone()
}

#[derive(Default)]
struct ProviderInner {
    default: Option<(String, Arc<dyn EnchantingProvider>)>,
    overrides: Vec<(String, i32, u64, Arc<dyn EnchantingProvider>)>,
}

fn next_provider_seq() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

/// 共享附魔提供者注册表：默认兜底 + 第三方按 `plugin_id` / `priority` 顶替。
///
/// 顶替语义与 `qexed_brand` / `qexed_xp` 一致：
/// - 默认兜底由 `qexed_enchanting` 以 `register_default` 注册；
/// - 第三方以 `register` / `register_with_priority` 注册即短路顶替默认实现；
/// - 优先级数值越大越优先，同优先级后注册优先；
/// - 插件禁用/卸载时 `remove_plugin` 后默认实现自动恢复。
#[derive(Clone, Default)]
pub struct EnchantingRegistry {
    inner: Arc<RwLock<ProviderInner>>,
}

impl EnchantingRegistry {
    /// 注册默认/兜底提供者（仅当无常规顶替时生效）。
    pub fn register_default(
        &self,
        plugin_id: impl Into<String>,
        provider: Arc<dyn EnchantingProvider>,
    ) {
        self.write().default = Some((plugin_id.into(), provider));
    }

    /// 注册常规提供者（默认优先级 0），注册后即顶替兜底实现。
    pub fn register(&self, plugin_id: impl Into<String>, provider: Arc<dyn EnchantingProvider>) {
        self.register_with_priority(plugin_id, 0, provider);
    }

    /// 注册带优先级的常规提供者（数值越大优先；同优先级后注册优先）。
    pub fn register_with_priority(
        &self,
        plugin_id: impl Into<String>,
        priority: i32,
        provider: Arc<dyn EnchantingProvider>,
    ) {
        let plugin_id = plugin_id.into();
        let mut guard = self.write();
        guard.overrides.retain(|(id, _, _, _)| id != &plugin_id);
        guard
            .overrides
            .push((plugin_id, priority, next_provider_seq(), provider));
    }

    /// 注销某插件的常规与默认注册，返回移除条目数。
    pub fn remove_plugin(&self, plugin_id: &str) -> usize {
        let mut guard = self.write();
        let before = guard.overrides.len();
        guard.overrides.retain(|(id, _, _, _)| id != plugin_id);
        let mut removed = before - guard.overrides.len();
        if guard
            .default
            .as_ref()
            .is_some_and(|(id, _)| id == plugin_id)
        {
            guard.default = None;
            removed += 1;
        }
        removed
    }

    /// 注销某插件的常规与默认注册，返回是否有条目被移除。
    pub fn unregister(&self, plugin_id: &str) -> bool {
        self.remove_plugin(plugin_id) > 0
    }

    /// 清空全部注册（含默认兜底）。
    pub fn clear(&self) {
        let mut guard = self.write();
        guard.default = None;
        guard.overrides.clear();
    }

    /// 当前生效的唯一提供者：常规最高优先级 → 默认兜底 → 内置 26.4.1 默认。
    #[must_use]
    pub fn active_provider(&self) -> Arc<dyn EnchantingProvider> {
        let guard = self.read();
        if let Some((_, _, _, provider)) = select_override(&guard.overrides) {
            return provider.clone();
        }
        if let Some((_, provider)) = guard.default.as_ref() {
            return provider.clone();
        }
        drop(guard);
        fallback_provider()
    }

    /// 当前生效提供者的 `plugin_id`（`None` 表示内核内置 26.4.1 兜底）。
    #[must_use]
    pub fn active_plugin(&self) -> Option<String> {
        let guard = self.read();
        select_override(&guard.overrides)
            .map(|(id, _, _, _)| id.clone())
            .or_else(|| guard.default.as_ref().map(|(id, _)| id.clone()))
    }

    /// 是否存在常规顶替提供者。
    #[must_use]
    pub fn is_overridden(&self) -> bool {
        !self.read().overrides.is_empty()
    }

    /// 已登记条目总数（含默认兜底）。
    #[must_use]
    pub fn provider_count(&self) -> usize {
        let guard = self.read();
        guard.overrides.len() + usize::from(guard.default.is_some())
    }

    /// 是否与另一个注册表共享同一底层服务表。
    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    /// 将本注册表绑定到进程级服务桥（由 `qexed_enchanting::on_register` 在
    /// `ctx.provide` 发布到内核服务表后同步调用，供 `PlayWorld` 查询）。
    pub fn bind(&self) {
        *bound_registry()
            .write()
            .unwrap_or_else(|err| err.into_inner()) = Some(self.clone());
    }

    /// 仅当当前绑定的正是本注册表时解绑，避免多实例测试互相误清。
    pub fn unbind(&self) -> bool {
        let mut guard = bound_registry()
            .write()
            .unwrap_or_else(|err| err.into_inner());
        if guard.as_ref().is_some_and(|bound| bound.same_as(self)) {
            *guard = None;
            true
        } else {
            false
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, ProviderInner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, ProviderInner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }
}

fn select_override(
    overrides: &[(String, i32, u64, Arc<dyn EnchantingProvider>)],
) -> Option<&(String, i32, u64, Arc<dyn EnchantingProvider>)> {
    overrides
        .iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)))
}

fn bound_registry() -> &'static RwLock<Option<EnchantingRegistry>> {
    static BOUND: OnceLock<RwLock<Option<EnchantingRegistry>>> = OnceLock::new();
    BOUND.get_or_init(|| RwLock::new(None))
}

/// 当前由内核服务表绑定的附魔提供者注册表（`None` 表示无插件注册）。
#[must_use]
pub fn bound_enchanting_registry() -> Option<EnchantingRegistry> {
    bound_registry()
        .read()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

/// `PlayWorld` 入口统一查询：当前生效的附魔 provider；无注册时回退内置默认。
#[must_use]
pub fn active_provider() -> Arc<dyn EnchantingProvider> {
    bound_enchanting_registry()
        .map_or_else(fallback_provider, |registry| registry.active_provider())
}

/// `PlayWorld` 入口统一查询：当前生效 provider 的插件 ID（无注册为 `None`）。
#[must_use]
pub fn active_provider_plugin() -> Option<String> {
    bound_enchanting_registry().and_then(|registry| registry.active_plugin())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session_with_item(name: &str) -> EnchantingSession {
        let mut session = EnchantingSession::new("minecraft:overworld".to_string(), 0, 64, 0, 42);
        let item = Registry::get().item_id(name).unwrap();
        session.item = ItemStack::new(item, 1);
        session.recompute();
        session
    }

    #[test]
    fn options_only_available_for_enchantable_items() {
        let session = session_with_item("minecraft:stone");
        assert!(session.options.iter().all(Option::is_none));
        assert!(session.option_clue(0).is_none());
        assert!(session.roll_option(0).is_none());
        // 有耐久标签但没有任何附魔台可用附魔的物品（南瓜/指南针）也不得出现选项。
        for name in ["minecraft:carved_pumpkin", "minecraft:compass"] {
            let session = session_with_item(name);
            assert!(session.options.iter().all(Option::is_none), "{name}");
        }

        let session = session_with_item("minecraft:diamond_sword");
        assert_eq!(
            session.options,
            [
                Some(EnchantOption {
                    cost_levels: 5,
                    lapis_cost: 1,
                    table_level: 10
                }),
                Some(EnchantOption {
                    cost_levels: 15,
                    lapis_cost: 2,
                    table_level: 20
                }),
                Some(EnchantOption {
                    cost_levels: 25,
                    lapis_cost: 3,
                    table_level: 30
                }),
            ]
        );
    }

    #[test]
    fn roll_option_is_deterministic_and_valid_for_item() {
        let session = session_with_item("minecraft:diamond_pickaxe");
        let first = session.roll_option(2).expect("third option");
        let second = session.roll_option(2).expect("third option");
        assert_eq!(first, second);
        assert!(!first.enchantments.is_empty());
        assert!(first.enchantments.iter().all(|e| {
            enchantment::enchantment_for_item(&e.id, "minecraft:diamond_pickaxe").is_some()
        }));
        assert!(session.roll_option(3).is_none());

        let empty = EnchantingSession::new("minecraft:overworld".to_string(), 0, 64, 0, 1);
        assert!(empty.roll_option(0).is_none());
        assert!(empty.option_clue(0).is_none());
    }

    #[test]
    fn clues_are_deterministic_and_match_roll() {
        let session = session_with_item("minecraft:diamond_sword");
        let clue = session.option_clue(2).expect("third option clue");
        assert!(clue.0 >= 0 && clue.0 <= 42);
        assert!(clue.1 >= 1);
        let rolled = session.roll_option(2).expect("roll");
        let first = &rolled.enchantments[0];
        assert_eq!(
            clue.0,
            enchantment::enchantment_registry_id(&first.id).unwrap()
        );
        assert_eq!(clue.1, first.level);
        assert_eq!(enchanting_data_frames(&session).len(), 10);
    }

    fn data_values(session: &EnchantingSession) -> std::collections::BTreeMap<i16, i16> {
        let mut map = std::collections::BTreeMap::new();
        for (_, payload) in enchanting_data_frames(session) {
            let len = payload.len();
            let property = i16::from_be_bytes([payload[len - 4], payload[len - 3]]);
            let value = i16::from_be_bytes([payload[len - 2], payload[len - 1]]);
            assert_eq!(
                map.insert(property, value),
                None,
                "duplicate property {property}"
            );
        }
        map
    }

    #[test]
    fn clue_data_frames_match_vanilla_enchantment_menu_data_slots() {
        let mut session = session_with_item("minecraft:diamond_pickaxe");
        let values = data_values(&session);
        assert_eq!(values.len(), 10);
        assert_eq!(values[&0], 5);
        assert_eq!(values[&1], 15);
        assert_eq!(values[&2], 25);
        assert_eq!(values[&3], (session.seed & 0x7fff) as i16);
        for i in 0..OPTION_COUNT {
            let (registry_id, level) = session.option_clue(i).expect("clue");
            assert_eq!(values[&(4 + i as i16)], registry_id as i16);
            assert_eq!(values[&(7 + i as i16)], level as i16);
            let rolled = session.roll_option(i).expect("roll");
            let def = enchantment::enchantment_by_name(&rolled.enchantments[0].id).unwrap();
            assert_eq!(registry_id, def.registry_id);
            assert_eq!(level, rolled.enchantments[0].level);
            assert_eq!(
                enchantment::REGISTRY_ORDER.get(registry_id as usize),
                Some(&def.id)
            );
            assert!(
                enchantment::enchantment_for_item(def.id, "minecraft:diamond_pickaxe").is_some()
            );
        }

        // 附魔后清空选项：0..2 等级需求置 0，4..9 提示 ID/等级置 -1（与原版 DataSlot 初值一致）。
        session.consume_option();
        let values = data_values(&session);
        for prop in 0..=2 {
            assert_eq!(values[&prop], 0);
        }
        for prop in 4..=9 {
            assert_eq!(values[&prop], -1, "property {prop}");
        }
        assert!(session.roll_option(0).is_none());
        assert!(session.option_clue(0).is_none());

        session.on_input_changed();
        assert!(session.option_clue(0).is_some());
        assert!(!session.used);
    }

    #[test]
    fn bookshelf_progression_matches_vanilla_max_power() {
        let mut session = session_with_item("minecraft:diamond_pickaxe");
        for (shelves, costs, powers) in [
            (0, [5, 15, 25], [10, 20, 30]),
            (5, [6, 16, 27], [15, 25, 30]),
            (10, [8, 18, 30], [20, 30, 30]),
            (15, [10, 20, 30], [25, 30, 30]),
        ] {
            session.bookshelves = shelves;
            session.recompute();
            assert_eq!(
                session.options.map(|o| o.unwrap().cost_levels),
                costs,
                "shelves={shelves}"
            );
            assert_eq!(
                session.options.map(|o| o.unwrap().table_level),
                powers,
                "shelves={shelves}"
            );
            assert_eq!(session.options.map(|o| o.unwrap().lapis_cost), [1, 2, 3]);
        }
    }

    #[test]
    fn bookshelf_count_follows_vanilla_ring_and_air_checks() {
        let registry = Registry::get();
        let bookshelf = registry.block_state_id("minecraft:bookshelf").unwrap();
        let air = registry.block_state_id("minecraft:air").unwrap();
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        let mut shelves = std::collections::HashSet::new();
        for dy in 0..=1 {
            for dx in -2i32..=2 {
                for dz in -2i32..=2 {
                    if dx.abs() == 2 || dz.abs() == 2 {
                        shelves.insert((8 + dx, 64 + dy, 8 + dz));
                    }
                }
            }
        }
        assert_eq!(shelves.len(), 32);
        let count = count_bookshelves("minecraft:overworld", 8, 64, 8, registry, |_, x, y, z| {
            if shelves.contains(&(x, y, z)) {
                Some(bookshelf)
            } else {
                Some(air)
            }
        });
        assert_eq!(count, 15, "vanilla caps bookshelf power at 15");

        // 距离 1 的书架或中间被方块遮挡的书架均无效。
        let near_and_blocked: std::collections::HashSet<(i32, i32, i32)> =
            [(7, 64, 8), (10, 64, 8), (10, 65, 8)].into_iter().collect();
        let count = count_bookshelves("minecraft:overworld", 8, 64, 8, registry, |_, x, y, z| {
            if near_and_blocked.contains(&(x, y, z)) {
                Some(bookshelf)
            } else if (x, y, z) == (9, 64, 8) || (x, y, z) == (9, 65, 8) {
                Some(stone)
            } else {
                Some(air)
            }
        });
        assert_eq!(count, 0);
    }

    #[test]
    fn lapis_detection_uses_registry_name() {
        let r = Registry::get();
        let lapis = ItemStack::new(r.item_id("minecraft:lapis_lazuli").unwrap(), 1);
        let diamond = ItemStack::new(r.item_id("minecraft:diamond").unwrap(), 1);
        assert!(EnchantingSession::is_lapis(&lapis));
        assert!(!EnchantingSession::is_lapis(&diamond));
        assert!(!EnchantingSession::is_lapis(&ItemStack::empty()));
    }
}
