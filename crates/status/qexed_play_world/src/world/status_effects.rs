//! 状态效果（药水效果）：权威状态、真实属性生效、到期清理与客户端同步。
//!
//! 效果 ID 对齐 26.4.1 `effects::EFFECT_NAMES`（`BuiltInRegistries.MOB_EFFECT`）。

use super::*;
use crate::player::MAX_FOOD;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// 26.4.1 状态效果注册表 ID（与 `effects::EFFECT_NAMES`、`BuiltInRegistries.MOB_EFFECT` 下标一致）。
#[allow(dead_code)]
mod mob_effect {
    pub(super) const SPEED: u32 = 0;
    pub(super) const SLOWNESS: u32 = 1;
    pub(super) const HASTE: u32 = 2;
    pub(super) const MINING_FATIGUE: u32 = 3;
    pub(super) const STRENGTH: u32 = 4;
    pub(super) const INSTANT_HEALTH: u32 = 5;
    pub(super) const INSTANT_DAMAGE: u32 = 6;
    pub(super) const JUMP_BOOST: u32 = 7;
    pub(super) const NAUSEA: u32 = 8;
    pub(super) const REGENERATION: u32 = 9;
    pub(super) const RESISTANCE: u32 = 10;
    pub(super) const FIRE_RESISTANCE: u32 = 11;
    pub(super) const WATER_BREATHING: u32 = 12;
    pub(super) const INVISIBILITY: u32 = 13;
    pub(super) const BLINDNESS: u32 = 14;
    pub(super) const NIGHT_VISION: u32 = 15;
    pub(super) const HUNGER: u32 = 16;
    pub(super) const WEAKNESS: u32 = 17;
    pub(super) const POISON: u32 = 18;
    pub(super) const WITHER: u32 = 19;
    pub(super) const HEALTH_BOOST: u32 = 20;
    pub(super) const ABSORPTION: u32 = 21;
    pub(super) const SATURATION: u32 = 22;
    pub(super) const GLOWING: u32 = 23;
    pub(super) const LEVITATION: u32 = 24;
    pub(super) const LUCK: u32 = 25;
    pub(super) const UNLUCK: u32 = 26;
    pub(super) const SLOW_FALLING: u32 = 27;
    pub(super) const CONDUIT_POWER: u32 = 28;
    pub(super) const DOLPHINS_GRACE: u32 = 29;
    pub(super) const BAD_OMEN: u32 = 30;
    pub(super) const HERO_OF_THE_VILLAGE: u32 = 31;
    pub(super) const DARKNESS: u32 = 32;
    pub(super) const TRIAL_OMEN: u32 = 33;
    pub(super) const RAID_OMEN: u32 = 34;
    pub(super) const WIND_CHARGED: u32 = 35;
    pub(super) const WEAVING: u32 = 36;
    pub(super) const OOZING: u32 = 37;
    pub(super) const INFESTED: u32 = 38;
    pub(super) const BREATH_OF_THE_NAUTILUS: u32 = 39;
    pub(super) const FREEZING: u32 = 40;
}

/// `ClientboundUpdateMobEffectPacket` 的 flags：显示粒子（0x02）+ 显示图标（0x04）。
const EFFECT_FLAGS_VISIBLE: u8 = 0x06;
/// 每级生命提升提供的最大生命值（`health_boost` 每级 +2 心 = +4 HP）。
const HEALTH_PER_LEVEL: f32 = 4.0;
/// 原版实体最大生命上限。
const VANILLA_MAX_HEALTH_CAP: f32 = 1024.0;

/// 原版周期效果的 tick 间隔表（下标 = amplifier；超出表长按最后一项）。
/// 与原版 `MobEffect.applyEffectTick` 一致：再生 50/25/12/6/3/1，
/// 中毒 25/12/6/3/1，凋零 40/20/10/5/2/1（amplifier 0..=31）。
fn vanilla_periodic_interval(effect_id: u32, amplifier: i32) -> Option<i32> {
    let amp = amplifier.clamp(0, 31) as usize;
    match effect_id {
        mob_effect::REGENERATION => Some([50, 25, 12, 6, 3, 1][amp.min(5)]),
        mob_effect::POISON => Some([25, 12, 6, 3, 1][amp.min(4)]),
        mob_effect::WITHER => Some([40, 20, 10, 5, 2, 1][amp.min(5)]),
        _ => None,
    }
}

/// 吸收池服务器侧状态（按 `(PlayWorld 实例地址, UUID)` 隔离，避免改动 `player.rs`）。
/// 原版 `Absorption`：每级 +4 HP 临时黄色生命，先于常规生命承伤、不可自然回复、到期消失。
#[derive(Debug, Clone, Copy)]
struct AbsorptionState {
    pool: f32,
    last_health: f32,
}

const SIDE_STATE_SHARDS: usize = 16;

static ABSORPTION_POOLS: OnceLock<[Mutex<HashMap<(usize, Uuid), AbsorptionState>>; SIDE_STATE_SHARDS]> =
    OnceLock::new();
/// 吸收池活跃计数：热路径无吸收效果时免锁跳过。
static ABSORPTION_ACTIVE: OnceLock<[AtomicU64; SIDE_STATE_SHARDS]> = OnceLock::new();
/// 每个活跃周期效果下次触发的 tick（自施加时刻起算，而非全局 tick 相位）。
static EFFECT_PERIODIC_NEXT: OnceLock<[Mutex<HashMap<(usize, Uuid, u32), u64>>; SIDE_STATE_SHARDS]> =
    OnceLock::new();

fn side_shard(uuid: &Uuid) -> usize {
    uuid.as_u128() as usize % SIDE_STATE_SHARDS
}

impl PlayWorld {
    /// 状态效果分片锁：与 `PlayerTable` 同键（16 路 striped），消除全局 Mutex 争用。
    #[inline]
    pub(super) fn player_effects_map(
        &self,
        uuid: &Uuid,
    ) -> std::sync::MutexGuard<'_, HashMap<Uuid, EffectSet>> {
        self.player_effects[uuid_tick_bucket(uuid)]
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
}

fn absorption_map(uuid: &Uuid) -> &'static Mutex<HashMap<(usize, Uuid), AbsorptionState>> {
    &ABSORPTION_POOLS.get_or_init(|| std::array::from_fn(|_| Mutex::new(HashMap::new())))[side_shard(uuid)]
}

fn absorption_active(uuid: &Uuid) -> &'static AtomicU64 {
    &ABSORPTION_ACTIVE.get_or_init(|| std::array::from_fn(|_| AtomicU64::new(0)))[side_shard(uuid)]
}

fn periodic_next_map(uuid: &Uuid) -> &'static Mutex<HashMap<(usize, Uuid, u32), u64>> {
    &EFFECT_PERIODIC_NEXT.get_or_init(|| std::array::from_fn(|_| Mutex::new(HashMap::new())))[side_shard(uuid)]
}

/// 原版瞬间治疗 `4 × 2^amplifier`、瞬间伤害 `6 × 2^amplifier`（amplifier 0..=31）。
fn vanilla_instant_amount(effect_id: u32, amplifier: i32) -> f32 {
    let amp = amplifier.clamp(0, 31);
    let base = if effect_id == mob_effect::INSTANT_HEALTH {
        4.0_f32
    } else {
        6.0_f32
    };
    base * 2.0_f32.powi(amp)
}

// ─── 26.4.1 数据驱动酿造与药水效果权威表 ──────────────────────────────────
//
// 26.4.1 已移除硬编码 `PotionBrewing`：配方由 `data/minecraft/recipe/brewing/*.json`
// （292 条）提供，由 `BrewingStandBlockEntity::isBrewable/doBrew` 经
// `RecipeManager::getRecipeFor(BrewingInput)` 匹配；药水效果由 `net.minecraft.world.item.alchemy.Potions`
// 的 `MobEffectInstance` 定义。下表严格对齐 `joined-26.4.1.jar`：
// - `water + nether_wart -> awkward`（26.4.1 不再经 `mundane` 中转；
//   `water + redstone/glowstone_dust -> mundane/thick` 为无后续配方的终态）；
// - `RecipePropertySet.BREWING_REAGENTS` 共 22 种原料；
// - `ItemTags.BREWING_POTION_INPUTS` 为 potion/splash_potion/lingering_potion/glass_bottle；
// - `BrewingStandMenu$FuelSlot::mayPlaceItem` 检查 `DataComponents.BREWING_FUEL`（烈焰粉 20 次）。

/// 26.4.1 `RecipePropertySet.BREWING_REAGENTS` 全集（22 种）。
const BREWING_REAGENTS_26_4_1: [&str; 22] = [
    "blaze_powder",
    "breeze_rod",
    "cobweb",
    "dragon_breath",
    "fermented_spider_eye",
    "ghast_tear",
    "glistering_melon_slice",
    "glowstone_dust",
    "golden_carrot",
    "gunpowder",
    "ice_ball",
    "magma_cream",
    "nether_wart",
    "phantom_membrane",
    "pufferfish",
    "rabbit_foot",
    "redstone",
    "slime_block",
    "spider_eye",
    "stone",
    "sugar",
    "turtle_helmet",
];

