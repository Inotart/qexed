//! 26.4.1（协议 779）熔炉配方、燃料时长与 200 tick 熔炼推进。
//!
//! 状态与 [`crate::block_entities::BlockEntity`] 的 `Items`/`BurnTime`/`CookTime`/
//! `BurnTimeTotal`/`CookTimeTotal` NBT 字段一一对应，保证 `.mca` 存档往返不丢进度。

use std::collections::HashMap;
use std::sync::OnceLock;

use qexed_packet::net_types::VarInt;
use qexed_packet::{PacketCodec as _, PacketWriter};

use crate::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_DATA, PACKET_OPEN_SCREEN,
    container_set_content_window_payload, open_screen_payload,
};
use crate::player::{Inventory, ItemStack, MAX_STACK};
use crate::registry::Registry;

/// 原版熔炉标准熔炼时长（20 TPS × 10s）。
pub const COOK_TIME_TICKS: i32 = 200;
/// 熔炉菜单窗口 ID（与 21 号工作台不冲突）。
pub const FURNACE_WINDOW_ID: i32 = 22;
/// 26.4.1 `minecraft:furnace` 菜单注册表 ID。
pub const FURNACE_MENU_TYPE: i32 = 15;

/// 熔炉类方块类型（决定可接受配方与烹饪速度）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FurnaceKind {
    Furnace,
    BlastFurnace,
    Smoker,
}

impl FurnaceKind {
    /// 由 26.4.1 方块实体类型 ID 映射（其余按普通熔炉处理）。
    pub fn from_entity_type(entity_type: i32) -> Self {
        match entity_type {
            crate::block_entities::TYPE_BLAST_FURNACE => Self::BlastFurnace,
            crate::block_entities::TYPE_SMOKER => Self::Smoker,
            _ => Self::Furnace,
        }
    }

    /// 该炉型是否接受此输入物品。
    pub fn allows(self, input: &str) -> bool {
        let short = input.strip_prefix("minecraft:").unwrap_or(input);
        match self {
            Self::Furnace => true,
            Self::BlastFurnace => matches!(
                short,
                "iron_ore"
                    | "deepslate_iron_ore"
                    | "raw_iron"
                    | "gold_ore"
                    | "deepslate_gold_ore"
                    | "raw_gold"
                    | "copper_ore"
                    | "deepslate_copper_ore"
                    | "raw_copper"
                    | "coal_ore"
                    | "deepslate_coal_ore"
                    | "diamond_ore"
                    | "deepslate_diamond_ore"
                    | "emerald_ore"
                    | "deepslate_emerald_ore"
                    | "lapis_ore"
                    | "deepslate_lapis_ore"
                    | "redstone_ore"
                    | "deepslate_redstone_ore"
                    | "nether_gold_ore"
                    | "nether_quartz_ore"
                    | "ancient_debris"
            ),
            Self::Smoker => matches!(
                short,
                "beef"
                    | "porkchop"
                    | "chicken"
                    | "mutton"
                    | "cod"
                    | "salmon"
                    | "rabbit"
                    | "potato"
                    | "kelp"
            ),
        }
    }

