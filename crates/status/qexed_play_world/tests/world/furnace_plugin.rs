//! `qexed_furnace` 与 `PlayWorld` 的接线集成测试：无 provider 回退、
//! 第三方按优先级顶替、卸载恢复、熔炉/漏斗/菜单帧与经验零回归。

use std::sync::{Arc, Mutex};

use bytes::BytesMut;
use qexed_nbt::{ListHeader, Tag, tag_id};
use qexed_play_world::block_entities::{self, BlockEntity, item_to_nbt};
use qexed_play_world::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_CONTAINER_SET_DATA, PACKET_OPEN_SCREEN,
    PACKET_SET_EXPERIENCE, SERVERBOUND_CHANGE_GAME_MODE, SERVERBOUND_CONTAINER_CLICK, read_i16_be,
    read_varint, write_varint,
};
use qexed_play_world::furnace::{
    COOK_TIME_TICKS, DEFAULT_SMELTING_PRIORITY, ExtractResult, FURNACE_WINDOW_ID, FurnaceKind,
    FurnaceState, InsertResult, SmeltingOutcome, SmeltingProvider, SmeltingRegistry,
    THIRD_PARTY_SMELTING_PRIORITY, default_extract_output, default_insert_fuel,
    default_insert_input, default_recipe_for_input, experience_for_output, fuel_ticks,
    furnace_content_frame, furnace_data_frames, furnace_open_frames,
};
use qexed_play_world::{Inventory, ItemStack, OVERWORLD, PlayWorld, Registry};
use uuid::Uuid;

static TEST_LOCK: Mutex<()> = Mutex::new(());

const LOW_ID: &str = "play.furnace.low";
const HIGH_ID: &str = "play.furnace.high";
const HIGHEST_ID: &str = "play.furnace.highest";

struct RegistryGuard;

impl RegistryGuard {
    fn acquire() -> (std::sync::MutexGuard<'static, ()>, Self) {
        let guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        for id in [LOW_ID, HIGH_ID, HIGHEST_ID] {
            SmeltingRegistry::global().unregister(id);
        }
        (guard, Self)
    }
}

impl Drop for RegistryGuard {
    fn drop(&mut self) {
        for id in [LOW_ID, HIGH_ID, HIGHEST_ID] {
            SmeltingRegistry::global().unregister(id);
        }
    }
}

/// 只覆盖可观察行为（配方/燃料/经验/帧标记）的第三方 provider，其余委托默认实现。
#[derive(Debug, Clone)]
struct StubProvider {
    id: &'static str,
    priority: i32,
    custom_recipe: Option<(u32, u32, i32, f32)>,
    fuel_multiplier: i32,
    bonus_xp: f32,
    frame_marker: &'static [u8],
}

impl StubProvider {
    fn plain(id: &'static str, priority: i32) -> Self {
        Self {
            id,
            priority,
            custom_recipe: None,
            fuel_multiplier: 1,
            bonus_xp: 0.0,
            frame_marker: b"",
        }
    }
}

impl SmeltingProvider for StubProvider {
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
        default_recipe_for_input(kind, item_id)
    }

    fn fuel_ticks(&self, stack: &ItemStack) -> i32 {
        fuel_ticks(stack) * self.fuel_multiplier
    }

    fn experience_for_output(&self, output_id: u32) -> f32 {
        if let Some((_, output, _, xp)) = self.custom_recipe
            && output_id == output
        {
            return xp + self.bonus_xp;
        }
        experience_for_output(output_id) + self.bonus_xp
    }

    fn tick_furnace(&self, kind: FurnaceKind, state: &mut FurnaceState) -> bool {
        if let Some(recipe) = self.recipe_for_input(kind, state.input.item) {
            state.tick_with_override_speed(&recipe.result, recipe.cook_time, kind.cook_speed())
        } else {
            state.tick_with_kind(kind)
        }
    }

    fn insert_input(
        &self,
        kind: FurnaceKind,
        state: &mut FurnaceState,
        stack: ItemStack,
    ) -> InsertResult {
        default_insert_input(kind, state, stack)
    }

    fn insert_fuel(&self, state: &mut FurnaceState, stack: ItemStack) -> InsertResult {
        default_insert_fuel(state, stack)
    }

    fn extract_output(&self, state: &mut FurnaceState, max_count: i32) -> ExtractResult {
        default_extract_output(state, max_count)
    }

    fn open_frames(&self, _kind: FurnaceKind) -> Vec<(&'static str, Vec<u8>)> {
        let mut frames = furnace_open_frames();
        if !self.frame_marker.is_empty()
            && let Some((_, payload)) = frames.first_mut()
        {
            payload.extend_from_slice(self.frame_marker);
        }
        frames
    }

    fn content_frame(
        &self,
        state: &FurnaceState,
        inventory: &Inventory,
    ) -> (&'static str, Vec<u8>) {
        let mut frame = furnace_content_frame(state, inventory);
        if !self.frame_marker.is_empty() {
            frame.1.extend_from_slice(self.frame_marker);
        }
        frame
    }

    fn data_frames(&self, state: &FurnaceState) -> Vec<(&'static str, Vec<u8>)> {
        furnace_data_frames(state)
    }
}