/// 26.4.1 `ItemTags.BREWING_POTION_INPUTS`（药水槽 0..2 可放入的物品）。
const BREWING_POTION_INPUTS_26_4_1: [&str; 4] = [
    "potion",
    "splash_potion",
    "lingering_potion",
    "glass_bottle",
];

/// 直接加入 `water` 产出 `mundane` 的原料（不含 nether_wart/glowstone_dust/fermented_spider_eye）。
const BREWING_WATER_MUNDANE_REAGENTS_26_4_1: [&str; 13] = [
    "blaze_powder",
    "breeze_rod",
    "cobweb",
    "ghast_tear",
    "glistering_melon_slice",
    "ice_ball",
    "magma_cream",
    "rabbit_foot",
    "redstone",
    "slime_block",
    "spider_eye",
    "stone",
    "sugar",
];

/// `awkward` + 效果原料 -> 效果药水（16 种，三容器种类通用）。
const BREWING_EFFECT_INGREDIENTS_26_4_1: [(&str, &str); 16] = [
    ("blaze_powder", "strength"),
    ("breeze_rod", "wind_charged"),
    ("cobweb", "weaving"),
    ("ghast_tear", "regeneration"),
    ("glistering_melon_slice", "healing"),
    ("golden_carrot", "night_vision"),
    ("ice_ball", "freezing"),
    ("magma_cream", "fire_resistance"),
    ("phantom_membrane", "slow_falling"),
    ("pufferfish", "water_breathing"),
    ("rabbit_foot", "leaping"),
    ("slime_block", "oozing"),
    ("spider_eye", "poison"),
    ("stone", "infested"),
    ("sugar", "swiftness"),
    ("turtle_helmet", "turtle_master"),
];

/// 26.4.1 酿造原料判定（对照 `BREWING_REAGENTS`）。
pub fn is_brewing_reagent_26_4_1(item_name: &str) -> bool {
    let short = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    BREWING_REAGENTS_26_4_1.contains(&short)
}

/// 26.4.1 药水槽可放入物品判定（对照 `PotionIngredient::isPotionInput`）。
pub fn is_brewing_potion_input_26_4_1(item_name: &str) -> bool {
    let short = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
    BREWING_POTION_INPUTS_26_4_1.contains(&short)
}

/// 26.4.1 燃料判定：`minecraft:blaze_powder` 携带 `BREWING_FUEL { uses: 20, speed_multiplier: 1 }`。
pub fn is_brewing_fuel_26_4_1(item_name: &str) -> bool {
    item_name.strip_prefix("minecraft:").unwrap_or(item_name) == "blaze_powder"
}

fn short_item_name_26_4_1(stack: &ItemStack, registry: &Registry) -> Option<&'static str> {
    let name = registry.item(stack.item)?.name;
    Some(name.strip_prefix("minecraft:").unwrap_or(name))
}

/// 26.4.1 `BrewingRecipe::matches` 的药水变换（不含容器转化）。
fn transformed_potion_26_4_1(potion: &str, reagent: &str) -> Option<&'static str> {
    if potion == "water" {
        return match reagent {
            "nether_wart" => Some("awkward"),
            "glowstone_dust" => Some("thick"),
            "fermented_spider_eye" => Some("weakness"),
            _ if BREWING_WATER_MUNDANE_REAGENTS_26_4_1.contains(&reagent) => Some("mundane"),
            _ => None,
        };
    }
    if potion == "awkward" {
        return BREWING_EFFECT_INGREDIENTS_26_4_1
            .iter()
            .find(|(item, _)| *item == reagent)
            .map(|(_, potion)| *potion);
    }
    match reagent {
        "redstone" => match potion {
            "night_vision" => Some("long_night_vision"),
            "invisibility" => Some("long_invisibility"),
            "leaping" => Some("long_leaping"),
            "fire_resistance" => Some("long_fire_resistance"),
            "swiftness" => Some("long_swiftness"),
            "slowness" => Some("long_slowness"),
            "turtle_master" => Some("long_turtle_master"),
            "water_breathing" => Some("long_water_breathing"),
            "poison" => Some("long_poison"),
            "regeneration" => Some("long_regeneration"),
            "strength" => Some("long_strength"),
            "weakness" => Some("long_weakness"),
            "slow_falling" => Some("long_slow_falling"),
            "freezing" => Some("long_freezing"),
            _ => None,
        },
        "glowstone_dust" => match potion {
            // 26.4.1 只接受基础效果药水（不接受 long_*，原版无 long_* + glowstone_dust 配方）。
            "leaping" => Some("strong_leaping"),
            "swiftness" => Some("strong_swiftness"),
            "slowness" => Some("strong_slowness"),
            "turtle_master" => Some("strong_turtle_master"),
            "healing" => Some("strong_healing"),
            "harming" => Some("strong_harming"),
            "poison" => Some("strong_poison"),
            "regeneration" => Some("strong_regeneration"),
            "strength" => Some("strong_strength"),
            _ => None,
        },
        "fermented_spider_eye" => match potion {
            "night_vision" => Some("invisibility"),
            "long_night_vision" => Some("long_invisibility"),
            "healing" => Some("harming"),
            "strong_healing" => Some("strong_harming"),
            "poison" | "long_poison" => Some("harming"),
            "strong_poison" => Some("strong_harming"),
            "swiftness" => Some("slowness"),
            "long_swiftness" => Some("long_slowness"),
            "leaping" => Some("slowness"),
            "long_leaping" => Some("long_slowness"),
            _ => None,
        },
        _ => None,
    }
}

/// 26.4.1 单瓶 + 原料的酿造结果；供 `BrewingState::tick` 与菜单接线复用。
/// 与原版 292 条 `data/minecraft/recipe/brewing/*.json` 等价。
/// 注：`brewing.rs` 由另一 actor 持有，待其在 `BrewingState::tick` 中委托本函数后即可移除 `allow(dead_code)`。
#[allow(dead_code)]
pub fn brew_result_26_4_1(
    bottle: &ItemStack,
    ingredient: &ItemStack,
    registry: &Registry,
) -> Option<brewing::BrewedItem> {
    if bottle.is_empty() || ingredient.is_empty() {
        return None;
    }
    let kind = short_item_name_26_4_1(bottle, registry)?;
    let reagent = short_item_name_26_4_1(ingredient, registry)?;
    if !matches!(kind, "potion" | "splash_potion" | "lingering_potion")
        || !is_brewing_reagent_26_4_1(reagent)
    {
        return None;
    }
    let potion = bottle.potion.as_deref().unwrap_or("water");
    let potion = potion.strip_prefix("minecraft:").unwrap_or(potion);
    brewing::potion_registry_id(potion)?;
    // `luck` 是唯一无 gunpowder/dragon_breath 配方的药水。
    if kind == "potion" && reagent == "gunpowder" && potion != "luck" {
        return Some(brewing::BrewedItem {
            item: registry.item_id("minecraft:splash_potion")?,
            potion: brewing::potion_name(brewing::potion_registry_id(potion)?)?,
        });
    }
    if kind == "splash_potion" && reagent == "dragon_breath" && potion != "luck" {
        return Some(brewing::BrewedItem {
            item: registry.item_id("minecraft:lingering_potion")?,
            potion: brewing::potion_name(brewing::potion_registry_id(potion)?)?,
        });
    }
    let next_potion = transformed_potion_26_4_1(potion, reagent)?;
    Some(brewing::BrewedItem {
        item: registry.item_id(&format!("minecraft:{kind}"))?,
        potion: next_potion,
    })
}