    /// 烹饪速度倍率：高炉/烟熏炉为 2。
    pub fn cook_speed(self) -> i32 {
        match self {
            Self::Furnace => 1,
            Self::BlastFurnace | Self::Smoker => 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FurnaceState {
    /// `Items[0]`：输入槽。
    pub input: ItemStack,
    /// `Items[1]`：燃料槽。
    pub fuel: ItemStack,
    /// `Items[2]`：产物槽。
    pub output: ItemStack,
    /// 剩余燃料刻数（`BurnTime` NBT）。
    pub burn_time: i32,
    /// 本次燃料总刻数（`BurnTimeTotal` NBT，供客户端进度条）。
    pub burn_time_total: i32,
    /// 当前熔炼进度（`CookTime` NBT）。
    pub cook_time: i32,
    /// 当前配方所需刻数（`CookTimeTotal` NBT）。
    pub cook_time_total: i32,
}

impl Default for FurnaceState {
    fn default() -> Self {
        Self {
            input: ItemStack::empty(),
            fuel: ItemStack::empty(),
            output: ItemStack::empty(),
            burn_time: 0,
            burn_time_total: 0,
            cook_time: 0,
            cook_time_total: COOK_TIME_TICKS,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RecipeDef {
    input: &'static str,
    output: &'static str,
    count: i32,
    cook_time: i32,
    experience: f32,
}

const fn smelting(input: &'static str, output: &'static str, count: i32) -> RecipeDef {
    RecipeDef {
        input,
        output,
        count,
        cook_time: COOK_TIME_TICKS,
        experience: 0.0,
    }
}

/// 原木 → 木炭、矿石/粗矿 → 锭、沙 → 玻璃、生肉 → 熟肉等基础熔炼配方。
const RECIPE_DEFS: &[RecipeDef] = &[
    smelting("minecraft:oak_log", "minecraft:charcoal", 1),
    smelting("minecraft:birch_log", "minecraft:charcoal", 1),
    smelting("minecraft:spruce_log", "minecraft:charcoal", 1),
    smelting("minecraft:jungle_log", "minecraft:charcoal", 1),
    smelting("minecraft:acacia_log", "minecraft:charcoal", 1),
    smelting("minecraft:dark_oak_log", "minecraft:charcoal", 1),
    smelting("minecraft:mangrove_log", "minecraft:charcoal", 1),
    smelting("minecraft:cherry_log", "minecraft:charcoal", 1),
    smelting("minecraft:coal_ore", "minecraft:coal", 1),
    smelting("minecraft:deepslate_coal_ore", "minecraft:coal", 1),
    smelting("minecraft:iron_ore", "minecraft:iron_ingot", 1),
    smelting("minecraft:deepslate_iron_ore", "minecraft:iron_ingot", 1),
    smelting("minecraft:raw_iron", "minecraft:iron_ingot", 1),
    smelting("minecraft:gold_ore", "minecraft:gold_ingot", 1),
    smelting("minecraft:deepslate_gold_ore", "minecraft:gold_ingot", 1),
    smelting("minecraft:raw_gold", "minecraft:gold_ingot", 1),
    smelting("minecraft:copper_ore", "minecraft:copper_ingot", 1),
    smelting("minecraft:deepslate_copper_ore", "minecraft:copper_ingot", 1),
    smelting("minecraft:raw_copper", "minecraft:copper_ingot", 1),
    smelting("minecraft:sand", "minecraft:glass", 1),
    smelting("minecraft:red_sand", "minecraft:glass", 1),
    smelting("minecraft:cobblestone", "minecraft:stone", 1),
    smelting("minecraft:cobbled_deepslate", "minecraft:deepslate", 1),
    smelting("minecraft:beef", "minecraft:cooked_beef", 1),
    smelting("minecraft:porkchop", "minecraft:cooked_porkchop", 1),
    smelting("minecraft:chicken", "minecraft:cooked_chicken", 1),
    smelting("minecraft:mutton", "minecraft:cooked_mutton", 1),
    smelting("minecraft:cod", "minecraft:cooked_cod", 1),
    smelting("minecraft:salmon", "minecraft:cooked_salmon", 1),
    smelting("minecraft:rabbit", "minecraft:cooked_rabbit", 1),
    smelting("minecraft:potato", "minecraft:baked_potato", 1),
    smelting("minecraft:kelp", "minecraft:dried_kelp", 1),
    smelting("minecraft:pale_oak_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_oak_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_spruce_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_birch_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_jungle_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_acacia_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_dark_oak_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_mangrove_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_cherry_log", "minecraft:charcoal", 1),
    smelting("minecraft:stripped_pale_oak_log", "minecraft:charcoal", 1),
    smelting("minecraft:diamond_ore", "minecraft:diamond", 1),
    smelting("minecraft:deepslate_diamond_ore", "minecraft:diamond", 1),
    smelting("minecraft:emerald_ore", "minecraft:emerald", 1),
    smelting("minecraft:deepslate_emerald_ore", "minecraft:emerald", 1),
    smelting("minecraft:lapis_ore", "minecraft:lapis_lazuli", 1),
    smelting("minecraft:deepslate_lapis_ore", "minecraft:lapis_lazuli", 1),
    smelting("minecraft:redstone_ore", "minecraft:redstone", 1),
    smelting("minecraft:deepslate_redstone_ore", "minecraft:redstone", 1),
    smelting("minecraft:nether_gold_ore", "minecraft:gold_ingot", 1),
    smelting("minecraft:nether_quartz_ore", "minecraft:quartz", 1),
    smelting("minecraft:ancient_debris", "minecraft:netherite_scrap", 1),
    smelting("minecraft:stone", "minecraft:smooth_stone", 1),
    smelting("minecraft:sandstone", "minecraft:smooth_sandstone", 1),
    smelting("minecraft:red_sandstone", "minecraft:smooth_red_sandstone", 1),
    smelting("minecraft:stone_bricks", "minecraft:cracked_stone_bricks", 1),
    smelting("minecraft:nether_bricks", "minecraft:cracked_nether_bricks", 1),
    smelting("minecraft:basalt", "minecraft:smooth_basalt", 1),
    smelting("minecraft:clay", "minecraft:terracotta", 1),
    smelting("minecraft:clay_ball", "minecraft:brick", 1),
    smelting("minecraft:netherrack", "minecraft:nether_brick", 1),
    smelting("minecraft:wet_sponge", "minecraft:sponge", 1),
    smelting("minecraft:mud", "minecraft:clay", 1),
    smelting("minecraft:cactus", "minecraft:green_dye", 1),
    smelting("minecraft:chorus_fruit", "minecraft:popped_chorus_fruit", 1),
];

#[derive(Debug, Clone)]
pub struct SmeltingRecipe {
    pub id: &'static str,
    pub input: &'static str,
    pub output: &'static str,
    pub output_id: u32,
    pub count: i32,
    pub cook_time: i32,
    pub experience: f32,
}

impl SmeltingRecipe {
    pub fn result(&self) -> ItemStack {
        ItemStack::new(self.output_id, self.count.max(1))
    }
}

#[derive(Debug, Default)]
pub(crate) struct FurnaceRegistry {
    recipes: Vec<SmeltingRecipe>,
    by_input: HashMap<String, usize>,
}

impl FurnaceRegistry {
    fn recipe_for(&self, input_name: &str) -> Option<&SmeltingRecipe> {
        self.by_input
            .get(input_name)
            .and_then(|idx| self.recipes.get(*idx))
    }
}

pub(crate) fn furnace_registry() -> &'static FurnaceRegistry {
    static REGISTRY: OnceLock<FurnaceRegistry> = OnceLock::new();
    REGISTRY.get_or_init(build_registry)
}

/// 26.4.1 配方书用的有序熔炼配方表（索引即 `RecipeDisplayId.index` 的偏移）。
pub fn smelting_recipes() -> &'static [SmeltingRecipe] {
    &furnace_registry().recipes
}

/// 原版风格熔炼经验（按输入物品；未列出的默认 0.1）。
fn smelting_experience(input: &str) -> f32 {
    let short = input.strip_prefix("minecraft:").unwrap_or(input);
    match short {
        "iron_ore" | "deepslate_iron_ore" | "raw_iron" | "gold_ore" | "deepslate_gold_ore"
        | "raw_gold" | "copper_ore" | "deepslate_copper_ore" | "raw_copper" => 0.7,
        "ancient_debris" => 2.0,
        "diamond_ore" | "deepslate_diamond_ore" | "emerald_ore" | "deepslate_emerald_ore"
        | "lapis_ore" | "deepslate_lapis_ore" | "redstone_ore" | "deepslate_redstone_ore"
        | "coal_ore" | "deepslate_coal_ore" | "nether_gold_ore" | "nether_quartz_ore"
        | "wet_sponge" => 0.2,
        "beef" | "porkchop" | "chicken" | "mutton" | "cod" | "salmon" | "rabbit" | "potato"
        | "kelp" => 0.35,
        "clay" | "clay_ball" => 0.3,
        "cactus" => 1.0,
        _ => 0.1,
    }
}

fn build_registry() -> FurnaceRegistry {
    let registry = Registry::get();
    let mut built = FurnaceRegistry::default();
    for def in RECIPE_DEFS {
        let (Some(_), Some(output_id)) =
            (registry.item_id(def.input), registry.item_id(def.output))
        else {
            continue;
        };
        let idx = built.recipes.len();
        built.recipes.push(SmeltingRecipe {
            id: def.input,
            input: def.input,
            output: def.output,
            output_id,
            count: def.count,
            cook_time: def.cook_time.max(1),
            experience: if def.experience > 0.0 {
                def.experience
            } else {
                smelting_experience(def.input)
            },
        });
        built.by_input.insert(def.input.to_string(), idx);
    }
    built
}

/// 返回产出物品对应的最高熔炼经验（用于取走产物时奖励玩家经验）。
pub fn experience_for_output(output_id: u32) -> f32 {
    furnace_registry()
        .recipes
        .iter()
        .filter(|recipe| recipe.output_id == output_id)
        .map(|recipe| recipe.experience)
        .fold(0.0, f32::max)
}

/// 物品名取自 `Registry`（26.4.1 `BuiltInRegistries.ITEM`）。
pub fn item_name(registry: &Registry, item_id: u32) -> &'static str {
    registry
        .item(item_id)
        .map(|info| info.name)
        .unwrap_or("minecraft:air")
}

/// 按输入物品查询熔炼配方。
pub fn recipe_for_input_name(input_name: &str) -> Option<&'static SmeltingRecipe> {
    furnace_registry().recipe_for(input_name)
}

pub fn recipe_for_input(item_id: u32) -> Option<&'static SmeltingRecipe> {
    recipe_for_input_name(item_name(Registry::get(), item_id))
}

/// 原版燃料值（tick）；不可燃返回 0。
pub fn fuel_ticks(stack: &ItemStack) -> i32 {
    if stack.is_empty() {
        return 0;
    }
    let name = item_name(Registry::get(), stack.item);
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    match short {
        "coal" | "charcoal" => 1600,
        "coal_block" => 16000,
        "lava_bucket" => 20000,
        "blaze_rod" => 2400,
        "dried_kelp_block" => 4000,
        "bamboo" => 50,
        "stick" | "bowl" | "dead_bush" => 100,
        "crafting_table"
        | "cartography_table"
        | "fletching_table"
        | "smithing_table"
        | "loom"
        | "composter"
        | "chest"
        | "trapped_chest"
        | "barrel"
        | "lectern"
        | "bookshelf"
        | "note_block"
        | "jukebox"
        | "ladder"
        | "bow"
        | "fishing_rod"
        | "crossbow"
        | "daylight_detector"
        | "target"
        | "beehive"
        | "bee_nest" => 300,
        "wooden_sword" | "wooden_pickaxe" | "wooden_shovel" | "wooden_axe" | "wooden_hoe" => {
            200
        }
        short if short.ends_with("_boat") || short.ends_with("_chest_boat") => 1200,
        short if short.ends_with("_door") => 200,
        short
            if short.ends_with("_trapdoor")
                || short.ends_with("_fence")
                || short.ends_with("_fence_gate")
                || short.ends_with("_stairs")
                || short.ends_with("_pressure_plate")
                || short.ends_with("_banner") =>
        {
            300
        }
        _ if short.ends_with("_planks")
            || short.ends_with("_log")
            || short.ends_with("_wood")
            || short.ends_with("_stem")
            || short.ends_with("_hyphae") =>
        {
            300
        }
        _ if short.ends_with("_slab") => 150,
        _ if short.ends_with("_sapling") || short.ends_with("_button") => 100,
        _ => 0,
    }
}

impl FurnaceState {
    pub fn current_recipe(&self) -> Option<&'static SmeltingRecipe> {
        self.current_recipe_for(FurnaceKind::Furnace)
    }

