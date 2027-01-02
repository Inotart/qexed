//! 编译期静态原版配方层：`include!` `$OUT_DIR/vanilla_recipes.rs` / `vanilla_tags.rs`。
//!
//! 静态表在进程内只读，永不因运行期 JSON/插件注册而被改写；运行期 `RecipeRegistry`
//! 仅在其上叠加独立的 overlay 层。

use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::model::{
    Ingredient, Recipe, RecipeCategory, RecipeData, RecipeKind, ResourceLocation, ResultItem,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VanillaManifest {
    pub recipe_count: usize,
    pub tag_count: usize,
    pub type_count: usize,
    /// `assets/vanilla` 全部规范化 JSON 的 sha256（与 `tools/gen_recipes.py --check` 一致）。
    pub sha256: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StaticIngredient {
    pub name: u32,
    pub len: u16,
    pub flags: u8,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StaticSlot {
    pub key: u16,
    pub ingredient: u32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct StaticRecipe {
    pub id: u16,
    pub kind: u8,
    pub category: u8,
    pub group: u16,
    pub result_item: u16,
    pub result_count: u16,
    pub cooking_time: u16,
    pub experience_bits: u32,
    pub extra: u16,
    pub flags: u8,
    pub pattern_start: u16,
    pub pattern_len: u8,
    pub slots_start: u32,
    pub slots_len: u16,
}

include!(concat!(env!("OUT_DIR"), "/vanilla_recipes.rs"));
include!(concat!(env!("OUT_DIR"), "/vanilla_tags.rs"));

fn string(idx: u16) -> &'static str {
    VANILLA_STRINGS[idx as usize]
}

fn simple_ingredient(idx: u16) -> Ingredient {
    let entry = VANILLA_INGREDIENTS[idx as usize];
    match entry.flags {
        0 => Ingredient::Item(string(entry.name as u16).to_string()),
        1 => Ingredient::Tag(string(entry.name as u16).to_string()),
        _ => Ingredient::AnyOf(Vec::new()),
    }
}

fn decode_ingredient(idx: u32) -> Option<Ingredient> {
    if idx == u32::MAX {
        return None;
    }
    let entry = VANILLA_INGREDIENTS[idx as usize];
    match entry.flags {
        0 => Some(Ingredient::Item(string(entry.name as u16).to_string())),
        1 => Some(Ingredient::Tag(string(entry.name as u16).to_string())),
        2 => {
            let start = entry.name as usize;
            let options = VANILLA_INGREDIENT_OPTIONS[start..start + entry.len as usize]
                .iter()
                .map(|&simple| simple_ingredient(simple))
                .collect();
            Some(Ingredient::AnyOf(options))
        }
        _ => None,
    }
}

fn decode_recipe(raw: &StaticRecipe) -> Recipe {
    let kind = RecipeKind::ALL[raw.kind as usize];
    let id = ResourceLocation::parse(string(raw.id)).expect("static recipe id must be valid");
    let category = (raw.category < 255)
        .then(|| RecipeCategory::ALL[raw.category as usize]);
    let group = (raw.group != u16::MAX).then(|| string(raw.group).to_string());
    let result = (raw.result_item != u16::MAX).then(|| ResultItem {
        item: string(raw.result_item).to_string(),
        count: i32::from(raw.result_count).max(1),
    });

    let slots = &VANILLA_SLOTS[raw.slots_start as usize..raw.slots_start as usize + raw.slots_len as usize];
    let mut slot_map = BTreeMap::new();
    let mut ordered = Vec::with_capacity(slots.len());
    for slot in slots {
        let key = string(slot.key);
        if let Some(ingredient) = decode_ingredient(slot.ingredient) {
            slot_map.insert(key.to_string(), ingredient.clone());
            ordered.push(ingredient);
        }
    }
    let take = |name: &str| -> Ingredient {
        slot_map
            .get(name)
            .cloned()
            .unwrap_or_else(|| panic!("static recipe {id} missing slot `{name}`"))
    };
    let string_or_none = |idx: u16| -> String {
        if idx == u16::MAX {
            String::new()
        } else {
            string(idx).to_string()
        }
    };

    let data = match kind {
        RecipeKind::CraftingShaped => {
            let start = raw.pattern_start as usize;
            let pattern = VANILLA_PATTERN[start..start + raw.pattern_len as usize]
                .iter()
                .map(|&idx| string(idx).to_string())
                .collect();
            let key = slot_map
                .into_iter()
                .map(|(ch, ingredient)| {
                    let c = ch.chars().next().expect("static shaped key char must exist");
                    (c, ingredient)
                })
                .collect();
            RecipeData::Shaped { pattern, key }
        }
        RecipeKind::CraftingShapeless => RecipeData::Shapeless {
            ingredients: ordered,
        },
        RecipeKind::Smelting
        | RecipeKind::Blasting
        | RecipeKind::Smoking
        | RecipeKind::CampfireCooking => RecipeData::Cooking {
            kind: crate::model::CookingKind::from_recipe_kind(kind)
                .unwrap_or(crate::model::CookingKind::Smelting),
            ingredient: take("ingredient"),
            cooking_time: i32::from(raw.cooking_time),
            experience: f32::from_bits(raw.experience_bits),
        },
        RecipeKind::StoneCutting => RecipeData::StoneCutting {
            ingredient: take("ingredient"),
        },
        RecipeKind::SmithingTransform => RecipeData::SmithingTransform {
            template: take("template"),
            base: take("base"),
            addition: take("addition"),
        },
        RecipeKind::SmithingTrim => RecipeData::SmithingTrim {
            template: take("template"),
            base: take("base"),
            addition: take("addition"),
            pattern: string_or_none(raw.extra),
        },
        RecipeKind::CraftingDye => RecipeData::Dye {
            target: take("target"),
            dye: take("dye"),
        },
        RecipeKind::CraftingTransmute => RecipeData::Transmute {
            input: take("input"),
            material: take("material"),
            material_count: i32::from(raw.extra),
            add_material_count_to_result: raw.flags & 1 != 0,
        },
        RecipeKind::CraftingImbue => RecipeData::Imbue {
            source: take("source"),
            material: take("material"),
        },
        RecipeKind::CraftingDecoratedPot => RecipeData::DecoratedPot {
            front: take("front"),
            back: take("back"),
            left: take("left"),
            right: take("right"),
        },
        RecipeKind::Brewing => RecipeData::Brewing {
            input: take("input"),
            reagent: take("reagent"),
            output_item: slot_map
                .get("output")
                .and_then(|ingredient| match ingredient {
                    Ingredient::Item(item) => Some(item.clone()),
                    _ => None,
                }),
        },
        RecipeKind::CraftingSpecialBannerduplicate
        | RecipeKind::CraftingSpecialBookcloning
        | RecipeKind::CraftingSpecialFireworkRocket
        | RecipeKind::CraftingSpecialFireworkStar
        | RecipeKind::CraftingSpecialFireworkStarFade
        | RecipeKind::CraftingSpecialMapextending
        | RecipeKind::CraftingSpecialRepairitem
        | RecipeKind::CraftingSpecialShielddecoration => RecipeData::Special { kind, slots: slot_map },
    };

    Recipe {
        id,
        kind,
        category,
        group,
        result,
        data,
    }
}

/// 只读的原版静态配方表，含按 ID / 产物 / 分类 / 类型的稠密索引。
#[derive(Debug)]
pub struct VanillaTable {
    recipes: Vec<Recipe>,
    by_id: BTreeMap<ResourceLocation, usize>,
    by_output: BTreeMap<String, Vec<usize>>,
    by_category: BTreeMap<RecipeCategory, Vec<usize>>,
    by_kind: BTreeMap<RecipeKind, Vec<usize>>,
}

impl VanillaTable {
    fn build() -> Self {
        let recipes: Vec<Recipe> = VANILLA_RECIPES.iter().map(decode_recipe).collect();
        let mut by_id = BTreeMap::new();
        let mut by_output: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut by_category: BTreeMap<RecipeCategory, Vec<usize>> = BTreeMap::new();
        let mut by_kind: BTreeMap<RecipeKind, Vec<usize>> = BTreeMap::new();
        for (idx, recipe) in recipes.iter().enumerate() {
            by_id.insert(recipe.id.clone(), idx);
            if let Some(item) = recipe.output_item() {
                by_output.entry(item.to_string()).or_default().push(idx);
            }
            if let Some(category) = recipe.category {
                by_category.entry(category).or_default().push(idx);
            }
            by_kind.entry(recipe.kind).or_default().push(idx);
        }
        Self {
            recipes,
            by_id,
            by_output,
            by_category,
            by_kind,
        }
    }

    #[must_use]
    pub fn get(&self, id: &ResourceLocation) -> Option<&Recipe> {
        self.by_id.get(id).map(|&idx| &self.recipes[idx])
    }

    #[must_use]
    pub fn all(&self) -> &[Recipe] {
        &self.recipes
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.recipes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.recipes.is_empty()
    }

    #[must_use]
    pub const fn manifest(&self) -> VanillaManifest {
        VANILLA_MANIFEST
    }

    /// 编译期生成的按类型稠密计数（索引为 [`RecipeKind::index`]）。
    #[must_use]
    pub fn type_counts(&self) -> [u16; 22] {
        *VANILLA_TYPE_COUNTS
    }

    /// 编译期生成的按产物排序的配方下标稠密索引。
    #[must_use]
    pub fn by_output_index(&self) -> &[u16] {
        VANILLA_BY_OUTPUT
    }

    #[must_use]
    pub fn by_output(&self, item: &str) -> Vec<&Recipe> {
        self.by_output
            .get(item)
            .map(|indices| indices.iter().map(|&idx| &self.recipes[idx]).collect())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn by_category(&self, category: RecipeCategory) -> Vec<&Recipe> {
        self.by_category
            .get(&category)
            .map(|indices| indices.iter().map(|&idx| &self.recipes[idx]).collect())
            .unwrap_or_default()
    }

    #[must_use]
    pub fn by_kind(&self, kind: RecipeKind) -> Vec<&Recipe> {
        self.by_kind
            .get(&kind)
            .map(|indices| indices.iter().map(|&idx| &self.recipes[idx]).collect())
            .unwrap_or_default()
    }
}

/// 进程内唯一的静态原版配方表（只读，永不修改）。
#[must_use]
pub fn vanilla_table() -> &'static VanillaTable {
    static TABLE: OnceLock<VanillaTable> = OnceLock::new();
    TABLE.get_or_init(VanillaTable::build)
}

#[must_use]
pub fn vanilla_manifest() -> VanillaManifest {
    VANILLA_MANIFEST
}
