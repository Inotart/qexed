//! 26.4.1 药水饮用、状态效果与酿造台完整链路集成测试。
//!
//! 依据 `joined-26.4.1.jar`：
//! - `net.minecraft.world.item.alchemy.Potions`（药水效果与时长）
//! - `data/minecraft/recipe/brewing/*.json`（292 条数据驱动配方）
//! - `BrewingStandBlockEntity::serverTick`（400 tick、烈焰粉 20 次燃料）
//! - `BrewingStandMenu`（窗口类型 12、槽位 0..2 药水瓶 / 3 原料 / 4 燃料）

use std::collections::HashMap;

use bytes::BytesMut;
use qexed_nbt::Tag;
use qexed_play_world::block_entities::BlockEntity;
use qexed_play_world::brewing::{
    BREWING_MENU_TYPE, BREWING_WINDOW_ID, BREW_TIME_TICKS, FUEL_PER_POWDER,
};
use qexed_play_world::codec::{
    PACKET_CONTAINER_SET_CONTENT, PACKET_OPEN_SCREEN, PACKET_REMOVE_MOB_EFFECT, PACKET_SET_HEALTH,
    PACKET_UPDATE_MOB_EFFECT, SERVERBOUND_CHAT_COMMAND, SERVERBOUND_CONTAINER_CLICK,
    SERVERBOUND_USE_ITEM, inventory_to_menu_slot, open_screen_payload, read_varint, update_mob_effect_payload,
    write_string, write_varint,
};
use qexed_play_world::effects;
use qexed_play_world::{ChunkData, GameMode, OVERWORLD, PlayWorld, Registry};
use qexed_sdk_core::CoreSdk;
use uuid::Uuid;

fn test_world() -> std::sync::Arc<PlayWorld> {
    let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
    // 手动注入全空气区块，避免依赖插件/磁盘生成。
    let mut root = HashMap::new();
    root.insert("xPos".to_string(), Tag::Int(0));
    root.insert("zPos".to_string(), Tag::Int(0));
    root.insert(
        "sections".to_string(),
        Tag::List(
            qexed_nbt::ListHeader {
                tag_id: 0x0a,
                length: 0,
            },
            Vec::new().into(),
        ),
    );
    let nbt = qexed_nbt::named::to_vec("", &Tag::Compound(root.into())).unwrap();
    let chunk = ChunkData::from_nbt(&nbt, world.registry()).unwrap();
    world.insert_chunk_for_tests(OVERWORLD, 0, 0, chunk);
    world
}

fn frame(id: i32, body: &[u8]) -> BytesMut {
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, id);
    out.extend_from_slice(body);
    BytesMut::from(&out[..])
}

fn use_item(sequence: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // MAIN_HAND
    write_varint(&mut body, sequence);
    body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
    body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
    frame(SERVERBOUND_USE_ITEM, &body)
}

fn container_click(container_id: i32, slot: i16, input: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, container_id);
    write_varint(&mut body, 0); // stateId
    body.extend_from_slice(&slot.to_be_bytes());
    body.push(0); // left button
    write_varint(&mut body, input);
    frame(SERVERBOUND_CONTAINER_CLICK, &body)
}

fn chat_command(cmd: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, cmd);
    frame(SERVERBOUND_CHAT_COMMAND, &body)
}

fn frames_named<'a>(frames: &'a [(&'static str, Vec<u8>)], name: &'static str) -> Vec<&'a [u8]> {
    frames
        .iter()
        .filter(|(frame_name, _)| *frame_name == name)
        .map(|(_, payload)| payload.as_slice())
        .collect()
}

fn effect_update(payload: &[u8]) -> (i32, i32, i32, i32, u8) {
    let mut idx = 0;
    let entity_id = read_varint(payload, &mut idx).unwrap();
    let effect_id = read_varint(payload, &mut idx).unwrap();
    let amplifier = read_varint(payload, &mut idx).unwrap();
    let duration = read_varint(payload, &mut idx).unwrap();
    (entity_id, effect_id, amplifier, duration, payload[idx])
}