    /// 按炉型过滤的当前配方（高炉仅矿物/金属，烟熏炉仅食物）。
    pub fn current_recipe_for(&self, kind: FurnaceKind) -> Option<&'static SmeltingRecipe> {
        if self.input.is_empty() {
            return None;
        }
        recipe_for_input(self.input.item).filter(|recipe| kind.allows(recipe.input))
    }

    pub fn content_slots(&self) -> [ItemStack; 3] {
        [self.input.clone(), self.fuel.clone(), self.output.clone()]
    }

    /// 客户端 `ContainerSetData` 的 4 个属性：burn/cook 进度与总量。
    pub fn container_properties(&self) -> [(i32, i16); 4] {
        [
            (0, clamp_i16(self.burn_time)),
            (1, clamp_i16(self.burn_time_total)),
            (2, clamp_i16(self.cook_time)),
            (3, clamp_i16(self.cook_time_total)),
        ]
    }

    pub fn is_burning(&self) -> bool {
        self.burn_time > 0
    }

    fn can_accept_output(&self, result: &ItemStack) -> bool {
        self.output.is_empty()
            || (self.output.item == result.item
                && self.output.name == result.name
                && self.output.lore == result.lore
                && self.output.enchantments == result.enchantments
                && self.output.custom_model_data == result.custom_model_data
                && self.output.damage == result.damage
                && self.output.count + result.count <= MAX_STACK)
    }

    fn merge_output(&mut self, result: &ItemStack) {
        if self.output.is_empty() {
            self.output = result.clone();
        } else {
            self.output.count += result.count;
        }
    }

    fn decrement_slot(slot: &mut ItemStack) {
        slot.count -= 1;
        if slot.count <= 0 {
            *slot = ItemStack::empty();
        }
    }

    /// 使用插件覆盖的熔炼配方推进 1 tick（对应 `FurnaceRecipeQuery` 钩子）。
    pub fn tick_with_override(&mut self, result: &ItemStack, cook_time: i32) -> bool {
        self.tick_with_override_speed(result, cook_time, 1)
    }

    /// 带烹饪速度倍率的插件配方推进（高炉/烟熏炉 `cook_speed=2`）。
    pub fn tick_with_override_speed(
        &mut self,
        result: &ItemStack,
        cook_time: i32,
        cook_speed: i32,
    ) -> bool {
        let cook_time = cook_time.max(1);
        let cook_speed = cook_speed.max(1);
        let blocked = !self.can_accept_output(result);
        if self.burn_time <= 0 {
            if blocked {
                self.cook_time = 0;
                return false;
            }
            let ticks = fuel_ticks(&self.fuel);
            if ticks <= 0 {
                self.cook_time = 0;
                return false;
            }
            self.burn_time = ticks;
            self.burn_time_total = ticks;
            Self::decrement_slot(&mut self.fuel);
        }
        let before = self.clone();
        self.burn_time = (self.burn_time - 1).max(0);
        self.cook_time_total = cook_time;
        self.cook_time = (self.cook_time + cook_speed).min(self.cook_time_total);
        if self.cook_time >= self.cook_time_total && self.can_accept_output(result) {
            Self::decrement_slot(&mut self.input);
            self.merge_output(result);
            self.cook_time = 0;
        }
        self != &before
    }

    /// 推进 1 tick；返回是否发生状态变化（用于 NBT 同步与持久化）。
    pub fn tick(&mut self) -> bool {
        self.tick_inner(FurnaceKind::Furnace, 1)
    }

    /// 带烹饪速度倍率的 tick（普通熔炉配方）。
    pub fn tick_with_speed(&mut self, cook_speed: i32) -> bool {
        self.tick_inner(FurnaceKind::Furnace, cook_speed)
    }

    /// 按炉型推进 1 tick（高炉/烟熏炉自动 2 倍速并过滤不适用配方）。
    pub fn tick_with_kind(&mut self, kind: FurnaceKind) -> bool {
        self.tick_inner(kind, kind.cook_speed())
    }

    fn tick_inner(&mut self, kind: FurnaceKind, cook_speed: i32) -> bool {
        let cook_speed = cook_speed.max(1);
        let recipe = self.current_recipe_for(kind);
        let blocked = recipe
            .as_ref()
            .is_some_and(|recipe| !self.can_accept_output(&recipe.result()));
        if self.burn_time <= 0 {
            if blocked {
                self.cook_time = 0;
                return false;
            }
            let ticks = fuel_ticks(&self.fuel);
            if ticks <= 0 || recipe.is_none() {
                self.cook_time = 0;
                return false;
            }
            self.burn_time = ticks;
            self.burn_time_total = ticks;
            Self::decrement_slot(&mut self.fuel);
        }
        let before = self.clone();
        self.burn_time = (self.burn_time - 1).max(0);
        if let Some(recipe) = recipe {
            self.cook_time_total = recipe.cook_time;
            self.cook_time = (self.cook_time + cook_speed).min(self.cook_time_total);
            if self.cook_time >= self.cook_time_total && self.can_accept_output(&recipe.result()) {
                let result = recipe.result();
                Self::decrement_slot(&mut self.input);
                self.merge_output(&result);
                self.cook_time = 0;
            }
        } else {
            self.cook_time = 0;
        }
        self != &before
    }
}

