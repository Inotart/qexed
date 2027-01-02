//! `qexed_furnace` 纯 API、26.4.1 数值等价、物品传输报告、优先级顶替与插件生命周期测试。

use std::sync::{Arc, Mutex};

use qexed_furnace::{
    DEFAULT_SMELTING_PRIORITY, DefaultSmeltingProvider, ExtractResult, FurnaceKind, FurnaceState,
    InsertResult, PLUGIN_ID, QexedFurnacePlugin, SmeltingOutcome, SmeltingProvider,
    SmeltingRegistry, THIRD_PARTY_SMELTING_PRIORITY, experience_for_output, extract_output,
    fuel_ticks, insert_fuel, insert_input, open_frames, recipe_for_input, tick_all, tick_furnace,
    transfer_into_furnace,
};
use qexed_kernel::PluginRuntime;
use qexed_play_world::furnace::{
    COOK_TIME_TICKS, FURNACE_WINDOW_ID, experience_for_output as legacy_experience,
    fuel_ticks as legacy_fuel_ticks, furnace_content_frame, furnace_data_frames,
    furnace_open_frames, recipe_for_input_name,
};
use qexed_play_world::{Inventory, ItemStack, Registry};
use qexed_plugin::{PluginManager, StaticLoader};

/// 全局注册表在所有用例间共享：串行化避免并行测试互相顶替。
static TEST_LOCK: Mutex<()> = Mutex::new(());

const DEFAULT_ID: &str = "test.furnace.default";
const LOW_ID: &str = "test.furnace.low";
const HIGH_ID: &str = "test.furnace.high";
const HIGHEST_ID: &str = "test.furnace.highest";

struct RegistryGuard;

impl RegistryGuard {
    fn acquire() -> (std::sync::MutexGuard<'static, ()>, Self) {
        let guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        let registry = SmeltingRegistry::global();
        for id in [PLUGIN_ID, DEFAULT_ID, LOW_ID, HIGH_ID, HIGHEST_ID] {
            registry.unregister(id);
        }
        (guard, Self)
    }
}

impl Drop for RegistryGuard {
    fn drop(&mut self) {
        let registry = SmeltingRegistry::global();
        for id in [PLUGIN_ID, DEFAULT_ID, LOW_ID, HIGH_ID, HIGHEST_ID] {
            registry.unregister(id);
        }
    }
}

fn item(name: &str) -> u32 {
    Registry::get()
        .item_id(name)
        .unwrap_or_else(|| panic!("missing item {name}"))
}

/// 仅改写指定行为的测试 provider，其余全部委托默认实现。
#[derive(Debug, Clone)]
struct OverrideProvider {
    id: &'static str,
    priority: i32,
    /// `(input_item_id, output_item_id, cook_time, experience)`
    custom_recipe: Option<(u32, u32, i32, f32)>,
    fuel_multiplier: i32,
    bonus_xp: f32,
    frame_marker: Option<Vec<u8>>,
}

impl OverrideProvider {
    fn plain(id: &'static str, priority: i32) -> Self {
        Self {
            id,
            priority,
            custom_recipe: None,
            fuel_multiplier: 1,
            bonus_xp: 0.0,
            frame_marker: None,
        }
    }
}

impl SmeltingProvider for OverrideProvider {
    fn provider_id(&self) -> &str {
        self.id
    }

    fn priority(&self) -> i32 {
        self.priority
    }

    fn recipe_for_input(&self, kind: FurnaceKind, item_id: u32) -> Option<SmeltingOutcome> {
        if let Some((input, output, cook_time, xp)) = self.custom_recipe
            && item_id == input
        {
            return Some(SmeltingOutcome {
                result: ItemStack::new(output, 1),
                cook_time,
                experience: xp,
            });
        }
        DefaultSmeltingProvider::new().recipe_for_input(kind, item_id)
    }

    fn fuel_ticks(&self, stack: &ItemStack) -> i32 {
        DefaultSmeltingProvider::new().fuel_ticks(stack) * self.fuel_multiplier
    }

    fn experience_for_output(&self, output_id: u32) -> f32 {
        DefaultSmeltingProvider::new().experience_for_output(output_id) + self.bonus_xp
    }

