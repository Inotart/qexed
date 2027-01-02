//! 玩家会话状态：背包、游戏模式、生存数值、挖掘计时与持久化。
//!
//! 全部逻辑为 779（26.4.1）原生语义的轻量实现，不依赖旧版代码。

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use qexed_entity::{AttributeKind, EntityKind, EntityTypeFacts};
use qexed_item::{ComponentValue, DataComponentType, global_default_component};
use qexed_nbt::{ListHeader, Tag};
use qexed_plugin_api::ItemEnchantment;
use uuid::Uuid;

use crate::codec::menu_slot_to_inventory;
use crate::registry::{AIR_STATE_ID, Registry};

pub const INVENTORY_SIZE: usize = 36;
pub const HOTBAR_SIZE: usize = 9;
/// `DataComponents.COMMON_ITEM_COMPONENTS` 的 `max_stack_size` 全局默认（64）。
pub const MAX_STACK: i32 = 64;

/// 由 `qexed_item` 查询全局默认最大堆叠数；与 [`MAX_STACK`] 等价。
fn max_stack() -> i32 {
    match global_default_component(DataComponentType::MaxStackSize) {
        Some(ComponentValue::MaxStackSize(n)) => n as i32,
        _ => MAX_STACK,
    }
}

/// 26.4.1 `Player` 默认 `max_health` 属性（20.0）。
pub const MAX_HEALTH: f32 = EntityTypeFacts::new(EntityKind::Player).max_health() as f32;

/// 从 `qexed_entity` 生成的 `Player` 精确属性表读取常量，缺失时回退属性全局默认。
const fn player_exact_attribute(attribute: AttributeKind) -> f64 {
    let entries = EntityTypeFacts::new(EntityKind::Player).exact_attribute_entries();
    let mut i = 0;
    while i < entries.len() {
        if entries[i].0 as u8 == attribute as u8 {
            return entries[i].1;
        }
        i += 1;
    }
    attribute.default_value()
}

pub const SAFE_FALL_DISTANCE: f64 = player_exact_attribute(AttributeKind::SafeFallDistance);
pub const MAX_FOOD: i32 = 20;
pub const MAX_SATURATION: f32 = 20.0;
pub const DEFAULT_SATURATION: f32 = 5.0;
pub const EXHAUSTION_FOOD_COST: f32 = 4.0;
pub const NATURAL_REGEN_FOOD_THRESHOLD: i32 = 18;
pub const NATURAL_REGEN_TICKS: u32 = 80; // 4s @ 20 TPS
pub const STARVATION_TICKS: u32 = 80;
pub const MIN_BREAK_DURATION: Duration = Duration::from_millis(50);
pub const BREAK_EARLY_TOLERANCE: Duration = Duration::from_millis(75);

/// 26.4.1 `GameType` 序号（`GameType.STREAM_CODEC` 枚举顺序）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameMode {
    Survival,
    #[default]
    Creative,
    Adventure,
    Spectator,
}

impl GameMode {
    pub fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::Survival),
            1 => Some(Self::Creative),
            2 => Some(Self::Adventure),
            3 => Some(Self::Spectator),
            _ => None,
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "survival" | "s" | "0" => Some(Self::Survival),
            "creative" | "c" | "1" => Some(Self::Creative),
            "adventure" | "a" | "2" => Some(Self::Adventure),
            "spectator" | "sp" | "3" => Some(Self::Spectator),
            _ => None,
        }
    }

    pub fn as_u8(self) -> u8 {
        match self {
            Self::Survival => 0,
            Self::Creative => 1,
            Self::Adventure => 2,
            Self::Spectator => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Survival => "survival",
            Self::Creative => "creative",
            Self::Adventure => "adventure",
            Self::Spectator => "spectator",
        }
    }

    pub fn is_creative(self) -> bool {
        matches!(self, Self::Creative)
    }

    /// 是否受生存规则（生命/饥饿/挖掘计时/物品消耗）约束。
    pub fn is_survival_like(self) -> bool {
        matches!(self, Self::Survival | Self::Adventure)
    }
}

/// 26.4.1 `minecraft:block_state` 组件（BlockItemStateProperties）：显式方块属性表。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BlockStateComponent {
    pub properties: Vec<(String, String)>,
}

/// 26.4.1 `minecraft:block_entity_data`（TypedEntityData<BlockEntityType>）。
#[derive(Debug, Clone, PartialEq)]
pub struct BlockEntityDataComponent {
    pub type_id: i32,
    pub type_name: String,
    pub nbt: Tag,
}

impl Eq for BlockEntityDataComponent {}

/// 26.4.1 `minecraft:entity_data`（TypedEntityData<EntityType>）。
#[derive(Debug, Clone, PartialEq)]
pub struct EntityDataComponent {
    pub type_id: i32,
    pub type_name: String,
    pub nbt: Tag,
}

impl Eq for EntityDataComponent {}

/// 26.4.1 物品栈：基础 `item`/`count` 之外携带名称、Lore、附魔、CustomModelData、耐久、
/// 药水类型，以及方块状态 / 方块实体 NBT / 实体 NBT 组件（中键拾取与刷怪蛋）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemStack {
    pub item: u32,
    pub count: i32,
    pub name: String,
    pub lore: Vec<String>,
    pub enchantments: Vec<ItemEnchantment>,
    pub custom_model_data: Option<i32>,
    pub damage: Option<i32>,
    /// 药水类型（短名，如 `swiftness`；`None` 表示非药水或普通水瓶）。
    /// 编码为 `potion_contents` 组件（ID 54）：`Some` 写入 `PotionContents(potion)`，
    /// `None` 不带组件（客户端按 `PotionContents.EMPTY` 显示「不可合成的药水 / 无效果」）。
    pub potion: Option<String>,
    /// `minecraft:block_state` 组件属性（按状态字符串顺序）。
    pub block_state: Vec<(String, String)>,
    /// `minecraft:block_entity_data` 组件。
    pub block_entity_data: Option<BlockEntityDataComponent>,
    /// `minecraft:entity_data` 组件（刷怪蛋携带实体类型/自定义数据）。
    pub entity_data: Option<EntityDataComponent>,
}

impl ItemStack {
    pub const fn empty() -> Self {
        Self {
            item: 0,
            count: 0,
            name: String::new(),
            lore: Vec::new(),
            enchantments: Vec::new(),
            custom_model_data: None,
            damage: None,
            potion: None,
            block_state: Vec::new(),
            block_entity_data: None,
            entity_data: None,
        }
    }

