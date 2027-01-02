//! 配方领域模型：26.4.1 真实配方类型、`ResourceLocation`、原料与校验错误。
//!
//! 本模块与 [`crate::parse`] 由 `build.rs` 以 `#[path]` 复用，保证编译期静态表
//! 与运行期 JSON 解析使用完全一致的语义，不存在两套解析规则漂移。

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 配方/物品命名空间 ID（`namespace:path`），与 Minecraft `ResourceLocation` 规则一致。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceLocation {
    namespace: String,
    path: String,
}

impl ResourceLocation {
    /// 构造并校验命名空间与路径。
    pub fn new(namespace: impl Into<String>, path: impl Into<String>) -> Result<Self, RecipeError> {
        let namespace = namespace.into();
        let path = path.into();
        if !valid_namespace(&namespace) || !valid_path(&path) {
            return Err(RecipeError::InvalidResourceLocation(format!(
                "{namespace}:{path}"
            )));
        }
        Ok(Self { namespace, path })
    }

    /// 解析 `namespace:path`；省略命名空间时按 `minecraft` 处理。
    pub fn parse(input: &str) -> Result<Self, RecipeError> {
        let (namespace, path) = match input.split_once(':') {
            Some((ns, path)) => (ns, path),
            None => ("minecraft", input),
        };
        Self::new(namespace, path)
    }

    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    #[must_use]
    pub fn as_str(&self) -> String {
        format!("{}:{}", self.namespace, self.path)
    }
}

fn valid_namespace(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.' || b == b'-')
}

fn valid_path(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'_' | b'.' | b'-' | b'/')
        })
}

impl fmt::Display for ResourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.namespace, self.path)
    }
}

impl FromStr for ResourceLocation {
    type Err = RecipeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<&str> for ResourceLocation {
    type Error = RecipeError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl TryFrom<String> for ResourceLocation {
    type Error = RecipeError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl Serialize for ResourceLocation {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.as_str())
    }
}

impl<'de> Deserialize<'de> for ResourceLocation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// 26.4.1 `data/minecraft/recipe/*.json` 中真实出现的全部 22 种配方类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeKind {
    Blasting,
    Brewing,
    CampfireCooking,
    CraftingDecoratedPot,
    CraftingDye,
    CraftingImbue,
    CraftingShaped,
    CraftingShapeless,
    CraftingSpecialBannerduplicate,
    CraftingSpecialBookcloning,
    CraftingSpecialFireworkRocket,
    CraftingSpecialFireworkStar,
    CraftingSpecialFireworkStarFade,
    CraftingSpecialMapextending,
    CraftingSpecialRepairitem,
    CraftingSpecialShielddecoration,
    CraftingTransmute,
    Smelting,
    SmithingTransform,
    SmithingTrim,
    Smoking,
    StoneCutting,
}

impl RecipeKind {
    /// 按原版 JSON `type` 字面量排列的稳定顺序（供编译期稠密索引使用）。
    pub const ALL: [Self; 22] = [
        Self::Blasting,
        Self::Brewing,
        Self::CampfireCooking,
        Self::CraftingDecoratedPot,
        Self::CraftingDye,
        Self::CraftingImbue,
        Self::CraftingShaped,
        Self::CraftingShapeless,
        Self::CraftingSpecialBannerduplicate,
        Self::CraftingSpecialBookcloning,
        Self::CraftingSpecialFireworkRocket,
        Self::CraftingSpecialFireworkStar,
        Self::CraftingSpecialFireworkStarFade,
        Self::CraftingSpecialMapextending,
        Self::CraftingSpecialRepairitem,
        Self::CraftingSpecialShielddecoration,
        Self::CraftingTransmute,
        Self::Smelting,
        Self::SmithingTransform,
        Self::SmithingTrim,
        Self::Smoking,
        Self::StoneCutting,
    ];

