//! 酿造台：药水配方、400 tick 酿造、烈焰粉燃料与药水效果表。
//!
//! 槽位：0..2 药水瓶、3 原料、4 燃料（烈焰粉）；菜单窗口 26 / 类型 12。
//! 药水类型存于 [`ItemStack::potion`] 并编码为 `potion_contents` 组件（ID 54）。

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_DATA, PACKET_OPEN_SCREEN,
    container_set_content_window_payload, open_screen_payload,
};
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

pub const BREWING_WINDOW_ID: i32 = 26;
/// 26.4.1 `menus` 注册表顺序：12 = `brewing_stand`。
pub const BREWING_MENU_TYPE: i32 = 12;
pub const BREW_TIME_TICKS: i32 = 400;
pub const FUEL_PER_POWDER: i32 = 20;

/// 26.4.1 `potions` 注册表顺序（`potion_contents` 的网络注册表 ID）。
pub const POTION_NAMES: [&str; 48] = [
    "water",
    "mundane",
    "thick",
    "awkward",
    "night_vision",
    "long_night_vision",
    "invisibility",
    "long_invisibility",
    "leaping",
    "long_leaping",
    "strong_leaping",
    "fire_resistance",
    "long_fire_resistance",
    "swiftness",
    "long_swiftness",
    "strong_swiftness",
    "slowness",
    "long_slowness",
    "strong_slowness",
    "turtle_master",
    "long_turtle_master",
    "strong_turtle_master",
    "water_breathing",
    "long_water_breathing",
    "healing",
    "strong_healing",
    "harming",
    "strong_harming",
    "poison",
    "long_poison",
    "strong_poison",
    "regeneration",
    "long_regeneration",
    "strong_regeneration",
    "strength",
    "long_strength",
    "strong_strength",
    "weakness",
    "long_weakness",
    "luck",
    "slow_falling",
    "long_slow_falling",
    "wind_charged",
    "weaving",
    "oozing",
    "infested",
    "freezing",
    "long_freezing",
];

pub fn potion_registry_id(name: &str) -> Option<i32> {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    POTION_NAMES
        .iter()
        .position(|candidate| *candidate == short)
        .map(|index| index as i32)
}

pub fn potion_name(id: i32) -> Option<&'static str> {
    usize::try_from(id)
        .ok()
        .and_then(|index| POTION_NAMES.get(index).copied())
}

pub fn is_potion_item_name(item_name: &str) -> bool {
    matches!(
        item_name.strip_prefix("minecraft:").unwrap_or(item_name),
        "potion" | "splash_potion" | "lingering_potion"
    )
}

pub fn is_blaze_powder(stack: &ItemStack) -> bool {
    Registry::get()
        .item(stack.item)
        .is_some_and(|info| info.name == "minecraft:blaze_powder")
}

/// 是否为酿造原料（下界疣/红石/萤石/发酵蛛眼/火药/龙息及各基础材料）。
pub fn is_brewing_ingredient(item_name: &str) -> bool {
    matches!(
        item_name.strip_prefix("minecraft:").unwrap_or(item_name),
        "nether_wart"
            | "redstone"
            | "glowstone_dust"
            | "fermented_spider_eye"
            | "sugar"
            | "rabbit_foot"
            | "glistering_melon_slice"
            | "spider_eye"
            | "ghast_tear"
            | "magma_cream"
            | "blaze_powder"
            | "golden_carrot"
            | "pufferfish"
            | "turtle_helmet"
            | "phantom_membrane"
            | "gunpowder"
            | "dragon_breath"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrewedItem {
    pub item: u32,
    pub potion: &'static str,
}

fn item_short_name(stack: &ItemStack) -> Option<&'static str> {
    let name = Registry::get().item(stack.item)?.name;
    Some(name.strip_prefix("minecraft:").unwrap_or(name))
}

fn ingredient_short(stack: &ItemStack) -> Option<&'static str> {
    item_short_name(stack)
}

