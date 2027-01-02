//! 核心触发器进度、父/子与组解锁、奖励、DataOnly 宿主接口与持久化测试。

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use qexed_advancement::{
    AdvancementConfig, AdvancementEngine, AdvancementRegistry, AdvancementStore,
    GameEvent, MemoryAdvancementStore, PlayerProgressSnapshot, QexedAdvancementPlugin,
    RewardGrant, TagLookup, VanillaAdvancementProvider,
    static_table,
};

struct StoneTagLookup;

impl TagLookup for StoneTagLookup {
    fn item_in_tag(&self, item: &str, tag: &str) -> bool {
        tag == "minecraft:stone_tool_materials"
            && matches!(item, "minecraft:cobblestone" | "minecraft:stone")
    }
}

#[derive(Clone, Default)]
struct RecordingStore {
    data: Arc<RwLock<BTreeMap<String, PlayerProgressSnapshot>>>,
}

impl AdvancementStore for RecordingStore {
    fn load(&self, player: &str) -> Option<PlayerProgressSnapshot> {
        self.data.read().unwrap().get(player).cloned()
    }

    fn save(&self, player: &str, snapshot: &PlayerProgressSnapshot) -> Result<(), String> {
        self.data.write().unwrap().insert(player.to_string(), snapshot.clone());
        Ok(())
    }

    fn remove(&self, player: &str) -> Result<(), String> {
        self.data.write().unwrap().remove(player);
        Ok(())
    }
}

fn vanilla_engine() -> AdvancementEngine {
    let registry = AdvancementRegistry::default();
    registry.register_default(QexedAdvancementPlugin::ID, Arc::new(VanillaAdvancementProvider));
    AdvancementEngine::new(registry)
}

#[test]
fn core_triggers_advance_criteria_and_unlock_with_rewards() {
    let registry = AdvancementRegistry::default();
    registry.register_default(QexedAdvancementPlugin::ID, Arc::new(VanillaAdvancementProvider));
    let engine = AdvancementEngine::new(registry).with_tag_lookup(Arc::new(StoneTagLookup));

    // 1) inventory_changed: minecraft:story/root 需要 crafting_table。
    let _out = engine.handle_event(
        "p1",
        &GameEvent::InventoryChanged {
            items: vec!["minecraft:stick".into()],
            counts: BTreeMap::new(),
        },
        1000,
    );
    assert!(!engine.is_unlocked("p1", "minecraft:story/root"), "irrelevant inventory must not unlock root");
    let out = engine.handle_event(
        "p1",
        &GameEvent::InventoryChanged {
            items: vec!["minecraft:crafting_table".into()],
            counts: BTreeMap::from([("minecraft:crafting_table".into(), 1)]),
        },
        1001,
    );
    assert!(engine.is_unlocked("p1", "minecraft:story/root"));
    assert_eq!(out.unlocked, vec!["minecraft:story/root"]);
    assert_eq!(out.packets.len(), 1);
    assert_eq!(out.packets[0].progress["minecraft:story/root"].criteria["crafting_table"], Some(1001));
    assert!(out.rewards.is_empty());

    // 2) inventory_changed + #tag: minecraft:story/mine_stone 父已解锁。
    let out = engine.handle_event(
        "p1",
        &GameEvent::InventoryChanged {
            items: vec!["minecraft:cobblestone".into()],
            counts: BTreeMap::new(),
        },
        1002,
    );
    assert!(engine.is_unlocked("p1", "minecraft:story/mine_stone"));
    assert_eq!(out.unlocked.len(), 1);

    // 3) tick + recipe_unlocked: recipes/decorations/crafting_table，父 recipes/root 需先经 DataOnly 解锁。
    let out = engine.handle_event("p1", &GameEvent::Tick, 1003);
    assert!(!engine.is_unlocked("p1", "minecraft:recipes/decorations/crafting_table"), "parent locked");
    assert!(out.unlocked.is_empty());
    let out = engine.grant_criterion("p1", "minecraft:recipes/root", "impossible", 1004);
    assert!(engine.is_unlocked("p1", "minecraft:recipes/root"));
    assert!(!out.unlocked.is_empty(), "parent unlock cascades to tick-satisfied recipe children");
    let mut rewards = out.rewards;
    let out = engine.handle_event(
        "p1",
        &GameEvent::RecipeUnlocked { recipe: "minecraft:crafting_table".into() },
        1005,
    );
    assert!(engine.is_unlocked("p1", "minecraft:recipes/decorations/crafting_table"));
    rewards.extend(out.rewards);
    assert!(
        rewards.contains(&RewardGrant {
            player: "p1".into(),
            advancement: "minecraft:recipes/decorations/crafting_table".into(),
            experience: 0,
            recipes: vec!["minecraft:crafting_table".into()],
            loot: vec![],
            function: None,
        }),
        "recipe reward granted once on unlock"
    );

    // 4) consume_item / fishing_rod_hooked / player_killed_entity / location / enter_block / enchanted_item
    let out = engine.handle_event("p1", &GameEvent::ConsumeItem { item: "minecraft:apple".into() }, 1006);
    assert_eq!(out.packets[0].progress["minecraft:husbandry/balanced_diet"].criteria["apple"], Some(1006));
    let out = engine.handle_event("p1", &GameEvent::FishingRodHooked { item: "minecraft:cod".into() }, 1007);
    assert_eq!(out.packets[0].progress["minecraft:husbandry/fishy_business"].criteria["cod"], Some(1007));
    let out = engine.handle_event("p1", &GameEvent::PlayerKilledEntity { entity: "minecraft:zombie".into(), killing_blow: None }, 1008);
    assert!(engine.is_unlocked("p1", "minecraft:adventure/root"));
    assert!(!out.unlocked.is_empty());
    let out = engine.handle_event("p1", &GameEvent::Location { biome: "minecraft:badlands".into(), dimension: "minecraft:overworld".into(), x: 0.0, y: 64.0, z: 0.0 }, 1009);
    assert_eq!(out.packets[0].progress["minecraft:adventure/adventuring_time"].criteria["minecraft:badlands"], Some(1009));
    let out = engine.handle_event("p1", &GameEvent::EnchantedItem { item: "minecraft:diamond_sword".into() }, 1010);
    assert_eq!(out.packets[0].progress["minecraft:story/enchant_item"].criteria["enchanted_item"], Some(1010));
    assert!(engine.unlocked_count("p1") >= 4);
}

