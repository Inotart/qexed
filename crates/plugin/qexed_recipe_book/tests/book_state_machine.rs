//! 配方之书状态机、解锁/刷新、顶替与插件生命周期测试。

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use qexed_kernel::{PluginConfigRead, PluginHost, PluginState};
use qexed_recipe::{
    CookingKind, Ingredient, Recipe, RecipeCategory, RecipeData, RecipeKind, RecipeProvider,
    ResourceLocation, ResultItem,
};
use qexed_recipe_book::book::{BookGroup, RecipeBook, RecipeBookService, RecipeLayout};
use qexed_recipe_book::codec::*;
use qexed_recipe_book::config::{RecipeBookConfig, apply_config_event};
use qexed_recipe_book::service::{
    BuiltinRecipeBookService, DelegatingBookService, RecipeBookRegistry, publish_recipes_changed,
    registry_from_services, service_from_services,
};
use qexed_recipe_book::{PLUGIN_ID, QexedRecipeBookPlugin, roundtrip_check};

fn mk_recipe(
    id: &str,
    kind: RecipeKind,
    category: Option<RecipeCategory>,
    output: &str,
    count: i32,
    data: RecipeData,
) -> Recipe {
    Recipe {
        id: ResourceLocation::parse(id).unwrap(),
        kind,
        category,
        group: None,
        result: Some(ResultItem {
            item: output.to_string(),
            count,
        }),
        data,
    }
}

fn planks_tag() -> Ingredient {
    Ingredient::Tag("#minecraft:planks".to_string())
}

fn sample_recipes() -> Vec<Recipe> {
    let mut stick_key = BTreeMap::new();
    stick_key.insert('P', planks_tag());
    let mut table_key = BTreeMap::new();
    table_key.insert('P', planks_tag());

    vec![
        mk_recipe(
            "minecraft:stick",
            RecipeKind::CraftingShaped,
            None,
            "minecraft:stick",
            4,
            RecipeData::Shaped {
                pattern: vec!["P".into(), "P".into()],
                key: stick_key.clone(),
            },
        ),
        mk_recipe(
            "minecraft:crafting_table",
            RecipeKind::CraftingShaped,
            Some(RecipeCategory::Building),
            "minecraft:crafting_table",
            1,
            RecipeData::Shaped {
                pattern: vec!["PP".into(), "PP".into()],
                key: table_key,
            },
        ),
        {
            let mut furnace_key = BTreeMap::new();
            furnace_key.insert('C', Ingredient::Tag("#minecraft:cobblestone".into()));
            mk_recipe(
                "minecraft:furnace",
                RecipeKind::CraftingShaped,
                Some(RecipeCategory::Building),
                "minecraft:furnace",
                1,
                RecipeData::Shaped {
                    pattern: vec!["CCC".into(), "C C".into(), "CCC".into()],
                    key: furnace_key,
                },
            )
        },
        mk_recipe(
            "minecraft:oak_planks",
            RecipeKind::CraftingShapeless,
            Some(RecipeCategory::Building),
            "minecraft:oak_planks",
            4,
            RecipeData::Shapeless {
                ingredients: vec![Ingredient::Item("minecraft:oak_log".into())],
            },
        ),
        mk_recipe(
            "minecraft:iron_ingot_from_smelting",
            RecipeKind::Smelting,
            Some(RecipeCategory::Blocks),
            "minecraft:iron_ingot",
            1,
            RecipeData::Cooking {
                kind: CookingKind::Smelting,
                ingredient: Ingredient::Item("minecraft:raw_iron".into()),
                cooking_time: 200,
                experience: 0.7,
            },
        ),
        mk_recipe(
            "minecraft:iron_ingot_from_blasting",
            RecipeKind::Blasting,
            Some(RecipeCategory::Blocks),
            "minecraft:iron_ingot",
            1,
            RecipeData::Cooking {
                kind: CookingKind::Blasting,
                ingredient: Ingredient::Item("minecraft:raw_iron".into()),
                cooking_time: 100,
                experience: 0.7,
            },
        ),
        mk_recipe(
            "minecraft:cooked_beef",
            RecipeKind::Smoking,
            Some(RecipeCategory::Food),
            "minecraft:cooked_beef",
            1,
            RecipeData::Cooking {
                kind: CookingKind::Smoking,
                ingredient: Ingredient::Item("minecraft:beef".into()),
                cooking_time: 100,
                experience: 0.35,
            },
        ),
        mk_recipe(
            "minecraft:smooth_stone",
            RecipeKind::StoneCutting,
            Some(RecipeCategory::Building),
            "minecraft:smooth_stone",
            1,
            RecipeData::StoneCutting {
                ingredient: Ingredient::Item("minecraft:stone".into()),
            },
        ),
        // 未知产物 ID：必须跳过，不向客户端下发非法物品栈
        mk_recipe(
            "minecraft:missing_output",
            RecipeKind::CraftingShapeless,
            Some(RecipeCategory::Blocks),
            "minecraft:no_such_item_779",
            1,
            RecipeData::Shapeless {
                ingredients: vec![Ingredient::Item("minecraft:oak_log".into())],
            },
        ),
    ]
}