    /// 原版 JSON `type` 字段值（例如 `minecraft:crafting_shaped`）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blasting => "minecraft:blasting",
            Self::Brewing => "minecraft:brewing",
            Self::CampfireCooking => "minecraft:campfire_cooking",
            Self::CraftingDecoratedPot => "minecraft:crafting_decorated_pot",
            Self::CraftingDye => "minecraft:crafting_dye",
            Self::CraftingImbue => "minecraft:crafting_imbue",
            Self::CraftingShaped => "minecraft:crafting_shaped",
            Self::CraftingShapeless => "minecraft:crafting_shapeless",
            Self::CraftingSpecialBannerduplicate => "minecraft:crafting_special_bannerduplicate",
            Self::CraftingSpecialBookcloning => "minecraft:crafting_special_bookcloning",
            Self::CraftingSpecialFireworkRocket => "minecraft:crafting_special_firework_rocket",
            Self::CraftingSpecialFireworkStar => "minecraft:crafting_special_firework_star",
            Self::CraftingSpecialFireworkStarFade => "minecraft:crafting_special_firework_star_fade",
            Self::CraftingSpecialMapextending => "minecraft:crafting_special_mapextending",
            Self::CraftingSpecialRepairitem => "minecraft:crafting_special_repairitem",
            Self::CraftingSpecialShielddecoration => "minecraft:crafting_special_shielddecoration",
            Self::CraftingTransmute => "minecraft:crafting_transmute",
            Self::Smelting => "minecraft:smelting",
            Self::SmithingTransform => "minecraft:smithing_transform",
            Self::SmithingTrim => "minecraft:smithing_trim",
            Self::Smoking => "minecraft:smoking",
            Self::StoneCutting => "minecraft:stonecutting",
        }
    }

    /// 在 `ALL` 中的稠密下标（编译期静态表索引）。
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Blasting => 0,
            Self::Brewing => 1,
            Self::CampfireCooking => 2,
            Self::CraftingDecoratedPot => 3,
            Self::CraftingDye => 4,
            Self::CraftingImbue => 5,
            Self::CraftingShaped => 6,
            Self::CraftingShapeless => 7,
            Self::CraftingSpecialBannerduplicate => 8,
            Self::CraftingSpecialBookcloning => 9,
            Self::CraftingSpecialFireworkRocket => 10,
            Self::CraftingSpecialFireworkStar => 11,
            Self::CraftingSpecialFireworkStarFade => 12,
            Self::CraftingSpecialMapextending => 13,
            Self::CraftingSpecialRepairitem => 14,
            Self::CraftingSpecialShielddecoration => 15,
            Self::CraftingTransmute => 16,
            Self::Smelting => 17,
            Self::SmithingTransform => 18,
            Self::SmithingTrim => 19,
            Self::Smoking => 20,
            Self::StoneCutting => 21,
        }
    }

    /// 是否为烧炼类配方（炉子 / 高炉 / 烟熏炉 / 营火）。
    #[must_use]
    pub const fn is_cooking(self) -> bool {
        matches!(
            self,
            Self::Smelting | Self::Blasting | Self::Smoking | Self::CampfireCooking
        )
    }

    /// 是否为工作台/背包网格配方（shaped / shapeless）。
    #[must_use]
    pub const fn is_crafting_grid(self) -> bool {
        matches!(self, Self::CraftingShaped | Self::CraftingShapeless)
    }
}

impl fmt::Display for RecipeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for RecipeKind {
    type Err = RecipeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == s)
            .ok_or_else(|| RecipeError::UnknownRecipeType(s.to_string()))
    }
}

/// 26.4.1 `RecipeBookCategory` 中真实出现的分类值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipeCategory {
    Building,
    Blocks,
    Equipment,
    Food,
    Redstone,
}

impl RecipeCategory {
    pub const ALL: [Self; 5] = [
        Self::Building,
        Self::Blocks,
        Self::Equipment,
        Self::Food,
        Self::Redstone,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Building => "building",
            Self::Blocks => "blocks",
            Self::Equipment => "equipment",
            Self::Food => "food",
            Self::Redstone => "redstone",
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Building => 0,
            Self::Blocks => 1,
            Self::Equipment => 2,
            Self::Food => 3,
            Self::Redstone => 4,
        }
    }
}

impl fmt::Display for RecipeCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for RecipeCategory {
    type Err = RecipeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|cat| cat.as_str() == s)
            .ok_or_else(|| RecipeError::InvalidCategory(s.to_string()))
    }
}

/// 烧炼容器类型：与 26.4.1 的四种 cooking 配方类型一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CookingKind {
    Smelting,
    Blasting,
    Smoking,
    CampfireCooking,
}