    pub const fn new(item: u32, count: i32) -> Self {
        Self {
            item,
            count,
            name: String::new(),
            lore: Vec::new(),
            enchantments: Vec::new(),
            custom_model_data: None,
            damage: None,
            potion: None,
            block_state: Vec::new(),
            block_entity_data: None,
            entity_data: None,
        }
    }

    /// 原版 `ItemStack.isSameItemSameComponents`（忽略数量）。
    pub fn same_item_and_components(&self, other: &Self) -> bool {
        self.item == other.item
            && self.name == other.name
            && self.lore == other.lore
            && self.enchantments == other.enchantments
            && self.custom_model_data == other.custom_model_data
            && self.damage == other.damage
            && self.potion == other.potion
            && self.block_state == other.block_state
            && self.block_entity_data == other.block_entity_data
            && self.entity_data == other.entity_data
    }

    /// 保留全部组件数据，仅替换数量（拆分/合并堆时使用）。
    pub fn with_count(&self, count: i32) -> Self {
        let mut stack = self.clone();
        stack.count = count;
        stack
    }

    pub fn is_empty(&self) -> bool {
        self.item == 0 || self.count <= 0
    }

    pub fn pair(&self) -> (u32, i32) {
        if self.is_empty() {
            (0, 0)
        } else {
            (self.item, self.count)
        }
    }

    pub fn normalized(self) -> Self {
        if self.is_empty() {
            Self::empty()
        } else {
            Self {
                count: self.count.min(max_stack()),
                ..self
            }
        }
    }
}

/// 36 格玩家背包：0..8 快捷栏、9..35 主背包。
#[derive(Debug, Clone)]
pub struct Inventory {
    pub slots: Vec<ItemStack>,
    pub selected: u8,
    pub cursor: ItemStack,
}

impl Default for Inventory {
    fn default() -> Self {
        Self::empty()
    }
}

impl Inventory {
    pub fn empty() -> Self {
        Self {
            slots: vec![ItemStack::empty(); INVENTORY_SIZE],
            selected: 0,
            cursor: ItemStack::empty(),
        }
    }


    pub fn get(&self, index: usize) -> ItemStack {
        self.slots
            .get(index)
            .cloned()
            .unwrap_or_else(ItemStack::empty)
    }

    pub fn set(&mut self, index: usize, stack: ItemStack) {
        if index < self.slots.len() {
            self.slots[index] = stack.normalized();
        }
    }

    pub fn selected_index(&self) -> usize {
        (self.selected as usize).min(HOTBAR_SIZE - 1)
    }

    pub fn selected_stack(&self) -> ItemStack {
        self.get(self.selected_index())
    }

    pub fn pairs(&self) -> Vec<(u32, i32)> {
        self.slots.iter().map(ItemStack::pair).collect()
    }

    /// 向背包加入物品，返回未放下的剩余数量。
    pub fn add_item(&mut self, item: u32, count: i32) -> i32 {
        self.add_stack(ItemStack::new(item, count))
    }

    /// 向背包加入带组件数据的物品栈，返回未放下的剩余数量。
    pub fn add_stack(&mut self, stack: ItemStack) -> i32 {
        let item = stack.item;
        let mut count = stack.count;
        if item == 0 || count <= 0 {
            return count.max(0);
        }
        // 先合并到同类且组件一致的堆。
        for slot in self.slots.iter_mut() {
            if count <= 0 {
                break;
            }
            if slot.item == item
                && slot.count > 0
                && slot.count < max_stack()
                && slot.same_item_and_components(&stack)
            {
                let add = (max_stack() - slot.count).min(count);
                slot.count += add;
                count -= add;
            }
        }
        // 再放入空槽。
        for slot in self.slots.iter_mut() {
            if count <= 0 {
                break;
            }
            if slot.is_empty() {
                let add = max_stack().min(count);
                *slot = stack.with_count(add);
                count -= add;
            }
        }
        count
    }

    pub fn consume_selected(&mut self, amount: i32) {
        let index = self.selected_index();
        if let Some(slot) = self.slots.get_mut(index) {
            slot.count -= amount;
            if slot.count <= 0 {
                *slot = ItemStack::empty();
            }
        }
    }

    pub fn clear(&mut self) {
        for slot in self.slots.iter_mut() {
            *slot = ItemStack::empty();
        }
        self.cursor = ItemStack::empty();
    }

    /// 处理 `InventoryMenu` 点击；`menu_slot` 为官方 46 槽序号。
    /// 返回 `true` 表示状态发生改变（调用方应重发 46 槽内容与 cursor）。
    pub fn click(&mut self, menu_slot: i16, button: i8, input: i32, creative: bool) -> bool {
        let Some(index) = menu_slot_to_inventory(menu_slot) else {
            return true; // 非玩家背包槽：回发状态让客户端复位
        };
        let button_u = button as u8;
        match input {
            0 => self.click_pickup(index, button_u == 1),
            1 => self.quick_move(index),
            2 => {
                let target = (button_u as usize).min(HOTBAR_SIZE - 1);
                if target != index {
                    self.slots.swap(index, target);
                }
                true
            }
            3 => {
                if !creative {
                    return false;
                }
                let slot = self.get(index);
                if self.cursor.is_empty() && !slot.is_empty() {
                    self.cursor = slot.with_count(max_stack());
                    true
                } else {
                    false
                }
            }
            4 => {
                let slot = self.get(index);
                if slot.is_empty() {
                    return false;
                }
                let remove = if button_u == 1 { slot.count } else { 1 };
                let left = slot.count - remove;
                self.slots[index] = if left > 0 {
                    slot.with_count(left)
                } else {
                    ItemStack::empty()
                };
                true
            }
            6 => {
                // PICKUP_ALL：把 cursor 同类且组件一致的物品填满背包。
                if self.cursor.is_empty() {
                    return false;
                }
                let cursor = self.cursor.clone();
                let mut remaining = cursor.count;
                for slot in self.slots.iter_mut() {
                    if remaining <= 0 {
                        break;
                    }
                    if slot.is_empty() {
                        let add = max_stack().min(remaining);
                        *slot = cursor.with_count(add);
                        remaining -= add;
                    } else if slot.item == cursor.item
                        && slot.count < max_stack()
                        && slot.same_item_and_components(&cursor)
                    {
                        let add = (max_stack() - slot.count).min(remaining);
                        slot.count += add;
                        remaining -= add;
                    }
                }
                self.cursor = if remaining > 0 {
                    cursor.with_count(remaining)
                } else {
                    ItemStack::empty()
                };
                true
            }
            _ => false,
        }
    }

