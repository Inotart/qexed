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
    PACKET_OPEN_SCREEN, container_set_content_window_payload, open_screen_payload, write_string,
    write_varint,
};
use crate::player::{Inventory, ItemStack};
use crate::registry::Registry;

/// 3×3 工作台菜单窗口 ID（与 2 号配置箱子菜单、0 号玩家背包不冲突）。
pub const CRAFTING_TABLE_WINDOW_ID: i32 = 21;
/// 26.4.1 `minecraft:crafting` 菜单注册表 ID。
pub const CRAFTING_MENU_TYPE: i32 = 13;

/// 779 Play Serverbound `minecraft:place_recipe`（配方书点击填充网格）。
pub const SERVERBOUND_PLACE_RECIPE: i32 = 39;
/// 779 `ClientboundUpdateRecipesPacket`：itemSets 与切石机配方集。
pub const PACKET_UPDATE_RECIPES: &str = "minecraft:update_recipes";
/// 779 `ClientboundRecipeBookSettingsPacket`：配方书四组开关。
pub const PACKET_RECIPE_BOOK_SETTINGS: &str = "minecraft:recipe_book_settings";
/// 779 `ClientboundRecipeBookAddPacket`：配方书条目（26.4.1 的配方声明包）。
pub const PACKET_RECIPE_BOOK_ADD: &str = "minecraft:recipe_book_add";

// 26.4.1 `Registries.RECIPE_DISPLAY` 顺序（official/26.4.1.json）。
const RECIPE_DISPLAY_SHAPELESS: i32 = 0;
const RECIPE_DISPLAY_SHAPED: i32 = 1;
const RECIPE_DISPLAY_FURNACE: i32 = 2;

// 26.4.1 `Registries.RECIPE_BOOK_CATEGORY` 顺序（official/26.4.1.json）。
const CATEGORY_CRAFTING_BUILDING_BLOCKS: i32 = 0;
const CATEGORY_CRAFTING_REDSTONE: i32 = 1;
const CATEGORY_CRAFTING_EQUIPMENT: i32 = 2;
const CATEGORY_CRAFTING_MISC: i32 = 3;
const CATEGORY_FURNACE_FOOD: i32 = 4;
const CATEGORY_FURNACE_BLOCKS: i32 = 5;
const CATEGORY_FURNACE_MISC: i32 = 6;

// 26.4.1 `Registries.SLOT_DISPLAY` 顺序（official/26.4.1.json）。
const SLOT_DISPLAY_EMPTY: i32 = 0;
const SLOT_DISPLAY_ANY_FUEL: i32 = 1;
const SLOT_DISPLAY_ITEM: i32 = 4;
const SLOT_DISPLAY_ITEM_STACK: i32 = 5;
const SLOT_DISPLAY_TAG: i32 = 6;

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

/// 配方书条目测试/桥接用的配方 ID 查询。
pub fn recipe_id_at(index: usize) -> Option<&'static str> {
    recipe_registry().recipes.get(index).map(|r| r.id)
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

/// 配方书条目索引到实际配方表的映射；索引与 26.4.1 `RecipeDisplayId.index` 一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecipeBookEntry {
    Crafting(usize),
    Smelting(usize),
}

/// 与 [`declare_recipes_payload`] 完全一致的配方书条目顺序。
pub fn recipe_book_entries() -> Vec<RecipeBookEntry> {
    let crafting = recipe_registry().recipes.len();
    let smelting = crate::furnace::smelting_recipes().len();
    (0..crafting)
        .map(RecipeBookEntry::Crafting)
        .chain((0..smelting).map(RecipeBookEntry::Smelting))
        .collect()
}

/// 配方书点击填充工作台/背包网格时使用的原料布局：
/// shaped 为 `(width, height, 行优先 Option<Ingredient>)`；
/// shapeless 为 `(1, 1, 原料列表)`，调用方按序填入网格前 N 格。
pub fn recipe_book_ingredients(
    entry: RecipeBookEntry,
) -> Option<(usize, usize, Vec<Option<Ingredient>>)> {
    match entry {
        RecipeBookEntry::Crafting(idx) => {
            let recipe = recipe_registry().recipes.get(idx)?;
            if recipe.shapeless.is_empty() {
                Some((recipe.width, recipe.height, recipe.ingredients.clone()))
            } else {
                Some((
                    1,
                    1,
                    recipe.shapeless.iter().copied().map(Some).collect(),
                ))
            }
        }
        RecipeBookEntry::Smelting(_) => None,
    }
}

