//! 26.4.1 配方之书状态机：分类、显示条目、解锁、刷新与网格填充布局。
//!
//! 数据源为 `qexed_recipe::RecipeProvider`（可选）；缺失时安全降级为空书，
//! `update_recipes` / `recipe_book_add` 仍可输出合法空帧，不会向客户端发送非法物品 ID。
//!
//! 物品注册表 ID 统一由 `qexed_play_world::Registry`（`data/779/items.tsv`）校验，
//! 标签成员由 `qexed_recipe::TagIndex` 的编译期静态标签表展开。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use qexed_play_world::Registry;
use qexed_recipe::{
    CookingKind, Ingredient, Recipe, RecipeCategory, RecipeData, RecipeKind, RecipeProvider,
    TagIndex,
};

use crate::codec::{
    CATEGORY_BLAST_FURNACE_BLOCKS, CATEGORY_BLAST_FURNACE_MISC, CATEGORY_CAMPFIRE,
    CATEGORY_CRAFTING_BUILDING_BLOCKS, CATEGORY_CRAFTING_EQUIPMENT, CATEGORY_CRAFTING_MISC,
    CATEGORY_CRAFTING_REDSTONE, CATEGORY_FURNACE_BLOCKS, CATEGORY_FURNACE_FOOD,
    CATEGORY_FURNACE_MISC, CATEGORY_SMOKER_FOOD, CATEGORY_STONECUTTER, FLAG_HIGHLIGHT,
    FLAG_NOTIFICATION, HolderSet, ItemSetEntry, PACKET_RECIPE_BOOK_ADD,
    PACKET_RECIPE_BOOK_SETTINGS, PACKET_UPDATE_RECIPES, PlaceRecipePacket, RecipeBookAdd,
    RecipeBookAddEntry, RecipeBookSettings, RecipeDisplay, RecipeDisplayEntry, SlotDisplay,
    StonecutterSelectableEntry, TypeSettings, UpdateRecipes, decode_recipe_book_add,
    decode_recipe_book_settings, decode_update_recipes, encode_recipe_book_add,
    encode_recipe_book_settings, encode_update_recipes,
};
use crate::config::RecipeBookConfig;

/// 配方在配方之书中的显示条目与可填充原料布局。
#[derive(Debug, Clone, PartialEq)]
pub struct BookEntry {
    /// `RecipeDisplayId.index`（从 0 连续分配）。
    pub index: i32,
    /// 配方资源 ID（如 `minecraft:oak_planks`）。
    pub recipe_id: String,
    /// 26.4.1 原版配方类型。
    pub kind: RecipeKind,
    /// 关联的烧炼容器（非烧炼配方为 `None`）。
    pub cooking_kind: Option<CookingKind>,
    /// 产物物品 ID（规范化，含 `minecraft:` 前缀）。
    pub output: String,
    /// 26.4.1 `RecipeBookCategory` 注册表 ID。
    pub category: i32,
    /// `OptionalInt group`（本插件默认不建分组）。
    pub group: Option<i32>,
    /// 26.4.1 `RecipeDisplay` 显示载荷。
    pub display: RecipeDisplay,
    /// `craftingRequirements`：客户端判定可合成所需原料集合。
    pub requirements: Vec<HolderSet>,
    /// 点击配方时填充工作台/熔炉/切石机槽位的原料布局。
    pub layout: RecipeLayout,
}

/// `place_recipe` 返回的原料布局；由主会话写入对应容器的槽位。
#[derive(Debug, Clone, PartialEq)]
pub enum RecipeLayout {
    /// 行优先，长度 `width * height`，`None` 为空位（shaped）。
    Shaped {
        width: usize,
        height: usize,
        ingredients: Vec<Option<Ingredient>>,
    },
    /// 按顺序填入网格前 N 个非空格（shapeless）。
    Shapeless(Vec<Ingredient>),
    /// 填入熔炉/高炉/烟熏炉/营火输入槽。
    Cooking(Ingredient),
    /// 填入切石机输入槽。
    StoneCutting(Ingredient),
    /// 仅展示，不提供网格填充（锻造/酿造/特殊配方等）。
    None,
}