fn effect_remove(payload: &[u8]) -> (i32, i32) {
    let mut idx = 0;
    (
        read_varint(payload, &mut idx).unwrap(),
        read_varint(payload, &mut idx).unwrap(),
    )
}

fn set_health(payload: &[u8]) -> (f32, i32, f32) {
    (
        f32::from_be_bytes(payload[0..4].try_into().unwrap()),
        payload[4] as i32,
        f32::from_be_bytes(payload[5..9].try_into().unwrap()),
    )
}

fn spawn_survival(world: &PlayWorld, uuid: &Uuid, name: &str) {
    world.spawn_frames_for(uuid, name);
    world.set_operator_for(Some(*uuid), name, true);
    world.handle_inbound_for(uuid, &chat_command("gamemode survival"));
}

/// 经菜单点击把背包槽物品放入酿造台槽位（光标拾取 + 目标槽放置）。
fn transfer(
    world: &PlayWorld,
    uuid: &Uuid,
    inventory_slot: usize,
    brewing_slot: i16,
) {
    let menu_slot = inventory_to_menu_slot(inventory_slot);
    world.handle_inbound_for(uuid, &container_click(0, menu_slot, 0));
    world.handle_inbound_for(
        uuid,
        &container_click(BREWING_WINDOW_ID, brewing_slot, 0),
    );
}