/// 配方书点击填充熔炉输入槽时使用的输入物品名。
pub fn recipe_book_smelting_input(entry: RecipeBookEntry) -> Option<&'static str> {
    match entry {
        RecipeBookEntry::Smelting(idx) => {
            crate::furnace::smelting_recipes().get(idx).map(|r| r.input)
        }
        RecipeBookEntry::Crafting(_) => None,
    }
}

fn tag_display_name(tag: IngredientTag) -> Option<&'static str> {
    match tag {
        IngredientTag::Planks => Some("minecraft:planks"),
        IngredientTag::Logs => Some("minecraft:logs"),
        IngredientTag::WoodenSlabs => Some("minecraft:wooden_slabs"),
        IngredientTag::Wool => Some("minecraft:wool"),
        IngredientTag::Cobblestone => None,
    }
}

/// `ByteBufCodecs.holderSet(Registries.ITEM)`：0 + Identifier 表示标签，
/// `size + 1` + `size` 个 VarInt 物品注册表 ID 表示直接列表。
fn write_holder_set(out: &mut Vec<u8>, registry: &Registry, ingredient: Ingredient) {
    match ingredient {
        Ingredient::Tag(tag) => {
            if let Some(name) = tag_display_name(tag) {
                write_varint(out, 0);
                write_string(out, name);
            } else {
                write_item_holder_set(
                    out,
                    ["minecraft:cobblestone", "minecraft:cobbled_deepslate"]
                        .into_iter()
                        .filter_map(|name| registry.item_id(name)),
                );
            }
        }
        Ingredient::Item(name) => {
            write_item_holder_set(out, registry.item_id(name));
        }
    }
}

fn write_item_holder_set(out: &mut Vec<u8>, ids: impl IntoIterator<Item = u32>) {
    let mut ids: Vec<u32> = ids.into_iter().collect();
    ids.sort_unstable();
    ids.dedup();
    write_varint(out, ids.len() as i32 + 1);
    for id in ids {
        write_varint(out, id as i32);
    }
}

/// 26.4.1 `SlotDisplay.STREAM_CODEC`：registry id + 对应载荷。
fn write_slot_display(out: &mut Vec<u8>, registry: &Registry, ingredient: Option<Ingredient>) {
    let Some(ingredient) = ingredient else {
        write_varint(out, SLOT_DISPLAY_EMPTY);
        return;
    };
    match ingredient {
        Ingredient::Item(name) => {
            if let Some(id) = registry.item_id(name) {
                write_varint(out, SLOT_DISPLAY_ITEM);
                write_varint(out, id as i32);
            } else {
                write_varint(out, SLOT_DISPLAY_EMPTY);
            }
        }
        Ingredient::Tag(tag) => {
            write_varint(out, SLOT_DISPLAY_TAG);
            if let Some(name) = tag_display_name(tag) {
                write_varint(out, 0);
                write_string(out, name);
            } else {
                write_item_holder_set(
                    out,
                    ["minecraft:cobblestone", "minecraft:cobbled_deepslate"]
                        .into_iter()
                        .filter_map(|name| registry.item_id(name)),
                );
            }
        }
    }
}

/// `SlotDisplay$ItemStackSlotDisplay`：item(VarInt) + count(VarInt) + 空 `DataComponentPatch`（两个 0）。
fn write_slot_display_item_stack(out: &mut Vec<u8>, item_id: u32, count: i32) {
    write_varint(out, SLOT_DISPLAY_ITEM_STACK);
    write_varint(out, item_id as i32);
    write_varint(out, count.max(1));
    write_varint(out, 0);
    write_varint(out, 0);
}

fn write_crafting_station(out: &mut Vec<u8>, registry: &Registry, width: usize, height: usize) {
    if (width >= 3 || height >= 3)
        && let Some(id) = registry.item_id("minecraft:crafting_table")
    {
        write_varint(out, SLOT_DISPLAY_ITEM);
        write_varint(out, id as i32);
        return;
    }
    write_varint(out, SLOT_DISPLAY_EMPTY);
}