/// 一次 `place_recipe` 请求的解析结果。
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedRecipe {
    pub packet: PlaceRecipePacket,
    /// 书类别由条目查得（26.4.1 线格式不携带该字段）。
    pub book_category: i32,
    pub recipe_id: String,
    pub layout: RecipeLayout,
}

/// 只读快照（供服务消费者/测试观测）。
#[derive(Debug, Clone, PartialEq)]
pub struct BookSnapshot {
    pub entries: Vec<BookEntry>,
    pub unlocked: Vec<i32>,
    pub settings: RecipeBookSettings,
    pub generation: u64,
    pub provider_attached: bool,
}

/// 供第三方服务替换的配方之书服务接口。
pub trait RecipeBookService: Send + Sync {
    fn snapshot(&self) -> BookSnapshot;
    fn generation(&self) -> u64;
    fn has_provider(&self) -> bool;
    fn entry(&self, index: i32) -> Option<BookEntry>;
    fn entry_by_id(&self, recipe_id: &str) -> Option<BookEntry>;
    fn by_output(&self, item: &str) -> Vec<BookEntry>;
    fn by_category(&self, category: i32) -> Vec<BookEntry>;
    fn unlocked_entries(&self) -> Vec<BookEntry>;
    fn settings(&self) -> RecipeBookSettings;
    fn set_settings(&self, settings: RecipeBookSettings);
    fn set_group(&self, group: BookGroup, open: bool, filtering: bool);
    fn unlock_all(&self);
    fn discover_items(&self, items: &[String]) -> Vec<(&'static str, Vec<u8>)>;
    fn place_recipe(&self, packet: PlaceRecipePacket) -> Option<PlacedRecipe>;
    fn join_frames(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)>;
    fn refresh_recipes(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)>;
    fn update_recipes_payload(&self) -> Vec<u8>;
    fn settings_payload(&self) -> Vec<u8>;
    fn add_payload(&self, replace: bool, max_entries: usize) -> Vec<u8>;
    fn remove_payload(&self, indices: &[i32]) -> Vec<u8>;
}

/// 26.4.1 `RecipeBookSettings` 四组开关索引。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookGroup {
    Crafting,
    Furnace,
    BlastFurnace,
    Smoker,
}

/// 配方之书状态机本体（纯逻辑，无全局状态）。
#[derive(Debug, Default)]
pub struct RecipeBook {
    entries: Vec<BookEntry>,
    by_id: HashMap<String, usize>,
    by_output: HashMap<String, Vec<usize>>,
    by_category: HashMap<i32, Vec<usize>>,
    discovered: HashSet<String>,
    unlocked: HashSet<i32>,
    settings: RecipeBookSettings,
    generation: u64,
    provider_attached: bool,
    tags: TagIndex,
}

impl RecipeBook {
    #[must_use]
    pub fn new() -> Self {
        Self {
            tags: TagIndex::new(),
            ..Self::default()
        }
    }