#[derive(Debug, Clone)]
struct MockProvider {
    recipes: Vec<Recipe>,
}

impl MockProvider {
    fn new() -> Self {
        Self {
            recipes: sample_recipes(),
        }
    }
}

impl RecipeProvider for MockProvider {
    fn recipe(&self, id: &ResourceLocation) -> Option<Recipe> {
        self.recipes.iter().find(|r| &r.id == id).cloned()
    }

    fn by_output(&self, item: &str) -> Vec<Recipe> {
        self.recipes
            .iter()
            .filter(|r| r.output_item() == Some(item))
            .cloned()
            .collect()
    }

    fn by_category(&self, category: RecipeCategory) -> Vec<Recipe> {
        self.recipes
            .iter()
            .filter(|r| r.category == Some(category))
            .cloned()
            .collect()
    }

    fn match_crafting_grid(&self, _grid: &[&str], _width: usize, _height: usize) -> Option<Recipe> {
        None
    }

    fn cooking_recipe_for(&self, input: &str, kind: CookingKind) -> Option<Recipe> {
        self.recipes
            .iter()
            .find(|r| match &r.data {
                RecipeData::Cooking {
                    kind: recipe_kind,
                    ingredient,
                    ..
                } if *recipe_kind == kind => {
                    matches!(ingredient, Ingredient::Item(name) if name == input)
                }
                _ => false,
            })
            .cloned()
    }

    fn smelting_recipes(&self) -> Vec<Recipe> {
        self.by_kind(RecipeKind::Smelting)
    }

    fn all_recipes(&self) -> Vec<Recipe> {
        self.recipes.clone()
    }

    fn recipe_count(&self) -> usize {
        self.recipes.len()
    }
}

impl MockProvider {
    fn by_kind(&self, kind: RecipeKind) -> Vec<Recipe> {
        self.recipes
            .iter()
            .filter(|r| r.kind == kind)
            .cloned()
            .collect()
    }
}

fn with_book(provider: Option<Arc<dyn RecipeProvider>>) -> RecipeBook {
    let mut book = RecipeBook::new();
    book.rebuild(provider.as_deref(), &RecipeBookConfig::default());
    book
}

#[test]
fn shaped_and_shapeless_entries_categorize_and_query_by_output() {
    let provider: Arc<dyn RecipeProvider> = Arc::new(MockProvider::new());
    let book = with_book(Some(provider));
    // 7 条有效配方（未知产物被跳过）
    assert_eq!(book.entries().len(), 8);
    for (idx, entry) in book.entries().iter().enumerate() {
        assert_eq!(entry.index, idx as i32);
        assert!(entry.index >= 0);
        assert!(!entry.requirements.is_empty());
    }

    let stick = book.entry_by_id("minecraft:stick").unwrap();
    assert_eq!(stick.category, CATEGORY_CRAFTING_MISC);
    assert_eq!(
        stick.layout,
        RecipeLayout::Shaped {
            width: 1,
            height: 2,
            ingredients: vec![Some(planks_tag()), Some(planks_tag())],
        }
    );
    assert_eq!(
        stick.display,
        RecipeDisplay::Shaped {
            width: 1,
            height: 2,
            ingredients: vec![SlotDisplay::Tag(HolderSet::Tag("minecraft:planks".into())); 2],
            result: SlotDisplay::ItemStack {
                item: qexed_play_world::Registry::get()
                    .item_id("minecraft:stick")
                    .unwrap(),
                count: 4,
            },
            station: SlotDisplay::Empty,
        }
    );

    let table = book.entry_by_id("minecraft:crafting_table").unwrap();
    assert_eq!(table.category, CATEGORY_CRAFTING_BUILDING_BLOCKS);
    assert!(matches!(
        table.display,
        RecipeDisplay::Shaped {
            station: SlotDisplay::Empty,
            ..
        }
    ));

    let furnace_recipe = book.entry_by_id("minecraft:furnace").unwrap();
    assert_eq!(furnace_recipe.category, CATEGORY_CRAFTING_BUILDING_BLOCKS);
    assert!(matches!(
        furnace_recipe.display,
        RecipeDisplay::Shaped {
            station: SlotDisplay::Item(_),
            ..
        }
    ));

    let planks = book.entry_by_id("minecraft:oak_planks").unwrap();
    assert_eq!(planks.category, CATEGORY_CRAFTING_BUILDING_BLOCKS);
    assert_eq!(
        planks.layout,
        RecipeLayout::Shapeless(vec![Ingredient::Item("minecraft:oak_log".into())])
    );
    assert_eq!(book.by_output("oak_planks").len(), 1);
    assert_eq!(book.by_output("minecraft:iron_ingot").len(), 2);
    assert_eq!(book.by_category(CATEGORY_CRAFTING_EQUIPMENT).len(), 0);
    assert_eq!(book.by_category(CATEGORY_CRAFTING_MISC).len(), 1);
    assert!(book.entry_by_id("minecraft:missing_output").is_none());
}