fn transformed_potion(potion: &str, ingredient: &str) -> Option<&'static str> {
    match ingredient {
        "nether_wart" if potion == "water" => Some("awkward"),
        "redstone" => match potion {
            "night_vision" => Some("long_night_vision"),
            "invisibility" => Some("long_invisibility"),
            "leaping" | "strong_leaping" => Some("long_leaping"),
            "fire_resistance" => Some("long_fire_resistance"),
            "swiftness" | "strong_swiftness" => Some("long_swiftness"),
            "slowness" | "strong_slowness" => Some("long_slowness"),
            "turtle_master" | "strong_turtle_master" => Some("long_turtle_master"),
            "water_breathing" => Some("long_water_breathing"),
            "poison" | "strong_poison" => Some("long_poison"),
            "regeneration" | "strong_regeneration" => Some("long_regeneration"),
            "strength" | "strong_strength" => Some("long_strength"),
            "weakness" => Some("long_weakness"),
            "slow_falling" => Some("long_slow_falling"),
            "freezing" => Some("long_freezing"),
            _ => None,
        },
        "glowstone_dust" => match potion {
            "leaping" | "long_leaping" => Some("strong_leaping"),
            "swiftness" | "long_swiftness" => Some("strong_swiftness"),
            "slowness" | "long_slowness" => Some("strong_slowness"),
            "turtle_master" | "long_turtle_master" => Some("strong_turtle_master"),
            "healing" => Some("strong_healing"),
            "harming" => Some("strong_harming"),
            "poison" | "long_poison" => Some("strong_poison"),
            "regeneration" | "long_regeneration" => Some("strong_regeneration"),
            "strength" | "long_strength" => Some("strong_strength"),
            _ => None,
        },
        "fermented_spider_eye" => match potion {
            "night_vision" => Some("invisibility"),
            "long_night_vision" => Some("long_invisibility"),
            "healing" => Some("harming"),
            "strong_healing" => Some("strong_harming"),
            "poison" | "long_poison" => Some("harming"),
            "strong_poison" => Some("strong_harming"),
            "swiftness" | "strong_swiftness" | "leaping" | "strong_leaping" => Some("slowness"),
            "long_swiftness" | "long_leaping" => Some("long_slowness"),
            "awkward" => Some("weakness"),
            _ => None,
        },
        "sugar" if potion == "awkward" => Some("swiftness"),
        "rabbit_foot" if potion == "awkward" => Some("leaping"),
        "glistering_melon_slice" if potion == "awkward" => Some("healing"),
        "spider_eye" if potion == "awkward" => Some("poison"),
        "ghast_tear" if potion == "awkward" => Some("regeneration"),
        "magma_cream" if potion == "awkward" => Some("fire_resistance"),
        "blaze_powder" if potion == "awkward" => Some("strength"),
        "golden_carrot" if potion == "awkward" => Some("night_vision"),
        "pufferfish" if potion == "awkward" => Some("water_breathing"),
        "turtle_helmet" if potion == "awkward" => Some("turtle_master"),
        "phantom_membrane" if potion == "awkward" => Some("slow_falling"),
        _ => None,
    }
}