/// 26.4.1 `Potions` 注册表的药水效果定义（严格对齐 `Potions` 字节码）。
/// 相对旧版 wiki 表的修正：`strong_poison` 432 tick、`strong_regeneration` 450 tick、
/// `freezing` 900 tick、`long_freezing` 1800 tick。
pub fn potion_effects_26_4_1(potion: &str) -> &'static [brewing::PotionEffect] {
    use brewing::PotionEffect as E;
    let short = potion.strip_prefix("minecraft:").unwrap_or(potion);
    const NIGHT_VISION: &[E] = &[E { effect: "night_vision", amplifier: 0, duration_ticks: 3600 }];
    const LONG_NIGHT_VISION: &[E] = &[E { effect: "night_vision", amplifier: 0, duration_ticks: 9600 }];
    const INVISIBILITY: &[E] = &[E { effect: "invisibility", amplifier: 0, duration_ticks: 3600 }];
    const LONG_INVISIBILITY: &[E] = &[E { effect: "invisibility", amplifier: 0, duration_ticks: 9600 }];
    const LEAPING: &[E] = &[E { effect: "jump_boost", amplifier: 0, duration_ticks: 3600 }];
    const LONG_LEAPING: &[E] = &[E { effect: "jump_boost", amplifier: 0, duration_ticks: 9600 }];
    const STRONG_LEAPING: &[E] = &[E { effect: "jump_boost", amplifier: 1, duration_ticks: 1800 }];
    const FIRE_RESISTANCE: &[E] = &[E { effect: "fire_resistance", amplifier: 0, duration_ticks: 3600 }];
    const LONG_FIRE_RESISTANCE: &[E] = &[E { effect: "fire_resistance", amplifier: 0, duration_ticks: 9600 }];
    const SWIFTNESS: &[E] = &[E { effect: "speed", amplifier: 0, duration_ticks: 3600 }];
    const LONG_SWIFTNESS: &[E] = &[E { effect: "speed", amplifier: 0, duration_ticks: 9600 }];
    const STRONG_SWIFTNESS: &[E] = &[E { effect: "speed", amplifier: 1, duration_ticks: 1800 }];
    const SLOWNESS: &[E] = &[E { effect: "slowness", amplifier: 0, duration_ticks: 1800 }];
    const LONG_SLOWNESS: &[E] = &[E { effect: "slowness", amplifier: 0, duration_ticks: 4800 }];
    const STRONG_SLOWNESS: &[E] = &[E { effect: "slowness", amplifier: 3, duration_ticks: 400 }];
    const TURTLE_MASTER: &[E] = &[
        E { effect: "slowness", amplifier: 3, duration_ticks: 400 },
        E { effect: "resistance", amplifier: 2, duration_ticks: 400 },
    ];
    const LONG_TURTLE_MASTER: &[E] = &[
        E { effect: "slowness", amplifier: 3, duration_ticks: 800 },
        E { effect: "resistance", amplifier: 2, duration_ticks: 800 },
    ];
    const STRONG_TURTLE_MASTER: &[E] = &[
        E { effect: "slowness", amplifier: 5, duration_ticks: 400 },
        E { effect: "resistance", amplifier: 3, duration_ticks: 400 },
    ];
    const WATER_BREATHING: &[E] = &[E { effect: "water_breathing", amplifier: 0, duration_ticks: 3600 }];
    const LONG_WATER_BREATHING: &[E] = &[E { effect: "water_breathing", amplifier: 0, duration_ticks: 9600 }];
    const HEALING: &[E] = &[E { effect: "instant_health", amplifier: 0, duration_ticks: 1 }];
    const STRONG_HEALING: &[E] = &[E { effect: "instant_health", amplifier: 1, duration_ticks: 1 }];
    const HARMING: &[E] = &[E { effect: "instant_damage", amplifier: 0, duration_ticks: 1 }];
    const STRONG_HARMING: &[E] = &[E { effect: "instant_damage", amplifier: 1, duration_ticks: 1 }];
    const POISON: &[E] = &[E { effect: "poison", amplifier: 0, duration_ticks: 900 }];
    const LONG_POISON: &[E] = &[E { effect: "poison", amplifier: 0, duration_ticks: 1800 }];
    const STRONG_POISON: &[E] = &[E { effect: "poison", amplifier: 1, duration_ticks: 432 }];
    const REGENERATION: &[E] = &[E { effect: "regeneration", amplifier: 0, duration_ticks: 900 }];
    const LONG_REGENERATION: &[E] = &[E { effect: "regeneration", amplifier: 0, duration_ticks: 1800 }];
    const STRONG_REGENERATION: &[E] = &[E { effect: "regeneration", amplifier: 1, duration_ticks: 450 }];
    const STRENGTH: &[E] = &[E { effect: "strength", amplifier: 0, duration_ticks: 3600 }];
    const LONG_STRENGTH: &[E] = &[E { effect: "strength", amplifier: 0, duration_ticks: 9600 }];
    const STRONG_STRENGTH: &[E] = &[E { effect: "strength", amplifier: 1, duration_ticks: 1800 }];
    const WEAKNESS: &[E] = &[E { effect: "weakness", amplifier: 0, duration_ticks: 1800 }];
    const LONG_WEAKNESS: &[E] = &[E { effect: "weakness", amplifier: 0, duration_ticks: 4800 }];
    const LUCK: &[E] = &[E { effect: "luck", amplifier: 0, duration_ticks: 6000 }];
    const SLOW_FALLING: &[E] = &[E { effect: "slow_falling", amplifier: 0, duration_ticks: 1800 }];
    const LONG_SLOW_FALLING: &[E] = &[E { effect: "slow_falling", amplifier: 0, duration_ticks: 4800 }];
    const WIND_CHARGED: &[E] = &[E { effect: "wind_charged", amplifier: 0, duration_ticks: 3600 }];
    const WEAVING: &[E] = &[E { effect: "weaving", amplifier: 0, duration_ticks: 3600 }];
    const OOZING: &[E] = &[E { effect: "oozing", amplifier: 0, duration_ticks: 3600 }];
    const INFESTED: &[E] = &[E { effect: "infested", amplifier: 0, duration_ticks: 3600 }];
    const FREEZING: &[E] = &[E { effect: "freezing", amplifier: 0, duration_ticks: 900 }];
    const LONG_FREEZING: &[E] = &[E { effect: "freezing", amplifier: 0, duration_ticks: 1800 }];
    match short {
        "night_vision" => NIGHT_VISION,
        "long_night_vision" => LONG_NIGHT_VISION,
        "invisibility" => INVISIBILITY,
        "long_invisibility" => LONG_INVISIBILITY,
        "leaping" => LEAPING,
        "long_leaping" => LONG_LEAPING,
        "strong_leaping" => STRONG_LEAPING,
        "fire_resistance" => FIRE_RESISTANCE,
        "long_fire_resistance" => LONG_FIRE_RESISTANCE,
        "swiftness" => SWIFTNESS,
        "long_swiftness" => LONG_SWIFTNESS,
        "strong_swiftness" => STRONG_SWIFTNESS,
        "slowness" => SLOWNESS,
        "long_slowness" => LONG_SLOWNESS,
        "strong_slowness" => STRONG_SLOWNESS,
        "turtle_master" => TURTLE_MASTER,
        "long_turtle_master" => LONG_TURTLE_MASTER,
        "strong_turtle_master" => STRONG_TURTLE_MASTER,
        "water_breathing" => WATER_BREATHING,
        "long_water_breathing" => LONG_WATER_BREATHING,
        "healing" => HEALING,
        "strong_healing" => STRONG_HEALING,
        "harming" => HARMING,
        "strong_harming" => STRONG_HARMING,
        "poison" => POISON,
        "long_poison" => LONG_POISON,
        "strong_poison" => STRONG_POISON,
        "regeneration" => REGENERATION,
        "long_regeneration" => LONG_REGENERATION,
        "strong_regeneration" => STRONG_REGENERATION,
        "strength" => STRENGTH,
        "long_strength" => LONG_STRENGTH,
        "strong_strength" => STRONG_STRENGTH,
        "weakness" => WEAKNESS,
        "long_weakness" => LONG_WEAKNESS,
        "luck" => LUCK,
        "slow_falling" => SLOW_FALLING,
        "long_slow_falling" => LONG_SLOW_FALLING,
        "wind_charged" => WIND_CHARGED,
        "weaving" => WEAVING,
        "oozing" => OOZING,
        "infested" => INFESTED,
        "freezing" => FREEZING,
        "long_freezing" => LONG_FREEZING,
        _ => &[],
    }
}