    fn click_pickup(&mut self, index: usize, right: bool) -> bool {
        let slot = self.get(index);
        let cursor = self.cursor.clone();
        if cursor.is_empty() {
            if slot.is_empty() {
                return false;
            }
            if right {
                let take = (slot.count + 1) / 2;
                self.cursor = slot.with_count(take);
                let left = slot.count - take;
                self.slots[index] = if left > 0 {
                    slot.with_count(left)
                } else {
                    ItemStack::empty()
                };
            } else {
                self.cursor = slot;
                self.slots[index] = ItemStack::empty();
            }
            return true;
        }
        if slot.is_empty() {
            let place = if right { 1.min(cursor.count) } else { cursor.count };
            self.slots[index] = cursor.with_count(place);
            let left = cursor.count - place;
            self.cursor = if left > 0 {
                cursor.with_count(left)
            } else {
                ItemStack::empty()
            };
            return true;
        }
        if slot.item == cursor.item
            && slot.count < max_stack()
            && slot.same_item_and_components(&cursor)
        {
            let add = if right {
                1.min(max_stack() - slot.count).min(cursor.count)
            } else {
                (max_stack() - slot.count).min(cursor.count)
            };
            self.slots[index] = slot.with_count(slot.count + add);
            let left = cursor.count - add;
            self.cursor = if left > 0 {
                cursor.with_count(left)
            } else {
                ItemStack::empty()
            };
            return true;
        }
        if !right {
            self.cursor = slot;
            self.slots[index] = cursor;
            return true;
        }
        false
    }

    fn quick_move(&mut self, index: usize) -> bool {
        let stack = self.get(index);
        if stack.is_empty() {
            return false;
        }
        // 快捷栏 ↔ 主背包
        let (start, end) = if index < HOTBAR_SIZE {
            (HOTBAR_SIZE, INVENTORY_SIZE)
        } else {
            (0, HOTBAR_SIZE)
        };
        let mut remaining = stack.count;
        for i in start..end {
            if remaining <= 0 {
                break;
            }
            let target = self.get(i);
            if target.item == stack.item
                && target.count < max_stack()
                && target.same_item_and_components(&stack)
            {
                let add = (max_stack() - target.count).min(remaining);
                self.slots[i].count += add;
                remaining -= add;
            }
        }
        for i in start..end {
            if remaining <= 0 {
                break;
            }
            if self.get(i).is_empty() {
                let add = max_stack().min(remaining);
                self.slots[i] = stack.with_count(add);
                remaining -= add;
            }
        }
        self.slots[index] = if remaining > 0 {
            stack.with_count(remaining)
        } else {
            ItemStack::empty()
        };
        true
    }
}

/// 生存数值状态（生命/饥饿/饱和/自然回复/星饿/摔落/虚空）。
#[derive(Debug, Clone, Copy)]
pub struct SurvivalState {
    pub health: f32,
    /// 最大生命值（属性模型值，默认 `MAX_HEALTH`；`apply_player_data` 读取 `MaxHealth`）。
    pub max_health: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub dead: bool,
    pub fall_start_y: Option<f64>,
    pub regen_ticks: u32,
    pub starve_ticks: u32,
    pub void_ticks: u32,
}

impl Default for SurvivalState {
    fn default() -> Self {
        Self::full()
    }
}

impl SurvivalState {
    pub fn full() -> Self {
        Self {
            health: MAX_HEALTH,
            max_health: MAX_HEALTH,
            food: MAX_FOOD,
            saturation: DEFAULT_SATURATION,
            exhaustion: 0.0,
            dead: false,
            fall_start_y: None,
            regen_ticks: 0,
            starve_ticks: 0,
            void_ticks: 0,
        }
    }

    pub fn reset(&mut self) {
        let max_health = self.max_health;
        *self = Self::full();
        self.max_health = max_health;
    }

    /// 设置生命值并做死亡判定；返回是否由活转死。
    pub fn set_health(&mut self, health: f32) -> bool {
        if !health.is_finite() {
            return false;
        }
        let was_dead = self.dead;
        self.health = health.clamp(0.0, self.max_health.max(1.0));
        self.dead = self.health <= 0.0;
        !was_dead && self.dead
    }

    /// 施加伤害；返回是否导致死亡（仅本次触发时返回 `true`）。
    pub fn damage(&mut self, amount: f32) -> bool {
        if self.dead || amount <= 0.0 {
            return false;
        }
        self.health = (self.health - amount).max(0.0);
        if self.health <= 0.0 {
            self.dead = true;
            return true;
        }
        false
    }

    /// 单 tick（50ms）生存更新：自然回复、星饿与耗尽值。
    pub fn tick(&mut self, pos_y: f64) -> bool {
        self.tick_with(pos_y, true)
    }

    /// 带规则开关的单 tick 更新；`natural_regeneration=false` 时禁用自然回血。
    pub fn tick_with(&mut self, pos_y: f64, natural_regeneration: bool) -> bool {
        self.tick_with_difficulty(pos_y, natural_regeneration, false, 1.0)
    }

    /// 带难度与规则的单 tick 更新：和平模式不饥饿/饿死，伤害按难度倍率缩放。
    pub fn tick_with_difficulty(
        &mut self,
        pos_y: f64,
        natural_regeneration: bool,
        peaceful: bool,
        damage_multiplier: f32,
    ) -> bool {
        if self.dead {
            return false;
        }
        let before = (self.health, self.food, self.saturation);
        // 虚空：低于世界最低点 64 格，每 10 tick 造成 4 点伤害。
        if pos_y < crate::codec::MIN_Y as f64 - 64.0 {
            self.void_ticks += 1;
            if self.void_ticks >= 10 {
                self.void_ticks = 0;
                if !peaceful {
                    self.damage((4.0 * damage_multiplier).max(1.0));
                }
            }
        } else {
            self.void_ticks = 0;
        }
        if self.dead {
            return true;
        }
        let regen_threshold = if peaceful { 1 } else { NATURAL_REGEN_FOOD_THRESHOLD };
        if natural_regeneration
            && self.food >= regen_threshold
            && self.health < self.max_health
        {
            self.regen_ticks += 1;
            if self.regen_ticks >= NATURAL_REGEN_TICKS {
                self.regen_ticks = 0;
                self.health = (self.health + 1.0).min(self.max_health);
                self.exhaustion += 6.0;
            }
        } else {
            self.regen_ticks = 0;
        }
        if !peaceful && self.food <= 0 {
            self.starve_ticks += 1;
            if self.starve_ticks >= STARVATION_TICKS {
                self.starve_ticks = 0;
                self.damage((1.0 * damage_multiplier).max(1.0));
            }
        } else {
            self.starve_ticks = 0;
        }
        if !peaceful && self.exhaustion >= EXHAUSTION_FOOD_COST {
            self.exhaustion -= EXHAUSTION_FOOD_COST;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else if self.food > 0 {
                self.food -= 1;
            }
        }
        before != (self.health, self.food, self.saturation)
    }