    /// 从 `RecipeProvider` 重建全部显示条目并重算解锁状态。
    pub fn rebuild(&mut self, provider: Option<&dyn RecipeProvider>, config: &RecipeBookConfig) {
        self.entries.clear();
        self.by_id.clear();
        self.by_output.clear();
        self.by_category.clear();
        self.unlocked.clear();
        self.generation += 1;

        let registry = Registry::get();
        let Some(provider) = provider else {
            self.provider_attached = false;
            log::warn!(
                target: "qexed_recipe_book",
                "RecipeProvider service missing; sending empty 26.4.1 recipe book"
            );
            return;
        };
        self.provider_attached = true;

        let mut recipes = provider.all_recipes();
        recipes.sort_by_key(|recipe| recipe.id.as_str());
        for recipe in recipes {
            let Some(entry) = build_entry(&recipe, registry, &self.tags, self.entries.len() as i32)
            else {
                continue;
            };
            let index = entry.index as usize;
            self.by_id.insert(entry.recipe_id.clone(), index);
            self.by_output
                .entry(normalize_item(&entry.output).to_string())
                .or_default()
                .push(index);
            self.by_category
                .entry(entry.category)
                .or_default()
                .push(index);
            self.entries.push(entry);
        }

        if config.auto_unlock {
            self.refresh_unlocks();
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[BookEntry] {
        &self.entries
    }

    #[must_use]
    pub fn entry(&self, index: i32) -> Option<&BookEntry> {
        usize::try_from(index)
            .ok()
            .and_then(|idx| self.entries.get(idx))
    }

    #[must_use]
    pub fn entry_by_id(&self, recipe_id: &str) -> Option<&BookEntry> {
        self.by_id
            .get(recipe_id)
            .and_then(|idx| self.entries.get(*idx))
    }

    /// 按产物物品查询所有显示条目（忽略 `minecraft:` 前缀差异）。
    #[must_use]
    pub fn by_output(&self, item: &str) -> Vec<&BookEntry> {
        self.by_output
            .get(normalize_item(item))
            .map(|indices| {
                indices
                    .iter()
                    .filter_map(|idx| self.entries.get(*idx))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 按 26.4.1 `RecipeBookCategory` 查询显示条目。
    #[must_use]
    pub fn by_category(&self, category: i32) -> Vec<&BookEntry> {
        self.by_category
            .get(&category)
            .map(|indices| {
                indices
                    .iter()
                    .filter_map(|idx| self.entries.get(*idx))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[must_use]
    pub fn unlocked(&self) -> &HashSet<i32> {
        &self.unlocked
    }

    #[must_use]
    pub fn unlocked_entries(&self) -> Vec<&BookEntry> {
        self.unlocked
            .iter()
            .filter_map(|idx| usize::try_from(*idx).ok())
            .filter_map(|idx| self.entries.get(idx))
            .collect()
    }

    #[must_use]
    pub fn settings(&self) -> RecipeBookSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: RecipeBookSettings) {
        self.settings = settings;
    }

    pub fn set_group(&mut self, group: BookGroup, open: bool, filtering: bool) {
        let target = match group {
            BookGroup::Crafting => &mut self.settings.crafting,
            BookGroup::Furnace => &mut self.settings.furnace,
            BookGroup::BlastFurnace => &mut self.settings.blast_furnace,
            BookGroup::Smoker => &mut self.settings.smoker,
        };
        *target = TypeSettings { open, filtering };
    }

    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[must_use]
    pub fn provider_attached(&self) -> bool {
        self.provider_attached
    }

    #[must_use]
    pub fn snapshot(&self) -> BookSnapshot {
        BookSnapshot {
            entries: self.entries.clone(),
            unlocked: self.unlocked.iter().copied().collect(),
            settings: self.settings,
            generation: self.generation,
            provider_attached: self.provider_attached,
        }
    }

    /// 解锁全部条目（创造模式/管理员用途）。
    pub fn unlock_all(&mut self) {
        self.unlocked = (0..self.entries.len() as i32).collect();
    }

    /// 按玩家已发现/获得的物品重算「已解锁配方」，返回新解锁的 `RecipeDisplayId.index`。
    pub fn discover_items<'a>(
        &mut self,
        items: impl IntoIterator<Item = &'a str>,
        config: &RecipeBookConfig,
    ) -> Vec<i32> {
        if !config.auto_unlock {
            return Vec::new();
        }
        let mut changed = false;
        for item in items {
            let normalized = normalize_item(item).to_string();
            if !normalized.is_empty() && self.discovered.insert(normalized) {
                changed = true;
            }
        }
        if !changed {
            return Vec::new();
        }
        self.refresh_unlocks()
    }

    /// 对当前已发现物品重新判定全部锁定条目（配方注册/覆盖后也调用此方法）。
    pub fn refresh_unlocks(&mut self) -> Vec<i32> {
        let mut newly_unlocked = Vec::new();
        for entry in &self.entries {
            if self.unlocked.contains(&entry.index) {
                continue;
            }
            if self.requirements_satisfied(&entry.requirements) {
                self.unlocked.insert(entry.index);
                newly_unlocked.push(entry.index);
            }
        }
        newly_unlocked
    }

    fn requirements_satisfied(&self, requirements: &[HolderSet]) -> bool {
        let registry = Registry::get();
        requirements.iter().all(|set| match set {
            HolderSet::Direct(ids) => ids.iter().any(|id| {
                registry
                    .item(*id)
                    .is_some_and(|info| self.discovered.contains(normalize_item(info.name)))
            }),
            HolderSet::Tag(tag) => self
                .tags
                .tag_items(tag)
                .iter()
                .any(|item| self.discovered.contains(normalize_item(item))),
        })
    }

    /// 解析 `ServerboundPlaceRecipePacket`，返回书类别与原料布局。
    #[must_use]
    pub fn place_recipe(&self, packet: PlaceRecipePacket) -> Option<PlacedRecipe> {
        if !self.unlocked.contains(&packet.recipe_index) {
            return None;
        }
        let entry = self.entry(packet.recipe_index)?;
        Some(PlacedRecipe {
            packet,
            book_category: entry.category,
            recipe_id: entry.recipe_id.clone(),
            layout: entry.layout.clone(),
        })
    }

    /// 生成 `ClientboundUpdateRecipesPacket` 载荷（itemSets + 切石机配方集）。
    #[must_use]
    pub fn update_recipes_payload(&self) -> Vec<u8> {
        encode_update_recipes(&self.update_recipes())
    }

    #[must_use]
    pub fn update_recipes(&self) -> UpdateRecipes {
        let mut grouped: BTreeMap<&'static str, BTreeSet<u32>> = BTreeMap::new();
        let mut stonecutter_recipes = Vec::new();
        for entry in &self.entries {
            match (&entry.cooking_kind, &entry.layout) {
                (Some(kind), RecipeLayout::Cooking(ingredient)) => {
                    let key = match kind {
                        CookingKind::Smelting => "minecraft:furnace_input",
                        CookingKind::Blasting => "minecraft:blast_furnace_input",
                        CookingKind::Smoking => "minecraft:smoker_input",
                        CookingKind::CampfireCooking => "minecraft:campfire_input",
                    };
                    grouped
                        .entry(key)
                        .or_default()
                        .extend(expand_ingredient_items(
                            ingredient,
                            Registry::get(),
                            &self.tags,
                        ));
                }
                (_, RecipeLayout::StoneCutting(ingredient)) => {
                    let Some(input) = holder_set(ingredient, Registry::get(), &self.tags) else {
                        continue;
                    };
                    let RecipeDisplay::Stonecutter { result, .. } = &entry.display else {
                        continue;
                    };
                    stonecutter_recipes.push(StonecutterSelectableEntry {
                        input,
                        option_display: result.clone(),
                    });
                }
                _ => {}
            }
        }
        let item_sets = grouped
            .into_iter()
            .map(|(key, items)| ItemSetEntry {
                key: key.to_string(),
                items: items.into_iter().collect(),
            })
            .collect();
        UpdateRecipes {
            item_sets,
            stonecutter_recipes,
        }
    }

    #[must_use]
    pub fn settings_payload(&self) -> Vec<u8> {
        encode_recipe_book_settings(&self.settings)
    }

    /// 生成 `ClientboundRecipeBookAddPacket` 载荷。
    #[must_use]
    pub fn add_payload(
        &self,
        replace: bool,
        max_entries: usize,
        max_display_entries: usize,
    ) -> Vec<u8> {
        encode_recipe_book_add(&self.recipe_book_add(replace, max_entries, max_display_entries))
    }

    #[must_use]
    pub fn recipe_book_add(
        &self,
        replace: bool,
        max_entries: usize,
        max_display_entries: usize,
    ) -> RecipeBookAdd {
        let cap = max_display_entries.min(crate::config::MAX_DISPLAY_ENTRIES_CAP);
        let entries: Vec<BookEntry> = if replace {
            self.entries.iter().take(cap).cloned().collect()
        } else {
            let mut indices: Vec<usize> = self
                .unlocked
                .iter()
                .filter_map(|idx| usize::try_from(*idx).ok())
                .collect();
            indices.sort_unstable();
            indices
                .into_iter()
                .filter_map(|idx| self.entries.get(idx))
                .take(cap)
                .cloned()
                .collect()
        };
        let entries = entries
            .into_iter()
            .take(max_entries)
            .map(|entry| {
                let flags = if replace || self.unlocked.contains(&entry.index) {
                    0
                } else {
                    FLAG_NOTIFICATION | FLAG_HIGHLIGHT
                };
                RecipeBookAddEntry {
                    contents: RecipeDisplayEntry {
                        id: entry.index,
                        display: entry.display,
                        group: entry.group,
                        category: entry.category,
                        crafting_requirements: Some(entry.requirements),
                    },
                    flags,
                }
            })
            .collect();
        RecipeBookAdd { entries, replace }
    }

    /// 对新解锁条目发出 `recipe_book_add(replace=false)` 帧（带通知/高亮标志）。
    #[must_use]
    pub fn unlock_frames(
        &self,
        indices: &[i32],
        max_display_entries: usize,
    ) -> Vec<(&'static str, Vec<u8>)> {
        let cap = max_display_entries.min(crate::config::MAX_DISPLAY_ENTRIES_CAP);
        let entries: Vec<RecipeBookAddEntry> = indices
            .iter()
            .filter_map(|idx| self.entry(*idx))
            .take(cap)
            .map(|entry| RecipeBookAddEntry {
                contents: RecipeDisplayEntry {
                    id: entry.index,
                    display: entry.display.clone(),
                    group: entry.group,
                    category: entry.category,
                    crafting_requirements: Some(entry.requirements.clone()),
                },
                flags: FLAG_NOTIFICATION | FLAG_HIGHLIGHT,
            })
            .collect();
        if entries.is_empty() {
            return Vec::new();
        }
        vec![(
            PACKET_RECIPE_BOOK_ADD,
            encode_recipe_book_add(&RecipeBookAdd {
                entries,
                replace: false,
            }),
        )]
    }

    /// 入服时下发的完整配方书帧组（顺序与原版一致）。
    #[must_use]
    pub fn join_frames(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)> {
        if !config.send_on_join {
            return Vec::new();
        }
        vec![
            (PACKET_UPDATE_RECIPES, self.update_recipes_payload()),
            (PACKET_RECIPE_BOOK_SETTINGS, self.settings_payload()),
            (
                PACKET_RECIPE_BOOK_ADD,
                self.add_payload(true, usize::MAX, config.max_display_entries),
            ),
        ]
    }

    /// 配方注册/覆盖后重发 `recipe_book_add(replace=true)`，并复位解锁集合。
    #[must_use]
    pub fn refresh_frames(
        &mut self,
        provider: Option<&dyn RecipeProvider>,
        config: &RecipeBookConfig,
    ) -> Vec<(&'static str, Vec<u8>)> {
        self.rebuild(provider, config);
        vec![(
            PACKET_RECIPE_BOOK_ADD,
            self.add_payload(true, usize::MAX, config.max_display_entries),
        )]
    }

    #[must_use]
    pub fn remove_payload(&self, indices: &[i32]) -> Vec<u8> {
        crate::codec::encode_recipe_book_remove(indices)
    }
}

/// 把单条 `qexed_recipe::Recipe` 转换为 26.4.1 显示条目与原料布局。
fn build_entry(
    recipe: &Recipe,
    registry: &Registry,
    tags: &TagIndex,
    index: i32,
) -> Option<BookEntry> {
    let kind = recipe.kind;
    if !matches!(
        kind,
        RecipeKind::CraftingShaped
            | RecipeKind::CraftingShapeless
            | RecipeKind::Smelting
            | RecipeKind::Blasting
            | RecipeKind::Smoking
            | RecipeKind::CampfireCooking
            | RecipeKind::StoneCutting
    ) {
        return None;
    }
    let result = recipe.result.as_ref()?;
    let output_item = registry.item_id(&result.item)?;
    let output_count = result.count.clamp(1, 99);
    let result_display = SlotDisplay::ItemStack {
        item: output_item,
        count: output_count,
    };
    let output = normalize_item(&result.item).to_string();
    let category = book_category(recipe, &output);

    let (display, layout, requirements_raw, cooking_kind) = match &recipe.data {
        RecipeData::Shaped { pattern, key } => {
            let (width, height, ingredients) = shaped_layout(pattern, key)?;
            let slots = ingredients
                .iter()
                .map(|ing| match ing {
                    Some(ing) => slot_display(ing, registry, tags),
                    None => Some(SlotDisplay::Empty),
                })
                .collect::<Option<Vec<_>>>()?;
            let station = if width >= 3 || height >= 3 {
                station_item("minecraft:crafting_table", registry)
            } else {
                SlotDisplay::Empty
            };
            let reqs: Vec<Ingredient> = ingredients.iter().flatten().cloned().collect();
            (
                RecipeDisplay::Shaped {
                    width: width as i32,
                    height: height as i32,
                    ingredients: slots,
                    result: result_display,
                    station,
                },
                RecipeLayout::Shaped {
                    width,
                    height,
                    ingredients,
                },
                reqs,
                None,
            )
        }
        RecipeData::Shapeless { ingredients } => {
            if ingredients.is_empty() || ingredients.len() > 9 {
                return None;
            }
            let slots = ingredients
                .iter()
                .map(|ing| slot_display(ing, registry, tags))
                .collect::<Option<Vec<_>>>()?;
            (
                RecipeDisplay::Shapeless {
                    ingredients: slots,
                    result: result_display,
                    station: SlotDisplay::Empty,
                },
                RecipeLayout::Shapeless(ingredients.clone()),
                ingredients.clone(),
                None,
            )
        }
        RecipeData::Cooking {
            kind,
            ingredient,
            cooking_time,
            experience,
        } => {
            let input = slot_display(ingredient, registry, tags)?;
            let station = cooking_station(*kind, registry);
            let duration = (*cooking_time).clamp(1, 20_000);
            (
                RecipeDisplay::Furnace {
                    ingredient: input,
                    fuel: SlotDisplay::AnyFuel,
                    result: result_display,
                    station,
                    duration,
                    experience: *experience,
                },
                RecipeLayout::Cooking(ingredient.clone()),
                vec![ingredient.clone()],
                Some(*kind),
            )
        }
        RecipeData::StoneCutting { ingredient } => {
            let input = slot_display(ingredient, registry, tags)?;
            let station = station_item("minecraft:stonecutter", registry);
            (
                RecipeDisplay::Stonecutter {
                    input,
                    result: result_display,
                    station,
                },
                RecipeLayout::StoneCutting(ingredient.clone()),
                vec![ingredient.clone()],
                None,
            )
        }
        _ => return None,
    };

    let mut seen = Vec::new();
    let mut requirements = Vec::new();
    for ingredient in requirements_raw {
        if seen.contains(&ingredient) {
            continue;
        }
        seen.push(ingredient.clone());
        requirements.push(holder_set(&ingredient, registry, tags)?);
    }

    Some(BookEntry {
        index,
        recipe_id: recipe.id.as_str(),
        kind,
        cooking_kind,
        output,
        category,
        group: None, // OPTIONAL_VAR_INT 空值；运行期分组过滤由 settings 四组开关承担
        display,
        requirements,
        layout,
    })
}

/// 与 `qexed_recipe::matcher::match_shaped` 一致的 pattern 空白裁剪。
fn shaped_layout(
    pattern: &[String],
    key: &BTreeMap<char, Ingredient>,
) -> Option<(usize, usize, Vec<Option<Ingredient>>)> {
    let row_len = pattern.first()?.chars().count();
    if row_len == 0 || row_len > 3 || pattern.is_empty() || pattern.len() > 3 {
        return None;
    }
    if pattern.iter().any(|row| row.chars().count() != row_len) {
        return None;
    }
    let mut min_x = row_len;
    let mut max_x = 0;
    let mut min_y = pattern.len();
    let mut max_y = 0;
    for (y, row) in pattern.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if ch != ' ' {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return None;
    }
    let width = max_x - min_x + 1;
    let height = max_y - min_y + 1;
    let mut ingredients = Vec::with_capacity(width * height);
    for row in &pattern[min_y..=max_y] {
        let chars: Vec<char> = row.chars().collect();
        for ch in &chars[min_x..=max_x] {
            if *ch == ' ' {
                ingredients.push(None);
            } else {
                ingredients.push(Some(key.get(ch)?.clone()));
            }
        }
    }
    Some((width, height, ingredients))
}

fn slot_display(
    ingredient: &Ingredient,
    registry: &Registry,
    tags: &TagIndex,
) -> Option<SlotDisplay> {
    match holder_set(ingredient, registry, tags)? {
        HolderSet::Tag(tag) => Some(SlotDisplay::Tag(HolderSet::Tag(tag))),
        HolderSet::Direct(ids) => match ids.as_slice() {
            [] => None,
            [id] => Some(SlotDisplay::Item(*id)),
            _ => Some(SlotDisplay::Tag(HolderSet::Direct(ids))),
        },
    }
}

fn holder_set(ingredient: &Ingredient, registry: &Registry, tags: &TagIndex) -> Option<HolderSet> {
    match ingredient {
        Ingredient::Item(name) => Some(HolderSet::Direct(vec![registry.item_id(name)?])),
        Ingredient::Tag(tag) => {
            let name = tag.strip_prefix('#').unwrap_or(tag);
            if crate::codec::valid_identifier(name) {
                Some(HolderSet::Tag(name.to_string()))
            } else {
                None
            }
        }
        Ingredient::AnyOf(options) => {
            let ids = expand_any_of(options, registry, tags);
            if ids.is_empty() {
                None
            } else {
                Some(HolderSet::Direct(ids))
            }
        }
    }
}

fn expand_ingredient_items(
    ingredient: &Ingredient,
    registry: &Registry,
    tags: &TagIndex,
) -> Vec<u32> {
    match ingredient {
        Ingredient::Item(name) => registry.item_id(name).into_iter().collect(),
        Ingredient::Tag(tag) => tags
            .tag_items(tag.strip_prefix('#').unwrap_or(tag))
            .iter()
            .filter_map(|name| registry.item_id(name))
            .collect(),
        Ingredient::AnyOf(options) => expand_any_of(options, registry, tags),
    }
}

fn expand_any_of(options: &[Ingredient], registry: &Registry, tags: &TagIndex) -> Vec<u32> {
    let mut ids = BTreeSet::new();
    for option in options {
        ids.extend(expand_ingredient_items(option, registry, tags));
    }
    ids.into_iter().collect()
}

fn station_item(name: &str, registry: &Registry) -> SlotDisplay {
    match registry.item_id(name) {
        Some(id) => SlotDisplay::Item(id),
        None => SlotDisplay::Empty,
    }
}

fn cooking_station(kind: CookingKind, registry: &Registry) -> SlotDisplay {
    match kind {
        CookingKind::Smelting => station_item("minecraft:furnace", registry),
        CookingKind::Blasting => station_item("minecraft:blast_furnace", registry),
        CookingKind::Smoking => station_item("minecraft:smoker", registry),
        CookingKind::CampfireCooking => station_item("minecraft:campfire", registry),
    }
}

fn book_category(recipe: &Recipe, output: &str) -> i32 {
    if let Some(kind) = CookingKind::from_recipe_kind(recipe.kind) {
        return match kind {
            CookingKind::Smelting => furnace_category(output),
            CookingKind::Blasting => {
                if output.ends_with("_ingot")
                    || output.contains("iron")
                    || output.contains("gold")
                    || output.contains("copper")
                {
                    CATEGORY_BLAST_FURNACE_BLOCKS
                } else {
                    CATEGORY_BLAST_FURNACE_MISC
                }
            }
            CookingKind::Smoking => CATEGORY_SMOKER_FOOD,
            CookingKind::CampfireCooking => CATEGORY_CAMPFIRE,
        };
    }
    if recipe.kind == RecipeKind::StoneCutting {
        return CATEGORY_STONECUTTER;
    }
    let short = output.strip_prefix("minecraft:").unwrap_or(output);
    if is_equipment(short) || recipe.category == Some(RecipeCategory::Equipment) {
        CATEGORY_CRAFTING_EQUIPMENT
    } else if is_redstone(short) || recipe.category == Some(RecipeCategory::Redstone) {
        CATEGORY_CRAFTING_REDSTONE
    } else if is_building_block(short)
        || matches!(
            recipe.category,
            Some(RecipeCategory::Building | RecipeCategory::Blocks)
        )
    {
        CATEGORY_CRAFTING_BUILDING_BLOCKS
    } else {
        CATEGORY_CRAFTING_MISC
    }
}

fn is_equipment(short: &str) -> bool {
    short.contains("pickaxe")
        || short.contains("axe")
        || short.contains("shovel")
        || short.contains("sword")
        || short.contains("helmet")
        || short.contains("chestplate")
        || short.contains("leggings")
        || short.contains("boots")
        || matches!(
            short,
            "bow" | "shield" | "fishing_rod" | "shears" | "bucket" | "flint_and_steel"
        )
}

fn is_redstone(short: &str) -> bool {
    short.contains("redstone")
        || matches!(
            short,
            "repeater"
                | "comparator"
                | "observer"
                | "piston"
                | "sticky_piston"
                | "dispenser"
                | "dropper"
        )
}

fn is_building_block(short: &str) -> bool {
    short.ends_with("_planks")
        || short.ends_with("_slab")
        || short.ends_with("_stairs")
        || short.ends_with("_wall")
        || short.contains("stone")
        || matches!(
            short,
            "furnace" | "crafting_table" | "chest" | "barrel" | "bricks"
        )
}

fn furnace_category(output: &str) -> i32 {
    let short = normalize_item(output);
    if short.starts_with("cooked_")
        || matches!(short, "baked_potato" | "dried_kelp" | "popped_chorus_fruit")
    {
        CATEGORY_FURNACE_FOOD
    } else if short == "charcoal"
        || short.ends_with("_ingot")
        || is_building_block(short)
        || matches!(
            short,
            "glass" | "brick" | "terracotta" | "sponge" | "smooth_basalt"
        )
    {
        CATEGORY_FURNACE_BLOCKS
    } else {
        CATEGORY_FURNACE_MISC
    }
}

#[must_use]
pub fn normalize_item(item: &str) -> &str {
    item.strip_prefix("minecraft:").unwrap_or(item)
}

/// 校验本 crate 生成的四类帧可被严格解码器无损往返。
#[must_use]
pub fn roundtrip_check(frames: &[(&str, Vec<u8>)]) -> bool {
    frames.iter().all(|(name, payload)| match *name {
        PACKET_UPDATE_RECIPES => decode_update_recipes(payload).is_ok(),
        PACKET_RECIPE_BOOK_SETTINGS => decode_recipe_book_settings(payload).is_ok(),
        PACKET_RECIPE_BOOK_ADD => decode_recipe_book_add(payload).is_ok(),
        _ => true,
    })
}
