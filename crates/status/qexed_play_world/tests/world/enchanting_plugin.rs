//! 附魔内置插件契约与 `PlayWorld` 接线集成测试。
//!
//! 覆盖：26.4.1 默认三档选项/结算逐字节等价、第三方 provider 覆盖选项/结算/物品应用、
//! 优先级排序与顶替/卸载恢复、无 provider 回退、内核插件生命周期与配置事件。

use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use bytes::BytesMut;
use qexed_kernel::{
    EventBus, EventPriority, KernelError, Plugin, PluginConfigRead, PluginContext, PluginHost,
    PluginManifest,
};
use qexed_play_world::codec::{
    PACKET_CONTAINER_SET_DATA, SERVERBOUND_CONTAINER_BUTTON_CLICK, SERVERBOUND_CONTAINER_CLICK,
    write_varint,
};
use qexed_play_world::enchanting::{
    self, DefaultEnchantingProvider, EnchantingProvider, EnchantingRegistry, EnchantingSession,
    OPTION_COUNT, default_option_clue, default_options_for, default_roll_option,
};
use qexed_play_world::enchantment;
use qexed_play_world::{ItemStack, PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner())
}

/// 序列化全局服务桥绑定，并在作用域结束时清理注册与绑定。
struct BoundGuard {
    registry: EnchantingRegistry,
}

impl BoundGuard {
    fn bind(registry: EnchantingRegistry) -> Self {
        registry.bind();
        Self { registry }
    }
}

impl Drop for BoundGuard {
    fn drop(&mut self) {
        self.registry.clear();
        self.registry.unbind();
    }
}

fn test_world() -> Arc<PlayWorld> {
    PlayWorld::with_view_radius(CoreSdk::default(), 0)
}

fn sword_stack() -> ItemStack {
    ItemStack::new(
        Registry::get().item_id("minecraft:diamond_sword").unwrap(),
        1,
    )
}

fn pickaxe_session(seed: i64, bookshelves: i32) -> EnchantingSession {
    let mut session = EnchantingSession::new("minecraft:overworld".into(), 8, 63, 8, seed);
    session.item = ItemStack::new(
        Registry::get()
            .item_id("minecraft:diamond_pickaxe")
            .unwrap(),
        1,
    );
    session.bookshelves = bookshelves;
    session.recompute();
    session
}

fn inbound(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::new();
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn container_click(container_id: i32, slot: i16, button: u8) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, container_id);
    write_varint(&mut body, 0);
    body.extend_from_slice(&slot.to_be_bytes());
    body.push(button);
    write_varint(&mut body, 0);
    inbound(SERVERBOUND_CONTAINER_CLICK, &body)
}

fn enchant_button_frame(button: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, enchanting::ENCHANTING_WINDOW_ID);
    write_varint(&mut body, button);
    inbound(SERVERBOUND_CONTAINER_BUTTON_CLICK, &body)
}