    /// 水平移动按原版体力消耗推进饥饿/饱和度（步行 0.01、冲刺 0.1 / 格）。
    pub fn exhaust_for_move(&mut self, horizontal_distance: f64, sprinting: bool) {
        if self.dead || horizontal_distance <= 0.0 {
            return;
        }
        self.exhaustion += (horizontal_distance * if sprinting { 0.1 } else { 0.01 }) as f32;
        if self.exhaustion >= EXHAUSTION_FOOD_COST {
            self.exhaustion -= EXHAUSTION_FOOD_COST;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else if self.food > 0 {
                self.food -= 1;
            }
        }
    }

    /// 位置更新时累计摔落距离；落地时返回摔落伤害（未超过安全距离返回 `None`）。
    pub fn on_move(&mut self, y: f64, on_ground: bool) -> Option<f32> {
        if self.dead {
            return None;
        }
        if on_ground {
            let start = self.fall_start_y.take();
            let dist = start.map(|s| s - y).unwrap_or(0.0);
            if dist > SAFE_FALL_DISTANCE {
                let damage = ((dist - SAFE_FALL_DISTANCE).floor() as f32).max(1.0);
                // 重置落地状态后返回伤害，由调用方统一应用。
                return Some(damage);
            }
            None
        } else {
            match self.fall_start_y {
                Some(start) if y <= start => {}
                _ => self.fall_start_y = Some(y),
            }
            None
        }
    }

    pub fn snapshot(&self) -> (f32, i32, f32) {
        (self.health, self.food, self.saturation)
    }
}

/// 生存挖掘计时状态。
#[derive(Debug, Clone, Copy)]
pub struct PendingDig {
    pub position: (i32, i32, i32),
    pub state_id: u32,
    pub started: Instant,
    pub required: Duration,
}

impl PendingDig {
    pub fn new(position: (i32, i32, i32), state_id: u32, now: Instant, hardness: f32) -> Self {
        let secs = (hardness.max(0.0) as f64) * 1.0;
        Self::with_required(
            position,
            state_id,
            now,
            Duration::from_secs_f64(secs).max(MIN_BREAK_DURATION),
        )
    }

    /// 外部挖掘速度插件修正后直接指定所需时长；无插件时与 `new` 完全一致。
    pub fn with_required(
        position: (i32, i32, i32),
        state_id: u32,
        now: Instant,
        required: Duration,
    ) -> Self {
        Self {
            position,
            state_id,
            started: now,
            required,
        }
    }

    pub fn can_finish(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) + BREAK_EARLY_TOLERANCE >= self.required
    }
}

/// 玩家会话：由 `PlayWorld` 按 UUID 保存。
#[derive(Debug, Clone)]
pub struct PlayerSession {
    pub username: String,
    /// 正版会话的 GameProfile 属性（含 `textures` 皮肤签名），随 Tab 列表与玩家实体同步。
    pub profile_properties: Vec<qexed_packet::net_types::ProfileProperty>,
    /// 当前维度键（默认 `minecraft:overworld`）。
    pub dimension: String,
    pub center: (i32, i32),
    pub sent: std::collections::HashSet<(i32, i32)>,
    pub inventory: Inventory,
    pub game_mode: GameMode,
    pub survival: SurvivalState,
    /// 玩家攻击伤害属性（默认 1.0）。
    pub attack_damage: f32,
    /// 命名空间 KV（PDC 等价）：`"namespace:key" -> KvValue JSON`，随玩家 NBT 持久化。
    pub meta: BTreeMap<String, serde_json::Value>,
    pub xp_progress: f32,
    pub xp_level: i32,
    pub xp_total: i32,
    pub position: (f64, f64, f64),
    pub yaw: f32,
    pub pitch: f32,
    pub pending_dig: Option<PendingDig>,
    /// 个人重生点（床）：`(dimension, x, y, z)`；未设置时使用世界出生点。
    pub spawn_point: Option<(String, i32, i32, i32)>,
    /// 末影箱 27 格个人存储。
    pub ender_chest: Vec<ItemStack>,
    pub spawned: bool,
    pub death_notified: bool,
    pub last_health_sent: (f32, i32, f32),
    pub last_xp_sent: (f32, i32, i32),
    /// 调试棒选中属性（`minecraft:debug_stick_state` 组件等价）。
    pub debug_stick_state: crate::debug_stick::DebugStickState,
}

impl PlayerSession {
    /// 新建玩家会话：原版新玩家默认背包全空（生存/创造/冒险一致），
    /// 仅读档时由 `apply_player_data` 恢复已有玩家物品。
    pub fn new(username: &str, _registry: &Registry) -> Self {
        let survival = SurvivalState::full();
        Self {
            username: username.to_string(),
            profile_properties: Vec::new(),
            dimension: crate::dimension::OVERWORLD.to_string(),
            center: (0, 0),
            sent: std::collections::HashSet::new(),
            inventory: Inventory::empty(),
            game_mode: GameMode::Creative,
            survival,
            attack_damage: EntityTypeFacts::new(EntityKind::Player)
                .attack_damage()
                .unwrap_or(1.0) as f32,
            meta: BTreeMap::new(),
            xp_progress: 0.0,
            xp_level: 0,
            xp_total: 0,
            position: (8.5, 64.0, 8.5),
            yaw: 0.0,
            pitch: 0.0,
            pending_dig: None,
            spawn_point: None,
            ender_chest: vec![ItemStack::empty(); 27],
            spawned: false,
            death_notified: false,
            debug_stick_state: crate::debug_stick::DebugStickState::default(),
            last_health_sent: survival.snapshot(),
            last_xp_sent: (0.0, 0, 0),
        }
    }

    pub fn health_changed(&self) -> bool {
        self.last_health_sent != self.survival.snapshot()
    }