fn item(name: &str) -> u32 {
    Registry::get()
        .item_id(name)
        .unwrap_or_else(|| panic!("missing item {name}"))
}

fn furnace_block_state() -> u32 {
    let r = Registry::get();
    r.item(r.item_id("minecraft:furnace").unwrap())
        .unwrap()
        .block_state_id as u32
}

fn hopper_block_state() -> u32 {
    let r = Registry::get();
    r.item(r.item_id("minecraft:hopper").unwrap())
        .unwrap()
        .block_state_id as u32
}

fn air_chunk_nbt(cx: i32, cz: i32) -> Vec<u8> {
    let mut root = std::collections::HashMap::new();
    root.insert("xPos".to_string(), Tag::Int(cx));
    root.insert("zPos".to_string(), Tag::Int(cz));
    root.insert(
        "sections".to_string(),
        Tag::List(
            ListHeader {
                tag_id: 0x0a,
                length: 0,
            },
            Vec::new().into(),
        ),
    );
    qexed_nbt::named::to_vec("", &Tag::Compound(root.into())).unwrap()
}

fn new_world(seed: u128) -> (Arc<PlayWorld>, Uuid) {
    let world = PlayWorld::with_view_radius(qexed_sdk_core::CoreSdk::default(), 0);
    world.set_chunk_source(Some(Arc::new(|_dim, cx, cz| {
        Ok(Some(air_chunk_nbt(cx, cz)))
    })));
    let uuid = Uuid::from_u128(seed);
    world.spawn_frames_for(&uuid, "Alice");
    // 生存模式：取走熔炉产物时发放经验（与既有经验测试口径一致）。
    let _ = world.handle_inbound_for(&uuid, &inbound(SERVERBOUND_CHANGE_GAME_MODE, &[0]));
    (world, uuid)
}

fn place_furnace(world: &PlayWorld, x: i32, y: i32, z: i32, state: &FurnaceState) {
    let block = furnace_block_state();
    let prev = world.set_block_in(OVERWORLD, x, y, z, block);
    let entity = world.block_entity(OVERWORLD, x, y, z);
    assert_eq!(
        entity.as_ref().map(|e| e.entity_type),
        Some(block_entities::TYPE_FURNACE),
        "state_name={:?}, prev={prev:?}",
        world.registry().block_state_name(block)
    );
    world.set_furnace_state_at(OVERWORLD, x, y, z, state);
}