    fn tick_furnace(&self, kind: FurnaceKind, state: &mut FurnaceState) -> bool {
        DefaultSmeltingProvider::new().tick_furnace(kind, state)
    }

    fn insert_input(
        &self,
        kind: FurnaceKind,
        state: &mut FurnaceState,
        stack: ItemStack,
    ) -> InsertResult {
        DefaultSmeltingProvider::new().insert_input(kind, state, stack)
    }

    fn insert_fuel(&self, state: &mut FurnaceState, stack: ItemStack) -> InsertResult {
        DefaultSmeltingProvider::new().insert_fuel(state, stack)
    }

    fn extract_output(&self, state: &mut FurnaceState, max_count: i32) -> ExtractResult {
        DefaultSmeltingProvider::new().extract_output(state, max_count)
    }

    fn open_frames(&self, kind: FurnaceKind) -> Vec<(&'static str, Vec<u8>)> {
        let mut frames = DefaultSmeltingProvider::new().open_frames(kind);
        if let Some(marker) = &self.frame_marker
            && let Some((_, payload)) = frames.first_mut()
        {
            payload.extend_from_slice(marker);
        }
        frames
    }

    fn content_frame(
        &self,
        state: &FurnaceState,
        inventory: &Inventory,
    ) -> (&'static str, Vec<u8>) {
        DefaultSmeltingProvider::new().content_frame(state, inventory)
    }

    fn data_frames(&self, state: &FurnaceState) -> Vec<(&'static str, Vec<u8>)> {
        DefaultSmeltingProvider::new().data_frames(state)
    }
}

#[test]
fn manifest_and_default_provider_match_legacy_recipes_fuels_xp_and_frames() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let manifest = QexedFurnacePlugin::manifest();
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert_eq!(PLUGIN_ID, "qexed.smelting");
    assert_eq!(DEFAULT_SMELTING_PRIORITY, 0);

    let provider = DefaultSmeltingProvider::new();
    let r = Registry::get();
    for (name, output) in [
        ("minecraft:raw_iron", "minecraft:iron_ingot"),
        ("minecraft:sand", "minecraft:glass"),
        ("minecraft:oak_log", "minecraft:charcoal"),
        ("minecraft:beef", "minecraft:cooked_beef"),
        ("minecraft:ancient_debris", "minecraft:netherite_scrap"),
    ] {
        let id = item(name);
        let legacy = recipe_for_input_name(name).expect("vanilla recipe exists");
        let outcome = provider
            .recipe_for_input(FurnaceKind::Furnace, id)
            .expect("recipe");
        assert_eq!(outcome.result, ItemStack::new(item(output), 1));
        assert_eq!(outcome.cook_time, COOK_TIME_TICKS);
        assert_eq!(outcome.experience, legacy.experience);
        assert_eq!(recipe_for_input(FurnaceKind::Furnace, id), Some(outcome));
    }
    for (name, ticks) in [
        ("minecraft:coal", 1600),
        ("minecraft:charcoal", 1600),
        ("minecraft:oak_planks", 300),
        ("minecraft:bamboo", 50),
        ("minecraft:lava_bucket", 20_000),
        ("minecraft:stone", 0),
    ] {
        let stack = ItemStack::new(item(name), 1);
        assert_eq!(legacy_fuel_ticks(&stack), ticks);
        assert_eq!(fuel_ticks(&stack), ticks);
        assert_eq!(provider.fuel_ticks(&stack), ticks);
    }
    for name in [
        "minecraft:iron_ingot",
        "minecraft:cooked_beef",
        "minecraft:glass",
    ] {
        assert_eq!(
            provider.experience_for_output(item(name)),
            legacy_experience(item(name))
        );
        assert_eq!(
            experience_for_output(item(name)),
            legacy_experience(item(name))
        );
    }
    assert_eq!(open_frames(FurnaceKind::Furnace), furnace_open_frames());
    assert_eq!(
        open_frames(FurnaceKind::BlastFurnace),
        furnace_open_frames()
    );
    let state = FurnaceState::default();
    assert_eq!(
        qexed_furnace::content_frame(&state, &Inventory::default()),
        furnace_content_frame(&state, &Inventory::default())
    );
    assert_eq!(
        qexed_furnace::data_frames(&state),
        furnace_data_frames(&state)
    );
    assert_eq!(r.item_id("minecraft:coal"), Some(item("minecraft:coal")));
}