    pub fn xp_changed(&self) -> bool {
        self.last_xp_sent != (self.xp_progress, self.xp_level, self.xp_total)
    }
}

/// 26.4.1 各等级升级所需经验（`Player.getXpNeededForNextLevel`）。
pub fn xp_needed_for_level(level: i32) -> i32 {
    if level <= 0 {
        return 7;
    }
    if level <= 15 {
        2 * level + 7
    } else if level <= 30 {
        5 * level - 38
    } else {
        9 * level - 158
    }
}

/// 累计经验 → (progress, level, total)。
pub fn xp_state_for_total(total: i32) -> (f32, i32, i32) {
    let total = total.max(0);
    let mut level = 0;
    let mut remaining = total;
    loop {
        let need = xp_needed_for_level(level);
        if remaining < need || level >= 1000 {
            let progress = (remaining as f32 / need as f32).clamp(0.0, 1.0);
            return (progress, level, total);
        }
        remaining -= need;
        level += 1;
    }
}

/// 由等级与当前等级内进度（0.0..1.0）反算累计经验，供铁砧扣等级时保持进度比例。
pub fn xp_total_for_level_progress(level: i32, progress: f32) -> i32 {
    let level = level.max(0);
    let mut total: i32 = (0..level).map(xp_needed_for_level).sum();
    let fraction = progress.clamp(0.0, 1.0);
    total = total.saturating_add(
        (fraction * xp_needed_for_level(level) as f32).floor() as i32,
    );
    total
}

/// 26.4.1 方块硬度（简化表，未知方块默认 1.0；不可破坏返回 `f32::INFINITY`）。
pub fn block_hardness(state_name: &str) -> f32 {
    let name = state_name.split('[').next().unwrap_or(state_name);
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    if short == "bedrock" || short == "barrier" || short == "command_block" || short == "end_portal_frame" {
        return f32::INFINITY;
    }
    if short.ends_with("_sapling")
        || short.ends_with("_tulip")
        || short.contains("flower")
        || short.contains("mushroom")
        || short.contains("torch")
        || short.contains("carpet")
        || matches!(
            short,
            "short_grass"
                | "tall_grass"
                | "fern"
                | "large_fern"
                | "dandelion"
                | "poppy"
                | "blue_orchid"
                | "allium"
                | "azure_bluet"
                | "oxeye_daisy"
                | "cornflower"
                | "lily_of_the_valley"
                | "wither_rose"
                | "dead_bush"
                | "wheat"
                | "carrots"
                | "potatoes"
                | "beetroots"
                | "sugar_cane"
                | "redstone_wire"
                | "lever"
                | "tripwire"
        )
    {
        return 0.0;
    }
    if short.contains("leaves") {
        return 0.2;
    }
    if short.ends_with("glass") || short.ends_with("glass_pane") {
        return 0.3;
    }
    if short.contains("log") || short.contains("wood") || short.contains("planks") {
        return 2.0;
    }
    if short.contains("cobblestone") {
        return 2.0;
    }
    if short.starts_with("deepslate") || short.contains("deepslate_") {
        return 3.0;
    }
    if short.contains("_ore") {
        return 3.0;
    }
    if short == "obsidian" || short == "crying_obsidian" {
        return 10.0;
    }
    match short {
        "dirt" | "grass_block" | "sand" | "gravel" | "clay" | "farmland" | "soul_sand"
        | "soul_soil" | "mud" | "netherrack" | "sandstone" | "red_sandstone" | "dripstone_block" => 0.5,
        "snow_block" | "ice" | "packed_ice" => 0.5,
        "stone" | "andesite" | "diorite" | "granite" | "tuff" | "calcite" => 1.5,
        "planks" => 2.0,
        _ => 1.0,
    }
}

/// 方块状态被破坏后的掉落物品 ID（生存模式入背包；创造模式不掉落）。
pub fn drop_item_for_block_state(registry: &Registry, state_id: u32) -> Option<u32> {
    if state_id == AIR_STATE_ID as u32 {
        return None;
    }
    let state_name = registry.block_state_name(state_id)?;
    let (name, props) = crate::redstone::parse_state_name(state_name);
    // 26.4.1 DoorBlock.playerWillDestroy：破坏上半不掉落，仅下半掉落门物品。
    if name.ends_with("_door") && props.get("half") == Some(&"upper") {
        return None;
    }
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    let drop_short = match short {
        "grass_block" | "mycelium" | "podzol" | "farmland" | "dirt_path" => "dirt",
        "stone" => "cobblestone",
        "deepslate" => "cobbled_deepslate",
        "coal_ore" | "deepslate_coal_ore" => "coal",
        "iron_ore" | "deepslate_iron_ore" => "raw_iron",
        "copper_ore" | "deepslate_copper_ore" => "raw_copper",
        "gold_ore" | "deepslate_gold_ore" => "raw_gold",
        "diamond_ore" | "deepslate_diamond_ore" => "diamond",
        "emerald_ore" | "deepslate_emerald_ore" => "emerald",
        "redstone_ore" | "deepslate_redstone_ore" => "redstone",
        "lapis_ore" | "deepslate_lapis_ore" => "lapis_lazuli",
        "nether_gold_ore" => "gold_nugget",
        "snow_block" => "snowball",
        "gravel" => "gravel",
        "short_grass" | "tall_grass" | "fern" | "large_fern" => "wheat_seeds",
        "oak_leaves" | "birch_leaves" | "spruce_leaves" | "jungle_leaves" | "acacia_leaves"
        | "dark_oak_leaves" | "mangrove_leaves" | "cherry_leaves" => return None,
        "glass" | "glass_pane" => return None,
        "wheat" | "carrots" | "potatoes" | "beetroots" => "wheat_seeds",
        other => other,
    };
    let full = format!("minecraft:{drop_short}");
    registry.item_id(&full)
}

// ---------------------------------------------------------------------------
// 持久化（命名 NBT）
// ---------------------------------------------------------------------------

const DATA_VERSION: i32 = 5141;

fn compound(entries: Vec<(&str, Tag)>) -> Tag {
    let mut map = HashMap::new();
    for (k, v) in entries {
        map.insert(k.to_string(), v);
    }
    Tag::Compound(Arc::new(map))
}

fn list(tag_id: u8, items: Vec<Tag>) -> Tag {
    Tag::List(
        ListHeader {
            tag_id,
            length: items.len() as i32,
        },
        Arc::from(items),
    )
}

pub fn player_data_path(save_dir: &Path, uuid: &Uuid) -> PathBuf {
    save_dir.join("playerdata").join(format!("{uuid}.dat"))
}