impl PlayWorld {
    /// 给玩家当前选中物品附加附魔；返回是否成功（物品不适用/附魔未知时返回 false）。
    pub fn enchant_selected(&self, uuid: &Uuid, raw: &str, level: i32) -> bool {
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return false;
        };
        let slot = session.inventory.selected_index();
        let mut stack = session.inventory.get(slot);
        let provider = enchanting::active_provider();
        let applied = if enchanting::bound_enchanting_registry().is_some() {
            provider.apply_enchantment(&mut stack, raw, level)
        } else {
            enchantment::apply_enchantment(&mut stack, raw, level)
        };
        if !applied {
            return false;
        }
        session.inventory.set(slot, stack);
        true
    }

    /// 给玩家背包指定槽发放物品；药水物品写入 `potion_contents` 组件（`potion` 注册表 ID）。
    /// 供酿造台/插件/集成测试使用，返回是否发放成功。
    pub fn give_item_for(
        &self,
        uuid: &Uuid,
        slot: usize,
        item_name: &str,
        count: i32,
        potion: Option<&str>,
    ) -> bool {
        let short_item = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
        let Some(item_id) = self.registry.item_id(&format!("minecraft:{short_item}")) else {
            return false;
        };
        let potion = potion.map(|raw| raw.strip_prefix("minecraft:").unwrap_or(raw));
        if let Some(potion) = potion
            && brewing::potion_registry_id(potion).is_none()
        {
            return false;
        }
        let mut stack = ItemStack::new(item_id, count.clamp(1, crate::player::MAX_STACK));
        stack.potion = potion.map(str::to_string);
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return false;
        };
        if slot >= session.inventory.pairs().len() {
            return false;
        }
        session.inventory.set(slot, stack);
        true
    }

    /// 玩家当前活跃状态效果快照。
    pub fn effect_snapshot(&self, uuid: &Uuid) -> Vec<effects::ActiveEffect> {
        self.player_effects_map(uuid)
            .get(uuid)
            .map(|set| set.all().to_vec())
            .unwrap_or_default()
    }

    /// 效果等级（原版语义：`amplifier + 1`）；未激活时返回 0。
    pub fn effect_level(&self, uuid: &Uuid, effect_id: u32) -> i32 {
        self.effect_amplifier(uuid, effect_id)
            .map_or(0, |amplifier| amplifier.saturating_add(1))
    }

    /// 效果是否激活。
    pub fn has_effect(&self, uuid: &Uuid, effect_id: u32) -> bool {
        self.effect_amplifier(uuid, effect_id).is_some()
    }

    /// 移动速度乘数：speed ×(1 + 0.2×等级)，slowness ×0.85^等级。
    pub fn movement_speed_multiplier(&self, uuid: &Uuid) -> f32 {
        let mut multiplier = 1.0_f32;
        if let Some(amplifier) = self.effect_amplifier(uuid, mob_effect::SPEED) {
            multiplier *= 1.0 + 0.2 * (amplifier + 1) as f32;
        }
        if let Some(amplifier) = self.effect_amplifier(uuid, mob_effect::SLOWNESS) {
            multiplier *= 0.85_f32.powi(amplifier + 1);
        }
        multiplier
    }

    /// 挖掘/破坏速度乘数：haste ×(1 + 0.2×等级)，mining_fatigue ×0.3^等级。
    pub fn mining_speed_multiplier(&self, uuid: &Uuid) -> f32 {
        let mut multiplier = 1.0_f32;
        if let Some(amplifier) = self.effect_amplifier(uuid, mob_effect::HASTE) {
            multiplier *= 1.0 + 0.2 * (amplifier + 1) as f32;
        }
        if let Some(amplifier) = self.effect_amplifier(uuid, mob_effect::MINING_FATIGUE) {
            multiplier *= 0.3_f32.powi(amplifier + 1);
        }
        multiplier
    }

    /// 受到伤害乘数：原版抗性「每级减免 20%，线性叠加」，V 级完全免疫。
    /// 饥饿、虚空与 `/kill` 伤害不经过本函数，因此天然豁免抗性。
    pub fn incoming_damage_multiplier(&self, uuid: &Uuid) -> f32 {
        (1.0 - 0.2 * self.effect_level(uuid, mob_effect::RESISTANCE) as f32).clamp(0.0, 1.0)
    }

    /// 攻击伤害加值：JE 力量 `+3 HP × level`、虚弱 `-4 HP × level`；
    /// 最终伤害由战斗结算钳制为 ≥0（≤0 时不造成伤害与击退）。
    pub fn attack_damage_bonus(&self, uuid: &Uuid) -> f32 {
        3.0 * self.effect_level(uuid, mob_effect::STRENGTH) as f32
            - 4.0 * self.effect_level(uuid, mob_effect::WEAKNESS) as f32
    }

    /// 移除指定效果并返回 `remove_mob_effect` 帧（用于蜂蜜瓶清除中毒）。
    pub fn remove_effect(&self, uuid: &Uuid, effect_id: u32) -> ReplyFrames {
        let removed = {
            let mut map = self.player_effects_map(uuid);
            let removed = map
                .get_mut(uuid)
                .is_some_and(|set| set.remove(effect_id));
            if map.get(uuid).is_some_and(|set| set.all().is_empty()) {
                map.remove(uuid);
            }
            removed
        };
        if !removed {
            return Vec::new();
        }
        periodic_next_map(uuid)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(self.world_addr(), *uuid, effect_id));
        if effect_id == mob_effect::ABSORPTION {
            return self.clear_absorption(uuid);
        }
        vec![(
            PACKET_REMOVE_MOB_EFFECT,
            remove_mob_effect_payload(self.player_entity_id(uuid), effect_id),
        )]
    }

    /// 当前吸收池剩余临时生命值（HP）。
    pub fn absorption_amount(&self, uuid: &Uuid) -> f32 {
        let key = (self.world_addr(), *uuid);
        absorption_map(uuid)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .map_or(0.0, |state| state.pool)
    }

    pub(super) fn current_effect_tick(&self) -> u64 {
        self.world_tick.load(Ordering::Relaxed)
    }

    /// 把吸收池变更同步给客户端（当前 779 `set_health` 线格式不含吸收字段，
    /// 仅维持服务器侧承伤语义与 `update_mob_effect` 图标）。
    fn absorption_sync_frame(&self, uuid: &Uuid) -> ReplyFrames {
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        if session.survival.dead {
            return Vec::new();
        }
        let (health, food, saturation) = session.survival.snapshot();
        if session.health_changed() {
            session.last_health_sent = (health, food, saturation);
            vec![(
                PACKET_SET_HEALTH,
                set_health_payload_values(health, food, saturation),
            )]
        } else {
            Vec::new()
        }
    }

    /// 将本 tick 内常规生命受到的伤害优先从吸收池扣除。
    /// 吸收池不可自然回复，仅在生命下降时消耗；效果到期或清空时池归零。
    /// 热路径先检查吸收池侧表：无吸收效果时一次分片读即可返回，不额外抢玩家分片锁。
    fn reconcile_absorption(&self, uuid: &Uuid) -> ReplyFrames {
        if absorption_active(uuid).load(Ordering::Relaxed) == 0 {
            return Vec::new();
        }
        let key = (self.world_addr(), *uuid);
        let mut pools = absorption_map(uuid).lock().unwrap_or_else(|e| e.into_inner());
        let Some(state) = pools.get_mut(&key) else {
            return Vec::new();
        };
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let health = session.survival.health;
        let mut restored_health = None;
        if state.pool > 0.0 && health < state.last_health - f32::EPSILON {
            let damage = (state.last_health - health).min(state.pool);
            state.pool -= damage;
            let restored = (health + damage).min(session.survival.max_health);
            state.last_health = restored;
            session.survival.set_health(restored);
            restored_health = Some(restored);
        } else {
            state.last_health = health;
        }
        drop(pools);
        if restored_health.is_none() || session.survival.dead {
            return Vec::new();
        }
        let (health, food, saturation) = session.survival.snapshot();
        if session.health_changed() {
            session.last_health_sent = (health, food, saturation);
            vec![(
                PACKET_SET_HEALTH,
                set_health_payload_values(health, food, saturation),
            )]
        } else {
            Vec::new()
        }
    }

    fn clear_absorption(&self, uuid: &Uuid) -> ReplyFrames {
        let key = (self.world_addr(), *uuid);
        if absorption_map(uuid)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key)
            .is_some()
        {
            absorption_active(uuid).fetch_sub(1, Ordering::Relaxed);
        }
        self.absorption_sync_frame(uuid)
    }

    /// `health_boost` 提供的额外最大生命值。
    pub fn health_boost_bonus(&self, uuid: &Uuid) -> f32 {
        HEALTH_PER_LEVEL * self.effect_level(uuid, mob_effect::HEALTH_BOOST) as f32
    }

    fn effect_amplifier(&self, uuid: &Uuid, effect_id: u32) -> Option<i32> {
        self.player_effects_map(uuid)
            .get(uuid)
            .and_then(|set| set.get(effect_id))
            .map(|effect| effect.amplifier.max(0))
    }

    /// 兼容宿主 `session.attack_damage` 模型（v4 插件/外部桥读取的旧 0.5×级 表达式）；
    /// 真实战斗伤害由 [`Self::attack_damage_bonus`] 的 JE 值经 `combat.rs` 计算。
    fn recompute_attack_damage(&self, uuid: &Uuid) {
        let strength = self.effect_level(uuid, mob_effect::STRENGTH) as f32;
        let weakness = self.effect_level(uuid, mob_effect::WEAKNESS) as f32;
        let mut players = self.players.lock_shard(uuid);
        if let Some(session) = players.get_mut(uuid) {
            session.attack_damage = (1.0 + 0.5 * strength - 0.5 * weakness).max(0.5);
        }
    }

    /// 原版 `saturation` 效果：施加瞬间 `+level` 饥饿 / `+2×level` 饱和，
    /// 存续期每 tick 固定 `+1` 饥饿 / `+2` 饱和（与等级无关）。
    fn apply_saturation(&self, uuid: &Uuid, food: i32, saturation: f32, out: &mut ReplyFrames) {
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return;
        };
        if session.survival.dead {
            return;
        }
        session.survival.food = (session.survival.food + food).min(MAX_FOOD);
        session.survival.saturation =
            (session.survival.saturation + saturation).clamp(0.0, session.survival.food as f32);
        let (sync, _) = self.prepare_survival_sync(uuid, session);
        out.extend(sync);
    }

    /// 把当前 `health_boost` 加成同步到 `survival.max_health` 并下发 `PACKET_SET_HEALTH`。
    /// `previous_bonus` 为调用方修改效果表前已有的生命加成，用于保留外部设置的血量上限基数。
    fn sync_health_boost(&self, uuid: &Uuid, previous_bonus: f32) -> ReplyFrames {
        let bonus = self.health_boost_bonus(uuid);
        let mut out = ReplyFrames::new();
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return out;
        };
        let base = (session.survival.max_health - previous_bonus).max(1.0);
        let new_max = (base + bonus).min(VANILLA_MAX_HEALTH_CAP);
        let max_changed = (session.survival.max_health - new_max).abs() > f32::EPSILON;
        if max_changed {
            session.survival.max_health = new_max;
        }
        let clamped = session
            .survival
            .health
            .min(session.survival.max_health)
            .max(0.0);
        if (clamped - session.survival.health).abs() > f32::EPSILON {
            session.survival.set_health(clamped);
        }
        if max_changed || session.health_changed() {
            let (health, food, saturation) = session.survival.snapshot();
            out.push((
                PACKET_SET_HEALTH,
                set_health_payload_values(health, food, saturation),
            ));
            session.last_health_sent = (health, food, saturation);
        }
        out
    }

    /// 应用药水效果（含瞬间治疗/伤害/饱和），返回需要下发给玩家的包；未知效果返回空帧。
    pub fn apply_effect(
        &self,
        uuid: &Uuid,
        effect_id: u32,
        amplifier: i32,
        duration_ticks: i32,
    ) -> ReplyFrames {
        let tick = self.current_effect_tick();
        self.apply_effect_at(uuid, effect_id, amplifier, duration_ticks, tick)
    }

    /// 以显式世界 tick 施加效果：周期效果首次触发自施加时刻起算。
    /// 叠加遵循 JE 规则：更高等级覆盖低等级；同等级仅更长持续覆盖短持续。
    pub fn apply_effect_at(
        &self,
        uuid: &Uuid,
        effect_id: u32,
        amplifier: i32,
        duration_ticks: i32,
        tick: u64,
    ) -> ReplyFrames {
        if effects::effect_name(effect_id).is_none() || duration_ticks <= 0 {
            return Vec::new();
        }
        let amp = amplifier.clamp(0, 31);
        let mut out = ReplyFrames::new();
        match effect_id {
            mob_effect::INSTANT_HEALTH | mob_effect::INSTANT_DAMAGE => {
                let delta = vanilla_instant_amount(effect_id, amp);
                let mut players = self.players.lock_shard(uuid);
                let Some(session) = players.get_mut(uuid) else {
                    return Vec::new();
                };
                if session.survival.dead {
                    return Vec::new();
                }
                if effect_id == mob_effect::INSTANT_HEALTH {
                    let healed = (session.survival.health + delta).min(session.survival.max_health);
                    session.survival.set_health(healed);
                } else {
                    session.survival.damage(delta);
                }
                let (sync, _) = self.prepare_survival_sync(uuid, session);
                out.extend(sync);
                return out;
            }
            mob_effect::SATURATION => {
                // 原版：立即 +level 饥饿、+2×level 饱和；之后每 tick 固定 +1 饥饿、+2 饱和。
                let level = amp + 1;
                self.apply_saturation(uuid, level, 2.0 * level as f32, &mut out);
            }
            _ => {}
        }
        let previous_bonus = self.health_boost_bonus(uuid);
        let entity_id = self.player_entity_id(uuid);
        {
            let mut map = self.player_effects_map(uuid);
            let set = map.entry(*uuid).or_default();
            if let Some(existing) = set.get(effect_id)
                && (existing.amplifier > amp
                    || (existing.amplifier == amp && existing.remaining_ticks > duration_ticks))
            {
                // JE 效果叠加：低等级不可降级已有高等级；同等级短持续不可覆盖长持续。
                return Vec::new();
            }
            let Some(applied) = set.apply(effect_id, amp, duration_ticks) else {
                return Vec::new();
            };
            out.push((
                PACKET_UPDATE_MOB_EFFECT,
                update_mob_effect_payload(
                    entity_id,
                    applied.effect_id,
                    applied.amplifier,
                    applied.remaining_ticks,
                    EFFECT_FLAGS_VISIBLE,
                ),
            ));
        }
        if let Some(interval) = vanilla_periodic_interval(effect_id, amp) {
            periodic_next_map(uuid)
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert((self.world_addr(), *uuid, effect_id), tick + interval as u64);
        }
        if effect_id == mob_effect::ABSORPTION {
            let pool = 4.0 * (amp + 1) as f32;
            let health = self
                .players
                .lock_shard(uuid)
                .get(uuid)
                .map(|session| session.survival.health)
                .unwrap_or(0.0);
            let inserted = absorption_map(uuid)
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    (self.world_addr(), *uuid),
                    AbsorptionState {
                        pool,
                        last_health: health,
                    },
                )
                .is_none();
            if inserted {
                absorption_active(uuid).fetch_add(1, Ordering::Relaxed);
            }
            out.extend(self.absorption_sync_frame(uuid));
        }
        if effect_id == mob_effect::HEALTH_BOOST {
            out.extend(self.sync_health_boost(uuid, previous_bonus));
        }
        if matches!(effect_id, mob_effect::STRENGTH | mob_effect::WEAKNESS) {
            self.recompute_attack_damage(uuid);
        }
        out
    }

    /// 清除玩家全部状态效果并返回移除帧。
    pub fn clear_effects(&self, uuid: &Uuid) -> ReplyFrames {
        let previous_bonus = self.health_boost_bonus(uuid);
        let had_absorption = self.absorption_amount(uuid) > 0.0;
        let ids = {
            let mut map = self.player_effects_map(uuid);
            let ids = map
                .get_mut(uuid)
                .map(|set| set.clear())
                .unwrap_or_default();
            if ids.is_empty() {
                map.remove(uuid);
            }
            ids
        };
        if ids.is_empty() {
            return Vec::new();
        }
        let entity_id = self.player_entity_id(uuid);
        let mut out: ReplyFrames = ids
            .iter()
            .copied()
            .map(|id| {
                (
                    PACKET_REMOVE_MOB_EFFECT,
                    remove_mob_effect_payload(entity_id, id),
                )
            })
            .collect();
        {
            let mut next = periodic_next_map(uuid).lock().unwrap_or_else(|e| e.into_inner());
            for id in &ids {
                next.remove(&(self.world_addr(), *uuid, *id));
            }
        }
        if had_absorption || ids.contains(&mob_effect::ABSORPTION) {
            out.extend(self.clear_absorption(uuid));
        }
        if previous_bonus > 0.0 {
            out.extend(self.sync_health_boost(uuid, previous_bonus));
        }
        self.recompute_attack_damage(uuid);
        out
    }

    /// 每 tick 递减状态效果持续时间，到期发出 `remove_mob_effect`，并处理周期作用。
    pub fn tick_effects_for(&self, uuid: &Uuid, tick: u64) -> ReplyFrames {
        self.world_tick.store(tick, Ordering::Relaxed);
        let mut out = self.reconcile_absorption(uuid);
        out.extend(self.tick_food_eating_for(uuid, tick));
        let (expired, periodic, previous_bonus) = {
            let mut map = self.player_effects_map(uuid);
            let Some(set) = map.get_mut(uuid) else {
                // 空效果快退：不触碰 player_entity_id 与 periodic_next_map 全局锁。
                return out;
            };
            let previous_bonus = set.get(mob_effect::HEALTH_BOOST).map_or(0.0, |effect| {
                HEALTH_PER_LEVEL * (effect.amplifier.max(0) + 1) as f32
            });
            let expired = set.tick();
            let periodic: Vec<effects::ActiveEffect> = set
                .all()
                .iter()
                .copied()
                .filter(|effect| {
                    vanilla_periodic_interval(effect.effect_id, effect.amplifier).is_some()
                        || matches!(
                            effect.effect_id,
                            mob_effect::HUNGER | mob_effect::SATURATION
                        )
                })
                .collect();
            if set.all().is_empty() {
                map.remove(uuid);
            }
            (expired, periodic, previous_bonus)
        };
        let entity_id = self.player_entity_id(uuid);
        out.extend(expired.iter().copied().map(|id| {
            (
                PACKET_REMOVE_MOB_EFFECT,
                remove_mob_effect_payload(entity_id, id),
            )
        }));
        if !expired.is_empty() {
            let mut next = periodic_next_map(uuid).lock().unwrap_or_else(|e| e.into_inner());
            for id in &expired {
                next.remove(&(self.world_addr(), *uuid, *id));
            }
        }
        if expired.contains(&mob_effect::HEALTH_BOOST) {
            out.extend(self.sync_health_boost(uuid, previous_bonus));
        }
        if expired.contains(&mob_effect::ABSORPTION) {
            out.extend(self.clear_absorption(uuid));
        }
        if expired
            .iter()
            .any(|&id| matches!(id, mob_effect::STRENGTH | mob_effect::WEAKNESS))
        {
            self.recompute_attack_damage(uuid);
        }
        for effect in &periodic {
            match effect.effect_id {
                mob_effect::HUNGER => {
                    // 原版 0.005 × level exhaustion / game tick，由常规生存 tick 转为饱食度消耗。
                    let mut players = self.players.lock_shard(uuid);
                    if let Some(session) = players.get_mut(uuid)
                        && !session.survival.dead
                    {
                        session.survival.exhaustion += 0.005 * (effect.amplifier.max(0) + 1) as f32;
                    }
                    continue;
                }
                mob_effect::SATURATION => {
                    self.apply_saturation(uuid, 1, 2.0, &mut out);
                    continue;
                }
                _ => {}
            }
            let Some(interval) = vanilla_periodic_interval(effect.effect_id, effect.amplifier)
            else {
                continue;
            };
            let key = (self.world_addr(), *uuid, effect.effect_id);
            let due = {
                let mut next = periodic_next_map(uuid).lock().unwrap_or_else(|e| e.into_inner());
                match next.get_mut(&key) {
                    Some(next_at) => {
                        let due = tick >= *next_at;
                        if due {
                            *next_at = tick + interval as u64;
                        }
                        due
                    }
                    None => {
                        next.insert(key, tick + interval as u64);
                        tick.is_multiple_of(interval as u64)
                    }
                }
            };
            if !due {
                continue;
            }
            let mut players = self.players.lock_shard(uuid);
            let Some(session) = players.get_mut(uuid) else {
                continue;
            };
            if session.survival.dead {
                continue;
            }
            match effect.effect_id {
                mob_effect::REGENERATION => {
                    let healed = (session.survival.health + 1.0).min(session.survival.max_health);
                    session.survival.set_health(healed);
                }
                mob_effect::POISON => {
                    // 原版中毒最低保留 1 HP（半颗心），不会致死。
                    let health = (session.survival.health - 1.0).max(1.0);
                    session.survival.set_health(health);
                }
                mob_effect::WITHER => {
                    session.survival.damage(1.0);
                }
                _ => {}
            }
        }
        if !periodic.is_empty() {
            let mut players = self.players.lock_shard(uuid);
            if let Some(session) = players.get_mut(uuid) {
                let (sync, _) = self.prepare_survival_sync(uuid, session);
                out.extend(sync);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::tests_common::{TEST_LOCK, test_world};
    use qexed_packet_id_table::{Direction, Stage, protocol_id_of_packet};

    /// 779 `ClientboundSetHealthPacket`：f32 health + VarInt food（0..=20 单字节）+ f32 saturation。
    fn health_bytes(health: f32, food: i32, saturation: f32) -> Vec<u8> {
        let mut out = health.to_be_bytes().to_vec();
        out.push(food as u8);
        out.extend_from_slice(&saturation.to_be_bytes());
        out
    }

    fn frames_named<'a>(frames: &'a ReplyFrames, name: &'static str) -> Vec<&'a [u8]> {
        frames
            .iter()
            .filter(|(frame_name, _)| *frame_name == name)
            .map(|(_, payload)| payload.as_slice())
            .collect()
    }

    #[test]
    fn mob_effect_packets_match_779_protocol_ids_and_wire_layout() {
        assert_eq!(
            protocol_id_of_packet(
                779,
                Stage::Play,
                Direction::Clientbound,
                "minecraft:update_mob_effect"
            ),
            Some(136)
        );
        assert_eq!(
            protocol_id_of_packet(
                779,
                Stage::Play,
                Direction::Clientbound,
                "minecraft:remove_mob_effect"
            ),
            Some(80)
        );
        assert_eq!(
            protocol_id_of_packet(
                779,
                Stage::Play,
                Direction::Clientbound,
                "minecraft:set_health"
            ),
            Some(107)
        );
        // entityId VarInt=1 + effectId VarInt=20(health_boost) + amplifier VarInt=1
        // + duration VarInt=200(0xC8 0x01) + flags u8=0x06(粒子+图标)
        assert_eq!(
            update_mob_effect_payload(1, 20, 1, 200, 0x06),
            vec![0x01, 0x14, 0x01, 0xC8, 0x01, 0x06]
        );
        // entityId VarInt=1 + effectId VarInt=20(health_boost)
        assert_eq!(remove_mob_effect_payload(1, 20), vec![0x01, 0x14]);
        assert_eq!(
            set_health_payload_values(20.0, 20, 5.0),
            health_bytes(20.0, 20, 5.0)
        );
    }

    #[test]
    fn health_boost_applies_vanilla_bonus_and_reverts_on_expiry() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9001);
        world.spawn_frames_for(&alice, "Alice");
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.max_health,
            20.0
        );

        // /effect give Alice health_boost 3 1 → level II（+8 HP），60 tick（3 秒 × 20 tick/秒）。
        let frames = world.apply_effect(&alice, mob_effect::HEALTH_BOOST, 1, 60);
        assert_eq!(
            frames_named(&frames, PACKET_UPDATE_MOB_EFFECT),
            vec![vec![0x01, 0x14, 0x01, 0x3C, 0x06].as_slice()]
        );
        assert_eq!(
            frames_named(&frames, PACKET_SET_HEALTH),
            vec![health_bytes(20.0, 20, 5.0).as_slice()]
        );
        assert_eq!(world.health_boost_bonus(&alice), 8.0);
        assert_eq!(world.effect_level(&alice, mob_effect::HEALTH_BOOST), 2);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.max_health,
            28.0
        );
        assert_eq!(
            world.effect_snapshot(&alice)[0].remaining_ticks,
            60,
            "duration 必须按原版 tick 数下发，不提前截断"
        );

        // 原版 MC-25088：同效果刷新不应清空额外血量；回满 28 HP 后重复施加保持 28 HP。
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.set_health(28.0);
            session.last_health_sent = session.survival.snapshot();
        }
        let refreshed = world.apply_effect(&alice, mob_effect::HEALTH_BOOST, 1, 60);
        assert_eq!(
            frames_named(&refreshed, PACKET_UPDATE_MOB_EFFECT),
            vec![vec![0x01, 0x14, 0x01, 0x3C, 0x06].as_slice()]
        );
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            28.0
        );
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.max_health,
            28.0
        );

        let mut expiry_frames = ReplyFrames::new();
        for tick in 1..=59 {
            let f = world.tick_effects_for(&alice, tick);
            assert!(
                frames_named(&f, PACKET_REMOVE_MOB_EFFECT).is_empty(),
                "tick {tick} 不应提前移除效果"
            );
            assert_eq!(
                world.effect_snapshot(&alice)[0].remaining_ticks,
                60 - tick as i32
            );
        }
        expiry_frames.extend(world.tick_effects_for(&alice, 60));
        assert_eq!(
            frames_named(&expiry_frames, PACKET_REMOVE_MOB_EFFECT),
            vec![vec![0x01, 0x14].as_slice()]
        );
        // 额外血量随效果结束回落并同步 set_health（28 → 20）。
        assert_eq!(
            frames_named(&expiry_frames, PACKET_SET_HEALTH),
            vec![health_bytes(20.0, 20, 5.0).as_slice()]
        );
        assert!(world.effect_snapshot(&alice).is_empty());
        assert_eq!(world.health_boost_bonus(&alice), 0.0);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.max_health,
            20.0
        );
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            20.0
        );
        assert!(world.tick_effects_for(&alice, 61).is_empty());
    }

    #[test]
    fn movement_mining_resistance_and_attack_bonuses_match_vanilla_levels() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9002);
        world.spawn_frames_for(&alice, "Alice");
        assert_eq!(world.movement_speed_multiplier(&alice), 1.0);
        assert_eq!(world.mining_speed_multiplier(&alice), 1.0);
        assert_eq!(world.incoming_damage_multiplier(&alice), 1.0);
        assert_eq!(world.attack_damage_bonus(&alice), 0.0);

        // Speed：原版每级 +20% 移动速度（level I/II/III = 1.2/1.4/1.6）。
        for (amplifier, expected) in [(0, 1.2), (1, 1.4), (2, 1.6)] {
            let frames = world.apply_effect(&alice, mob_effect::SPEED, amplifier, 100);
            assert_eq!(
                frames_named(&frames, PACKET_UPDATE_MOB_EFFECT),
                vec![vec![0x01, 0x00, amplifier as u8, 0x64, 0x06].as_slice()]
            );
            assert!((world.movement_speed_multiplier(&alice) - expected).abs() < 1e-6);
        }
        // Slowness I：×0.85，与 Speed III 叠加 = 1.6 × 0.85 = 1.36。
        world.apply_effect(&alice, mob_effect::SLOWNESS, 0, 100);
        assert!((world.movement_speed_multiplier(&alice) - 1.36).abs() < 1e-6);
        world.apply_effect(&alice, mob_effect::SLOWNESS, 1, 100);
        assert!((world.movement_speed_multiplier(&alice) - 1.6 * 0.85 * 0.85).abs() < 1e-6);

        // Haste I = 1.2；Mining Fatigue I = 0.3；原版两者相乘 = 0.36。
        world.apply_effect(&alice, mob_effect::HASTE, 0, 100);
        assert!((world.mining_speed_multiplier(&alice) - 1.2).abs() < 1e-6);
        world.apply_effect(&alice, mob_effect::MINING_FATIGUE, 0, 100);
        assert!((world.mining_speed_multiplier(&alice) - 0.36).abs() < 1e-6);
        world.apply_effect(&alice, mob_effect::MINING_FATIGUE, 1, 100);
        assert!((world.mining_speed_multiplier(&alice) - 0.108).abs() < 1e-6);

        // Resistance I..V：JE 线性 1 − 0.2×level，V 级完全免疫。
        for (amplifier, expected) in [(0, 0.8), (1, 0.6), (2, 0.4), (3, 0.2), (4, 0.0)] {
            world.apply_effect(&alice, mob_effect::RESISTANCE, amplifier, 100);
            assert!((world.incoming_damage_multiplier(&alice) - expected).abs() < 1e-6);
        }

        // JE 战斗伤害：Strength +3×级、Weakness −4×级；session.attack_damage 保持宿主旧模型。
        world.apply_effect(&alice, mob_effect::STRENGTH, 1, 100);
        assert_eq!(world.effect_level(&alice, mob_effect::STRENGTH), 2);
        assert_eq!(world.attack_damage_bonus(&alice), 6.0);
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 2.0);
        world.apply_effect(&alice, mob_effect::WEAKNESS, 0, 100);
        assert_eq!(world.attack_damage_bonus(&alice), 2.0);
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 1.5);

        let cleared = world.clear_effects(&alice);
        assert_eq!(frames_named(&cleared, PACKET_REMOVE_MOB_EFFECT).len(), 7);
        assert_eq!(world.movement_speed_multiplier(&alice), 1.0);
        assert_eq!(world.mining_speed_multiplier(&alice), 1.0);
        assert_eq!(world.incoming_damage_multiplier(&alice), 1.0);
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 1.0);
    }

    #[test]
    fn instant_health_damage_and_saturation_match_vanilla_amounts() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9003);
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.set_health(10.0);
            session.survival.saturation = 5.0;
            session.last_health_sent = session.survival.snapshot();
        }

        // Instant Health I/II/III：原版 4 × 2^amplifier = 4 / 8 / 16 HP，瞬时生效不进入效果表。
        let heal = world.apply_effect(&alice, mob_effect::INSTANT_HEALTH, 0, 1);
        assert_eq!(
            frames_named(&heal, PACKET_SET_HEALTH),
            vec![health_bytes(14.0, 20, 5.0).as_slice()]
        );
        assert!(world.effect_snapshot(&alice).is_empty());
        world.apply_effect(&alice, mob_effect::INSTANT_HEALTH, 1, 1);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            20.0
        );
        {
            let mut players = world.players.lock_shard(&alice);
            players.get_mut(&alice).unwrap().survival.set_health(10.0);
        }
        world.apply_effect(&alice, mob_effect::INSTANT_HEALTH, 2, 1);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            20.0
        );

        // Instant Damage I/II：原版 6 × 2^amplifier = 6 / 12 HP。
        let hurt = world.apply_effect(&alice, mob_effect::INSTANT_DAMAGE, 0, 1);
        assert_eq!(
            frames_named(&hurt, PACKET_SET_HEALTH),
            vec![health_bytes(14.0, 20, 5.0).as_slice()]
        );
        world.apply_effect(&alice, mob_effect::INSTANT_DAMAGE, 1, 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 2.0);
        assert!(world.effect_snapshot(&alice).is_empty());

        // Saturation II：立即 +2 饥饿、+4 饱和，之后每 tick +1 饥饿、+2 饱和（上限受食物值约束）。
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = 14;
            session.survival.saturation = 1.0;
            session.last_health_sent = session.survival.snapshot();
        }
        let sat = world.apply_effect(&alice, mob_effect::SATURATION, 1, 3);
        assert_eq!(
            frames_named(&sat, PACKET_UPDATE_MOB_EFFECT),
            vec![vec![0x01, 0x16, 0x01, 0x03, 0x06].as_slice()]
        );
        assert_eq!(
            frames_named(&sat, PACKET_SET_HEALTH),
            vec![health_bytes(2.0, 16, 5.0).as_slice()]
        );
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.food, 16);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.saturation,
            5.0
        );
        let sat_tick = world.tick_effects_for(&alice, 1);
        assert_eq!(
            frames_named(&sat_tick, PACKET_SET_HEALTH),
            vec![health_bytes(2.0, 17, 7.0).as_slice()]
        );
    }

    #[test]
    fn periodic_regeneration_poison_wither_and_hunger_match_vanilla_ticks() {
        let _guard = TEST_LOCK.lock().unwrap();

        // Regeneration I：原版每 50 tick 回复 1 HP；49 tick 不回血，第 50 tick 精确 +1.0。
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9004);
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.set_health(10.0);
            session.last_health_sent = session.survival.snapshot();
        }
        world.apply_effect_at(&alice, mob_effect::REGENERATION, 0, 100, 0);
        for tick in 1..=49 {
            assert!(
                frames_named(&world.tick_effects_for(&alice, tick), PACKET_SET_HEALTH).is_empty()
            );
            assert_eq!(
                world.session_snapshot(&alice).unwrap().survival.health,
                10.0
            );
        }
        let regen_tick = world.tick_effects_for(&alice, 50);
        assert_eq!(
            frames_named(&regen_tick, PACKET_SET_HEALTH),
            vec![health_bytes(11.0, 20, 5.0).as_slice()]
        );
        // Regeneration II：高等级覆盖低等级，原版每 25 tick 回复 1 HP（自施加时刻起算）。
        world.apply_effect_at(&alice, mob_effect::REGENERATION, 1, 50, 50);
        for tick in 51..=74 {
            assert!(
                frames_named(&world.tick_effects_for(&alice, tick), PACKET_SET_HEALTH).is_empty()
            );
        }
        let regen_ii = world.tick_effects_for(&alice, 75);
        assert_eq!(
            frames_named(&regen_ii, PACKET_SET_HEALTH),
            vec![health_bytes(12.0, 20, 5.0).as_slice()]
        );

        // Poison I：原版每 25 tick 扣 1 HP，最低停在 1 HP（半颗心），不会致死。
        let world = test_world(Menus::default());
        let bob = Uuid::from_u128(9005);
        world.spawn_frames_for(&bob, "Bob");
        {
            let mut players = world.players.lock_shard(&bob);
            let session = players.get_mut(&bob).unwrap();
            session.survival.set_health(2.0);
            session.last_health_sent = session.survival.snapshot();
        }
        world.apply_effect_at(&bob, mob_effect::POISON, 0, 100, 0);
        for tick in 1..=24 {
            world.tick_effects_for(&bob, tick);
            assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 2.0);
        }
        let poison_tick = world.tick_effects_for(&bob, 25);
        assert_eq!(
            frames_named(&poison_tick, PACKET_SET_HEALTH),
            vec![health_bytes(1.0, 20, 5.0).as_slice()]
        );
        world.tick_effects_for(&bob, 50);
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 1.0);
        assert!(!world.session_snapshot(&bob).unwrap().survival.dead);

        // Wither I：原版每 40 tick 扣 1 HP，且可致死；自 tick=50 施加 → 首次 tick=90。
        world.clear_effects(&bob);
        {
            let mut players = world.players.lock_shard(&bob);
            let session = players.get_mut(&bob).unwrap();
            session.survival.set_health(2.0);
            session.last_health_sent = session.survival.snapshot();
        }
        world.apply_effect_at(&bob, mob_effect::WITHER, 0, 81, 50);
        for tick in 51..=89 {
            world.tick_effects_for(&bob, tick);
            assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 2.0);
        }
        let wither_first = world.tick_effects_for(&bob, 90);
        assert_eq!(
            frames_named(&wither_first, PACKET_SET_HEALTH),
            vec![health_bytes(1.0, 20, 5.0).as_slice()]
        );
        for tick in 91..=129 {
            world.tick_effects_for(&bob, tick);
            assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 1.0);
        }
        let wither_second = world.tick_effects_for(&bob, 130);
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 0.0);
        assert!(world.session_snapshot(&bob).unwrap().survival.dead);
        assert!(!frames_named(&wither_second, PACKET_SET_HEALTH).is_empty());

        // Hunger I：原版每 game tick 增加 0.005 × level exhaustion。
        let world = test_world(Menus::default());
        let carol = Uuid::from_u128(9006);
        world.spawn_frames_for(&carol, "Carol");
        world.apply_effect(&carol, mob_effect::HUNGER, 0, 10);
        for tick in 1..=4 {
            world.tick_effects_for(&carol, tick);
        }
        let exhaustion = world.session_snapshot(&carol).unwrap().survival.exhaustion;
        assert!(
            (exhaustion - 0.02).abs() < 1e-5,
            "Hunger I 每 tick 增加 0.005 exhaustion，4 tick 应为 0.02，实际 {exhaustion}"
        );
    }

    #[test]
    fn expired_effects_send_exact_remove_frames_with_players_entity_id() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9007);
        let bob = Uuid::from_u128(9008);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        assert_eq!(world.player_entity_id(&alice), 1);
        assert_eq!(world.player_entity_id(&bob), 2);

        // 第二名玩家的 update/remove 帧必须使用其自身 entityId=2，而非硬编码 1。
        let applied = world.apply_effect(&bob, mob_effect::SPEED, 0, 2);
        assert_eq!(
            frames_named(&applied, PACKET_UPDATE_MOB_EFFECT),
            vec![vec![0x02, 0x00, 0x00, 0x02, 0x06].as_slice()]
        );
        assert!(
            frames_named(&world.tick_effects_for(&bob, 1), PACKET_REMOVE_MOB_EFFECT).is_empty()
        );
        let expired = world.tick_effects_for(&bob, 2);
        assert_eq!(
            frames_named(&expired, PACKET_REMOVE_MOB_EFFECT),
            vec![vec![0x02, 0x00].as_slice()]
        );
        assert!(world.effect_snapshot(&bob).is_empty());
        assert!(world.tick_effects_for(&bob, 3).is_empty());

        // 多效果同刻到期：按施加顺序逐条发送精确 remove_mob_effect 帧。
        world.apply_effect(&alice, mob_effect::HEALTH_BOOST, 0, 3);
        world.apply_effect(&alice, mob_effect::SPEED, 0, 3);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.max_health,
            24.0
        );
        let mut all_frames = ReplyFrames::new();
        for tick in 1..=2 {
            assert!(
                frames_named(
                    &world.tick_effects_for(&alice, tick),
                    PACKET_REMOVE_MOB_EFFECT
                )
                .is_empty()
            );
        }
        all_frames.extend(world.tick_effects_for(&alice, 3));
        assert_eq!(
            frames_named(&all_frames, PACKET_REMOVE_MOB_EFFECT),
            vec![
                vec![0x01, 0x14].as_slice(), // health_boost = 20
                vec![0x01, 0x00].as_slice(), // speed = 0
            ]
        );
        assert_eq!(
            frames_named(&all_frames, PACKET_SET_HEALTH),
            vec![health_bytes(20.0, 20, 5.0).as_slice()]
        );
        assert!(world.effect_snapshot(&alice).is_empty());
        assert_eq!(world.health_boost_bonus(&alice), 0.0);
        assert_eq!(world.movement_speed_multiplier(&alice), 1.0);
        assert!(world.tick_effects_for(&alice, 4).is_empty());
    }

    #[test]
    fn clear_effects_sends_exact_remove_frames_and_reverts_health_boost() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9009);
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.set_health(24.0);
            session.last_health_sent = session.survival.snapshot();
        }
        world.apply_effect(&alice, mob_effect::HEALTH_BOOST, 0, 200);
        world.apply_effect(&alice, mob_effect::STRENGTH, 0, 200);
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 1.5);

        let cleared = world.clear_effects(&alice);
        assert_eq!(
            frames_named(&cleared, PACKET_REMOVE_MOB_EFFECT),
            vec![
                vec![0x01, 0x14].as_slice(), // health_boost
                vec![0x01, 0x04].as_slice(), // strength
            ]
        );
        assert_eq!(
            frames_named(&cleared, PACKET_SET_HEALTH),
            vec![health_bytes(20.0, 20, 5.0).as_slice()]
        );
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 1.0);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.max_health,
            20.0
        );
        assert!(world.clear_effects(&alice).is_empty());
    }

    #[test]
    fn vanilla_26_4_1_brewing_recipes_cover_exactly_292_jar_recipes() {
        let registry = Registry::get();
        let mut matched = 0;
        for kind in ["potion", "splash_potion", "lingering_potion"] {
            let item = registry.item_id(&format!("minecraft:{kind}")).unwrap();
            for reagent in BREWING_REAGENTS_26_4_1 {
                let ingredient = ItemStack::new(
                    registry.item_id(&format!("minecraft:{reagent}")).unwrap(),
                    1,
                );
                for potion in brewing::POTION_NAMES {
                    let mut bottle = ItemStack::new(item, 1);
                    bottle.potion = Some(potion.to_string());
                    if brew_result_26_4_1(&bottle, &ingredient, registry).is_some() {
                        matched += 1;
                    }
                }
            }
        }
        assert_eq!(
            matched, 292,
            "26.4.1 data/minecraft/recipe/brewing 共 292 条配方"
        );

        let stack = |item: &str, potion: Option<&str>| {
            let mut s = ItemStack::new(registry.item_id(item).unwrap(), 1);
            s.potion = potion.map(str::to_string);
            s
        };
        let reagent = |name: &str| stack(&format!("minecraft:{name}"), None);
        let water = stack("minecraft:potion", Some("water"));
        let awkward = stack("minecraft:potion", Some("awkward"));
        assert_eq!(
            brew_result_26_4_1(&water, &reagent("nether_wart"), registry)
                .unwrap()
                .potion,
            "awkward"
        );
        assert_eq!(
            brew_result_26_4_1(&water, &reagent("redstone"), registry)
                .unwrap()
                .potion,
            "mundane"
        );
        assert_eq!(
            brew_result_26_4_1(&water, &reagent("glowstone_dust"), registry)
                .unwrap()
                .potion,
            "thick"
        );
        assert_eq!(
            brew_result_26_4_1(&water, &reagent("fermented_spider_eye"), registry)
                .unwrap()
                .potion,
            "weakness"
        );
        assert_eq!(
            brew_result_26_4_1(&awkward, &reagent("sugar"), registry)
                .unwrap()
                .potion,
            "swiftness"
        );
        let swiftness = stack("minecraft:potion", Some("swiftness"));
        assert_eq!(
            brew_result_26_4_1(&swiftness, &reagent("redstone"), registry)
                .unwrap()
                .potion,
            "long_swiftness"
        );
        assert_eq!(
            brew_result_26_4_1(&swiftness, &reagent("glowstone_dust"), registry)
                .unwrap()
                .potion,
            "strong_swiftness"
        );
        assert!(
            brew_result_26_4_1(
                &stack("minecraft:potion", Some("long_swiftness")),
                &reagent("glowstone_dust"),
                registry
            )
            .is_none(),
            "26.4.1 无 long_* + glowstone_dust 配方"
        );
        assert!(
            brew_result_26_4_1(&water, &reagent("golden_carrot"), registry).is_none(),
            "golden_carrot 只能加入 awkward"
        );
        assert_eq!(
            brew_result_26_4_1(&awkward, &reagent("breeze_rod"), registry)
                .unwrap()
                .potion,
            "wind_charged"
        );
        assert_eq!(
            brew_result_26_4_1(&swiftness, &reagent("gunpowder"), registry)
                .unwrap()
                .item,
            registry.item_id("minecraft:splash_potion").unwrap()
        );
        assert_eq!(
            brew_result_26_4_1(
                &stack("minecraft:splash_potion", Some("swiftness")),
                &reagent("dragon_breath"),
                registry
            )
            .unwrap()
            .item,
            registry.item_id("minecraft:lingering_potion").unwrap()
        );
        assert!(
            brew_result_26_4_1(
                &stack("minecraft:potion", Some("luck")),
                &reagent("gunpowder"),
                registry
            )
            .is_none(),
            "luck 无投掷配方"
        );
    }

    #[test]
    fn vanilla_26_4_1_potion_effects_match_potions_class() {
        for potion in brewing::POTION_NAMES {
            for effect in potion_effects_26_4_1(potion) {
                assert!(effects::effect_id(effect.effect).is_some());
                assert!(effect.duration_ticks > 0);
            }
        }
        assert_eq!(
            potion_effects_26_4_1("minecraft:swiftness")[0].duration_ticks,
            3600
        );
        assert_eq!(
            potion_effects_26_4_1("long_swiftness")[0].duration_ticks,
            9600
        );
        assert_eq!(
            potion_effects_26_4_1("strong_poison")[0].duration_ticks,
            432
        );
        assert_eq!(
            potion_effects_26_4_1("strong_regeneration")[0].duration_ticks,
            450
        );
        assert_eq!(potion_effects_26_4_1("freezing")[0].duration_ticks, 900);
        assert_eq!(
            potion_effects_26_4_1("long_freezing")[0].duration_ticks,
            1800
        );
        assert!(potion_effects_26_4_1("water").is_empty());
        assert!(potion_effects_26_4_1("awkward").is_empty());
        assert_eq!(potion_effects_26_4_1("turtle_master").len(), 2);
    }
}