fn crafting_category(output: &str) -> i32 {
    let short = output.strip_prefix("minecraft:").unwrap_or(output);
    if short.contains("pickaxe")
        || short.contains("axe")
        || short.contains("shovel")
        || short.contains("sword")
        || short.contains("helmet")
        || short.contains("chestplate")
        || short.contains("leggings")
        || short.contains("boots")
        || matches!(short, "bow" | "shield" | "fishing_rod" | "shears" | "bucket" | "flint_and_steel")
    {
        CATEGORY_CRAFTING_EQUIPMENT
    } else if short.contains("redstone") || short == "repeater" || short == "comparator" {
        CATEGORY_CRAFTING_REDSTONE
    } else if short.ends_with("_planks") || short == "furnace" || short.contains("stone") {
        CATEGORY_CRAFTING_BUILDING_BLOCKS
    } else {
        CATEGORY_CRAFTING_MISC
    }
}

fn smelting_category(output: &str) -> i32 {
    let short = output.strip_prefix("minecraft:").unwrap_or(output);
    if short.starts_with("cooked_")
        || short == "baked_potato"
        || short == "dried_kelp"
        || short == "popped_chorus_fruit"
    {
        CATEGORY_FURNACE_FOOD
    } else if short == "charcoal"
        || short.ends_with("_ingot")
        || short == "glass"
        || short == "stone"
        || short == "deepslate"
        || short == "brick"
        || short == "terracotta"
        || short == "nether_brick"
        || short == "smooth_stone"
        || short == "smooth_sandstone"
        || short == "smooth_red_sandstone"
        || short == "cracked_stone_bricks"
        || short == "cracked_nether_bricks"
        || short == "smooth_basalt"
        || short == "sponge"
    {
        CATEGORY_FURNACE_BLOCKS
    } else {
        CATEGORY_FURNACE_MISC
    }
}

/// `RecipeDisplayEntry.STREAM_CODEC`：
/// `RecipeDisplayId(VarInt)` + `RecipeDisplay(registry id + payload)` +
/// `OptionalInt group(ByteBufCodecs.OPTIONAL_VAR_INT: 空=0, 有值=value+1)` + `RecipeBookCategory(VarInt)` +
/// `Optional<List<Ingredient>> craftingRequirements(bool + list)`。
fn write_recipe_display_entry(
    out: &mut Vec<u8>,
    index: i32,
    category: i32,
    requirements: &[Ingredient],
    write_display: impl FnOnce(&mut Vec<u8>),
) {
    write_varint(out, index);
    write_display(out);
    write_varint(out, 0); // OPTIONAL_VAR_INT 空值=0（官方 26.4.1 ByteBufCodecs 映射）
    write_varint(out, category);
    out.push(1); // craftingRequirements: Optional.present()
    let mut seen: Vec<Ingredient> = Vec::new();
    for ingredient in requirements {
        if !seen.contains(ingredient) {
            seen.push(*ingredient);
        }
    }
    write_varint(out, seen.len() as i32);
    let registry = Registry::get();
    for ingredient in seen {
        write_holder_set(out, registry, ingredient);
    }
    out.push(0); // ClientboundRecipeBookAddPacket.Entry.flags: byte（0=无 notification/highlight）
}