/// 将玩家会话编码为命名 NBT（`pos`/`inventory`/`survival`/`xp` 等）。
pub fn player_data_to_nbt(session: &PlayerSession, registry: &Registry) -> Tag {
    let inv_items: Vec<Tag> = session
        .inventory
        .slots
        .iter()
        .enumerate()
        .filter(|(_, stack)| !stack.is_empty())
        .map(|(index, stack)| {
            let mut entries = vec![
                ("Slot", Tag::Byte(index as i8)),
                ("Count", Tag::Int(stack.count)),
                ("ItemId", Tag::Int(stack.item as i32)),
            ];
            if let Some(info) = registry.item(stack.item) {
                entries.push(("Item", Tag::String(Arc::from(info.name))));
            }
            if !stack.name.is_empty() {
                entries.push(("Name", Tag::String(Arc::from(stack.name.as_str()))));
            }
            if !stack.lore.is_empty() {
                entries.push((
                    "Lore",
                    list(
                        8, // TAG_String
                        stack
                            .lore
                            .iter()
                            .map(|line| Tag::String(Arc::from(line.as_str())))
                            .collect(),
                    ),
                ));
            }
            if !stack.enchantments.is_empty() {
                entries.push((
                    "Enchantments",
                    list(
                        10, // TAG_Compound
                        stack
                            .enchantments
                            .iter()
                            .map(|ench| {
                                compound(vec![
                                    ("Id", Tag::String(Arc::from(ench.id.as_str()))),
                                    ("Lvl", Tag::Int(ench.level)),
                                ])
                            })
                            .collect(),
                    ),
                ));
            }
            if let Some(cmd) = stack.custom_model_data {
                entries.push(("CustomModelData", Tag::Int(cmd)));
            }
            if let Some(damage) = stack.damage {
                entries.push(("Damage", Tag::Int(damage)));
            }
            if let Some(potion) = &stack.potion {
                entries.push((
                    "Potion",
                    Tag::String(Arc::from(format!("minecraft:{potion}"))),
                ));
            }
            compound(entries)
        })
        .collect();
    let position = list(
        6, // TAG_Double
        vec![
            Tag::Double(session.position.0),
            Tag::Double(session.position.1),
            Tag::Double(session.position.2),
        ],
    );
    let mut pdc = HashMap::new();
    for (key, value) in &session.meta {
        if let Ok(json) = serde_json::to_string(value) {
            pdc.insert(key.clone(), Tag::String(Arc::from(json)));
        }
    }
    let mut entries: Vec<(&str, Tag)> = vec![
        ("DataVersion", Tag::Int(DATA_VERSION)),
        ("Dimension", Tag::String(Arc::from(session.dimension.as_str()))),
        ("Pos", position),
        ("Yaw", Tag::Float(session.yaw)),
        ("Pitch", Tag::Float(session.pitch)),
        ("GameMode", Tag::Int(session.game_mode.as_u8() as i32)),
        ("Selected", Tag::Int(session.inventory.selected as i32)),
        ("Health", Tag::Float(session.survival.health)),
        ("MaxHealth", Tag::Float(session.survival.max_health)),
        ("AttackDamage", Tag::Float(session.attack_damage)),
        ("Food", Tag::Int(session.survival.food)),
        ("Saturation", Tag::Float(session.survival.saturation)),
        ("XpProgress", Tag::Float(session.xp_progress)),
        ("XpLevel", Tag::Int(session.xp_level)),
        ("XpTotal", Tag::Int(session.xp_total)),
        ("QexedPdc", Tag::Compound(Arc::new(pdc))),
        ("Inventory", list(10, inv_items)),
    ];
    if let Some((dimension, x, y, z)) = &session.spawn_point {
        entries.push(("SpawnDimension", Tag::String(Arc::from(dimension.as_str()))));
        entries.push(("SpawnX", Tag::Int(*x)));
        entries.push(("SpawnY", Tag::Int(*y)));
        entries.push(("SpawnZ", Tag::Int(*z)));
    }
    let ender_items: Vec<Tag> = session
        .ender_chest
        .iter()
        .enumerate()
        .filter(|(_, stack)| !stack.is_empty())
        .map(|(slot, stack)| crate::block_entities::item_to_nbt(stack, slot as i32, registry))
        .collect();
    if !ender_items.is_empty() {
        entries.push((
            "EnderItems",
            list(10, ender_items),
        ));
    }
    compound(entries)
}