impl CookingKind {
    pub const ALL: [Self; 4] = [
        Self::Smelting,
        Self::Blasting,
        Self::Smoking,
        Self::CampfireCooking,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Smelting => "minecraft:smelting",
            Self::Blasting => "minecraft:blasting",
            Self::Smoking => "minecraft:smoking",
            Self::CampfireCooking => "minecraft:campfire_cooking",
        }
    }

    #[must_use]
    pub const fn recipe_kind(self) -> RecipeKind {
        match self {
            Self::Smelting => RecipeKind::Smelting,
            Self::Blasting => RecipeKind::Blasting,
            Self::Smoking => RecipeKind::Smoking,
            Self::CampfireCooking => RecipeKind::CampfireCooking,
        }
    }

    /// 由配方类型反查烧炼容器类型；非 cooking 类型返回 `None`。
    #[must_use]
    pub const fn from_recipe_kind(kind: RecipeKind) -> Option<Self> {
        match kind {
            RecipeKind::Smelting => Some(Self::Smelting),
            RecipeKind::Blasting => Some(Self::Blasting),
            RecipeKind::Smoking => Some(Self::Smoking),
            RecipeKind::CampfireCooking => Some(Self::CampfireCooking),
            _ => None,
        }
    }

    /// 26.4.1 炉型加速倍率（高炉/烟熏炉为 2，熔炉/营火为 1）。
    #[must_use]
    pub const fn cook_speed(self) -> i32 {
        match self {
            Self::Smelting | Self::CampfireCooking => 1,
            Self::Blasting | Self::Smoking => 2,
        }
    }
}

impl fmt::Display for CookingKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 配方原料：精确物品、`#namespace:path` 标签、或「任一」备选列表。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Ingredient {
    /// 精确物品 ID，例如 `minecraft:oak_planks`。
    Item(String),
    /// 物品标签 ID（含 `#` 前缀），例如 `#minecraft:planks`。
    Tag(String),
    /// 数组中任一原料匹配即可。
    AnyOf(Vec<Ingredient>),
}

impl Ingredient {
    /// 统一 `minecraft:` 前缀后判断该原料是否接受给定的物品 ID。
    #[must_use]
    pub fn matches(&self, item: &str, tags: &dyn TagMatcher) -> bool {
        let item = normalize_item(item);
        match self {
            Self::Item(expected) => item == normalize_item(expected),
            Self::Tag(tag) => tags.contains(tag, item),
            Self::AnyOf(options) => options.iter().any(|option| option.matches(item, tags)),
        }
    }

    /// 收集本原料涉及的全部精确物品 ID（用于 779 Registry 校验）。
    pub fn collect_items<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Item(item) => out.push(item.as_str()),
            Self::Tag(_) => {}
            Self::AnyOf(options) => {
                for option in options {
                    option.collect_items(out);
                }
            }
        }
    }
}

/// 标签成员查询接口（静态 26.4.1 标签 + 运行期动态标签）。
pub trait TagMatcher: Send + Sync {
    fn contains(&self, tag: &str, item: &str) -> bool;
}

#[must_use]
pub fn normalize_item(item: &str) -> &str {
    item.strip_prefix("minecraft:").unwrap_or(item)
}

/// 配方产物（`result` / `output` 对象的 `id` 与 `count`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultItem {
    pub item: String,
    pub count: i32,
}

/// 按真实原版 JSON 结构建模的配方数据体（22 种类型全覆盖）。
#[derive(Debug, Clone, PartialEq)]
pub enum RecipeData {
    Shaped {
        pattern: Vec<String>,
        key: BTreeMap<char, Ingredient>,
    },
    Shapeless {
        ingredients: Vec<Ingredient>,
    },
    Cooking {
        kind: CookingKind,
        ingredient: Ingredient,
        /// 原版 `cookingtime`（tick，26.4.1 如 200 / 600）。
        cooking_time: i32,
        /// 原版 `experience`（f32，如 0.1 / 0.35）。
        experience: f32,
    },
    StoneCutting {
        ingredient: Ingredient,
    },
    SmithingTransform {
        template: Ingredient,
        base: Ingredient,
        addition: Ingredient,
    },
    SmithingTrim {
        template: Ingredient,
        base: Ingredient,
        addition: Ingredient,
        pattern: String,
    },
    Dye {
        target: Ingredient,
        dye: Ingredient,
    },
    Transmute {
        input: Ingredient,
        material: Ingredient,
        material_count: i32,
        add_material_count_to_result: bool,
    },
    Imbue {
        source: Ingredient,
        material: Ingredient,
    },
    DecoratedPot {
        front: Ingredient,
        back: Ingredient,
        left: Ingredient,
        right: Ingredient,
    },
    /// 8 种 `minecraft:crafting_special_*` 类型，按字段名保留全部原料槽。
    Special {
        kind: RecipeKind,
        slots: BTreeMap<String, Ingredient>,
    },
    /// 26.4.1 `minecraft:brewing`：input / reagent / output 为带组件的对象。
    Brewing {
        input: Ingredient,
        reagent: Ingredient,
        output_item: Option<String>,
    },
}