fn clamp_i16(value: i32) -> i16 {
    value.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// `ClientboundOpenScreenPacket`：熔炉菜单。
pub fn furnace_open_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(FURNACE_WINDOW_ID, FURNACE_MENU_TYPE, "Furnace"),
    )]
}

/// `ClientboundContainerSetContentPacket`（熔炉 39 槽：0 输入、1 燃料、2 产物、3..29 主背包、30..38 快捷栏）。
pub fn furnace_content_payload(state: &FurnaceState, inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 39];
    slots[0] = state.input.clone();
    slots[1] = state.fuel.clone();
    slots[2] = state.output.clone();
    for i in 0..27 {
        slots[3 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[30 + i] = inventory.get(i);
    }
    container_set_content_window_payload(FURNACE_WINDOW_ID, 0, &slots, &empty)
}

/// `ClientboundContainerSetDataPacket`：单条属性帧（window_id VarInt + property i16 + value i16，BE）。
pub fn container_set_data_payload(window_id: i32, property: i32, value: i16) -> Vec<u8> {
    let mut out = Vec::with_capacity(8);
    let mut writer = PacketWriter::new(&mut out);
    let _ = VarInt(window_id).serialize(&mut writer);
    let _ = (property as i16).serialize(&mut writer);
    let _ = value.serialize(&mut writer);
    out
}