/// 将命名 NBT 恢复进已有会话；缺字段保留默认值。成功解析返回 `true`。
pub fn apply_player_data(tag: &Tag, registry: &Registry, session: &mut PlayerSession) -> bool {
    let Tag::Compound(root) = tag else {
        return false;
    };
    if let Some(Tag::String(v)) = root.get("Dimension")
        && let Some(normalized) = crate::dimension::normalize(v) {
            session.dimension = normalized;
        }
    if let Some(Tag::List(_, pos)) = root.get("Pos")
        && pos.len() >= 3 {
            let coord = |i: usize| match &pos[i] {
                Tag::Double(v) => Some(*v),
                Tag::Float(v) => Some(*v as f64),
                Tag::Int(v) => Some(*v as f64),
                _ => None,
            };
            if let (Some(x), Some(y), Some(z)) = (coord(0), coord(1), coord(2))
                && x.is_finite() && y.is_finite() && z.is_finite() {
                    session.position = (x, y, z);
                }
        }
    if let Some(Tag::Float(v)) = root.get("Yaw") {
        session.yaw = *v;
    }
    if let Some(Tag::Float(v)) = root.get("Pitch") {
        session.pitch = *v;
    }
    if let (
        Some(Tag::String(dimension)),
        Some(Tag::Int(x)),
        Some(Tag::Int(y)),
        Some(Tag::Int(z)),
    ) = (
        root.get("SpawnDimension"),
        root.get("SpawnX"),
        root.get("SpawnY"),
        root.get("SpawnZ"),
    ) && let Some(normalized) = crate::dimension::normalize(dimension)
    {
        session.spawn_point = Some((normalized, *x, *y, *z));
    }
    if let Some(Tag::Int(v)) = root.get("GameMode")
        && let Some(mode) = GameMode::from_id(*v) {
            session.game_mode = mode;
        }
    if let Some(Tag::Int(v)) = root.get("Selected") {
        session.inventory.selected = (*v).clamp(0, HOTBAR_SIZE as i32 - 1) as u8;
    }
    if let Some(Tag::Float(v)) = root.get("MaxHealth")
        && v.is_finite() && *v >= 1.0 {
            session.survival.max_health = *v;
        }
    if let Some(Tag::Float(v)) = root.get("AttackDamage")
        && v.is_finite() && *v >= 0.0 {
            session.attack_damage = *v;
        }
    if let Some(Tag::Compound(map)) = root.get("QexedPdc") {
        let mut meta = BTreeMap::new();
        for (key, value) in map.iter() {
            if let Tag::String(json) = value
                && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(json.as_ref()) {
                    meta.insert(key.clone(), parsed);
                }
        }
        session.meta = meta;
    }
    if let Some(Tag::Float(v)) = root.get("Health")
        && v.is_finite() {
            session.survival.health = v.clamp(0.0, session.survival.max_health);
            if session.survival.health <= 0.0 {
                session.survival.reset();
            }
        }
    if let Some(Tag::Int(v)) = root.get("Food") {
        session.survival.food = (*v).clamp(0, MAX_FOOD);
    }
    if let Some(Tag::Float(v)) = root.get("Saturation")
        && v.is_finite() {
            session.survival.saturation = v.clamp(0.0, MAX_SATURATION);
        }
    if let Some(Tag::Float(v)) = root.get("XpProgress") {
        session.xp_progress = v.clamp(0.0, 1.0);
    }
    if let Some(Tag::Int(v)) = root.get("XpLevel") {
        session.xp_level = (*v).max(0);
    }
    if let Some(Tag::Int(v)) = root.get("XpTotal") {
        session.xp_total = (*v).max(0);
    }
    if let Some(Tag::List(_, items)) = root.get("EnderItems") {
        let mut chest = vec![ItemStack::empty(); 27];
        for tag in items.iter() {
            if let Some((slot, stack)) = crate::block_entities::item_from_nbt(tag, registry)
                && slot >= 0
                && (slot as usize) < chest.len()
            {
                chest[slot as usize] = stack;
            }
        }
        session.ender_chest = chest;
    }
    if let Some(Tag::List(_, items)) = root.get("Inventory") {
        let mut inventory = Inventory::empty();
        for item in items.iter() {
            let Tag::Compound(map) = item else { continue };
            let slot = match map.get("Slot") {
                Some(Tag::Byte(v)) => *v as u8 as usize,
                Some(Tag::Int(v)) => *v as usize,
                _ => continue,
            };
            let count = match map.get("Count") {
                Some(Tag::Int(v)) => *v,
                Some(Tag::Byte(v)) => *v as i32,
                _ => continue,
            };
            let item_id = match map.get("Item") {
                Some(Tag::String(name)) => registry.item_id(name.as_ref()),
                _ => None,
            }
            .or_else(|| match map.get("ItemId") {
                Some(Tag::Int(v)) => Some(*v as u32),
                _ => None,
            })
            .filter(|id| registry.item(*id).is_some());
            if let (Some(id), true) = (item_id, slot < INVENTORY_SIZE) {
                let mut stack = ItemStack::new(id, count);
                if let Some(Tag::String(name)) = map.get("Name") {
                    stack.name = name.to_string();
                }
                if let Some(Tag::List(_, lines)) = map.get("Lore") {
                    stack.lore = lines
                        .iter()
                        .filter_map(|tag| match tag {
                            Tag::String(s) => Some(s.to_string()),
                            _ => None,
                        })
                        .collect();
                }
                if let Some(Tag::List(_, tags)) = map.get("Enchantments") {
                    stack.enchantments = tags
                        .iter()
                        .filter_map(|tag| {
                            let Tag::Compound(ench) = tag else {
                                return None;
                            };
                            let id = match ench.get("Id") {
                                Some(Tag::String(s)) => s.to_string(),
                                _ => return None,
                            };
                            let level = match ench.get("Lvl") {
                                Some(Tag::Int(v)) => *v,
                                Some(Tag::Byte(v)) => *v as i32,
                                _ => 1,
                            };
                            Some(ItemEnchantment { id, level })
                        })
                        .collect();
                }
                if let Some(Tag::Int(v)) = map.get("CustomModelData") {
                    stack.custom_model_data = Some(*v);
                }
                if let Some(Tag::Int(v)) = map.get("Damage") {
                    stack.damage = Some(*v);
                }
                if let Some(Tag::String(potion)) = map.get("Potion") {
                    stack.potion = Some(
                        potion
                            .strip_prefix("minecraft:")
                            .unwrap_or(potion.as_ref())
                            .to_string(),
                    );
                }
                inventory.set(slot, stack);
            }
        }
        inventory.selected = session.inventory.selected;
        session.inventory = inventory;
    }
    session.survival.fall_start_y = None;
    session.survival.dead = false;
    session.death_notified = false;
    session.last_health_sent = session.survival.snapshot();
    if session.xp_total > 0 && (session.xp_level == 0 && session.xp_progress == 0.0) {
        let (progress, level, total) = xp_state_for_total(session.xp_total);
        session.xp_progress = progress;
        session.xp_level = level;
        session.xp_total = total;
    }
    session.last_xp_sent = (session.xp_progress, session.xp_level, session.xp_total);
    true
}

/// 从 `<save>/playerdata/<uuid>.dat` 读取玩家数据；缺失或损坏时返回 `false`。
pub fn load_player_data(
    save_dir: &Path,
    uuid: &Uuid,
    registry: &Registry,
    session: &mut PlayerSession,
) -> bool {
    let path = player_data_path(save_dir, uuid);
    let Ok((_, tag)) = qexed_nbt::from_file(&path) else {
        return false;
    };
    apply_player_data(&tag, registry, session)
}