#[test]
fn furnace_blasting_smoking_and_stonecutter_categorization() {
    let provider: Arc<dyn RecipeProvider> = Arc::new(MockProvider::new());
    let book = with_book(Some(provider));

    let smelt = book
        .entry_by_id("minecraft:iron_ingot_from_smelting")
        .unwrap();
    assert_eq!(smelt.category, CATEGORY_FURNACE_BLOCKS);
    assert_eq!(smelt.cooking_kind, Some(CookingKind::Smelting));
    match &smelt.display {
        RecipeDisplay::Furnace {
            fuel,
            duration,
            experience,
            ..
        } => {
            assert_eq!(*fuel, SlotDisplay::AnyFuel);
            assert_eq!(*duration, 200);
            assert!((*experience - 0.7).abs() < f32::EPSILON);
        }
        other => panic!("unexpected display {other:?}"),
    }

    let blast = book
        .entry_by_id("minecraft:iron_ingot_from_blasting")
        .unwrap();
    assert_eq!(blast.category, CATEGORY_BLAST_FURNACE_BLOCKS);
    let smoke = book.entry_by_id("minecraft:cooked_beef").unwrap();
    assert_eq!(smoke.category, CATEGORY_SMOKER_FOOD);
    let stone = book.entry_by_id("minecraft:smooth_stone").unwrap();
    assert_eq!(stone.category, CATEGORY_STONECUTTER);
    assert_eq!(
        stone.layout,
        RecipeLayout::StoneCutting(Ingredient::Item("minecraft:stone".into()))
    );
    assert!(matches!(stone.display, RecipeDisplay::Stonecutter { .. }));

    // update_recipes 携带 itemSets 与切石机配方集，且严格帧可解码
    let updates = book.update_recipes();
    assert_eq!(updates.item_sets.len(), 3);
    assert_eq!(updates.stonecutter_recipes.len(), 1);
    assert_eq!(
        decode_update_recipes(&book.update_recipes_payload()),
        Ok(updates)
    );
}

#[test]
fn place_recipe_returns_ingredient_layout_and_book_category() {
    let provider: Arc<dyn RecipeProvider> = Arc::new(MockProvider::new());
    let mut book = with_book(Some(provider));
    // 未解锁时禁止填充
    let stick_entry = book.entry_by_id("minecraft:stick").unwrap().clone();
    assert!(
        book.place_recipe(PlaceRecipePacket {
            container_id: 0,
            recipe_index: stick_entry.index,
            use_max_items: false,
        })
        .is_none()
    );

    book.unlock_all();
    let placed = book
        .place_recipe(PlaceRecipePacket {
            container_id: 21,
            recipe_index: stick_entry.index,
            use_max_items: true,
        })
        .unwrap();
    assert_eq!(placed.book_category, CATEGORY_CRAFTING_MISC);
    assert_eq!(placed.recipe_id, "minecraft:stick");
    assert_eq!(placed.packet.container_id, 21);
    assert!(placed.packet.use_max_items);
    assert_eq!(
        placed.layout,
        RecipeLayout::Shaped {
            width: 1,
            height: 2,
            ingredients: vec![Some(planks_tag()), Some(planks_tag())],
        }
    );

    let planks = book.entry_by_id("minecraft:oak_planks").unwrap().clone();
    let placed = book
        .place_recipe(PlaceRecipePacket {
            container_id: 0,
            recipe_index: planks.index,
            use_max_items: false,
        })
        .unwrap();
    assert_eq!(placed.book_category, CATEGORY_CRAFTING_BUILDING_BLOCKS);
    assert_eq!(
        placed.layout,
        RecipeLayout::Shapeless(vec![Ingredient::Item("minecraft:oak_log".into())])
    );

    let smelt = book
        .entry_by_id("minecraft:iron_ingot_from_smelting")
        .unwrap()
        .clone();
    assert_eq!(
        book.place_recipe(PlaceRecipePacket {
            container_id: 21,
            recipe_index: smelt.index,
            use_max_items: false,
        })
        .unwrap()
        .layout,
        RecipeLayout::Cooking(Ingredient::Item("minecraft:raw_iron".into()))
    );
    assert!(
        book.place_recipe(PlaceRecipePacket {
            container_id: 21,
            recipe_index: 999,
            use_max_items: false,
        })
        .is_none()
    );
}