#[test]
fn parent_child_and_group_unlock_propagate() {
    let registry = AdvancementRegistry::default();
    let mut root = static_table::advancement_at(0).clone();
    root.id = "qexed:tree/root".into();
    root.parent = None;
    root.children.clear();
    root.criteria.clear();
    root.criteria.insert("start".into(), qexed_advancement::Criterion {
        trigger: "minecraft:tick".into(),
        conditions: None,
    });
    root.requirements = vec![vec!["start".into()]];
    root.groups = vec!["qexed:group".into()];

    let mut child = root.clone();
    child.id = "qexed:tree/child".into();
    child.parent = Some("qexed:tree/root".into());
    child.children.clear();
    child.groups.clear();
    child.criteria.clear();
    child.criteria.insert("next".into(), qexed_advancement::Criterion {
        trigger: "minecraft:tick".into(),
        conditions: None,
    });
    child.requirements = vec![vec!["next".into()]];

    let mut sibling = child.clone();
    sibling.id = "qexed:tree/sibling".into();
    sibling.parent = None;
    sibling.groups = vec!["qexed:group".into()];

    registry.register_advancements("qexed.test", vec![root, child, sibling]);
    assert_eq!(registry.len(), 3);
    let advs = registry.effective_advancements();
    assert_eq!(advs["qexed:tree/root"].children, vec!["qexed:tree/child"]);

    let engine = AdvancementEngine::new(registry);
    let out = engine.handle_event("p2", &GameEvent::Tick, 5000);
    assert!(engine.is_unlocked("p2", "qexed:tree/root"));
    assert!(engine.is_unlocked("p2", "qexed:tree/child"), "parent unlock cascades to satisfied child");
    assert!(engine.is_unlocked("p2", "qexed:tree/sibling"), "group unlock cascades");
    assert_eq!(out.unlocked.len(), 3);
    assert_eq!(engine.unlocked_count("p2"), 3);
}

#[test]
fn data_only_grant_criterion_and_trigger_host_interface() {
    let engine = vanilla_engine();
    // minecraft:bred_animals 使用 DataOnly 触发器 minecraft:bred_animals。
    let out = engine.trigger("p3", "minecraft:bred_animals", 7000);
    assert!(out.unlocked.is_empty(), "parent chain not yet unlocked");
    let snapshot = engine.snapshot("p3");
    assert!(snapshot.completed.contains_key("minecraft:husbandry/bred_all_animals"));
    // minecraft:cured_zombie_villager 使用 DataOnly 触发器 minecraft:cured_zombie_villager。
    let out = engine.grant_criterion("p3", "minecraft:story/cure_zombie_villager", "cured_zombie", 7001);
    assert!(out.unlocked.is_empty(), "parent chain not yet unlocked");
    assert_eq!(
        engine.snapshot("p3").completed["minecraft:story/cure_zombie_villager"]["cured_zombie"],
        7001
    );

    // 26.4.1 无 broke_block 原版触发器，但宿主可通过自定义条件 + grant_criterion 驱动。
    let out = engine.handle_event("p3", &GameEvent::BrokeBlock { block: "minecraft:stone".into(), item: None }, 7002);
    assert!(out.is_empty());
    assert!(engine.grant_criterion("p3", "minecraft:unknown/adv", "x", 7003).is_empty());
}

#[test]
fn store_persistence_restores_player_progress() {
    let store = Arc::new(RecordingStore::default());
    let registry = AdvancementRegistry::default();
    registry.register_default(QexedAdvancementPlugin::ID, Arc::new(VanillaAdvancementProvider));
    let engine = AdvancementEngine::new(registry.clone()).with_store(store.clone());

    engine.handle_event(
        "p4",
        &GameEvent::InventoryChanged {
            items: vec!["minecraft:crafting_table".into()],
            counts: Default::default(),
        },
        8000,
    );
    assert_eq!(store.load("p4").unwrap().completed["minecraft:story/root"]["crafting_table"], 8000);
    engine.save_player("p4").expect("save");

    let restored = AdvancementEngine::new(registry).with_store(store.clone());
    restored.load_player("p4");
    assert!(restored.is_unlocked("p4", "minecraft:story/root"));
    assert_eq!(restored.snapshot("p4").completed["minecraft:story/root"]["crafting_table"], 8000);

    let full = restored.full_update("p4");
    assert!(full.reset);
    assert_eq!(full.added.len(), qexed_advancement::VANILLA_ADVANCEMENT_COUNT);
    assert_eq!(full.progress["minecraft:story/root"].criteria["crafting_table"], Some(8000));

    let reset = restored.revoke_all("p4");
    assert!(reset.reset);
    assert!(!restored.is_unlocked("p4", "minecraft:story/root"));
    assert!(store.load("p4").is_none());

    let _ = MemoryAdvancementStore::new();
    let _ = AdvancementConfig::default();
}