/// 将玩家会话写入 `<save>/playerdata/<uuid>.dat`（gzip 命名 NBT）。
pub fn save_player_data(
    save_dir: &Path,
    uuid: &Uuid,
    registry: &Registry,
    session: &PlayerSession,
) -> Result<(), String> {
    let path = player_data_path(save_dir, uuid);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tag = player_data_to_nbt(session, registry);
    qexed_nbt::to_file(&path, "", &tag, true).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_add_merge_and_click_pickup() {
        let mut inv = Inventory::empty();
        let stone = 1u32;
        assert_eq!(inv.add_item(stone, 70), 0);
        assert_eq!(inv.get(0), ItemStack::new(stone, 64));
        assert_eq!(inv.get(1), ItemStack::new(stone, 6));
        // menu slot 36 是快捷栏 0
        assert!(inv.click(36, 0, 0, true));
        assert_eq!(inv.cursor, ItemStack::new(stone, 64));
        assert!(inv.get(0).is_empty());
        assert!(inv.click(36, 0, 0, true));
        assert_eq!(inv.get(0), ItemStack::new(stone, 64));
        assert!(inv.cursor.is_empty());
        // right click 取半
        assert!(inv.click(36, 1, 0, true));
        assert_eq!(inv.cursor, ItemStack::new(stone, 32));
        assert_eq!(inv.get(0), ItemStack::new(stone, 32));
        // creative clone
        inv.cursor = ItemStack::empty();
        assert!(inv.click(36, 0, 3, true));
        assert_eq!(inv.cursor, ItemStack::new(stone, 64));
        // quick move
        let mut inv = Inventory::empty();
        inv.set(0, ItemStack::new(stone, 10));
        assert!(inv.click(36, 0, 1, false));
        assert!(inv.get(0).is_empty());
        assert_eq!(inv.get(9), ItemStack::new(stone, 10));
    }

    #[test]
    fn survival_regen_starve_and_fall_damage() {
        let mut state = SurvivalState::full();
        state.health = 10.0;
        let mut changed = false;
        for _ in 0..NATURAL_REGEN_TICKS {
            changed |= state.tick(64.0);
        }
        assert!(changed);
        assert_eq!(state.health, 11.0);

        state.food = 0;
        state.health = 20.0;
        // 0 食物下每 4s 掉 1 点
        for _ in 0..STARVATION_TICKS {
            state.tick(64.0);
        }
        assert_eq!(state.health, 19.0);

        state.reset();
        assert_eq!(state.on_move(80.0, false), None);
        assert_eq!(state.on_move(70.0, false), None);
        assert_eq!(state.on_move(60.0, true), Some(17.0)); // 20-3=17
        assert_eq!(state.on_move(62.0, true), None); // 仅 2 格安全
    }

    #[test]
    fn xp_curve_matches_vanilla_thresholds() {
        assert_eq!(xp_needed_for_level(0), 7);
        assert_eq!(xp_needed_for_level(15), 37);
        assert_eq!(xp_needed_for_level(16), 42);
        assert_eq!(xp_state_for_total(0), (0.0, 0, 0));
        let (progress, level, total) = xp_state_for_total(7 + 2);
        assert_eq!((level, total), (1, 9));
        assert!((progress - 2.0 / 9.0).abs() < 1e-6);
        let (progress, level, total) = xp_state_for_total(16);
        assert_eq!((progress, level, total), (0.0, 2, 16));
    }

    #[test]
    fn hardness_and_drop_mapping() {
        assert_eq!(block_hardness("minecraft:stone"), 1.5);
        assert_eq!(block_hardness("minecraft:oak_log"), 2.0);
        assert_eq!(block_hardness("minecraft:short_grass"), 0.0);
        assert!(block_hardness("minecraft:bedrock").is_infinite());
        let registry = Registry::get();
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        assert_eq!(
            drop_item_for_block_state(registry, stone),
            registry.item_id("minecraft:cobblestone")
        );
        let air = registry.block_state_id("minecraft:air").unwrap();
        assert_eq!(drop_item_for_block_state(registry, air), None);
    }

    #[test]
    fn player_data_nbt_roundtrip() {
        let registry = Registry::get();
        let mut session = PlayerSession::new("tester", registry);
        session.position = (12.5, 70.0, -3.25);
        session.dimension = crate::dimension::THE_NETHER.to_string();
        session.yaw = 90.0;
        session.game_mode = GameMode::Survival;
        session.inventory.selected = 3;
        session.inventory.clear();
        session
            .inventory
            .add_item(registry.item_id("minecraft:dirt").unwrap(), 12);
        session.survival.health = 13.0;
        session.survival.food = 15;
        session.survival.saturation = 2.5;
        let (progress, level, total) = xp_state_for_total(25);
        session.xp_progress = progress;
        session.xp_level = level;
        session.xp_total = total;

        let tag = player_data_to_nbt(&session, registry);
        let mut restored = PlayerSession::new("tester", registry);
        assert!(apply_player_data(&tag, registry, &mut restored));
        assert_eq!(restored.position, session.position);
        assert_eq!(restored.dimension, crate::dimension::THE_NETHER);
        assert_eq!(restored.game_mode, GameMode::Survival);
        assert_eq!(restored.inventory.selected, 3);
        assert_eq!(
            restored.inventory.get(0),
            ItemStack::new(registry.item_id("minecraft:dirt").unwrap(), 12)
        );
        assert_eq!(restored.survival.health, 13.0);
        assert_eq!(restored.survival.food, 15);
        assert_eq!(restored.xp_total, total);
        assert_eq!(restored.xp_level, level);
    }

    #[test]
    fn player_data_nbt_persists_namespaced_meta_and_max_health() {
        let registry = Registry::get();
        let mut session = PlayerSession::new("tester", registry);
        session.survival.max_health = 60.0;
        session.survival.health = 45.0;
        session.attack_damage = 8.5;
        session.meta.insert(
            "entity_level:entity_level".into(),
            serde_json::json!({"Int": 7}),
        );
        session.meta.insert(
            "qexed:display".into(),
            serde_json::json!({"String": "幽魂"}),
        );
        session.meta.insert(
            "qexed:ratio".into(),
            serde_json::json!({"Float": 1.25}),
        );
        session.meta.insert(
            "qexed:blob".into(),
            serde_json::json!({"Bytes": [1, 2, 3]}),
        );

        let tag = player_data_to_nbt(&session, registry);
        let mut restored = PlayerSession::new("tester", registry);
        assert!(apply_player_data(&tag, registry, &mut restored));
        assert_eq!(restored.survival.max_health, 60.0);
        assert_eq!(restored.survival.health, 45.0);
        assert_eq!(restored.attack_damage, 8.5);
        assert_eq!(restored.meta, session.meta);

        // 文件级往返：gzip 命名 NBT 保存/重载后命名空间 KV 仍完整。
        let dir = std::env::temp_dir().join(format!(
            "qexed_play_world_meta_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let uuid = Uuid::from_u128(991);
        save_player_data(&dir, &uuid, registry, &session).unwrap();
        let mut from_disk = PlayerSession::new("tester", registry);
        assert!(load_player_data(&dir, &uuid, registry, &mut from_disk));
        assert_eq!(from_disk.meta, session.meta);
        assert_eq!(from_disk.survival.health, 45.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