fn data_map(frames: &[(&'static str, Vec<u8>)]) -> BTreeMap<i16, i16> {
    let mut map = BTreeMap::new();
    for (packet, payload) in frames {
        if *packet != PACKET_CONTAINER_SET_DATA {
            continue;
        }
        let len = payload.len();
        let property = i16::from_be_bytes([payload[len - 4], payload[len - 3]]);
        let value = i16::from_be_bytes([payload[len - 2], payload[len - 1]]);
        assert_eq!(
            map.insert(property, value),
            None,
            "duplicate property {property}"
        );
    }
    map
}

/// 只覆写指定能力的测试 provider（其余沿用 26.4.1 默认实现）。
struct TestProvider {
    options: Option<[Option<enchanting::EnchantOption>; OPTION_COUNT]>,
    clue: Option<(i32, i32)>,
    roll: Option<ItemStack>,
    apply_count: Arc<AtomicUsize>,
    roll_count: Arc<AtomicUsize>,
    custom_apply: Option<String>,
}

impl TestProvider {
    fn new() -> Self {
        Self {
            options: None,
            clue: None,
            roll: None,
            apply_count: Arc::new(AtomicUsize::new(0)),
            roll_count: Arc::new(AtomicUsize::new(0)),
            custom_apply: None,
        }
    }

    fn with_options(mut self, options: [Option<enchanting::EnchantOption>; OPTION_COUNT]) -> Self {
        self.options = Some(options);
        self
    }

    fn with_clue(mut self, clue: (i32, i32)) -> Self {
        self.clue = Some(clue);
        self
    }

    fn with_roll(mut self, roll: ItemStack) -> Self {
        self.roll = Some(roll);
        self
    }

    fn with_custom_apply(mut self, id: &'static str) -> Self {
        self.custom_apply = Some(id.to_string());
        self
    }
}

impl EnchantingProvider for TestProvider {
    fn options_for(&self, session: &EnchantingSession) -> enchanting::EnchantOptions {
        if session.used {
            return [None; OPTION_COUNT];
        }
        self.options.unwrap_or_else(|| default_options_for(session))
    }

    fn clue_for_slot(&self, session: &EnchantingSession, index: usize) -> Option<(i32, i32)> {
        if self.clue.is_some() && !session.item.is_empty() && session.options[index].is_some() {
            self.clue
        } else {
            default_option_clue(session, index)
        }
    }

    fn roll_option(&self, session: &EnchantingSession, index: usize) -> Option<ItemStack> {
        self.roll_count.fetch_add(1, Ordering::SeqCst);
        if let Some(roll) = &self.roll
            && session.options[index].is_some()
        {
            return Some(roll.clone());
        }
        enchanting::default_roll_option_with(session, index, |stack, raw, level| {
            self.apply_enchantment(stack, raw, level)
        })
    }

    fn apply_enchantment(&self, stack: &mut ItemStack, raw: &str, level: i32) -> bool {
        self.apply_count.fetch_add(1, Ordering::SeqCst);
        if let Some(custom) = &self.custom_apply
            && !stack.is_empty()
        {
            if stack.enchantments.iter().any(|e| e.id == *custom) {
                return false;
            }
            stack.enchantments.push(qexed_plugin_api::ItemEnchantment {
                id: custom.clone(),
                level: level.clamp(1, 5),
            });
            return true;
        }
        enchantment::apply_enchantment(stack, raw, level)
    }
}

const TEST_MANIFEST: &str = r#"
id = "test.enchanting_host"
version = "0.1.0"
api = "0.1"
runtime = "static"
entry = "unused"
"#;

/// 模拟 `qexed_enchanting` 的内核服务注册 + on_cleanup 回滚。
struct HostPlugin;

impl Plugin for HostPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = match ctx.require::<EnchantingRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(EnchantingRegistry::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };
        registry.register_default("qexed.enchanting", Arc::new(DefaultEnchantingProvider));
        registry.bind();
        ctx.on_cleanup(move || {
            registry.remove_plugin("qexed.enchanting");
            registry.unbind();
        });
        Ok(())
    }
}

/// 模拟第三方插件按优先级顶替并在卸载后恢复。
struct OverridePlugin {
    priority: i32,
    provider: Arc<dyn EnchantingProvider>,
}

impl Plugin for OverridePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let registry = match ctx.require::<EnchantingRegistry>() {
            Ok(existing) => (*existing).clone(),
            Err(_) => {
                let created = Arc::new(EnchantingRegistry::default());
                ctx.provide(created.clone())?;
                (*created).clone()
            }
        };
        let id = ctx.id().as_str().to_string();
        registry.register_with_priority(id.clone(), self.priority, self.provider.clone());
        registry.bind();
        ctx.on_cleanup(move || {
            registry.unregister(&id);
        });
        Ok(())
    }
}

#[test]
fn default_options_clues_and_roll_are_byte_for_byte_equivalent_to_vanilla() {
    let _guard = test_lock();
    assert!(enchanting::bound_enchanting_registry().is_none());

    let session = pickaxe_session(42, 10);
    assert_eq!(session.options, default_options_for(&session));
    assert_eq!(session.options.map(|o| o.unwrap().cost_levels), [8, 18, 30]);
    assert_eq!(
        session.options.map(|o| o.unwrap().table_level),
        [20, 30, 30]
    );
    for index in 0..OPTION_COUNT {
        assert_eq!(
            session.option_clue(index),
            default_option_clue(&session, index)
        );
        assert_eq!(
            session.roll_option(index),
            default_roll_option(&session, index)
        );
    }
    let default_frames = enchanting::enchanting_data_frames(&session);
    let provider_frames =
        enchanting::enchanting_data_frames_with(&session, &DefaultEnchantingProvider);
    assert_eq!(default_frames, provider_frames);
    assert_eq!(data_map(&default_frames).len(), 10);
}