/// 单瓶 + 原料的酿造结果；无配方或药水物品类型不适用时返回 `None`。
pub fn brew_result(bottle: &ItemStack, ingredient: &ItemStack) -> Option<BrewedItem> {
    if bottle.is_empty() || ingredient.is_empty() {
        return None;
    }
    let kind = item_short_name(bottle)?;
    let ingredient_name = ingredient_short(ingredient)?;
    let kind_after = match (kind, ingredient_name) {
        ("potion", "gunpowder") => "splash_potion",
        ("splash_potion", "dragon_breath") => "lingering_potion",
        (kind, _) => kind,
    };
    if !is_potion_item_name(kind) {
        return None;
    }
    let potion = bottle
        .potion
        .as_deref()
        .unwrap_or(if kind == "potion" { "water" } else { "" });
    let potion = potion.strip_prefix("minecraft:").unwrap_or(potion);
    if potion.is_empty() {
        return None;
    }
    let next_potion = if kind_after != kind {
        potion_registry_id(potion)?;
        potion_name(potion_registry_id(potion)?)?
    } else {
        transformed_potion(potion, ingredient_name)?
    };
    let item = Registry::get()
        .item_id(&format!("minecraft:{kind_after}"))?;
    Some(BrewedItem {
        item,
        potion: next_potion,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrewingState {
    pub bottles: [ItemStack; 3],
    pub ingredient: ItemStack,
    pub fuel: ItemStack,
    pub brew_time: i32,
    pub fuel_power: i32,
}

impl Default for BrewingState {
    fn default() -> Self {
        Self {
            bottles: [
                ItemStack::empty(),
                ItemStack::empty(),
                ItemStack::empty(),
            ],
            ingredient: ItemStack::empty(),
            fuel: ItemStack::empty(),
            brew_time: 0,
            fuel_power: 0,
        }
    }
}

impl BrewingState {
    pub fn content_slots(&self) -> Vec<ItemStack> {
        vec![
            self.bottles[0].clone(),
            self.bottles[1].clone(),
            self.bottles[2].clone(),
            self.ingredient.clone(),
            self.fuel.clone(),
        ]
    }

    pub fn has_recipe(&self) -> bool {
        !self.ingredient.is_empty()
            && self
                .bottles
                .iter()
                .any(|bottle| brew_result(bottle, &self.ingredient).is_some())
    }

    pub fn can_brew(&self) -> bool {
        self.has_recipe() && (self.fuel_power > 0 || is_blaze_powder(&self.fuel))
    }

    /// 推进 1 tick；返回是否发生变化（用于 NBT 同步与持久化）。
    pub fn tick(&mut self) -> bool {
        let before = self.clone();
        if !self.has_recipe() {
            self.brew_time = 0;
            return *self != before;
        }
        if self.fuel_power <= 0 {
            if !is_blaze_powder(&self.fuel) {
                self.brew_time = 0;
                return *self != before;
            }
            self.fuel.count -= 1;
            if self.fuel.count <= 0 {
                self.fuel = ItemStack::empty();
            }
            self.fuel_power = FUEL_PER_POWDER;
        }
        self.brew_time = (self.brew_time + 1).min(BREW_TIME_TICKS);
        if self.brew_time >= BREW_TIME_TICKS {
            let ingredient = self.ingredient.clone();
            let mut brewed = false;
            for bottle in &mut self.bottles {
                if let Some(result) = brew_result(bottle, &ingredient) {
                    let mut stack = ItemStack::new(result.item, 1);
                    stack.potion = Some(result.potion.to_string());
                    *bottle = stack;
                    brewed = true;
                }
            }
            if brewed {
                self.ingredient.count -= 1;
                if self.ingredient.count <= 0 {
                    self.ingredient = ItemStack::empty();
                }
                self.fuel_power = (self.fuel_power - 1).max(0);
            }
            self.brew_time = 0;
        }
        *self != before
    }
}

/// 药水饮用/投掷（简化：均作用于饮用者）后的效果条目。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PotionEffect {
    pub effect: &'static str,
    /// 0 起放大器（等级 - 1）。
    pub amplifier: i32,
    pub duration_ticks: i32,
}

pub fn potion_effects(potion: &str) -> &'static [PotionEffect] {
    let potion = potion.strip_prefix("minecraft:").unwrap_or(potion);
    const NIGHT_VISION: &[PotionEffect] = &[PotionEffect { effect: "night_vision", amplifier: 0, duration_ticks: 3600 }];
    const LONG_NIGHT_VISION: &[PotionEffect] = &[PotionEffect { effect: "night_vision", amplifier: 0, duration_ticks: 9600 }];
    const INVISIBILITY: &[PotionEffect] = &[PotionEffect { effect: "invisibility", amplifier: 0, duration_ticks: 3600 }];
    const LONG_INVISIBILITY: &[PotionEffect] = &[PotionEffect { effect: "invisibility", amplifier: 0, duration_ticks: 9600 }];
    const LEAPING: &[PotionEffect] = &[PotionEffect { effect: "jump_boost", amplifier: 0, duration_ticks: 3600 }];
    const LONG_LEAPING: &[PotionEffect] = &[PotionEffect { effect: "jump_boost", amplifier: 0, duration_ticks: 9600 }];
    const STRONG_LEAPING: &[PotionEffect] = &[PotionEffect { effect: "jump_boost", amplifier: 1, duration_ticks: 1800 }];
    const FIRE_RESISTANCE: &[PotionEffect] = &[PotionEffect { effect: "fire_resistance", amplifier: 0, duration_ticks: 3600 }];
    const LONG_FIRE_RESISTANCE: &[PotionEffect] = &[PotionEffect { effect: "fire_resistance", amplifier: 0, duration_ticks: 9600 }];
    const SWIFTNESS: &[PotionEffect] = &[PotionEffect { effect: "speed", amplifier: 0, duration_ticks: 3600 }];
    const LONG_SWIFTNESS: &[PotionEffect] = &[PotionEffect { effect: "speed", amplifier: 0, duration_ticks: 9600 }];
    const STRONG_SWIFTNESS: &[PotionEffect] = &[PotionEffect { effect: "speed", amplifier: 1, duration_ticks: 1800 }];
    const SLOWNESS: &[PotionEffect] = &[PotionEffect { effect: "slowness", amplifier: 0, duration_ticks: 1800 }];
    const LONG_SLOWNESS: &[PotionEffect] = &[PotionEffect { effect: "slowness", amplifier: 0, duration_ticks: 4800 }];
    const STRONG_SLOWNESS: &[PotionEffect] = &[PotionEffect { effect: "slowness", amplifier: 3, duration_ticks: 400 }];
    const TURTLE_MASTER: &[PotionEffect] = &[
        PotionEffect { effect: "resistance", amplifier: 2, duration_ticks: 400 },
        PotionEffect { effect: "slowness", amplifier: 3, duration_ticks: 400 },
    ];
    const LONG_TURTLE_MASTER: &[PotionEffect] = &[
        PotionEffect { effect: "resistance", amplifier: 2, duration_ticks: 800 },
        PotionEffect { effect: "slowness", amplifier: 3, duration_ticks: 800 },
    ];
    const STRONG_TURTLE_MASTER: &[PotionEffect] = &[
        PotionEffect { effect: "resistance", amplifier: 3, duration_ticks: 400 },
        PotionEffect { effect: "slowness", amplifier: 5, duration_ticks: 400 },
    ];
    const WATER_BREATHING: &[PotionEffect] = &[PotionEffect { effect: "water_breathing", amplifier: 0, duration_ticks: 3600 }];
    const LONG_WATER_BREATHING: &[PotionEffect] = &[PotionEffect { effect: "water_breathing", amplifier: 0, duration_ticks: 9600 }];
    const HEALING: &[PotionEffect] = &[PotionEffect { effect: "instant_health", amplifier: 0, duration_ticks: 1 }];
    const STRONG_HEALING: &[PotionEffect] = &[PotionEffect { effect: "instant_health", amplifier: 1, duration_ticks: 1 }];
    const HARMING: &[PotionEffect] = &[PotionEffect { effect: "instant_damage", amplifier: 0, duration_ticks: 1 }];
    const STRONG_HARMING: &[PotionEffect] = &[PotionEffect { effect: "instant_damage", amplifier: 1, duration_ticks: 1 }];
    const POISON: &[PotionEffect] = &[PotionEffect { effect: "poison", amplifier: 0, duration_ticks: 900 }];
    const LONG_POISON: &[PotionEffect] = &[PotionEffect { effect: "poison", amplifier: 0, duration_ticks: 1800 }];
    const STRONG_POISON: &[PotionEffect] = &[PotionEffect { effect: "poison", amplifier: 1, duration_ticks: 420 }];
    const REGENERATION: &[PotionEffect] = &[PotionEffect { effect: "regeneration", amplifier: 0, duration_ticks: 900 }];
    const LONG_REGENERATION: &[PotionEffect] = &[PotionEffect { effect: "regeneration", amplifier: 0, duration_ticks: 1800 }];
    const STRONG_REGENERATION: &[PotionEffect] = &[PotionEffect { effect: "regeneration", amplifier: 1, duration_ticks: 440 }];
    const STRENGTH: &[PotionEffect] = &[PotionEffect { effect: "strength", amplifier: 0, duration_ticks: 3600 }];
    const LONG_STRENGTH: &[PotionEffect] = &[PotionEffect { effect: "strength", amplifier: 0, duration_ticks: 9600 }];
    const STRONG_STRENGTH: &[PotionEffect] = &[PotionEffect { effect: "strength", amplifier: 1, duration_ticks: 1800 }];
    const WEAKNESS: &[PotionEffect] = &[PotionEffect { effect: "weakness", amplifier: 0, duration_ticks: 1800 }];
    const LONG_WEAKNESS: &[PotionEffect] = &[PotionEffect { effect: "weakness", amplifier: 0, duration_ticks: 4800 }];
    const LUCK: &[PotionEffect] = &[PotionEffect { effect: "luck", amplifier: 0, duration_ticks: 6000 }];
    const SLOW_FALLING: &[PotionEffect] = &[PotionEffect { effect: "slow_falling", amplifier: 0, duration_ticks: 1800 }];
    const LONG_SLOW_FALLING: &[PotionEffect] = &[PotionEffect { effect: "slow_falling", amplifier: 0, duration_ticks: 4800 }];
    const WIND_CHARGED: &[PotionEffect] = &[PotionEffect { effect: "wind_charged", amplifier: 0, duration_ticks: 3600 }];
    const WEAVING: &[PotionEffect] = &[PotionEffect { effect: "weaving", amplifier: 0, duration_ticks: 3600 }];
    const OOZING: &[PotionEffect] = &[PotionEffect { effect: "oozing", amplifier: 0, duration_ticks: 3600 }];
    const INFESTED: &[PotionEffect] = &[PotionEffect { effect: "infested", amplifier: 0, duration_ticks: 3600 }];
    const FREEZING: &[PotionEffect] = &[PotionEffect { effect: "freezing", amplifier: 0, duration_ticks: 1800 }];
    const LONG_FREEZING: &[PotionEffect] = &[PotionEffect { effect: "freezing", amplifier: 0, duration_ticks: 3600 }];
    match potion {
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

pub fn brewing_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(BREWING_WINDOW_ID, BREWING_MENU_TYPE, "Brewing Stand"),
    )]
}