fn place_hopper(world: &PlayWorld, x: i32, y: i32, z: i32, items: &[ItemStack]) {
    let r = Registry::get();
    let mut compound = std::collections::HashMap::new();
    compound.insert("id".into(), Tag::String(Arc::from("minecraft:hopper")));
    compound.insert("x".into(), Tag::Int(x));
    compound.insert("y".into(), Tag::Int(y));
    compound.insert("z".into(), Tag::Int(z));
    compound.insert("TransferCooldown".into(), Tag::Int(0));
    let entries: Vec<Tag> = items
        .iter()
        .enumerate()
        .filter(|(_, stack)| !stack.is_empty())
        .map(|(slot, stack)| item_to_nbt(stack, slot as i32, r))
        .collect();
    compound.insert(
        "Items".into(),
        Tag::List(
            ListHeader {
                tag_id: tag_id::COMPOUND,
                length: entries.len() as i32,
            },
            Arc::from(entries),
        ),
    );
    let tag = Tag::Compound(Arc::from(compound));
    let entity = BlockEntity::from_nbt(&tag).expect("valid hopper entity");
    assert_eq!(entity.entity_type, block_entities::TYPE_HOPPER);
    assert_eq!(
        entity.items(r).first().unwrap_or(&ItemStack::empty()),
        items.first().unwrap_or(&ItemStack::empty())
    );
    world.set_block_in(OVERWORLD, x, y, z, hopper_block_state());
    world.set_block_entity(OVERWORLD, entity);
}

fn inbound(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::new();
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn container_click(container_id: i32, slot: i16, button: u8, input: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, container_id);
    write_varint(&mut body, 0);
    body.extend_from_slice(&slot.to_be_bytes());
    body.push(button);
    write_varint(&mut body, input);
    inbound(SERVERBOUND_CONTAINER_CLICK, &body)
}

fn data_properties(payload: &[u8]) -> (i16, i16) {
    let mut pos = 0;
    assert_eq!(read_varint(payload, &mut pos), Some(FURNACE_WINDOW_ID));
    (
        read_i16_be(payload, &mut pos).unwrap(),
        read_i16_be(payload, &mut pos).unwrap(),
    )
}