#[test]
fn no_provider_falls_back_to_builtin_default_in_play_world_with_zero_regression() {
    let _guard = test_lock();
    assert!(enchanting::bound_enchanting_registry().is_none());
    assert_eq!(enchanting::active_provider_plugin(), None);

    let world = test_world();
    let alice = Uuid::from_u128(0x8001);
    world.spawn_frames_for(&alice, "Alice");
    assert!(world.give_item_for(&alice, 0, "minecraft:diamond_sword", 1, None));
    assert!(world.enchant_selected(&alice, "sharpness", 9));
    let snapshot = world.session_snapshot(&alice).unwrap();
    assert_eq!(snapshot.inventory.get(0).enchantments[0].id, "sharpness");
    assert_eq!(snapshot.inventory.get(0).enchantments[0].level, 5);
    assert!(
        !world.enchant_selected(&alice, "smite", 5),
        "互斥附魔必须拒绝"
    );

    let opened = world.open_enchanting_table_for(&alice, "minecraft:overworld", 8, 63, 8);
    let empty_session = EnchantingSession::new("minecraft:overworld".into(), 8, 63, 8, 0);
    let opened_map = data_map(&opened);
    let default_map = data_map(&enchanting::enchanting_data_frames(&empty_session));
    for prop in [0, 1, 2, 4, 5, 6, 7, 8, 9] {
        assert_eq!(opened_map[&prop], default_map[&prop], "property {prop}");
    }
}

#[test]
fn third_party_provider_overrides_table_options_and_clues_in_play_world() {
    let _guard = test_lock();
    let registry = EnchantingRegistry::default();
    registry.register_default("qexed.enchanting", Arc::new(DefaultEnchantingProvider));
    let custom = Arc::new(
        TestProvider::new()
            .with_options([
                Some(enchanting::EnchantOption {
                    cost_levels: 3,
                    lapis_cost: 1,
                    table_level: 10,
                }),
                Some(enchanting::EnchantOption {
                    cost_levels: 9,
                    lapis_cost: 1,
                    table_level: 20,
                }),
                Some(enchanting::EnchantOption {
                    cost_levels: 27,
                    lapis_cost: 2,
                    table_level: 30,
                }),
            ])
            .with_clue((
                enchantment::enchantment_registry_id("sharpness").unwrap(),
                4,
            )),
    );
    registry.register("rpg.enchanting", custom);
    let _bound = BoundGuard::bind(registry);

    let world = test_world();
    let alice = Uuid::from_u128(0x8002);
    world.spawn_frames_for(&alice, "Alice");
    let opened = world.open_enchanting_table_for(&alice, "minecraft:overworld", 8, 63, 8);
    let frames = data_map(&opened);
    assert_eq!(frames[&0], 3);
    assert_eq!(frames[&1], 9);
    assert_eq!(frames[&2], 27);
    // 空槽无选项：提示仍为 -1；有物品时才由 provider.clue_for_slot 给出自定义提示。
    for prop in 4..=9 {
        assert_eq!(frames[&prop], -1);
    }

    let mut session = pickaxe_session(42, 0);
    session.recompute_with(enchanting::active_provider().as_ref());
    let custom_frames =
        enchanting::enchanting_data_frames_with(&session, enchanting::active_provider().as_ref());
    let custom_map = data_map(&custom_frames);
    assert_eq!(
        custom_map[&4],
        enchantment::enchantment_registry_id("sharpness").unwrap() as i16
    );
    assert_eq!(custom_map[&7], 4);
}

#[test]
fn third_party_provider_overrides_item_enchantment_application_and_restores() {
    let _guard = test_lock();
    let registry = EnchantingRegistry::default();
    registry.register_default("qexed.enchanting", Arc::new(DefaultEnchantingProvider));
    let custom = Arc::new(TestProvider::new().with_custom_apply("rpg:custom_curse"));
    let apply_count = custom.apply_count.clone();
    registry.register("rpg.enchanting", custom);
    let _bound = BoundGuard::bind(registry.clone());

    let world = test_world();
    let alice = Uuid::from_u128(0x8003);
    world.spawn_frames_for(&alice, "Alice");
    assert!(world.give_item_for(&alice, 0, "minecraft:diamond_sword", 1, None));
    assert!(world.enchant_selected(&alice, "sharpness", 5));
    assert_eq!(apply_count.load(Ordering::SeqCst), 1);
    let snapshot = world.session_snapshot(&alice).unwrap();
    assert_eq!(
        snapshot.inventory.get(0).enchantments[0].id,
        "rpg:custom_curse"
    );
    assert_eq!(snapshot.inventory.get(0).enchantments[0].level, 5);

    registry.unregister("rpg.enchanting");
    assert_eq!(
        enchanting::active_provider_plugin().as_deref(),
        Some("qexed.enchanting")
    );
    assert!(world.enchant_selected(&alice, "unbreaking", 3));
    assert_eq!(
        apply_count.load(Ordering::SeqCst),
        1,
        "卸载后不再调用第三方 provider"
    );
    let snapshot = world.session_snapshot(&alice).unwrap();
    assert!(
        snapshot
            .inventory
            .get(0)
            .enchantments
            .iter()
            .any(|e| e.id == "unbreaking")
    );
}