#[test]
fn drinking_potions_applies_status_effects_attributes_and_update_frames() {
    let world = test_world();
    let alice = Uuid::from_u128(9101);
    spawn_survival(&world, &alice, "Alice");
    assert_eq!(world.session_snapshot(&alice).unwrap().game_mode, GameMode::Survival);
    let entity_id = world.player_entity_id(&alice);

    // 先用 /effect give wither VI 造成 5 HP 伤害（20 -> 15），再清除效果，
    // 用于验证瞬间治疗与后续再生（全公开 API，不触碰玩家私有会话）。
    world.handle_inbound_for(&alice, &chat_command("effect give @s wither 20 5"));
    for tick in 1..=5 {
        world.tick_effects_for(&alice, tick);
    }
    assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 15.0);
    world.handle_inbound_for(&alice, &chat_command("effect clear @s"));
    assert!(world.effect_snapshot(&alice).is_empty());

    // 1) swiftness → speed I 3600 tick，移动速度 ×1.2，返还空玻璃瓶。
    assert!(world.give_item_for(&alice, 0, "minecraft:potion", 1, Some("swiftness")));
    let frames = world.handle_inbound_for(&alice, &use_item(1));
    let speed_id = effects::effect_id("speed").unwrap();
    assert_eq!(
        frames_named(&frames, PACKET_UPDATE_MOB_EFFECT)
            .iter()
            .map(|p| effect_update(p))
            .collect::<Vec<_>>(),
        vec![(entity_id, speed_id as i32, 0, 3600, 0x06)]
    );
    assert_eq!(
        frames_named(&frames, PACKET_UPDATE_MOB_EFFECT),
        vec![update_mob_effect_payload(entity_id, speed_id, 0, 3600, 0x06).as_slice()]
    );
    assert_eq!(world.effect_level(&alice, speed_id), 1);
    assert!((world.movement_speed_multiplier(&alice) - 1.2).abs() < 1e-6);
    let glass_id = world.registry().item_id("minecraft:glass_bottle").unwrap();
    assert!(
        world
            .session_snapshot(&alice)
            .unwrap()
            .inventory
            .slots
            .iter()
            .any(|stack| stack.item == glass_id && stack.count > 0),
        "饮用后应返还空玻璃瓶"
    );

    // 2) healing → instant_health I：+4 HP（15 -> 19），不进入持续效果表。
    assert!(world.give_item_for(&alice, 0, "minecraft:potion", 1, Some("healing")));
    let frames = world.handle_inbound_for(&alice, &use_item(2));
    assert_eq!(
        frames_named(&frames, PACKET_SET_HEALTH)
            .iter()
            .map(|p| set_health(p))
            .collect::<Vec<_>>(),
        vec![(19.0, 20, 5.0)]
    );
    assert_eq!(
        world.session_snapshot(&alice).unwrap().survival.health,
        19.0
    );
    assert!(!world.has_effect(&alice, effects::effect_id("instant_health").unwrap()));

    // 3) regeneration I 900 tick：自施加时刻起每 50 tick 回复 1 HP。
    assert!(world.give_item_for(&alice, 0, "minecraft:potion", 1, Some("regeneration")));
    let frames = world.handle_inbound_for(&alice, &use_item(3));
    let regen_id = effects::effect_id("regeneration").unwrap();
    assert_eq!(
        frames_named(&frames, PACKET_UPDATE_MOB_EFFECT),
        vec![update_mob_effect_payload(entity_id, regen_id, 0, 900, 0x06).as_slice()]
    );
    assert_eq!(world.effect_level(&alice, regen_id), 1);
    for tick in 6..55 {
        let tick_frames = world.tick_effects_for(&alice, tick);
        assert!(frames_named(&tick_frames, PACKET_SET_HEALTH).is_empty());
    }
    let regen_tick = world.tick_effects_for(&alice, 55);
    assert_eq!(
        frames_named(&regen_tick, PACKET_SET_HEALTH)
            .iter()
            .map(|p| set_health(p))
            .collect::<Vec<_>>(),
        vec![(20.0, 20, 5.0)]
    );
    assert_eq!(
        world.session_snapshot(&alice).unwrap().survival.health,
        20.0
    );

    // 4) night_vision I 3600 tick。
    assert!(world.give_item_for(&alice, 0, "minecraft:splash_potion", 1, Some("night_vision")));
    let frames = world.handle_inbound_for(&alice, &use_item(4));
    let night_id = effects::effect_id("night_vision").unwrap();
    assert_eq!(
        frames_named(&frames, PACKET_UPDATE_MOB_EFFECT),
        vec![update_mob_effect_payload(entity_id, night_id, 0, 3600, 0x06).as_slice()]
    );
    assert_eq!(world.effect_level(&alice, night_id), 1);

    // 5) lingering_potion 也走同一套效果与同步路径。
    assert!(world.give_item_for(&alice, 0, "minecraft:lingering_potion", 1, Some("swiftness")));
    let frames = world.handle_inbound_for(&alice, &use_item(5));
    assert_eq!(
        frames_named(&frames, PACKET_UPDATE_MOB_EFFECT),
        vec![update_mob_effect_payload(entity_id, speed_id, 0, 3600, 0x06).as_slice()]
    );
    assert_eq!(world.effect_snapshot(&alice).len(), 3);
}