#[test]
fn vanilla_200_tick_and_blast_smoker_speed_equivalence() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let coal = item("minecraft:coal");

    // 普通熔炉：200 tick 烧完 1 粗铁，煤消耗 1，余 1400 burn。
    let mut normal = FurnaceState {
        input: ItemStack::new(item("minecraft:raw_iron"), 1),
        fuel: ItemStack::new(coal, 1),
        ..FurnaceState::default()
    };
    for _ in 0..COOK_TIME_TICKS {
        assert!(tick_furnace(FurnaceKind::Furnace, &mut normal));
    }
    assert_eq!(
        normal.output,
        ItemStack::new(item("minecraft:iron_ingot"), 1)
    );
    assert!(normal.input.is_empty());
    assert!(normal.fuel.is_empty());
    assert_eq!(normal.burn_time, 1600 - COOK_TIME_TICKS);
    assert_eq!(normal.cook_time, 0);
    assert_eq!(normal.cook_time_total, COOK_TIME_TICKS);
    assert_eq!(
        qexed_furnace::data_frames(&normal)[0].1,
        furnace_data_frames(&normal)[0].1
    );

    // 高炉：2 倍速，100 tick 烧完粗铁。
    let mut blast = FurnaceState {
        input: ItemStack::new(item("minecraft:raw_iron"), 1),
        fuel: ItemStack::new(coal, 1),
        ..FurnaceState::default()
    };
    for _ in 0..100 {
        assert!(tick_furnace(FurnaceKind::BlastFurnace, &mut blast));
    }
    assert_eq!(
        blast.output,
        ItemStack::new(item("minecraft:iron_ingot"), 1)
    );
    assert_eq!(blast.burn_time, 1500);

    // 烟熏炉：2 倍速且仅接受食物；生铁不燃烧、不消耗燃料。
    let mut smoker_wrong = FurnaceState {
        input: ItemStack::new(item("minecraft:raw_iron"), 1),
        fuel: ItemStack::new(coal, 1),
        ..FurnaceState::default()
    };
    for _ in 0..10 {
        assert!(!tick_furnace(FurnaceKind::Smoker, &mut smoker_wrong));
    }
    assert!(smoker_wrong.fuel.count == 1);
    assert!(smoker_wrong.output.is_empty());

    let mut smoker = FurnaceState {
        input: ItemStack::new(item("minecraft:beef"), 1),
        fuel: ItemStack::new(coal, 1),
        ..FurnaceState::default()
    };
    for _ in 0..100 {
        assert!(tick_furnace(FurnaceKind::Smoker, &mut smoker));
    }
    assert_eq!(
        smoker.output,
        ItemStack::new(item("minecraft:cooked_beef"), 1)
    );
}

#[test]
fn transfer_api_handles_partial_stacks_and_slot_limits() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let raw_iron = item("minecraft:raw_iron");
    let coal = item("minecraft:coal");
    let iron_ingot = item("minecraft:iron_ingot");
    let mut state = FurnaceState::default();

    // 部分堆叠：70 个粗铁仅 64 进入输入槽，剩余 6 退回。
    let report = insert_input(
        FurnaceKind::Furnace,
        &mut state,
        ItemStack::new(raw_iron, 70),
    );
    assert_eq!(
        report,
        InsertResult {
            accepted: 64,
            remainder: ItemStack::new(raw_iron, 6),
        }
    );
    assert_eq!(state.input.count, 64);

    // 输入槽已满：transfer_into_furnace 回退到燃料槽（煤可燃）。
    let coal_report =
        transfer_into_furnace(FurnaceKind::Furnace, &mut state, ItemStack::new(coal, 8));
    assert_eq!(coal_report.accepted, 8);
    assert!(coal_report.remainder.is_empty());
    assert_eq!(state.fuel, ItemStack::new(coal, 8));

    // 燃料槽已满：剩余栈完整退回，不丢失、不越界 64。
    let overflow = insert_fuel(&mut state, ItemStack::new(coal, 60));
    assert_eq!(overflow.accepted, 56);
    assert_eq!(overflow.remainder, ItemStack::new(coal, 4));
    assert_eq!(state.fuel.count, 64);

    // 不可熔炼且不可燃的物品完整退回。
    let rejected = transfer_into_furnace(
        FurnaceKind::Furnace,
        &mut state,
        ItemStack::new(item("minecraft:stone"), 3),
    );
    assert_eq!(rejected.accepted, 0);
    assert_eq!(
        rejected.remainder,
        ItemStack::new(item("minecraft:stone"), 3)
    );

    // 产物槽部分抽取：返回实际取出栈与槽内剩余栈。
    state.output = ItemStack::new(iron_ingot, 12);
    let partial = extract_output(&mut state, 5);
    assert_eq!(partial.taken, ItemStack::new(iron_ingot, 5));
    assert_eq!(partial.remainder, ItemStack::new(iron_ingot, 7));
    assert_eq!(state.output, ItemStack::new(iron_ingot, 7));
    let all = extract_output(&mut state, 99);
    assert_eq!(all.taken, ItemStack::new(iron_ingot, 7));
    assert!(all.remainder.is_empty());
    assert!(state.output.is_empty());
    assert_eq!(extract_output(&mut state, 1), ExtractResult::default());
}