#[test]
fn discover_items_unlocks_and_refresh_recipes_rebuilds_after_override() {
    let provider: Arc<dyn RecipeProvider> = Arc::new(MockProvider::new());
    let config = RecipeBookConfig::default();
    let mut book = with_book(Some(provider.clone()));
    assert!(book.unlocked().is_empty());

    let newly = book.discover_items(["minecraft:oak_log"], &config);
    assert_eq!(newly.len(), 1);
    assert_eq!(
        book.entry(newly[0]).unwrap().recipe_id,
        "minecraft:oak_planks"
    );
    let frames = book.unlock_frames(&newly, config.max_display_entries);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].0, PACKET_RECIPE_BOOK_ADD);
    let decoded = decode_recipe_book_add(&frames[0].1).unwrap();
    assert!(!decoded.replace);
    assert_eq!(decoded.entries.len(), 1);
    assert_eq!(decoded.entries[0].flags, FLAG_NOTIFICATION | FLAG_HIGHLIGHT);

    // 已解锁物品重复发现不再触发解锁
    assert!(book.discover_items(["oak_log"], &config).is_empty());

    // 标签原料：#minecraft:planks 包含 oak_planks
    let newly = book.discover_items(["minecraft:oak_planks"], &config);
    assert_eq!(newly.len(), 2); // stick + crafting_table

    // 覆盖 provider 后刷新：generation 递增，重发 replace=true 帧并保留已发现解锁
    let mut custom = MockProvider::new();
    custom
        .recipes
        .retain(|r| r.id.as_str() != "minecraft:oak_planks");
    custom.recipes.push(mk_recipe(
        "minecraft:torch",
        RecipeKind::CraftingShapeless,
        Some(RecipeCategory::Blocks),
        "minecraft:torch",
        4,
        RecipeData::Shapeless {
            ingredients: vec![
                Ingredient::Item("minecraft:coal".into()),
                Ingredient::Item("minecraft:stick".into()),
            ],
        },
    ));
    // 让 torch 的煤 + 木棍均已发现，刷新后自动解锁
    book.discover_items(["minecraft:coal", "minecraft:stick"], &config);

    let custom: Arc<dyn RecipeProvider> = Arc::new(custom);
    let before = book.generation();
    let frames = book.refresh_frames(Some(custom.as_ref()), &config);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].0, PACKET_RECIPE_BOOK_ADD);
    assert!(decode_recipe_book_add(&frames[0].1).unwrap().replace);
    assert!(book.generation() > before);
    assert!(book.entry_by_id("minecraft:oak_planks").is_none());
    assert!(book.entry_by_id("minecraft:torch").is_some());
    // oak_log / oak_planks 已发现，stick 与 torch 自动解锁
    assert!(
        book.entry_by_id("minecraft:torch")
            .is_some_and(|entry| book.unlocked().contains(&entry.index))
    );
}