#[test]
fn no_provider_fallback_preserves_vanilla_tick_frames_recipe_book_and_xp() {
    let (_guard, _registry) = RegistryGuard::acquire();
    assert_eq!(SmeltingRegistry::global().active_provider_id(), None);

    let (world, alice) = new_world(0x8101);
    let coal = item("minecraft:coal");
    let raw_iron = item("minecraft:raw_iron");
    let iron_ingot = item("minecraft:iron_ingot");
    place_furnace(
        &world,
        8,
        64,
        8,
        &FurnaceState {
            input: ItemStack::new(raw_iron, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        },
    );

    let opened = world.open_furnace_for(&alice, OVERWORLD, 8, 64, 8);
    assert_eq!(opened[0].0, PACKET_OPEN_SCREEN);
    assert_eq!(opened[0].1, furnace_open_frames()[0].1);
    let content: Vec<&Vec<u8>> = opened
        .iter()
        .filter(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
        .map(|(_, payload)| payload)
        .collect();
    assert_eq!(content.len(), 1);
    assert_eq!(
        content[0],
        &furnace_content_frame(
            &world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap(),
            &Inventory::default()
        )
        .1
    );

    for _ in 0..COOK_TIME_TICKS {
        assert!(world.tick_furnace_at(OVERWORLD, 8, 64, 8));
    }
    let state = world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap();
    assert_eq!(state.output, ItemStack::new(iron_ingot, 1));
    assert_eq!(state.burn_time, 1600 - COOK_TIME_TICKS);
    let data: Vec<(i16, i16)> = world
        .furnace_menu_sync_frames(&alice)
        .iter()
        .filter(|(name, _)| *name == PACKET_CONTAINER_SET_DATA)
        .map(|(_, payload)| data_properties(payload))
        .collect();
    assert_eq!(data, vec![(0, 1400), (1, 1600), (2, 0), (3, 200)]);

    // 生存模式取走铁锭获得原版 0.7 经验（round(0.7) = 1）。
    let frames = world.handle_inbound_for(&alice, &container_click(FURNACE_WINDOW_ID, 2, 0, 0));
    assert!(
        frames
            .iter()
            .any(|(name, _)| *name == PACKET_SET_EXPERIENCE)
    );
    assert!(
        world
            .furnace_state_at(OVERWORLD, 8, 64, 8)
            .unwrap()
            .output
            .is_empty()
    );
}

#[test]
fn no_provider_hopper_insertion_and_extraction_stay_byte_identical() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let (world, _alice) = new_world(0x8102);
    let raw_iron = item("minecraft:raw_iron");
    let coal = item("minecraft:coal");
    let iron_ingot = item("minecraft:iron_ingot");

    place_furnace(&world, 8, 64, 8, &FurnaceState::default());
    // 上方漏斗向下方熔炉投料：raw_iron 可熔炼先进入输入槽，煤随后可进燃料槽。
    place_hopper(
        &world,
        8,
        65,
        8,
        &[ItemStack::new(raw_iron, 1), ItemStack::new(coal, 1)],
    );
    world.tick_hoppers_for(1);
    let state = world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap();
    assert_eq!(state.input, ItemStack::new(raw_iron, 1));

    // 下方漏斗从上方熔炉产物槽抽取 1 个铁锭。
    place_furnace(
        &world,
        8,
        64,
        8,
        &FurnaceState {
            output: ItemStack::new(iron_ingot, 3),
            ..FurnaceState::default()
        },
    );
    place_hopper(&world, 8, 63, 8, &[]);
    world.tick_hoppers_for(2);
    let state = world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap();
    assert_eq!(state.output, ItemStack::new(iron_ingot, 2));
    let hopper = world
        .block_entity(OVERWORLD, 8, 63, 8)
        .expect("hopper below furnace");
    assert_eq!(
        hopper.items(Registry::get())[0],
        ItemStack::new(iron_ingot, 1)
    );
}

#[test]
fn third_party_provider_overrides_playworld_tick_frames_and_xp() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let registry = SmeltingRegistry::global();
    let sand = item("minecraft:sand");
    let glass = item("minecraft:glass");
    let diamond = item("minecraft:diamond");
    let coal = item("minecraft:coal");

    let mut high = StubProvider::plain(HIGH_ID, THIRD_PARTY_SMELTING_PRIORITY);
    high.custom_recipe = Some((sand, diamond, 1, 7.5));
    high.bonus_xp = 4.0;
    high.frame_marker = b"third-party";
    registry.register(HIGH_ID, high.priority(), Arc::new(high));
    assert_eq!(registry.active_provider_id().as_deref(), Some(HIGH_ID));

    let (world, alice) = new_world(0x8103);
    place_furnace(
        &world,
        8,
        64,
        8,
        &FurnaceState {
            input: ItemStack::new(sand, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        },
    );
    let opened = world.open_furnace_for(&alice, OVERWORLD, 8, 64, 8);
    assert!(opened.iter().any(|(name, payload)| {
        *name == PACKET_OPEN_SCREEN && payload.ends_with(b"third-party")
    }));
    assert!(opened.iter().any(|(name, payload)| {
        *name == PACKET_CONTAINER_SET_CONTENT && payload.ends_with(b"third-party")
    }));

    // 第三方 1 tick 配方生效，产物为钻石；取走获得 7.5 + 4.0 = 11.5 → 12 经验。
    assert!(world.tick_furnace_at(OVERWORLD, 8, 64, 8));
    assert_eq!(
        world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap().output,
        ItemStack::new(diamond, 1)
    );
    let frames = world.handle_inbound_for(&alice, &container_click(FURNACE_WINDOW_ID, 2, 0, 0));
    let xp_payload = frames
        .iter()
        .find(|(name, _)| *name == PACKET_SET_EXPERIENCE)
        .map(|(_, payload)| payload.clone())
        .expect("xp packet");
    // SetExperience：f32 BE progress + VarInt level + VarInt total
    let mut xp_pos = 4;
    let _level = read_varint(&xp_payload, &mut xp_pos);
    assert_eq!(read_varint(&xp_payload, &mut xp_pos), Some(12));

    // 卸载第三方后恢复原版 200 tick + 玻璃。
    assert!(registry.unregister(HIGH_ID).is_some());
    assert_eq!(registry.active_provider_id(), None);
    place_furnace(
        &world,
        8,
        64,
        8,
        &FurnaceState {
            input: ItemStack::new(sand, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        },
    );
    assert!(world.tick_furnace_at(OVERWORLD, 8, 64, 8));
    assert!(
        world
            .furnace_state_at(OVERWORLD, 8, 64, 8)
            .unwrap()
            .output
            .is_empty()
    );
    for _ in 1..COOK_TIME_TICKS {
        assert!(world.tick_furnace_at(OVERWORLD, 8, 64, 8));
    }
    assert_eq!(
        world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap().output,
        ItemStack::new(glass, 1)
    );
}

#[test]
fn priority_ordering_and_unload_restore_in_playworld() {
    let (_guard, _registry) = RegistryGuard::acquire();
    let registry = SmeltingRegistry::global();
    let sand = item("minecraft:sand");
    let coal = item("minecraft:coal");
    let glass = item("minecraft:glass");
    let diamond = item("minecraft:diamond");
    let gold_ingot = item("minecraft:gold_ingot");

    let mut low = StubProvider::plain(LOW_ID, DEFAULT_SMELTING_PRIORITY - 5);
    low.frame_marker = b"low";
    registry.register(LOW_ID, low.priority(), Arc::new(low));
    let mut high = StubProvider::plain(HIGH_ID, THIRD_PARTY_SMELTING_PRIORITY);
    high.frame_marker = b"high";
    high.custom_recipe = Some((sand, diamond, 1, 0.0));
    registry.register(HIGH_ID, high.priority(), Arc::new(high));
    let mut highest = StubProvider::plain(HIGHEST_ID, THIRD_PARTY_SMELTING_PRIORITY);
    highest.frame_marker = b"highest";
    highest.custom_recipe = Some((sand, gold_ingot, 1, 0.0));
    registry.register(HIGHEST_ID, highest.priority(), Arc::new(highest));
    assert_eq!(registry.active_provider_id().as_deref(), Some(HIGHEST_ID));

    let (world, alice) = new_world(0x8104);
    place_furnace(
        &world,
        8,
        64,
        8,
        &FurnaceState {
            input: ItemStack::new(sand, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        },
    );
    let opened = world.open_furnace_for(&alice, OVERWORLD, 8, 64, 8);
    assert!(opened[0].1.ends_with(b"highest"));
    assert!(world.tick_furnace_at(OVERWORLD, 8, 64, 8));
    assert_eq!(
        world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap().output,
        ItemStack::new(gold_ingot, 1)
    );

    // 卸载最高优先级 → 回落到同优先级先注册者 high。
    assert!(registry.unregister(HIGHEST_ID).is_some());
    assert_eq!(registry.active_provider_id().as_deref(), Some(HIGH_ID));
    place_furnace(
        &world,
        8,
        64,
        8,
        &FurnaceState {
            input: ItemStack::new(sand, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        },
    );
    assert!(world.tick_furnace_at(OVERWORLD, 8, 64, 8));
    assert_eq!(
        world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap().output,
        ItemStack::new(diamond, 1)
    );

    // 卸载 high → 回落到 low（仅帧标记，配方仍为原版玻璃）。
    assert!(registry.unregister(HIGH_ID).is_some());
    assert_eq!(registry.active_provider_id().as_deref(), Some(LOW_ID));
    let opened = world.open_furnace_for(&alice, OVERWORLD, 8, 64, 8);
    assert!(opened[0].1.ends_with(b"low"));
    place_furnace(
        &world,
        8,
        64,
        8,
        &FurnaceState {
            input: ItemStack::new(sand, 1),
            fuel: ItemStack::new(coal, 1),
            ..FurnaceState::default()
        },
    );
    assert!(
        world
            .furnace_state_at(OVERWORLD, 8, 64, 8)
            .unwrap()
            .output
            .is_empty()
    );
    for _ in 0..COOK_TIME_TICKS {
        assert!(world.tick_furnace_at(OVERWORLD, 8, 64, 8));
    }
    assert_eq!(
        world.furnace_state_at(OVERWORLD, 8, 64, 8).unwrap().output,
        ItemStack::new(glass, 1)
    );

    // 全部卸载 → 无 provider 回退。
    assert!(registry.unregister(LOW_ID).is_some());
    assert_eq!(registry.active_provider_id(), None);
    assert_eq!(registry.provider_count(), 0);
}