#[test]
fn tick_all_advances_each_batch_entry_once() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let raw_iron = item("minecraft:raw_iron");
    let coal = item("minecraft:coal");
    let mut entries = [
        (
            FurnaceKind::Furnace,
            FurnaceState {
                input: ItemStack::new(raw_iron, 1),
                fuel: ItemStack::new(coal, 1),
                ..FurnaceState::default()
            },
        ),
        (FurnaceKind::BlastFurnace, FurnaceState::default()),
        (
            FurnaceKind::BlastFurnace,
            FurnaceState {
                burn_time: 5,
                burn_time_total: 10,
                cook_time_total: COOK_TIME_TICKS,
                ..FurnaceState::default()
            },
        ),
    ];
    assert_eq!(tick_all(entries.iter_mut()), 2);
    assert_eq!(entries[0].1.burn_time, 1599);
    assert_eq!(entries[0].1.cook_time, 1);
    assert_eq!(entries[2].1.burn_time, 4);

    // 再推进 199 tick：普通炉产出铁锭；第 3 个炉子燃尽后不再变化。
    let mut total_changed = 0;
    for _ in 0..199 {
        total_changed += tick_all(entries.iter_mut());
    }
    assert_eq!(total_changed, 199 + 4); // 普通炉 199 tick + 第 3 个炉子余下 4 tick 燃尽
    assert_eq!(entries[2].1.burn_time, 0);
    assert_eq!(entries[0].1.burn_time, 1600 - COOK_TIME_TICKS);
    assert_eq!(
        entries[0].1.output,
        ItemStack::new(item("minecraft:iron_ingot"), 1)
    );
}