/// `ClientboundRecipeBookAddPacket`（779 id 76）：26.4.1 配方书声明包。
///
/// 26.4.1 已不再使用旧版 `ClientboundDeclareRecipesPacket` 的 registry holder + Ingredient
/// 布局，而是由 `recipe_book_add` 下发 `RecipeDisplayEntry` 列表（`replace=true`）；
/// 每条包含 `RecipeDisplay`（shaped/shapeless/furnace）、分类与 `craftingRequirements`，
/// 使客户端配方书既能显示配方也能在玩家背包里点击填充/高亮可合成配方。
pub fn declare_recipes_payload() -> Vec<u8> {
    let registry = Registry::get();
    let mut out = Vec::new();
    let entries = recipe_book_entries();
    write_varint(&mut out, entries.len() as i32); // List<Entry>
    for (index, entry) in entries.iter().enumerate() {
        match *entry {
            RecipeBookEntry::Crafting(idx) => {
                let Some(recipe) = recipe_registry().recipes.get(idx) else {
                    continue;
                };
                let requirements: Vec<Ingredient> = if recipe.shapeless.is_empty() {
                    recipe
                        .ingredients
                        .iter()
                        .copied()
                        .flatten()
                        .collect()
                } else {
                    recipe.shapeless.clone()
                };
                let output_id = recipe.output.item;
                let output_count = recipe.output.count;
                let category = crafting_category(item_name(registry, output_id));
                let width = recipe.width;
                let height = recipe.height;
                let shaped = recipe.shapeless.is_empty();
                let ingredients = recipe.ingredients.clone();
                let shapeless = recipe.shapeless.clone();
                write_recipe_display_entry(
                    &mut out,
                    index as i32,
                    category,
                    &requirements,
                    |out| {
                        if shaped {
                            write_varint(out, RECIPE_DISPLAY_SHAPED);
                            write_varint(out, width as i32);
                            write_varint(out, height as i32);
                            write_varint(out, ingredients.len() as i32);
                            for ingredient in &ingredients {
                                write_slot_display(out, registry, *ingredient);
                            }
                        } else {
                            write_varint(out, RECIPE_DISPLAY_SHAPELESS);
                            write_varint(out, shapeless.len() as i32);
                            for ingredient in &shapeless {
                                write_slot_display(out, registry, Some(*ingredient));
                            }
                        }
                        write_slot_display_item_stack(out, output_id, output_count);
                        write_crafting_station(out, registry, width, height);
                    },
                );
            }
            RecipeBookEntry::Smelting(idx) => {
                let Some(recipe) = crate::furnace::smelting_recipes().get(idx) else {
                    continue;
                };
                let input_name = recipe.input;
                let output = recipe.output;
                let count = recipe.count;
                let cook_time = recipe.cook_time;
                let experience = recipe.experience;
                let category = smelting_category(output);
                let input_ingredient = Ingredient::Item(input_name);
                write_recipe_display_entry(
                    &mut out,
                    index as i32,
                    category,
                    &[input_ingredient],
                    |out| {
                        write_varint(out, RECIPE_DISPLAY_FURNACE);
                        write_slot_display(out, registry, Some(input_ingredient));
                        write_varint(out, SLOT_DISPLAY_ANY_FUEL);
                        write_slot_display_item_stack(out, recipe.output_id, count);
                        if let Some(id) = registry.item_id("minecraft:furnace") {
                            write_varint(out, SLOT_DISPLAY_ITEM);
                            write_varint(out, id as i32);
                        } else {
                            write_varint(out, SLOT_DISPLAY_EMPTY);
                        }
                        write_varint(out, cook_time);
                        out.extend_from_slice(&experience.to_be_bytes());
                    },
                );
            }
        }
    }
    out.push(1); // replace = true
    out
}

/// `ClientboundUpdateRecipesPacket`（779 id 137）：空 itemSets + 空切石机配方集。
pub fn update_recipes_payload() -> Vec<u8> {
    vec![0, 0]
}

/// `ClientboundRecipeBookSettingsPacket`（779 id 78）：4 组 `TypeSettings(open, filtering)` 全默认 false。
pub fn recipe_book_settings_payload() -> Vec<u8> {
    vec![0; 8]
}