#[test]
fn settings_four_groups_and_join_frames_are_strictly_decodable() {
    let provider: Arc<dyn RecipeProvider> = Arc::new(MockProvider::new());
    let mut book = with_book(Some(provider));
    book.set_group(BookGroup::Crafting, true, false);
    book.set_group(BookGroup::Furnace, false, true);
    book.set_group(BookGroup::BlastFurnace, true, true);
    book.set_group(BookGroup::Smoker, true, false);
    assert_eq!(
        book.settings(),
        RecipeBookSettings {
            crafting: TypeSettings {
                open: true,
                filtering: false
            },
            furnace: TypeSettings {
                open: false,
                filtering: true
            },
            blast_furnace: TypeSettings {
                open: true,
                filtering: true
            },
            smoker: TypeSettings {
                open: true,
                filtering: false
            },
        }
    );

    let config = RecipeBookConfig::default();
    let frames = book.join_frames(&config);
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[0].0, PACKET_UPDATE_RECIPES);
    assert_eq!(frames[1].0, PACKET_RECIPE_BOOK_SETTINGS);
    assert_eq!(frames[2].0, PACKET_RECIPE_BOOK_ADD);
    assert_eq!(
        decode_recipe_book_settings(&frames[1].1),
        Ok(book.settings())
    );
    let add = decode_recipe_book_add(&frames[2].1).unwrap();
    assert!(add.replace);
    assert_eq!(add.entries.len(), book.entries().len());
    assert!(roundtrip_check(&frames));
    assert_eq!(
        book.remove_payload(&[0, 1]),
        encode_recipe_book_remove(&[0, 1])
    );
}

#[test]
fn missing_provider_degrades_safely_to_empty_book() {
    let mut book = with_book(None);
    assert!(!book.provider_attached());
    assert!(book.entries().is_empty());
    assert_eq!(book.update_recipes_payload(), vec![0, 0]);
    assert_eq!(book.settings_payload(), vec![0; 8]);
    assert_eq!(book.add_payload(true, usize::MAX, 4096), vec![0, 1]);
    assert!(
        book.discover_items(["minecraft:oak_log"], &RecipeBookConfig::default())
            .is_empty()
    );
    assert!(book.unlocked_entries().is_empty());
    assert!(roundtrip_check(
        &book.join_frames(&RecipeBookConfig::default())
    ));
}

struct StubService {
    inner: Arc<dyn RecipeBookService>,
    marker: u64,
}

impl RecipeBookService for StubService {
    fn snapshot(&self) -> qexed_recipe_book::BookSnapshot {
        self.inner.snapshot()
    }
    fn generation(&self) -> u64 {
        self.marker
    }
    fn has_provider(&self) -> bool {
        self.inner.has_provider()
    }
    fn entry(&self, index: i32) -> Option<qexed_recipe_book::BookEntry> {
        self.inner.entry(index)
    }
    fn entry_by_id(&self, recipe_id: &str) -> Option<qexed_recipe_book::BookEntry> {
        self.inner.entry_by_id(recipe_id)
    }
    fn by_output(&self, item: &str) -> Vec<qexed_recipe_book::BookEntry> {
        self.inner.by_output(item)
    }
    fn by_category(&self, category: i32) -> Vec<qexed_recipe_book::BookEntry> {
        self.inner.by_category(category)
    }
    fn unlocked_entries(&self) -> Vec<qexed_recipe_book::BookEntry> {
        self.inner.unlocked_entries()
    }
    fn settings(&self) -> RecipeBookSettings {
        self.inner.settings()
    }
    fn set_settings(&self, settings: RecipeBookSettings) {
        self.inner.set_settings(settings);
    }
    fn set_group(&self, group: BookGroup, open: bool, filtering: bool) {
        self.inner.set_group(group, open, filtering);
    }
    fn unlock_all(&self) {
        self.inner.unlock_all();
    }
    fn discover_items(&self, items: &[String]) -> Vec<(&'static str, Vec<u8>)> {
        self.inner.discover_items(items)
    }
    fn place_recipe(&self, packet: PlaceRecipePacket) -> Option<qexed_recipe_book::PlacedRecipe> {
        self.inner.place_recipe(packet)
    }
    fn join_frames(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)> {
        self.inner.join_frames(config)
    }
    fn refresh_recipes(&self, config: &RecipeBookConfig) -> Vec<(&'static str, Vec<u8>)> {
        self.inner.refresh_recipes(config)
    }
    fn update_recipes_payload(&self) -> Vec<u8> {
        self.inner.update_recipes_payload()
    }
    fn settings_payload(&self) -> Vec<u8> {
        self.inner.settings_payload()
    }
    fn add_payload(&self, replace: bool, max_entries: usize) -> Vec<u8> {
        self.inner.add_payload(replace, max_entries)
    }
    fn remove_payload(&self, indices: &[i32]) -> Vec<u8> {
        self.inner.remove_payload(indices)
    }
}