#[test]
fn brewing_stand_window_and_full_water_awkward_swiftness_long_swiftness_chain() {
    let world = test_world();
    let alice = Uuid::from_u128(9102);
    spawn_survival(&world, &alice, "Alice");
    let registry = Registry::get();
    let brewing_state_id = registry
        .block_state_id("minecraft:brewing_stand")
        .unwrap_or_else(|| {
            registry
                .block_state_id("minecraft:brewing_stand[has_bottle_0=false,has_bottle_1=false,has_bottle_2=false]")
                .unwrap()
        });
    assert!(world.set_block_in(OVERWORLD, 8, 63, 8, brewing_state_id).is_some());
    world.set_block_entity(OVERWORLD, BlockEntity::brewing(8, 63, 8));

    // 打开酿造台：窗口 26 / 菜单类型 12。
    let opened = world.open_brewing_for(&alice, OVERWORLD, 8, 63, 8);
    assert_eq!(
        frames_named(&opened, PACKET_OPEN_SCREEN),
        vec![open_screen_payload(BREWING_WINDOW_ID, BREWING_MENU_TYPE, "Brewing Stand").as_slice()]
    );
    assert_eq!(
        frames_named(&opened, PACKET_CONTAINER_SET_CONTENT).len(),
        1
    );

    // 26.4.1 配方链：water + nether_wart -> awkward（直接，不经 mundane）；
    // awkward + sugar -> swiftness；swiftness + redstone -> long_swiftness。
    assert!(world.give_item_for(&alice, 0, "minecraft:potion", 1, Some("water")));
    assert!(world.give_item_for(&alice, 1, "minecraft:nether_wart", 1, None));
    assert!(world.give_item_for(&alice, 2, "minecraft:blaze_powder", 1, None));
    assert!(world.give_item_for(&alice, 3, "minecraft:sugar", 1, None));
    assert!(world.give_item_for(&alice, 4, "minecraft:redstone", 1, None));

    transfer(&world, &alice, 0, 0);
    transfer(&world, &alice, 1, 3);
    transfer(&world, &alice, 2, 4);
    let state = world
        .block_entity(OVERWORLD, 8, 63, 8)
        .unwrap()
        .brewing_state(registry);
    assert_eq!(state.bottles[0].potion.as_deref(), Some("water"));
    assert_eq!(state.bottles[1].item, 0);
    assert_eq!(
        state.ingredient.item,
        registry.item_id("minecraft:nether_wart").unwrap()
    );
    assert_eq!(
        state.fuel.item,
        registry.item_id("minecraft:blaze_powder").unwrap()
    );
    assert_eq!(state.brew_time, 0);
    assert_eq!(state.fuel_power, 0);

    // 400 tick 推进：第 1 tick 点燃燃料获得 20 次，第 400 tick 出瓶并消耗 1 次燃料。
    world.tick_brewing_for(1);
    let started = world
        .block_entity(OVERWORLD, 8, 63, 8)
        .unwrap()
        .brewing_state(registry);
    assert_eq!(started.brew_time, 1);
    assert_eq!(started.fuel_power, FUEL_PER_POWDER);
    assert!(started.fuel.is_empty());
    for tick in 2..BREW_TIME_TICKS {
        world.tick_brewing_for(tick as u64);
        let mid = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .brewing_state(registry);
        assert_eq!(mid.brew_time, tick);
    }
    world.tick_brewing_for(BREW_TIME_TICKS as u64);
    let awkward = world
        .block_entity(OVERWORLD, 8, 63, 8)
        .unwrap()
        .brewing_state(registry);
    assert_eq!(awkward.bottles[0].potion.as_deref(), Some("awkward"));
    assert_eq!(awkward.brew_time, 0);
    assert_eq!(awkward.fuel_power, FUEL_PER_POWDER - 1);
    assert!(awkward.ingredient.is_empty());

    // awkward + sugar -> swiftness（复用剩余燃料 19）。
    transfer(&world, &alice, 3, 3);
    for tick in (BREW_TIME_TICKS + 1)..=(BREW_TIME_TICKS * 2) {
        world.tick_brewing_for(tick as u64);
    }
    let swiftness = world
        .block_entity(OVERWORLD, 8, 63, 8)
        .unwrap()
        .brewing_state(registry);
    assert_eq!(swiftness.bottles[0].potion.as_deref(), Some("swiftness"));
    assert_eq!(swiftness.fuel_power, FUEL_PER_POWDER - 2);
    assert!(swiftness.ingredient.is_empty());

    // swiftness + redstone -> long_swiftness。
    transfer(&world, &alice, 4, 3);
    for tick in (BREW_TIME_TICKS * 2 + 1)..=(BREW_TIME_TICKS * 3) {
        world.tick_brewing_for(tick as u64);
    }
    let long_swiftness = world
        .block_entity(OVERWORLD, 8, 63, 8)
        .unwrap()
        .brewing_state(registry);
    assert_eq!(
        long_swiftness.bottles[0].potion.as_deref(),
        Some("long_swiftness")
    );
    assert_eq!(long_swiftness.fuel_power, FUEL_PER_POWDER - 3);
    assert!(long_swiftness.ingredient.is_empty());
    assert_eq!(long_swiftness.brew_time, 0);

    // 取出成品饮用，验证 26.4.1 延长型速度药水 9600 tick。
    let menu_slot = inventory_to_menu_slot(0);
    world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 0, 0));
    world.handle_inbound_for(&alice, &container_click(0, menu_slot, 0));
    assert_eq!(
        world
            .session_snapshot(&alice)
            .unwrap()
            .inventory
            .get(0)
            .potion
            .as_deref(),
        Some("long_swiftness")
    );
    let frames = world.handle_inbound_for(&alice, &use_item(6));
    assert_eq!(
        frames_named(&frames, PACKET_UPDATE_MOB_EFFECT),
        vec![update_mob_effect_payload(
            world.player_entity_id(&alice),
            effects::effect_id("speed").unwrap(),
            0,
            9600,
            0x06
        )
        .as_slice()]
    );
    assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 9600);
}