#[test]
fn enchanting_button_click_delegates_to_provider_option_and_roll() {
    let _guard = test_lock();
    let registry = EnchantingRegistry::default();
    let mut free_options = [None; OPTION_COUNT];
    free_options[0] = Some(enchanting::EnchantOption {
        cost_levels: 0,
        lapis_cost: 0,
        table_level: 10,
    });
    let custom = Arc::new(
        TestProvider::new()
            .with_options(free_options)
            .with_roll(sword_stack()),
    );
    let roll_count = custom.roll_count.clone();
    registry.register("zero.cost", custom);
    let _bound = BoundGuard::bind(registry);

    let world = test_world();
    let alice = Uuid::from_u128(0x8004);
    world.spawn_frames_for(&alice, "Alice");
    assert!(world.give_item_for(&alice, 9, "minecraft:diamond_sword", 1, None));
    world.open_enchanting_table_for(&alice, "minecraft:overworld", 8, 63, 8);
    // 槽 2 -> 槽 0：把背包槽 9 的钻石剑放入附魔台物品槽。
    world.handle_inbound_for(
        &alice,
        &container_click(enchanting::ENCHANTING_WINDOW_ID, 2, 0),
    );
    world.handle_inbound_for(
        &alice,
        &container_click(enchanting::ENCHANTING_WINDOW_ID, 0, 0),
    );
    let before = world.handle_inbound_for(&alice, &enchant_button_frame(0));
    assert_eq!(roll_count.load(Ordering::SeqCst), 1);
    assert_eq!(data_map(&before)[&0], 0, "按钮结算后选项清空");
    // used 后重复点击不得再次调用 provider.roll_option。
    world.handle_inbound_for(&alice, &enchant_button_frame(0));
    assert_eq!(roll_count.load(Ordering::SeqCst), 1);
}

#[test]
fn priority_ordering_tie_break_and_unregister_restore_default() {
    let _guard = test_lock();
    let registry = EnchantingRegistry::default();
    registry.register_default("qexed.enchanting", Arc::new(DefaultEnchantingProvider));
    registry.register_with_priority("low", -1, Arc::new(TestProvider::new()));
    registry.register_with_priority("mid_a", 5, Arc::new(TestProvider::new()));
    registry.register_with_priority("mid_b", 5, Arc::new(TestProvider::new()));
    registry.register_with_priority("high", 10, Arc::new(TestProvider::new()));
    let _bound = BoundGuard::bind(registry.clone());

    assert_eq!(registry.active_plugin().as_deref(), Some("high"));
    assert_eq!(registry.provider_count(), 5);
    assert!(registry.is_overridden());

    assert!(registry.unregister("high"));
    assert_eq!(
        registry.active_plugin().as_deref(),
        Some("mid_b"),
        "同优先级后注册优先"
    );

    assert_eq!(registry.remove_plugin("mid_b"), 1);
    assert_eq!(registry.active_plugin().as_deref(), Some("mid_a"));

    registry.remove_plugin("mid_a");
    registry.remove_plugin("low");
    assert_eq!(
        registry.active_plugin().as_deref(),
        Some("qexed.enchanting")
    );
    assert!(!registry.is_overridden());

    registry.remove_plugin("qexed.enchanting");
    assert_eq!(registry.active_plugin(), None);
    assert_eq!(enchanting::active_provider_plugin(), None);
    // 完全无注册时仍返回内置 26.4.1 默认。
    assert_eq!(
        enchanting::active_provider().options_for(&pickaxe_session(42, 0)),
        default_options_for(&pickaxe_session(42, 0))
    );
}