/// 入服时一次性下发配方书所需的全部 779 帧。
pub fn declare_recipes_frames() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        (PACKET_UPDATE_RECIPES, update_recipes_payload()),
        (PACKET_RECIPE_BOOK_SETTINGS, recipe_book_settings_payload()),
        (PACKET_RECIPE_BOOK_ADD, declare_recipes_payload()),
    ]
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

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum DecodedSlot {
        Empty,
        AnyFuel,
        Item(u32),
        ItemStack(u32, i32),
        Tag(String),
        HolderSet(Vec<u32>),
    }

    fn decode_slot_display(payload: &[u8], pos: &mut usize) -> DecodedSlot {
        let kind = crate::codec::read_varint(payload, pos).unwrap();
        match kind {
            SLOT_DISPLAY_EMPTY => DecodedSlot::Empty,
            SLOT_DISPLAY_ANY_FUEL => DecodedSlot::AnyFuel,
            SLOT_DISPLAY_ITEM => {
                DecodedSlot::Item(crate::codec::read_varint(payload, pos).unwrap() as u32)
            }
            SLOT_DISPLAY_ITEM_STACK => {
                let item = crate::codec::read_varint(payload, pos).unwrap() as u32;
                let count = crate::codec::read_varint(payload, pos).unwrap();
                assert_eq!(crate::codec::read_varint(payload, pos), Some(0)); // added components
                assert_eq!(crate::codec::read_varint(payload, pos), Some(0)); // removed components
                DecodedSlot::ItemStack(item, count)
            }
            SLOT_DISPLAY_TAG => decode_holder_set(payload, pos),
            other => panic!("unexpected SlotDisplay registry id {other}"),
        }
    }

    fn decode_holder_set(payload: &[u8], pos: &mut usize) -> DecodedSlot {
        let tagged = crate::codec::read_varint(payload, pos).unwrap();
        if tagged == 0 {
            let tag = crate::codec::read_string(payload, pos).unwrap();
            DecodedSlot::Tag(tag)
        } else {
            let mut ids = Vec::new();
            for _ in 0..(tagged - 1) {
                ids.push(crate::codec::read_varint(payload, pos).unwrap() as u32);
            }
            DecodedSlot::HolderSet(ids)
        }
    }

    #[derive(Debug)]
    struct DecodedEntry {
        index: i32,
        display_kind: i32,
        width: i32,
        height: i32,
        ingredients: Vec<DecodedSlot>,
        result: DecodedSlot,
        station: DecodedSlot,
        group: i32,
        category: i32,
        requirements: Vec<DecodedSlot>,
        duration: Option<i32>,
        experience: Option<f32>,
    }

    fn decode_recipe_book_add(payload: &[u8]) -> Vec<DecodedEntry> {
        let mut pos = 0;
        let count = crate::codec::read_varint(payload, &mut pos).unwrap();
        let mut entries = Vec::new();
        for (entry_idx, _raw) in (0..count).enumerate() {
            let index = crate::codec::read_varint(payload, &mut pos).unwrap();
            let display_kind = crate::codec::read_varint(payload, &mut pos).unwrap();
            let (width, height, ingredients, result, station, duration, experience) = match display_kind {
                RECIPE_DISPLAY_SHAPED => {
                    let width = crate::codec::read_varint(payload, &mut pos).unwrap();
                    let height = crate::codec::read_varint(payload, &mut pos).unwrap();
                    let n = crate::codec::read_varint(payload, &mut pos).unwrap();
                    assert_eq!(n, width * height);
                    let ingredients = (0..n)
                        .map(|_| decode_slot_display(payload, &mut pos))
                        .collect();
                    let result = decode_slot_display(payload, &mut pos);
                    let station = decode_slot_display(payload, &mut pos);
                    (width, height, ingredients, result, station, None, None)
                }
                RECIPE_DISPLAY_SHAPELESS => {
                    let n = crate::codec::read_varint(payload, &mut pos).unwrap();
                    let ingredients = (0..n)
                        .map(|_| decode_slot_display(payload, &mut pos))
                        .collect();
                    let result = decode_slot_display(payload, &mut pos);
                    let station = decode_slot_display(payload, &mut pos);
                    (1, 1, ingredients, result, station, None, None)
                }
                RECIPE_DISPLAY_FURNACE => {
                    let ingredient = decode_slot_display(payload, &mut pos);
                    let fuel = decode_slot_display(payload, &mut pos);
                    assert_eq!(fuel, DecodedSlot::AnyFuel);
                    let result = decode_slot_display(payload, &mut pos);
                    let station = decode_slot_display(payload, &mut pos);
                    let duration = crate::codec::read_varint(payload, &mut pos).unwrap();
                    let experience = f32::from_be_bytes([
                        payload[pos],
                        payload[pos + 1],
                        payload[pos + 2],
                        payload[pos + 3],
                    ]);
                    pos += 4;
                    (1, 1, vec![ingredient], result, station, Some(duration), Some(experience))
                }
                other => panic!("unexpected RecipeDisplay registry id {other}"),
            };
            let group = crate::codec::read_varint(payload, &mut pos).unwrap();
            let category = crate::codec::read_varint(payload, &mut pos).unwrap();
            let present = payload[pos];
            pos += 1;
            assert_eq!(
                present, 1,
                "craftingRequirements must be present at entry={entry_idx}/{count} index={index} pos={pos}, group={group}, category={category}, ctx={:02x?}",
                &payload[pos.saturating_sub(16)..(pos + 8).min(payload.len())]
            );
            let req_count = crate::codec::read_varint(payload, &mut pos).unwrap();
            let requirements = (0..req_count)
                .map(|_| decode_holder_set(payload, &mut pos))
                .collect();
            assert_eq!(payload[pos], 0, "entry flags must be 0");
            pos += 1;
            entries.push(DecodedEntry {
                index,
                display_kind,
                width,
                height,
                ingredients,
                result,
                station,
                group,
                category,
                requirements,
                duration,
                experience,
            });
        }
        assert_eq!(payload[pos], 1, "replace flag must be true");
        assert_eq!(pos + 1, payload.len());
        entries
    }

    #[test]
    fn declare_recipes_frames_follow_vanilla_26_4_1_recipe_book_wire_layout() {
        use qexed_network::{Direction, Stage};
        use qexed_packet_id_table::protocol_id_of_packet;

        let frames = declare_recipes_frames();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].0, PACKET_UPDATE_RECIPES);
        assert_eq!(frames[1].0, PACKET_RECIPE_BOOK_SETTINGS);
        assert_eq!(frames[2].0, PACKET_RECIPE_BOOK_ADD);
        assert_eq!(
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, PACKET_UPDATE_RECIPES),
            Some(137)
        );
        assert_eq!(
            protocol_id_of_packet(
                779,
                Stage::Play,
                Direction::Clientbound,
                PACKET_RECIPE_BOOK_SETTINGS
            ),
            Some(78)
        );
        assert_eq!(
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, PACKET_RECIPE_BOOK_ADD),
            Some(76)
        );
        assert_eq!(frames[0].1, vec![0, 0]);
        assert_eq!(frames[1].1, vec![0; 8]);

        let registry = Registry::get();
        let item_id = |name: &str| registry.item_id(name).unwrap();
        let entries = decode_recipe_book_add(&frames[2].1);
        assert_eq!(entries.len(), recipe_book_entries().len());
        assert!(entries.len() >= 100);

        let find = |name: &str| -> (usize, &DecodedEntry) {
            let idx = recipe_book_entries()
                .iter()
                .position(|entry| match entry {
                    RecipeBookEntry::Crafting(i) => {
                        recipe_registry().recipes[*i].id == name
                    }
                    RecipeBookEntry::Smelting(i) => {
                        crate::furnace::smelting_recipes()[*i].input == name
                    }
                })
                .unwrap_or_else(|| panic!("missing recipe book entry {name}"));
            (idx, &entries[idx])
        };

        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(entry.index, i as i32, "RecipeDisplayId.index");
            assert_eq!(entry.group, 0, "OPTIONAL_VAR_INT empty must encode as 0");
            assert!((0..=12).contains(&entry.category));
            assert!(!entry.requirements.is_empty());
            let DecodedSlot::ItemStack(result_id, result_count) = entry.result else {
                panic!("recipe result must be ItemStackSlotDisplay");
            };
            assert!(result_id > 0 && (1..=64).contains(&result_count));
        }

        // 原版 crafting_shaped：木棍 1×2 = 两个 #minecraft:planks → 4 木棍，2×2 合成站为空。
        let (_, stick) = find("minecraft:stick");
        assert_eq!(stick.display_kind, RECIPE_DISPLAY_SHAPED);
        assert_eq!((stick.width, stick.height), (1, 2));
        assert_eq!(
            stick.ingredients,
            vec![DecodedSlot::Tag("minecraft:planks".into()); 2]
        );
        assert_eq!(stick.result, DecodedSlot::ItemStack(item_id("minecraft:stick"), 4));
        assert_eq!(stick.station, DecodedSlot::Empty);
        assert_eq!(stick.category, CATEGORY_CRAFTING_MISC);
        assert_eq!(stick.requirements, vec![DecodedSlot::Tag("minecraft:planks".into())]);

        // 原版 crafting_shaped：熔炉 3×3 = 圆石标签（直接 HolderSet）→ 1 熔炉，3×3 站为工作台。
        let (_, furnace) = find("minecraft:furnace");
        assert_eq!(furnace.display_kind, RECIPE_DISPLAY_SHAPED);
        assert_eq!((furnace.width, furnace.height), (3, 3));
        let mut cobble_ids = vec![
            item_id("minecraft:cobblestone"),
            item_id("minecraft:cobbled_deepslate"),
        ];
        cobble_ids.sort_unstable();
        assert_eq!(furnace.ingredients[0], DecodedSlot::HolderSet(cobble_ids.clone()));
        assert_eq!(
            furnace.result,
            DecodedSlot::ItemStack(item_id("minecraft:furnace"), 1)
        );
        assert_eq!(furnace.station, DecodedSlot::Item(item_id("minecraft:crafting_table")));
        assert_eq!(furnace.category, CATEGORY_CRAFTING_BUILDING_BLOCKS);

        // 原版 crafting_shapeless：橡木原木 → 4 橡木木板。
        let (_, planks) = find("minecraft:oak_planks");
        assert_eq!(planks.display_kind, RECIPE_DISPLAY_SHAPELESS);
        assert_eq!(planks.ingredients, vec![DecodedSlot::Item(item_id("minecraft:oak_log"))]);
        assert_eq!(
            planks.result,
            DecodedSlot::ItemStack(item_id("minecraft:oak_planks"), 4)
        );
        assert_eq!(planks.category, CATEGORY_CRAFTING_BUILDING_BLOCKS);

        // 原版火把：煤 + 木棍（misc 分类）。
        let (_, torch) = find("minecraft:torch");
        assert_eq!(torch.display_kind, RECIPE_DISPLAY_SHAPELESS);
        assert_eq!(
            torch.ingredients,
            vec![
                DecodedSlot::Item(item_id("minecraft:coal")),
                DecodedSlot::Item(item_id("minecraft:stick")),
            ]
        );
        assert_eq!(torch.result, DecodedSlot::ItemStack(item_id("minecraft:torch"), 4));
        assert_eq!(torch.category, CATEGORY_CRAFTING_MISC);

        // 原版钻石镐（装备分类、3×3 工作台）。
        let (_, pickaxe) = find("minecraft:diamond_pickaxe");
        assert_eq!(pickaxe.display_kind, RECIPE_DISPLAY_SHAPED);
        assert_eq!((pickaxe.width, pickaxe.height), (3, 3));
        assert_eq!(
            pickaxe.result,
            DecodedSlot::ItemStack(item_id("minecraft:diamond_pickaxe"), 1)
        );
        assert_eq!(pickaxe.station, DecodedSlot::Item(item_id("minecraft:crafting_table")));
        assert_eq!(pickaxe.category, CATEGORY_CRAFTING_EQUIPMENT);

        // 原版 furnace：粗铁 → 铁锭，200 tick、0.7 经验、AnyFuel 燃料、熔炉图标、熔炉方块分类。
        let (_, smelt_iron) = find("minecraft:raw_iron");
        assert_eq!(smelt_iron.display_kind, RECIPE_DISPLAY_FURNACE);
        assert_eq!(smelt_iron.ingredients, vec![DecodedSlot::Item(item_id("minecraft:raw_iron"))]);
        assert_eq!(
            smelt_iron.result,
            DecodedSlot::ItemStack(item_id("minecraft:iron_ingot"), 1)
        );
        assert_eq!(smelt_iron.station, DecodedSlot::Item(item_id("minecraft:furnace")));
        assert_eq!(smelt_iron.duration, Some(200));
        assert_eq!(smelt_iron.experience, Some(0.7));
        assert_eq!(smelt_iron.category, CATEGORY_FURNACE_BLOCKS);
        assert_eq!(smelt_iron.requirements, vec![DecodedSlot::HolderSet(vec![
            item_id("minecraft:raw_iron")
        ])]);

        // 原版 furnace：生牛肉 → 熟牛肉，200 tick、0.35 经验、熔炉食物分类。
        let (_, smelt_beef) = find("minecraft:beef");
        assert_eq!(smelt_beef.display_kind, RECIPE_DISPLAY_FURNACE);
        assert_eq!(
            smelt_beef.result,
            DecodedSlot::ItemStack(item_id("minecraft:cooked_beef"), 1)
        );
        assert_eq!(smelt_beef.duration, Some(200));
        assert_eq!(smelt_beef.experience, Some(0.35));
        assert_eq!(smelt_beef.category, CATEGORY_FURNACE_FOOD);
    }
}