#[test]
fn effect_expiry_sends_remove_frame_and_repeat_drink_refreshes_duration() {
    let world = test_world();
    let alice = Uuid::from_u128(9103);
    spawn_survival(&world, &alice, "Alice");
    let entity_id = world.player_entity_id(&alice);
    let night_id = effects::effect_id("night_vision").unwrap();
    let speed_id = effects::effect_id("speed").unwrap();

    // /effect give @s night_vision 2 → 40 tick，到期精确发出 remove_mob_effect。
    world.handle_inbound_for(&alice, &chat_command("effect give @s night_vision 2"));
    assert_eq!(world.effect_level(&alice, night_id), 1);
    for tick in 1..40 {
        let frames = world.tick_effects_for(&alice, tick);
        assert!(frames_named(&frames, PACKET_REMOVE_MOB_EFFECT).is_empty());
    }
    let expired = world.tick_effects_for(&alice, 40);
    assert_eq!(
        frames_named(&expired, PACKET_REMOVE_MOB_EFFECT),
        vec![vec![entity_id as u8, night_id as u8].as_slice()]
    );
    assert!(world.effect_snapshot(&alice).is_empty());

    // 重复饮用同效果刷新时长：先 speed I 3600，推进 10 tick 后饮用 long_swiftness 9600。
    assert!(world.give_item_for(&alice, 0, "minecraft:potion", 1, Some("swiftness")));
    world.handle_inbound_for(&alice, &use_item(1));
    for tick in 41..=50 {
        world.tick_effects_for(&alice, tick);
    }
    assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 3590);
    assert!(world.give_item_for(&alice, 0, "minecraft:potion", 1, Some("long_swiftness")));
    let refreshed = world.handle_inbound_for(&alice, &use_item(2));
    assert_eq!(
        frames_named(&refreshed, PACKET_UPDATE_MOB_EFFECT),
        vec![update_mob_effect_payload(entity_id, speed_id, 0, 9600, 0x06).as_slice()]
    );
    assert_eq!(world.effect_snapshot(&alice).len(), 1);
    assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 9600);

    // 9600 tick 后移除；第 9599 tick 不得提前移除。
    for tick in 51..(50 + 9600) {
        let frames = world.tick_effects_for(&alice, tick);
        assert!(frames_named(&frames, PACKET_REMOVE_MOB_EFFECT).is_empty());
    }
    let removed = world.tick_effects_for(&alice, 50 + 9600);
    assert_eq!(frames_named(&removed, PACKET_REMOVE_MOB_EFFECT).len(), 1);
    assert_eq!(
        effect_remove(frames_named(&removed, PACKET_REMOVE_MOB_EFFECT)[0]),
        (entity_id, speed_id as i32)
    );
    assert!(world.effect_snapshot(&alice).is_empty());
    assert!((world.movement_speed_multiplier(&alice) - 1.0).abs() < 1e-6);
}