/// 完整配方定义（静态原版层、JSON 层、插件层共用同一类型）。
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub id: ResourceLocation,
    pub kind: RecipeKind,
    pub category: Option<RecipeCategory>,
    pub group: Option<String>,
    pub result: Option<ResultItem>,
    pub data: RecipeData,
}

impl Recipe {
    /// 遍历配方中引用的所有原料（供校验与索引）。
    pub fn ingredients(&self) -> Vec<&Ingredient> {
        match &self.data {
            RecipeData::Shaped { key, .. } => key.values().collect(),
            RecipeData::Shapeless { ingredients } => ingredients.iter().collect(),
            RecipeData::Cooking { ingredient, .. }
            | RecipeData::StoneCutting { ingredient }
            | RecipeData::Imbue { material: ingredient, .. } => vec![ingredient],
            RecipeData::SmithingTransform {
                template,
                base,
                addition,
            }
            | RecipeData::SmithingTrim {
                template,
                base,
                addition,
                ..
            } => vec![template, base, addition],
            RecipeData::Dye { target, dye } => vec![target, dye],
            RecipeData::Transmute { input, material, .. } => vec![input, material],
            RecipeData::DecoratedPot {
                front,
                back,
                left,
                right,
            } => vec![front, back, left, right],
            RecipeData::Special { slots, .. } => slots.values().collect(),
            RecipeData::Brewing { input, reagent, .. } => vec![input, reagent],
        }
    }

    /// 收集所有需要按 779 Registry 校验的精确物品 ID。
    pub fn referenced_items(&self) -> Vec<String> {
        let mut items = Vec::new();
        for ingredient in self.ingredients() {
            ingredient.collect_items(&mut items);
        }
        if let Some(result) = &self.result {
            items.push(result.item.as_str());
        }
        if let RecipeData::Brewing {
            output_item: Some(item),
            ..
        } = &self.data
        {
            items.push(item.as_str());
        }
        items.into_iter().map(str::to_string).collect()
    }

    /// 产物物品 ID（若配方有产物）。
    #[must_use]
    pub fn output_item(&self) -> Option<&str> {
        self.result.as_ref().map(|r| r.item.as_str())
    }
}

/// 配方加载/注册/冲突诊断错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipeError {
    InvalidResourceLocation(String),
    UnknownRecipeType(String),
    InvalidCategory(String),
    InvalidJson(String),
    UnknownItem(String),
    InvalidIngredient(String),
    InvalidPattern(String),
    DuplicateKey(char),
    Conflict(String),
}

impl fmt::Display for RecipeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidResourceLocation(value) => write!(f, "invalid resource location: {value}"),
            Self::UnknownRecipeType(value) => write!(f, "unknown recipe type: {value}"),
            Self::InvalidCategory(value) => write!(f, "invalid recipe category: {value}"),
            Self::InvalidJson(value) => write!(f, "invalid recipe JSON: {value}"),
            Self::UnknownItem(value) => write!(f, "unknown item id in 779 Registry: {value}"),
            Self::InvalidIngredient(value) => write!(f, "invalid ingredient: {value}"),
            Self::InvalidPattern(value) => write!(f, "invalid shaped pattern: {value}"),
            Self::DuplicateKey(ch) => write!(f, "duplicate shaped key: {ch}"),
            Self::Conflict(value) => write!(f, "recipe conflict: {value}"),
        }
    }
}

impl std::error::Error for RecipeError {}