/// 酿造台 41 槽：0..2 瓶、3 原料、4 燃料、5..31 主背包、32..40 快捷栏。
pub fn brewing_content_payload(state: &BrewingState, inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 41];
    slots[0] = state.bottles[0].clone();
    slots[1] = state.bottles[1].clone();
    slots[2] = state.bottles[2].clone();
    slots[3] = state.ingredient.clone();
    slots[4] = state.fuel.clone();
    for i in 0..27 {
        slots[5 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[32 + i] = inventory.get(i);
    }
    container_set_content_window_payload(BREWING_WINDOW_ID, 0, &slots, &empty)
}

/// 数据属性：0 当前酿造时间、1 燃料剩余次数、2 总酿造时间、3 总燃料次数。
pub fn brewing_data_frames(state: &BrewingState) -> Vec<(&'static str, Vec<u8>)> {
    let mut frames = Vec::with_capacity(4);
    for (property, value) in [
        (0, state.brew_time),
        (1, state.fuel_power),
        (2, BREW_TIME_TICKS),
        (3, FUEL_PER_POWDER),
    ] {
        frames.push((
            PACKET_CONTAINER_SET_DATA,
            crate::furnace::container_set_data_payload(
                BREWING_WINDOW_ID,
                property,
                value.clamp(0, i16::MAX as i32) as i16,
            ),
        ));
    }
    frames
}