/// 熔炉全部 4 条进度条帧。
pub fn furnace_data_frames(state: &FurnaceState) -> Vec<(&'static str, Vec<u8>)> {
    state
        .container_properties()
        .into_iter()
        .map(|(property, value)| {
            (
                PACKET_CONTAINER_SET_DATA,
                container_set_data_payload(FURNACE_WINDOW_ID, property, value),
            )
        })
        .collect()
}

/// 熔炉内容帧（包裹为 `ReplyFrames` 形式）。
pub fn furnace_content_frame(state: &FurnaceState, inventory: &Inventory) -> (&'static str, Vec<u8>) {
    (PACKET_CONTAINER_SET_CONTENT, furnace_content_payload(state, inventory))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_furnace_recipes_resolve_against_779_registry() {
        let registry = Registry::get();
        assert!(furnace_registry().recipes.len() >= 65);
        for def in RECIPE_DEFS {
            assert!(registry.item_id(def.input).is_some(), "unknown input {}", def.input);
            assert!(registry.item_id(def.output).is_some(), "unknown output {}", def.output);
        }
        assert_eq!(fuel_ticks(&ItemStack::new(registry.item_id("minecraft:coal").unwrap(), 1)), 1600);
        assert_eq!(fuel_ticks(&ItemStack::new(registry.item_id("minecraft:oak_planks").unwrap(), 1)), 300);
        assert_eq!(fuel_ticks(&ItemStack::new(registry.item_id("minecraft:stone").unwrap(), 1)), 0);
    }

    #[test]
    fn blast_furnace_speed_doubles_cooking_without_extra_fuel() {
        let r = Registry::get();
        let mut state = FurnaceState {
            input: ItemStack::new(id_or_panic(r, "minecraft:raw_iron"), 1),
            fuel: ItemStack::new(id_or_panic(r, "minecraft:coal"), 1),
            ..FurnaceState::default()
        };
        for _ in 0..100 {
            assert!(state.tick_with_speed(2));
        }
        assert_eq!(state.output.item, id_or_panic(r, "minecraft:iron_ingot"));
        assert_eq!(state.output.count, 1);
        assert!(state.input.is_empty());
        assert_eq!(state.burn_time, 1600 - 100);
        assert!(state.fuel.is_empty());
        assert_eq!(state.cook_time, 0);
    }

    #[test]
    fn appliance_filters_recipes_and_speed() {
        let r = Registry::get();
        let raw_iron = id_or_panic(r, "minecraft:raw_iron");
        let beef = id_or_panic(r, "minecraft:beef");
        let cooked_beef = id_or_panic(r, "minecraft:cooked_beef");
        let coal = id_or_panic(r, "minecraft:coal");

        assert_eq!(
            FurnaceKind::from_entity_type(crate::block_entities::TYPE_BLAST_FURNACE),
            FurnaceKind::BlastFurnace
        );
        assert_eq!(FurnaceKind::Smoker.cook_speed(), 2);
        assert!(FurnaceKind::BlastFurnace.allows("minecraft:raw_iron"));
        assert!(!FurnaceKind::BlastFurnace.allows("minecraft:beef"));
        assert!(FurnaceKind::Smoker.allows("minecraft:beef"));
        assert!(!FurnaceKind::Smoker.allows("minecraft:raw_iron"));

        let mut blast_wrong = FurnaceState {
            input: ItemStack::new(beef, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        };
        for _ in 0..10 {
            assert!(!blast_wrong.tick_with_kind(FurnaceKind::BlastFurnace));
        }
        assert!(blast_wrong.output.is_empty());
        assert_eq!(blast_wrong.input.count, 1);

        let mut smoker_wrong = FurnaceState {
            input: ItemStack::new(raw_iron, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        };
        for _ in 0..10 {
            assert!(!smoker_wrong.tick_with_kind(FurnaceKind::Smoker));
        }
        assert!(smoker_wrong.output.is_empty());

        let mut normal = FurnaceState {
            input: ItemStack::new(beef, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        };
        for _ in 0..COOK_TIME_TICKS {
            assert!(normal.tick());
        }
        assert_eq!(normal.output.item, cooked_beef);
    }

    #[test]
    fn expanded_fuels_match_vanilla_ticks() {
        let r = Registry::get();
        let fuel = |name: &str| fuel_ticks(&ItemStack::new(id_or_panic(r, name), 1));
        assert_eq!(fuel("minecraft:stick"), 100);
        assert_eq!(fuel("minecraft:oak_door"), 200);
        assert_eq!(fuel("minecraft:oak_trapdoor"), 300);
        assert_eq!(fuel("minecraft:oak_stairs"), 300);
        assert_eq!(fuel("minecraft:composter"), 300);
        assert_eq!(fuel("minecraft:wooden_pickaxe"), 200);
        assert_eq!(fuel("minecraft:oak_boat"), 1200);
        assert_eq!(fuel("minecraft:oak_sapling"), 100);
        assert_eq!(fuel("minecraft:oak_slab"), 150);
        assert_eq!(fuel("minecraft:oak_planks"), 300);
    }

    fn id_or_panic(registry: &Registry, name: &str) -> u32 {
        registry.item_id(name).unwrap_or_else(|| panic!("missing item {name}"))
    }

    #[test]
    fn content_frame_after_vanilla_200_tick_smelting_exposes_output_slot_immediately() {
        let r = Registry::get();
        let raw_iron = id_or_panic(r, "minecraft:raw_iron");
        let coal = id_or_panic(r, "minecraft:coal");
        let iron_ingot = id_or_panic(r, "minecraft:iron_ingot");
        let mut state = FurnaceState {
            input: ItemStack::new(raw_iron, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        };
        // 原版煤 1600 tick、普通熔炉 200 tick 熔炼 1 个粗铁 → 1 个铁锭。
        for tick in 1..=COOK_TIME_TICKS {
            assert!(state.tick(), "tick {tick} must change furnace state");
        }
        assert!(state.input.is_empty());
        assert!(state.fuel.is_empty());
        assert_eq!(state.output.item, iron_ingot);
        assert_eq!(state.output.count, 1);
        assert_eq!(state.burn_time, 1600 - COOK_TIME_TICKS);
        assert_eq!(state.cook_time, 0);
        assert_eq!(state.cook_time_total, COOK_TIME_TICKS);

        let (name, payload) = furnace_content_frame(&state, &Inventory::default());
        assert_eq!(name, PACKET_CONTAINER_SET_CONTENT);
        let mut pos = 0;
        assert_eq!(crate::codec::read_varint(&payload, &mut pos), Some(FURNACE_WINDOW_ID));
        assert_eq!(crate::codec::read_varint(&payload, &mut pos), Some(0));
        assert_eq!(crate::codec::read_varint(&payload, &mut pos), Some(39));
        assert_eq!(crate::codec::read_item_stack(&payload, &mut pos), Some((0, 0))); // slot 0 input
        assert_eq!(crate::codec::read_item_stack(&payload, &mut pos), Some((0, 0))); // slot 1 fuel
        assert_eq!(crate::codec::read_item_stack(&payload, &mut pos), Some((iron_ingot, 1))); // slot 2 output

        let data = furnace_data_frames(&state);
        assert_eq!(data.len(), 4);
        let values: Vec<(i16, i16)> = data
            .iter()
            .map(|(packet_name, frame)| {
                assert_eq!(*packet_name, PACKET_CONTAINER_SET_DATA);
                let mut p = 0;
                assert_eq!(crate::codec::read_varint(frame, &mut p), Some(FURNACE_WINDOW_ID));
                let property = crate::codec::read_i16_be(frame, &mut p).unwrap();
                let value = crate::codec::read_i16_be(frame, &mut p).unwrap();
                (property, value)
            })
            .collect();
        assert_eq!(
            values,
            vec![
                (0, (1600 - COOK_TIME_TICKS) as i16), // burn
                (1, 1600),                            // burn total
                (2, 0),                               // cook
                (3, 200),                             // cook total
            ]
        );
    }
}