#[test]
fn priority_replacement_and_cleanup_restore() {
    let config = Arc::new(RwLock::new(RecipeBookConfig::default()));
    let provider: Arc<dyn RecipeProvider> = Arc::new(MockProvider::new());
    let builtin: Arc<dyn RecipeBookService> =
        Arc::new(BuiltinRecipeBookService::new(Some(provider), config));
    let registry = RecipeBookRegistry::new();
    registry.register_with_priority(PLUGIN_ID, 0, builtin.clone());
    assert_eq!(registry.effective().unwrap().generation(), 1);

    registry.register_with_priority(
        "acme.custom",
        100,
        Arc::new(StubService {
            inner: builtin.clone(),
            marker: 777,
        }),
    );
    assert_eq!(registry.effective().unwrap().generation(), 777);

    // 较低优先级不顶替 custom（100），但高于默认（0）
    registry.register_with_priority(
        "acme.low",
        10,
        Arc::new(StubService {
            inner: builtin.clone(),
            marker: 55,
        }),
    );
    assert_eq!(registry.effective().unwrap().generation(), 777);

    assert!(registry.unregister("acme.custom"));
    assert_eq!(registry.effective().unwrap().generation(), 55);
    assert!(registry.unregister("acme.low"));
    assert_eq!(registry.effective().unwrap().generation(), 1);
}

#[test]
fn plugin_lifecycle_with_provider_config_and_recipes_changed_event() {
    let mut host = PluginHost::new(".");
    let shared = host.shared();
    let provider: Arc<dyn RecipeProvider> = Arc::new(MockProvider::new());
    shared
        .services()
        .provide::<dyn RecipeProvider>(provider.clone())
        .unwrap();

    let id = host
        .add_plugin(
            QexedRecipeBookPlugin::manifest(),
            Box::new(QexedRecipeBookPlugin::new()),
        )
        .unwrap();
    assert_eq!(host.plugin_state(&id), Some(PluginState::Discovered));
    host.enable(&id).unwrap();
    assert_eq!(host.plugin_state(&id), Some(PluginState::Enabled));

    let service = service_from_services(shared.services());
    assert!(service.has_provider());
    assert_eq!(service.snapshot().entries.len(), 8);
    assert!(!service.join_frames(&RecipeBookConfig::default()).is_empty());
    let frames = service.discover_items(&["minecraft:oak_log".to_string()]);
    assert_eq!(frames.len(), 1);
    assert_eq!(
        decode_recipe_book_add(&frames[0].1).unwrap().entries.len(),
        1
    );

    // 核心配置事件热更新
    let mut config_event = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: "recipe_book".to_string(),
        content: Some(
            r#"{"send_on_join":false,"auto_unlock":false,"max_display_entries":99999}"#.into(),
        ),
        error: None,
    };
    assert_eq!(
        shared
            .events()
            .publish_to_plugin(PLUGIN_ID, &mut config_event),
        1
    );
    let registry = registry_from_services(shared.services());
    assert!(registry.is_some());

    // 配方变更事件触发刷新并把帧缓存到待下发队列
    let registry = registry.unwrap();
    assert_eq!(
        publish_recipes_changed(shared.events(), "test.override", 1),
        1
    );
    let pending = registry.take_pending_frames();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].0, PACKET_RECIPE_BOOK_ADD);
    assert!(decode_recipe_book_add(&pending[0].1).unwrap().replace);

    host.disable(&id).unwrap();
    assert_eq!(host.plugin_state(&id), Some(PluginState::Disabled));
    assert!(!shared.services().contains::<dyn RecipeBookService>());
    assert_eq!(registry.service_count(), 0);
    assert!(registry.take_pending_frames().is_empty());
    assert_eq!(DelegatingBookService.snapshot().entries.len(), 0);
}

#[test]
fn config_event_clamps_and_ignores_invalid_content() {
    let handle = Arc::new(RwLock::new(RecipeBookConfig::default()));
    let mut event = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: "recipe_book".to_string(),
        content: Some(r#"{"max_display_entries":999999}"#.into()),
        error: None,
    };
    assert!(apply_config_event(&handle, &event));
    assert_eq!(handle.read().unwrap().max_display_entries, 16_384);

    event.content = Some("{invalid json".into());
    assert!(!apply_config_event(&handle, &event));
    assert_eq!(handle.read().unwrap().max_display_entries, 16_384);

    event.plugin_id = "foreign.plugin".into();
    event.content = Some(r#"{"max_display_entries":10}"#.into());
    assert!(!apply_config_event(&handle, &event));
}