#[test]
fn kernel_plugin_lifecycle_registers_service_overrides_and_cleans_up() {
    let _guard = test_lock();
    let root = std::env::temp_dir().join(format!(
        "qexed_enchanting_plugin_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut host = PluginHost::new(&root);
    let host_id = host
        .add_plugin(
            PluginManifest::parse_toml(TEST_MANIFEST).unwrap(),
            Box::new(HostPlugin),
        )
        .unwrap();
    host.enable(&host_id).unwrap();

    let services = host.shared().services().clone();
    let registry = services
        .get::<EnchantingRegistry>()
        .expect("ctx.provide 发布服务");
    assert_eq!(
        registry.active_plugin().as_deref(),
        Some("qexed.enchanting")
    );
    assert_eq!(
        enchanting::active_provider_plugin().as_deref(),
        Some("qexed.enchanting")
    );

    let manifest = PluginManifest::parse_toml(
        r#"
id = "test.enchanting_override"
version = "0.1.0"
api = "0.1"
runtime = "static"
entry = "unused"
"#,
    )
    .unwrap();
    let override_id = host
        .add_plugin(
            manifest,
            Box::new(OverridePlugin {
                priority: 10,
                provider: Arc::new(TestProvider::new().with_options([None; OPTION_COUNT])),
            }),
        )
        .unwrap();
    host.enable(&override_id).unwrap();
    assert_eq!(
        registry.active_plugin().as_deref(),
        Some("test.enchanting_override")
    );

    let world = test_world();
    let alice = Uuid::from_u128(0x8005);
    world.spawn_frames_for(&alice, "Alice");
    let open = world.open_enchanting_table_for(&alice, "minecraft:overworld", 8, 63, 8);
    assert_eq!(data_map(&open)[&0], 0);

    host.disable(&override_id).unwrap();
    assert_eq!(
        registry.active_plugin().as_deref(),
        Some("qexed.enchanting")
    );
    host.disable(&host_id).unwrap();
    assert!(!services.contains::<EnchantingRegistry>());
    assert_eq!(enchanting::active_provider_plugin(), None);
    assert!(!registry.unbind(), "on_cleanup 已解绑");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn config_read_event_updates_enchanting_provider_options() {
    let _guard = test_lock();
    let shared_config = Arc::new(Mutex::new(true));
    let config_flag = shared_config.clone();
    let events = EventBus::new();
    let _sub = events.subscribe_for_plugin::<PluginConfigRead, _>(
        "qexed.enchanting".to_string(),
        EventPriority::Normal,
        move |event| {
            if event.plugin_id == "qexed.enchanting"
                && event.name == "enchanting"
                && let Some(json) = event.content.as_deref()
                && let Ok(value) = serde_json::from_str::<serde_json::Value>(json)
            {
                *config_flag.lock().unwrap() = value
                    .get("table_enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
            }
        },
    );
    let registry = EnchantingRegistry::default();
    let flag = shared_config.clone();
    registry.register_default(
        "qexed.enchanting",
        Arc::new(ConfigDrivenProvider { enabled: flag }),
    );
    let _bound = BoundGuard::bind(registry);

    let mut session = pickaxe_session(42, 0);
    assert!(session.options[0].is_some());

    let mut read = PluginConfigRead {
        plugin_id: "qexed.enchanting".into(),
        name: "enchanting".into(),
        content: Some(r#"{"table_enabled":false}"#.into()),
        error: None,
    };
    assert_eq!(events.publish_to_plugin("qexed.enchanting", &mut read), 1);
    session.recompute_with(enchanting::active_provider().as_ref());
    assert!(session.options.iter().all(Option::is_none));

    let mut restore = PluginConfigRead {
        plugin_id: "qexed.enchanting".into(),
        name: "enchanting".into(),
        content: Some(r#"{"table_enabled":true}"#.into()),
        error: None,
    };
    events.publish_to_plugin("qexed.enchanting", &mut restore);
    session.recompute_with(enchanting::active_provider().as_ref());
    assert!(session.options[0].is_some());
}

struct ConfigDrivenProvider {
    enabled: Arc<Mutex<bool>>,
}

impl EnchantingProvider for ConfigDrivenProvider {
    fn options_for(&self, session: &EnchantingSession) -> enchanting::EnchantOptions {
        if *self.enabled.lock().unwrap() {
            default_options_for(session)
        } else {
            [None; OPTION_COUNT]
        }
    }
}

#[test]
fn group_b_override_affects_default_roll_option_settlement() {
    let _guard = test_lock();
    let registry = EnchantingRegistry::default();
    let custom = Arc::new(TestProvider::new().with_custom_apply("rpg:settled"));
    let apply_count = custom.apply_count.clone();
    registry.register("apply.only", custom);
    let _bound = BoundGuard::bind(registry);

    let session = pickaxe_session(42, 0);
    let provider = enchanting::active_provider();
    let rolled = provider.roll_option(&session, 2).expect("rolled");
    assert_eq!(rolled.enchantments.len(), 1);
    assert_eq!(rolled.enchantments[0].id, "rpg:settled");
    assert!(apply_count.load(Ordering::SeqCst) >= 1);

    // 能力组 B 亦可独立查询。
    assert_eq!(
        provider.enchantment_registry_id("minecraft:sharpness"),
        enchantment::enchantment_registry_id("sharpness")
    );
    assert!(provider.enchantments_conflict("sharpness", "smite"));
    assert!(
        provider
            .enchantment_for_item("sharpness", "minecraft:diamond_sword")
            .is_some()
    );
}
