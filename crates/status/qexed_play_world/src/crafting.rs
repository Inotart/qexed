//! 26.4.1（协议 779）原版合成配方表、2×2/3×3 网格判定与合成动作。
//!
//! 配方语义参考原版 `crafting_shaped` / `crafting_shapeless`：
//! - shaped：允许在网格中平移（裁剪空白边），网格内除配方占用格外必须为空；
//! - shapeless：非空格子构成的多重集合必须与配方原料多重集合完全一致；
//! - 消耗结果槽时每个非空格子消耗 1 件；背包放不下时整次合成取消（回滚容器内容）。
//!
//! 所有物品名在首次访问时通过 [`Registry`] 校验（数据源 `data/779/items.tsv`），
//! 未知 ID 的配方定义会被跳过，保证不会向客户端发出非法物品栈。

use std::sync::OnceLock;

use crate::codec::{
    PACKET_OPEN_SCREEN, container_set_content_window_payload, open_screen_payload,
};
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

/// 3×3 工作台菜单窗口 ID（与 2 号配置箱子菜单、0 号玩家背包不冲突）。
pub const CRAFTING_TABLE_WINDOW_ID: i32 = 21;
/// 26.4.1 `minecraft:crafting` 菜单注册表 ID。
pub const CRAFTING_MENU_TYPE: i32 = 13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngredientTag {
    /// `#minecraft:planks`
    Planks,
    /// `#minecraft:logs`（log / wood / stem / hyphae）
    Logs,
    /// `#minecraft:wooden_slabs`
    WoodenSlabs,
    /// `#minecraft:wool`
    Wool,
    /// `#minecraft:cobblestone` / `#minecraft:cobbled_deepslate`
    Cobblestone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ingredient {
    Item(&'static str),
    Tag(IngredientTag),
}

impl Ingredient {
    pub fn matches(self, item_name: &str) -> bool {
        let short = item_name.strip_prefix("minecraft:").unwrap_or(item_name);
        match self {
            Self::Item(name) => {
                let expected = name.strip_prefix("minecraft:").unwrap_or(name);
                short == expected
            }
            Self::Tag(tag) => match tag {
                IngredientTag::Planks => short.ends_with("_planks"),
                IngredientTag::Logs => {
                    short.ends_with("_log")
                        || short.ends_with("_wood")
                        || short.ends_with("_stem")
                        || short.ends_with("_hyphae")
                }
                IngredientTag::WoodenSlabs => short.ends_with("_slab") && !short.starts_with("stone_"),
                IngredientTag::Wool => short.ends_with("_wool"),
                IngredientTag::Cobblestone => {
                    short == "cobblestone" || short == "cobbled_deepslate"
                }
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RecipeDef {
    id: &'static str,
    /// 非空表示 shaped；每行字符数相同，长度 1..=3，高度 1..=3。
    pattern: &'static [&'static str],
    key: &'static [(char, Ingredient)],
    /// shapeless 原料列表。
    ingredients: &'static [Ingredient],
    output: &'static str,
    count: i32,
}

const fn shapeless(
    id: &'static str,
    ingredients: &'static [Ingredient],
    output: &'static str,
    count: i32,
) -> RecipeDef {
    RecipeDef {
        id,
        pattern: &[],
        key: &[],
        ingredients,
        output,
        count,
    }
}

const fn shaped(
    id: &'static str,
    pattern: &'static [&'static str],
    key: &'static [(char, Ingredient)],
    output: &'static str,
    count: i32,
) -> RecipeDef {
    RecipeDef {
        id,
        pattern,
        key,
        ingredients: &[],
        output,
        count,
    }
}

const PLANKS: Ingredient = Ingredient::Tag(IngredientTag::Planks);
const SLAB: Ingredient = Ingredient::Tag(IngredientTag::WoodenSlabs);
const COBBLE: Ingredient = Ingredient::Tag(IngredientTag::Cobblestone);
const WOOL: Ingredient = Ingredient::Tag(IngredientTag::Wool);
const STICK: Ingredient = Ingredient::Item("minecraft:stick");
const COAL: Ingredient = Ingredient::Item("minecraft:coal");
const CHARCOAL: Ingredient = Ingredient::Item("minecraft:charcoal");
const IRON: Ingredient = Ingredient::Item("minecraft:iron_ingot");
const GOLD: Ingredient = Ingredient::Item("minecraft:gold_ingot");
const DIAMOND: Ingredient = Ingredient::Item("minecraft:diamond");
const LEATHER: Ingredient = Ingredient::Item("minecraft:leather");
const STRING: Ingredient = Ingredient::Item("minecraft:string");
const FLINT: Ingredient = Ingredient::Item("minecraft:flint");
const OAK_PLANKS: Ingredient = Ingredient::Item("minecraft:oak_planks");

const P_KEY: &[(char, Ingredient)] = &[('P', PLANKS)];
const C_KEY: &[(char, Ingredient)] = &[('C', COBBLE)];
const PS_KEY: &[(char, Ingredient)] = &[('P', PLANKS), ('S', STICK)];
const CS_KEY: &[(char, Ingredient)] = &[('C', COBBLE), ('S', STICK)];
const IS_KEY: &[(char, Ingredient)] = &[('I', IRON), ('S', STICK)];
const GS_KEY: &[(char, Ingredient)] = &[('G', GOLD), ('S', STICK)];
const DS_KEY: &[(char, Ingredient)] = &[('D', DIAMOND), ('S', STICK)];
const OAK_SIGN_KEY: &[(char, Ingredient)] = &[('P', OAK_PLANKS), ('S', STICK)];
const BARREL_KEY: &[(char, Ingredient)] = &[('P', PLANKS), ('S', SLAB)];
const LEATHER_ARMOR_KEY: &[(char, Ingredient)] = &[('M', LEATHER)];
const IRON_ARMOR_KEY: &[(char, Ingredient)] = &[('M', IRON)];
const GOLD_ARMOR_KEY: &[(char, Ingredient)] = &[('M', GOLD)];
const DIAMOND_ARMOR_KEY: &[(char, Ingredient)] = &[('M', DIAMOND)];
const BED_KEY: &[(char, Ingredient)] = &[('W', WOOL), ('P', PLANKS)];
const BOW_KEY: &[(char, Ingredient)] = &[('S', STICK), ('T', STRING)];
const SHIELD_KEY: &[(char, Ingredient)] = &[('W', PLANKS), ('I', IRON)];
const FISHING_ROD_KEY: &[(char, Ingredient)] = &[('S', STICK), ('T', STRING)];

/// 基础原版配方集；26.4.1 物品 ID 已对照 `data/779/items.tsv`。
const RECIPE_DEFS: &[RecipeDef] = &[
    // 原木 → 木板（shapeless，8 种原版木材 + `_wood` 变体）
    shapeless("minecraft:oak_planks", &[Ingredient::Item("minecraft:oak_log")], "minecraft:oak_planks", 4),
    shapeless("minecraft:oak_planks_from_wood", &[Ingredient::Item("minecraft:oak_wood")], "minecraft:oak_planks", 4),
    shapeless("minecraft:birch_planks", &[Ingredient::Item("minecraft:birch_log")], "minecraft:birch_planks", 4),
    shapeless("minecraft:birch_planks_from_wood", &[Ingredient::Item("minecraft:birch_wood")], "minecraft:birch_planks", 4),
    shapeless("minecraft:spruce_planks", &[Ingredient::Item("minecraft:spruce_log")], "minecraft:spruce_planks", 4),
    shapeless("minecraft:spruce_planks_from_wood", &[Ingredient::Item("minecraft:spruce_wood")], "minecraft:spruce_planks", 4),
    shapeless("minecraft:jungle_planks", &[Ingredient::Item("minecraft:jungle_log")], "minecraft:jungle_planks", 4),
    shapeless("minecraft:jungle_planks_from_wood", &[Ingredient::Item("minecraft:jungle_wood")], "minecraft:jungle_planks", 4),
    shapeless("minecraft:acacia_planks", &[Ingredient::Item("minecraft:acacia_log")], "minecraft:acacia_planks", 4),
    shapeless("minecraft:acacia_planks_from_wood", &[Ingredient::Item("minecraft:acacia_wood")], "minecraft:acacia_planks", 4),
    shapeless("minecraft:dark_oak_planks", &[Ingredient::Item("minecraft:dark_oak_log")], "minecraft:dark_oak_planks", 4),
    shapeless("minecraft:dark_oak_planks_from_wood", &[Ingredient::Item("minecraft:dark_oak_wood")], "minecraft:dark_oak_planks", 4),
    shapeless("minecraft:mangrove_planks", &[Ingredient::Item("minecraft:mangrove_log")], "minecraft:mangrove_planks", 4),
    shapeless("minecraft:mangrove_planks_from_wood", &[Ingredient::Item("minecraft:mangrove_wood")], "minecraft:mangrove_planks", 4),
    shapeless("minecraft:cherry_planks", &[Ingredient::Item("minecraft:cherry_log")], "minecraft:cherry_planks", 4),
    shapeless("minecraft:cherry_planks_from_wood", &[Ingredient::Item("minecraft:cherry_wood")], "minecraft:cherry_planks", 4),
    shapeless("minecraft:stick_from_bamboo", &[Ingredient::Item("minecraft:bamboo")], "minecraft:stick", 1),
    // 火把（煤/木炭 + 木棍，shapeless）
    shapeless("minecraft:torch", &[COAL, STICK], "minecraft:torch", 4),
    shapeless("minecraft:torch_from_charcoal", &[CHARCOAL, STICK], "minecraft:torch", 4),
    // 2×2 与 3×3 基础方块
    shaped("minecraft:stick", &["P", "P"], P_KEY, "minecraft:stick", 4),
    shaped("minecraft:crafting_table", &["PP", "PP"], P_KEY, "minecraft:crafting_table", 1),
    shaped("minecraft:furnace", &["CCC", "C C", "CCC"], C_KEY, "minecraft:furnace", 1),
    shaped("minecraft:chest", &["PPP", "P P", "PPP"], P_KEY, "minecraft:chest", 1),
    shaped("minecraft:barrel", &["PSP", "P P", "PSP"], BARREL_KEY, "minecraft:barrel", 1),
    shaped("minecraft:oak_sign", &["PPP", "PPP", " S "], OAK_SIGN_KEY, "minecraft:oak_sign", 3),
    // 工具基础配方（木质/石质/铁质）
    shaped("minecraft:wooden_pickaxe", &["PPP", " S ", " S "], PS_KEY, "minecraft:wooden_pickaxe", 1),
    shaped("minecraft:stone_pickaxe", &["CCC", " S ", " S "], CS_KEY, "minecraft:stone_pickaxe", 1),
    shaped("minecraft:iron_pickaxe", &["III", " S ", " S "], IS_KEY, "minecraft:iron_pickaxe", 1),
    shaped("minecraft:wooden_axe", &["PP ", "P S", "  S"], PS_KEY, "minecraft:wooden_axe", 1),
    shaped("minecraft:wooden_axe_mirrored", &[" PP", "S P", "S  "], PS_KEY, "minecraft:wooden_axe", 1),
    shaped("minecraft:stone_axe", &["CC ", "C S", "  S"], CS_KEY, "minecraft:stone_axe", 1),
    shaped("minecraft:iron_axe", &["II ", "I S", "  S"], IS_KEY, "minecraft:iron_axe", 1),
    shaped("minecraft:wooden_shovel", &["P", "S", "S"], PS_KEY, "minecraft:wooden_shovel", 1),
    shaped("minecraft:stone_shovel", &["C", "S", "S"], CS_KEY, "minecraft:stone_shovel", 1),
    shaped("minecraft:iron_shovel", &["I", "S", "S"], IS_KEY, "minecraft:iron_shovel", 1),
    shaped("minecraft:wooden_sword", &["P", "P", "S"], PS_KEY, "minecraft:wooden_sword", 1),
    shaped("minecraft:stone_sword", &["C", "C", "S"], CS_KEY, "minecraft:stone_sword", 1),
    shaped("minecraft:iron_sword", &["I", "I", "S"], IS_KEY, "minecraft:iron_sword", 1),
    shaped("minecraft:golden_pickaxe", &["GGG", " S ", " S "], GS_KEY, "minecraft:golden_pickaxe", 1),
    shaped("minecraft:diamond_pickaxe", &["DDD", " S ", " S "], DS_KEY, "minecraft:diamond_pickaxe", 1),
    shaped("minecraft:stone_axe_mirrored", &[" CC", "S C", "S  "], CS_KEY, "minecraft:stone_axe", 1),
    shaped("minecraft:iron_axe_mirrored", &[" II", "S I", "S  "], IS_KEY, "minecraft:iron_axe", 1),
    shaped("minecraft:golden_axe", &["GG ", "G S", "  S"], GS_KEY, "minecraft:golden_axe", 1),
    shaped("minecraft:golden_axe_mirrored", &[" GG", "S G", "S  "], GS_KEY, "minecraft:golden_axe", 1),
    shaped("minecraft:diamond_axe", &["DD ", "D S", "  S"], DS_KEY, "minecraft:diamond_axe", 1),
    shaped("minecraft:diamond_axe_mirrored", &[" DD", "S D", "S  "], DS_KEY, "minecraft:diamond_axe", 1),
    shaped("minecraft:golden_shovel", &["G", "S", "S"], GS_KEY, "minecraft:golden_shovel", 1),
    shaped("minecraft:diamond_shovel", &["D", "S", "S"], DS_KEY, "minecraft:diamond_shovel", 1),
    shaped("minecraft:golden_sword", &["G", "G", "S"], GS_KEY, "minecraft:golden_sword", 1),
    shaped("minecraft:diamond_sword", &["D", "D", "S"], DS_KEY, "minecraft:diamond_sword", 1),
    // 工具/装备
    shaped("minecraft:shears", &[" I", "I "], &[('I', IRON)], "minecraft:shears", 1),
    shaped("minecraft:bucket", &["I I", " I "], &[('I', IRON)], "minecraft:bucket", 1),
    shapeless("minecraft:flint_and_steel", &[IRON, FLINT], "minecraft:flint_and_steel", 1),
    shaped("minecraft:bow", &[" ST", "S T", " ST"], BOW_KEY, "minecraft:bow", 1),
    shaped("minecraft:shield", &["WIW", "WWW", " W "], SHIELD_KEY, "minecraft:shield", 1),
    shaped("minecraft:fishing_rod", &["  S", " ST", "S T"], FISHING_ROD_KEY, "minecraft:fishing_rod", 1),
    shaped("minecraft:red_bed", &["WWW", "PPP"], BED_KEY, "minecraft:red_bed", 1),
    // 盔甲（皮革/铁/金/钻石）
    shaped("minecraft:leather_helmet", &["MMM", "M M"], LEATHER_ARMOR_KEY, "minecraft:leather_helmet", 1),
    shaped("minecraft:leather_chestplate", &["M M", "MMM", "MMM"], LEATHER_ARMOR_KEY, "minecraft:leather_chestplate", 1),
    shaped("minecraft:leather_leggings", &["MMM", "M M", "M M"], LEATHER_ARMOR_KEY, "minecraft:leather_leggings", 1),
    shaped("minecraft:leather_boots", &["M M", "M M"], LEATHER_ARMOR_KEY, "minecraft:leather_boots", 1),
    shaped("minecraft:iron_helmet", &["MMM", "M M"], IRON_ARMOR_KEY, "minecraft:iron_helmet", 1),
    shaped("minecraft:iron_chestplate", &["M M", "MMM", "MMM"], IRON_ARMOR_KEY, "minecraft:iron_chestplate", 1),
    shaped("minecraft:iron_leggings", &["MMM", "M M", "M M"], IRON_ARMOR_KEY, "minecraft:iron_leggings", 1),
    shaped("minecraft:iron_boots", &["M M", "M M"], IRON_ARMOR_KEY, "minecraft:iron_boots", 1),
    shaped("minecraft:golden_helmet", &["MMM", "M M"], GOLD_ARMOR_KEY, "minecraft:golden_helmet", 1),
    shaped("minecraft:golden_chestplate", &["M M", "MMM", "MMM"], GOLD_ARMOR_KEY, "minecraft:golden_chestplate", 1),
    shaped("minecraft:golden_leggings", &["MMM", "M M", "M M"], GOLD_ARMOR_KEY, "minecraft:golden_leggings", 1),
    shaped("minecraft:golden_boots", &["M M", "M M"], GOLD_ARMOR_KEY, "minecraft:golden_boots", 1),
    shaped("minecraft:diamond_helmet", &["MMM", "M M"], DIAMOND_ARMOR_KEY, "minecraft:diamond_helmet", 1),
    shaped("minecraft:diamond_chestplate", &["M M", "MMM", "MMM"], DIAMOND_ARMOR_KEY, "minecraft:diamond_chestplate", 1),
    shaped("minecraft:diamond_leggings", &["MMM", "M M", "M M"], DIAMOND_ARMOR_KEY, "minecraft:diamond_leggings", 1),
    shaped("minecraft:diamond_boots", &["M M", "M M"], DIAMOND_ARMOR_KEY, "minecraft:diamond_boots", 1),
];

#[derive(Debug, Clone)]
struct Recipe {
    id: &'static str,
    width: usize,
    height: usize,
    /// 行优先，长度 `width * height`；`None` 为空位。
    ingredients: Vec<Option<Ingredient>>,
    shapeless: Vec<Ingredient>,
    output: ItemStack,
}

impl Recipe {
    fn matches(&self, grid: &[ItemStack], width: usize, height: usize) -> bool {
        if grid.len() < width * height {
            return false;
        }
        if !self.shapeless.is_empty() {
            let mut available: Vec<&str> = grid
                .iter()
                .take(width * height)
                .filter(|stack| !stack.is_empty())
                .map(|stack| item_name(Registry::get(), stack.item))
                .collect();
            if available.len() != self.shapeless.len() {
                return false;
            }
            for ingredient in &self.shapeless {
                let Some(pos) = available.iter().position(|name| ingredient.matches(name)) else {
                    return false;
                };
                available.remove(pos);
            }
            return true;
        }
        for y_offset in 0..=height.saturating_sub(self.height) {
            for x_offset in 0..=width.saturating_sub(self.width) {
                if self.matches_shaped_at(grid, width, height, x_offset, y_offset) {
                    return true;
                }
            }
        }
        false
    }

    fn matches_shaped_at(
        &self,
        grid: &[ItemStack],
        grid_width: usize,
        grid_height: usize,
        x_offset: usize,
        y_offset: usize,
    ) -> bool {
        for y in 0..grid_height {
            for x in 0..grid_width {
                let filled = !grid[y * grid_width + x].is_empty();
                let ingredient = y
                    .checked_sub(y_offset)
                    .filter(|ry| *ry < self.height)
                    .zip(x.checked_sub(x_offset).filter(|rx| *rx < self.width))
                    .and_then(|(ry, rx)| self.ingredients.get(ry * self.width + rx))
                    .copied()
                    .flatten();
                match (filled, ingredient) {
                    (false, None) => {}
                    (true, Some(ingredient)) => {
                        let name = item_name(Registry::get(), grid[y * grid_width + x].item);
                        if !ingredient.matches(name) {
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
        }
        true
    }
}

#[derive(Debug, Clone)]
pub struct MatchedCraftingRecipe {
    pub id: &'static str,
    pub output: ItemStack,
}

#[derive(Debug, Default)]
pub(crate) struct RecipeRegistry {
    recipes: Vec<Recipe>,
}

impl RecipeRegistry {
    fn match_grid(
        &self,
        grid: &[ItemStack],
        width: usize,
        height: usize,
    ) -> Option<MatchedCraftingRecipe> {
        self.recipes
            .iter()
            .find(|recipe| {
                recipe.width <= width
                    && recipe.height <= height
                    && recipe.matches(grid, width, height)
            })
            .map(|recipe| MatchedCraftingRecipe {
                id: recipe.id,
                output: recipe.output.clone(),
            })
    }
}

pub(crate) fn recipe_registry() -> &'static RecipeRegistry {
    static REGISTRY: OnceLock<RecipeRegistry> = OnceLock::new();
    REGISTRY.get_or_init(build_recipes)
}

fn build_recipes() -> RecipeRegistry {
    let registry = Registry::get();
    let mut recipes = Vec::with_capacity(RECIPE_DEFS.len());
    for def in RECIPE_DEFS {
        let Some(output_id) = registry.item_id(def.output) else {
            continue;
        };
        if !def.pattern.is_empty() {
            let height = def.pattern.len();
            let width = def.pattern[0].chars().count();
            if height == 0 || height > 3 || width == 0 || width > 3 {
                continue;
            }
            if def.pattern.iter().any(|row| row.chars().count() != width) {
                continue;
            }
            let mut ingredients = Vec::with_capacity(width * height);
            let mut valid = true;
            for row in def.pattern {
                for ch in row.chars() {
                    if ch == ' ' {
                        ingredients.push(None);
                        continue;
                    }
                    let Some((_, ingredient)) = def.key.iter().find(|(k, _)| *k == ch) else {
                        valid = false;
                        break;
                    };
                    if !ingredient_available(registry, *ingredient) {
                        valid = false;
                        break;
                    }
                    ingredients.push(Some(*ingredient));
                }
                if !valid {
                    break;
                }
            }
            if !valid {
                continue;
            }
            recipes.push(Recipe {
                id: def.id,
                width,
                height,
                ingredients,
                shapeless: Vec::new(),
                output: ItemStack::new(output_id, def.count.max(1)),
            });
        } else {
            if def.ingredients.is_empty() || def.ingredients.len() > 9 {
                continue;
            }
            if !def.ingredients.iter().all(|i| ingredient_available(registry, *i)) {
                continue;
            }
            recipes.push(Recipe {
                id: def.id,
                width: 1,
                height: 1,
                ingredients: Vec::new(),
                shapeless: def.ingredients.to_vec(),
                output: ItemStack::new(output_id, def.count.max(1)),
            });
        }
    }
    RecipeRegistry { recipes }
}

fn ingredient_available(registry: &Registry, ingredient: Ingredient) -> bool {
    match ingredient {
        Ingredient::Item(name) => registry.item_id(name).is_some(),
        Ingredient::Tag(_) => (0..registry.item_count())
            .any(|id| ingredient.matches(item_name(registry, id as u32))),
    }
}

fn item_name(registry: &Registry, item_id: u32) -> &'static str {
    registry
        .item(item_id)
        .map(|info| info.name)
        .unwrap_or("minecraft:air")
}

/// 2×2 背包 / 3×3 工作台合成网格及其当前结果槽。
#[derive(Debug, Clone)]
pub struct CraftingGrid {
    pub width: usize,
    pub height: usize,
    pub slots: Vec<ItemStack>,
    pub result: ItemStack,
    pub recipe_id: Option<&'static str>,
}

impl CraftingGrid {
    pub fn new(width: usize, height: usize) -> Self {
        let mut grid = Self {
            width,
            height,
            slots: vec![ItemStack::empty(); width * height],
            result: ItemStack::empty(),
            recipe_id: None,
        };
        grid.recompute();
        grid
    }

    pub fn slot_count(&self) -> usize {
        self.width * self.height
    }

    pub fn set_slot(&mut self, index: usize, stack: ItemStack) -> bool {
        if index >= self.slot_count() {
            return false;
        }
        self.slots[index] = stack.normalized();
        self.recompute();
        true
    }

    pub fn slot(&self, index: usize) -> ItemStack {
        self.slots.get(index).cloned().unwrap_or_else(ItemStack::empty)
    }

    pub fn recompute(&mut self) {
        match recipe_registry().match_grid(&self.slots, self.width, self.height) {
            Some(matched) => {
                self.result = matched.output;
                self.recipe_id = Some(matched.id);
            }
            None => {
                self.result = ItemStack::empty();
                self.recipe_id = None;
            }
        }
    }

    /// 从结果槽取一次合成产物：先确认背包能完整放下，再消耗每格 1 件，失败不改动网格。
    pub fn take_result(&mut self, inventory: &mut Inventory) -> Option<ItemStack> {
        // `slots` 是公开字段，直接改写后可能未同步结果槽；取产物前按当前网格重算一次。
        self.recompute();
        let result = self.result.clone();
        if result.is_empty() || !can_add_stack(inventory, &result) {
            return None;
        }
        for slot in &mut self.slots {
            if slot.is_empty() {
                continue;
            }
            slot.count -= 1;
            if slot.count <= 0 {
                *slot = ItemStack::empty();
            }
        }
        let _ = inventory.add_stack(result.clone());
        self.recompute();
        Some(result)
    }

    /// Shift 连点：在配方不变且背包有空间时重复合成，返回产物列表。
    pub fn take_result_batch(&mut self, inventory: &mut Inventory, max: usize) -> Vec<ItemStack> {
        let mut out = Vec::new();
        if self.result.is_empty() {
            return out;
        }
        let first_item = self.result.item;
        let recipe = self.recipe_id;
        for _ in 0..max.min(64) {
            if self.recipe_id != recipe || self.result.item != first_item {
                break;
            }
            let Some(crafted) = self.take_result(inventory) else {
                break;
            };
            out.push(crafted);
        }
        out
    }
}

/// 模拟背包合并与空槽分配，判定 `stack` 是否能完整放入（用于失败回滚保护）。
pub fn can_add_stack(inventory: &Inventory, stack: &ItemStack) -> bool {
    let mut remaining = stack.count;
    if stack.is_empty() {
        return true;
    }
    for slot in &inventory.slots {
        if remaining <= 0 {
            return true;
        }
        if same_kind(slot, stack) && slot.count < crate::player::MAX_STACK {
            remaining -= (crate::player::MAX_STACK - slot.count).min(remaining);
        }
    }
    for slot in &inventory.slots {
        if remaining <= 0 {
            return true;
        }
        if slot.is_empty() {
            remaining -= crate::player::MAX_STACK.min(remaining);
        }
    }
    remaining <= 0
}

fn same_kind(a: &ItemStack, b: &ItemStack) -> bool {
    a.item == b.item
        && a.name == b.name
        && a.lore == b.lore
        && a.enchantments == b.enchantments
        && a.custom_model_data == b.custom_model_data
        && a.damage == b.damage
}

/// 对任意网格直接做配方匹配（供菜单与事件桥查询）。
pub fn match_grid(grid: &[ItemStack], width: usize, height: usize) -> Option<MatchedCraftingRecipe> {
    recipe_registry().match_grid(grid, width, height)
}

/// `ClientboundOpenScreenPacket`：合成菜单。
pub fn crafting_open_frames(window_id: i32, title: &str) -> Vec<(&'static str, Vec<u8>)> {
    vec![(
        PACKET_OPEN_SCREEN,
        open_screen_payload(window_id, CRAFTING_MENU_TYPE, title),
    )]
}

/// 玩家背包 46 槽内容（0 结果、1..4 2×2 合成格、5..8 护甲、9..35 主背包、36..44 快捷栏、45 副手）。
pub fn inventory_crafting_content_payload(grid: &CraftingGrid, inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 46];
    slots[0] = grid.result.clone();
    for i in 0..grid.slot_count().min(4) {
        slots[1 + i] = grid.slot(i);
    }
    for i in 0..27 {
        slots[9 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[36 + i] = inventory.get(i);
    }
    container_set_content_window_payload(0, 0, &slots, &empty)
}

/// 3×3 工作台 46 槽内容（0 结果、1..9 网格、10..36 主背包、37..45 快捷栏）。
pub fn table_crafting_content_payload(grid: &CraftingGrid, inventory: &Inventory) -> Vec<u8> {
    let empty = ItemStack::empty();
    let mut slots = vec![empty.clone(); 46];
    slots[0] = grid.result.clone();
    for i in 0..grid.slot_count().min(9) {
        slots[1 + i] = grid.slot(i);
    }
    for i in 0..27 {
        slots[10 + i] = inventory.get(9 + i);
    }
    for i in 0..9 {
        slots[37 + i] = inventory.get(i);
    }
    container_set_content_window_payload(CRAFTING_TABLE_WINDOW_ID, 0, &slots, &empty)
}

/// 3×3 工作台点击槽位 → 玩家背包索引（0..35）。
pub fn table_slot_to_inventory(slot: i16) -> Option<usize> {
    match slot {
        10..=36 => Some((slot - 10) as usize + 9),
        37..=45 => Some((slot - 37) as usize),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_tool_armor_and_utility_recipes_match() {
        let r = Registry::get();
        let stack = |name: &str| ItemStack::new(r.item_id(name).unwrap(), 1);

        let mut sword = CraftingGrid::new(3, 3);
        sword.set_slot(0, stack("minecraft:diamond"));
        sword.set_slot(3, stack("minecraft:diamond"));
        sword.set_slot(6, stack("minecraft:stick"));
        assert_eq!(
            match_grid(&sword.slots, 3, 3).unwrap().output.item,
            r.item_id("minecraft:diamond_sword").unwrap()
        );

        let mut bed = CraftingGrid::new(3, 3);
        for col in 0..3 {
            bed.set_slot(col, stack("minecraft:white_wool"));
            bed.set_slot(3 + col, stack("minecraft:oak_planks"));
        }
        assert_eq!(
            match_grid(&bed.slots, 3, 3).unwrap().output.item,
            r.item_id("minecraft:red_bed").unwrap()
        );

        let mut bow = CraftingGrid::new(3, 3);
        for index in [1, 3, 7] {
            bow.set_slot(index, stack("minecraft:stick"));
        }
        for index in [2, 5, 8] {
            bow.set_slot(index, stack("minecraft:string"));
        }
        assert_eq!(
            match_grid(&bow.slots, 3, 3).unwrap().output.item,
            r.item_id("minecraft:bow").unwrap()
        );

        let mut helmet = CraftingGrid::new(3, 3);
        for index in [0, 1, 2, 3, 5] {
            helmet.set_slot(index, stack("minecraft:iron_ingot"));
        }
        assert_eq!(
            match_grid(&helmet.slots, 3, 3).unwrap().output.item,
            r.item_id("minecraft:iron_helmet").unwrap()
        );

        let mut bucket = CraftingGrid::new(3, 3);
        for index in [0, 2, 4] {
            bucket.set_slot(index, stack("minecraft:iron_ingot"));
        }
        assert_eq!(
            match_grid(&bucket.slots, 3, 3).unwrap().output.item,
            r.item_id("minecraft:bucket").unwrap()
        );
    }

    #[test]
    fn all_recipe_definitions_resolve_against_779_registry() {
        let registry = Registry::get();
        assert!(recipe_registry().recipes.len() >= 30);
        for def in RECIPE_DEFS {
            assert!(
                registry.item_id(def.output).is_some(),
                "unknown recipe output {}",
                def.output
            );
            let ingredients = if def.pattern.is_empty() {
                def.ingredients.to_vec()
            } else {
                def.key.iter().map(|(_, i)| *i).collect()
            };
            for ingredient in ingredients {
                assert!(
                    ingredient_available(registry, ingredient),
                    "unavailable ingredient {ingredient:?} in {}",
                    def.id
                );
            }
        }
    }
}