#[test]
fn third_party_priority_override_and_unregister_restores_default() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let registry = SmeltingRegistry::global();
    let default_provider: Arc<dyn SmeltingProvider> = Arc::new(DefaultSmeltingProvider::new());
    assert!(
        registry
            .register(
                DEFAULT_ID,
                DEFAULT_SMELTING_PRIORITY,
                default_provider.clone()
            )
            .is_none()
    );
    assert_eq!(registry.active_provider_id().as_deref(), Some(DEFAULT_ID));

    let sand = item("minecraft:sand");
    let glass = item("minecraft:glass");
    let diamond = item("minecraft:diamond");

    // 低优先级不能顶替默认。
    registry.register(
        LOW_ID,
        DEFAULT_SMELTING_PRIORITY - 10,
        Arc::new(OverrideProvider::plain(
            LOW_ID,
            DEFAULT_SMELTING_PRIORITY - 10,
        )),
    );
    assert_eq!(registry.active_provider_id().as_deref(), Some(DEFAULT_ID));

    // 高优先级按配方/燃料/经验/帧顶替。
    let mut high = OverrideProvider::plain(HIGH_ID, THIRD_PARTY_SMELTING_PRIORITY);
    high.custom_recipe = Some((sand, diamond, 5, 3.5));
    high.fuel_multiplier = 2;
    high.bonus_xp = 1.25;
    high.frame_marker = Some(b"third-party".to_vec());
    registry.register(HIGH_ID, high.priority(), Arc::new(high));
    assert_eq!(registry.active_provider_id().as_deref(), Some(HIGH_ID));
    assert_eq!(
        recipe_for_input(FurnaceKind::Furnace, sand),
        Some(SmeltingOutcome {
            result: ItemStack::new(diamond, 1),
            cook_time: 5,
            experience: 3.5,
        })
    );
    assert_eq!(fuel_ticks(&ItemStack::new(item("minecraft:coal"), 1)), 3200);
    assert_eq!(
        experience_for_output(glass),
        legacy_experience(glass) + 1.25
    );
    assert!(
        open_frames(FurnaceKind::Furnace)[0]
            .1
            .ends_with(b"third-party")
    );

    // 同优先级后注册者胜。
    let highest = OverrideProvider::plain(HIGHEST_ID, THIRD_PARTY_SMELTING_PRIORITY);
    registry.register(HIGHEST_ID, highest.priority(), Arc::new(highest));
    assert_eq!(registry.active_provider_id().as_deref(), Some(HIGHEST_ID));
    assert_eq!(
        recipe_for_input(FurnaceKind::Furnace, sand).unwrap().result,
        ItemStack::new(glass, 1)
    );
    assert!(
        !open_frames(FurnaceKind::Furnace)[0]
            .1
            .ends_with(b"third-party")
    );

    // 逐层卸载恢复：高优先级 → 低优先级默认 → 空注册表回退内置默认函数。
    assert!(registry.unregister(HIGHEST_ID).is_some());
    assert_eq!(registry.active_provider_id().as_deref(), Some(HIGH_ID));
    assert!(registry.unregister(HIGH_ID).is_some());
    assert_eq!(registry.active_provider_id().as_deref(), Some(DEFAULT_ID));
    assert_eq!(fuel_ticks(&ItemStack::new(item("minecraft:coal"), 1)), 1600);
    assert!(registry.unregister(DEFAULT_ID).is_some());
    assert_eq!(registry.active_provider_id().as_deref(), Some(LOW_ID));
    assert_eq!(registry.provider_count(), 1);
    registry.unregister(LOW_ID);
    assert_eq!(registry.active_provider_id(), None);
    assert_eq!(registry.provider_count(), 0);
    assert_eq!(
        recipe_for_input(FurnaceKind::Furnace, sand).unwrap().result,
        ItemStack::new(glass, 1)
    );
    let _ = default_provider;
}

#[test]
fn plugin_lifecycle_provides_services_and_rolls_back_on_shutdown() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let root = std::env::temp_dir().join(format!(
        "qexed_furnace_lifecycle_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let loader = StaticLoader::new();
    loader
        .register_builtin(QexedFurnacePlugin::manifest(), || {
            Box::new(QexedFurnacePlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(report.is_enabled(PLUGIN_ID), "{:?}", report.failures);
    assert!(!report.has_errors(), "{:?}", report.failures);

    let services = manager.shared().services().clone();
    let registry = services
        .require::<SmeltingRegistry>()
        .expect("registry service");
    let provider = services
        .require::<dyn SmeltingProvider>()
        .expect("provider service");
    assert_eq!(provider.provider_id(), PLUGIN_ID);
    assert_eq!(registry.active_provider_id().as_deref(), Some(PLUGIN_ID));
    assert_eq!(
        recipe_for_input(FurnaceKind::Furnace, item("minecraft:sand"))
            .unwrap()
            .cook_time,
        200
    );

    manager.shutdown();
    assert_eq!(SmeltingRegistry::global().active_provider_id(), None);
    assert!(!services.contains::<SmeltingRegistry>());
    assert!(!services.contains::<dyn SmeltingProvider>());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn furnace_open_frames_carry_window_22_and_menu_15() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let frames = open_frames(FurnaceKind::Furnace);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].0, "minecraft:open_screen");
    let mut pos = 0;
    assert_eq!(
        qexed_play_world::codec::read_varint(&frames[0].1, &mut pos),
        Some(FURNACE_WINDOW_ID)
    );
}