pub fn brewing_content_frame(
    state: &BrewingState,
    inventory: &Inventory,
) -> (&'static str, Vec<u8>) {
    (
        PACKET_CONTAINER_SET_CONTENT,
        brewing_content_payload(state, inventory),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(name: &str, potion: Option<&str>) -> ItemStack {
        let mut stack = ItemStack::new(Registry::get().item_id(name).unwrap(), 1);
        stack.potion = potion.map(str::to_string);
        stack
    }

    #[test]
    fn potion_registry_ids_match_26_4_1() {
        assert_eq!(potion_registry_id("water"), Some(0));
        assert_eq!(potion_registry_id("minecraft:awkward"), Some(3));
        assert_eq!(potion_registry_id("strong_swiftness"), Some(15));
        assert_eq!(potion_registry_id("long_freezing"), Some(47));
        assert_eq!(potion_name(13), Some("swiftness"));
        assert_eq!(potion_registry_id("unknown"), None);
    }

    #[test]
    fn brewing_chain_and_container_transforms() {
        let water = stack("minecraft:potion", Some("water"));
        let wart = stack("minecraft:nether_wart", None);
        let awkward = brew_result(&water, &wart).expect("awkward");
        assert_eq!(awkward.potion, "awkward");
        assert_eq!(
            awkward.item,
            Registry::get().item_id("minecraft:potion").unwrap()
        );

        let awkward_stack = stack("minecraft:potion", Some("awkward"));
        let sugar = stack("minecraft:sugar", None);
        let swiftness = brew_result(&awkward_stack, &sugar).expect("swiftness");
        assert_eq!(swiftness.potion, "swiftness");
        let swiftness_stack = stack("minecraft:potion", Some("swiftness"));
        let redstone = stack("minecraft:redstone", None);
        assert_eq!(
            brew_result(&swiftness_stack, &redstone).unwrap().potion,
            "long_swiftness"
        );
        let glowstone = stack("minecraft:glowstone_dust", None);
        assert_eq!(
            brew_result(&swiftness_stack, &glowstone).unwrap().potion,
            "strong_swiftness"
        );
        let gunpowder = stack("minecraft:gunpowder", None);
        let splash = brew_result(&swiftness_stack, &gunpowder).expect("splash");
        assert_eq!(
            splash.item,
            Registry::get().item_id("minecraft:splash_potion").unwrap()
        );
        let dragon = stack("minecraft:dragon_breath", None);
        let splash_stack = stack("minecraft:splash_potion", Some("swiftness"));
        let lingering = brew_result(&splash_stack, &dragon).expect("lingering");
        assert_eq!(
            lingering.item,
            Registry::get().item_id("minecraft:lingering_potion").unwrap()
        );
        assert_eq!(lingering.potion, "swiftness");

        let night = stack("minecraft:potion", Some("night_vision"));
        let fermented = stack("minecraft:fermented_spider_eye", None);
        assert_eq!(
            brew_result(&night, &fermented).unwrap().potion,
            "invisibility"
        );
    }

    #[test]
    fn brewing_state_consumes_fuel_and_ingredient_after_400_ticks() {
        let r = Registry::get();
        let mut state = BrewingState {
            bottles: [
                stack("minecraft:potion", Some("water")),
                stack("minecraft:potion", Some("water")),
                ItemStack::empty(),
            ],
            ingredient: ItemStack::new(r.item_id("minecraft:nether_wart").unwrap(), 1),
            fuel: ItemStack::new(r.item_id("minecraft:blaze_powder").unwrap(), 2),
            ..BrewingState::default()
        };
        assert!(state.can_brew());
        for _ in 0..BREW_TIME_TICKS {
            state.tick();
        }
        assert_eq!(state.brew_time, 0);
        assert_eq!(state.fuel_power, FUEL_PER_POWDER - 1);
        assert_eq!(state.fuel.count, 1);
        assert_eq!(state.bottles[0].potion.as_deref(), Some("awkward"));
        assert_eq!(state.bottles[1].potion.as_deref(), Some("awkward"));
        assert!(state.bottles[2].is_empty());
        assert!(state.ingredient.is_empty());
    }

    #[test]
    fn brewing_without_fuel_or_recipe_stays_idle() {
        let r = Registry::get();
        let mut no_fuel = BrewingState {
            bottles: [
                stack("minecraft:potion", Some("water")),
                ItemStack::empty(),
                ItemStack::empty(),
            ],
            ingredient: ItemStack::new(r.item_id("minecraft:nether_wart").unwrap(), 1),
            ..BrewingState::default()
        };
        for _ in 0..10 {
            assert!(!no_fuel.tick());
        }
        assert_eq!(no_fuel.brew_time, 0);

        let mut no_recipe = BrewingState {
            bottles: [
                stack("minecraft:potion", Some("water")),
                ItemStack::empty(),
                ItemStack::empty(),
            ],
            ingredient: ItemStack::new(r.item_id("minecraft:sugar").unwrap(), 1),
            fuel: ItemStack::new(r.item_id("minecraft:blaze_powder").unwrap(), 1),
            ..BrewingState::default()
        };
        for _ in 0..10 {
            assert!(!no_recipe.tick());
        }
        assert_eq!(no_recipe.brew_time, 0);
    }
}

#[cfg(test)]
mod effect_tests {
    use super::*;
    use crate::effects;

    #[test]
    fn potion_effect_tables_resolve_to_known_effects() {
        for potion in POTION_NAMES {
            for effect in potion_effects(potion) {
                assert!(
                    effects::effect_id(effect.effect).is_some(),
                    "{} -> {}",
                    potion,
                    effect.effect
                );
                assert!(effect.duration_ticks > 0);
            }
        }
        assert_eq!(potion_effects("swiftness")[0].effect, "speed");
        assert_eq!(potion_effects("strong_harming")[0].amplifier, 1);
        assert_eq!(potion_effects("turtle_master").len(), 2);
        assert!(potion_effects("water").is_empty());
    }

    #[test]
    fn je_potion_durations_match_wiki_tables() {
        // Wiki Potion#Usage（Java Edition）：延长型 1:30 = 1800 tick（BE 为 2400）；
        // 再生 II 0:22 = 440 tick、中毒 II 0:21 = 420 tick。
        assert_eq!(potion_effects("long_regeneration")[0].duration_ticks, 1800);
        assert_eq!(potion_effects("long_poison")[0].duration_ticks, 1800);
        assert_eq!(potion_effects("strong_regeneration")[0].duration_ticks, 440);
        assert_eq!(potion_effects("strong_poison")[0].duration_ticks, 420);
        assert_eq!(potion_effects("regeneration")[0].duration_ticks, 900);
        assert_eq!(potion_effects("poison")[0].duration_ticks, 900);
        assert_eq!(potion_effects("strong_regeneration")[0].amplifier, 1);
        assert_eq!(potion_effects("strong_poison")[0].amplifier, 1);
    }
}
