//! PlayWorld 宿主行为单元测试分片 a（从原 `tests_host` 原样迁移）。

use super::*;
use crate::codec::{PACKET_OPEN_SCREEN, write_varint};
use crate::menus::MenuActionKind;
use crate::registry::AIR_STATE_ID;
use std::sync::Mutex as StdMutex;
use super::tests_common::*;

    #[test]
    fn menu_open_click_actions_and_close() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::Command { command, .. } => {
                    vec![ExternalAction::SystemMessage(format!("cmd:{command}"))]
                }
                _ => Vec::new(),
            }
        });
        let world = test_world(menu_config());
        let alice = Uuid::from_u128(301);
        world.spawn_frames_for(&alice, "Alice");

        // OpenMenu 命中配置：open_screen + container_set_content，无占位文本。
        let open = world.apply_external_actions(
            &alice,
            vec![ExternalAction::OpenMenu("xiangqi_select".into())],
        );
        assert_eq!(frame_count(&open, PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&open, PACKET_CONTAINER_SET_CONTENT), 1);
        assert!(system_texts(&open).is_empty());
        assert_eq!(
            world.active_menu.lock().unwrap().get(&alice).map(String::as_str),
            Some("xiangqi_select")
        );

        // 点击槽位 10：清光标 + 重同步内容 + 执行命令 + 关闭窗口。
        let click = world.handle_inbound_for(&alice, &container_click(2, 10, 0));
        assert_eq!(frame_count(&click, PACKET_CONTAINER_SET_SLOT), 1);
        assert_eq!(frame_count(&click, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&click, PACKET_CONTAINER_CLOSE), 1);
        assert!(system_texts(&click).contains(&"cmd:xiangqi bot".to_string()));
        assert!(world.active_menu.lock().unwrap().get(&alice).is_none());

        // OpenMenu kind 打开子菜单并保留 active_menu；Transfer 发 transfer 帧与消息。
        let _ = world.apply_external_actions(
            &alice,
            vec![ExternalAction::OpenMenu("xiangqi_select".into())],
        );
        let sub = world.handle_inbound_for(&alice, &container_click(2, 14, 0));
        assert_eq!(frame_count(&sub, PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&sub, PACKET_CONTAINER_CLOSE), 0);
        assert_eq!(
            world.active_menu.lock().unwrap().get(&alice).map(String::as_str),
            Some("sub_menu")
        );
        let transfer = world.handle_inbound_for(&alice, &container_click(2, 10, 0));
        assert_eq!(frame_count(&transfer, PACKET_TRANSFER), 1);
        assert!(system_texts(&transfer).contains(&"正在跳转".to_string()));

        // 入站 ContainerClose 清 active_menu 并派发事件，不返回帧。
        let _ = world.apply_external_actions(
            &alice,
            vec![ExternalAction::OpenMenu("xiangqi_select".into())],
        );
        let mut close_body = Vec::new();
        write_varint(&mut close_body, 2);
        let close = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close_body));
        assert!(close.is_empty());
        assert!(world.active_menu.lock().unwrap().get(&alice).is_none());
        assert!(events.lock().unwrap().iter().any(|event| matches!(
            event,
            ExternalEvent::ContainerClose { window_id: 2, .. }
        )));
        assert_eq!(menu_config().chests[0].items[0].action.kind, MenuActionKind::Command);
        external_bridge::clear_test_handler();
    }

    #[test]
    fn teleport_with_custom_dimension_switches_without_player_join() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            Vec::new()
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(302);
        world.spawn_frames_for(&alice, "Alice");
        assert_eq!(events.lock().unwrap().len(), 1); // 仅 PlayerJoin

        let frames = world.apply_external_actions(
            &alice,
            vec![ExternalAction::Teleport {
                dimension: "qexed:xiangqi_lobby".into(),
                x: 12.0,
                y: 70.0,
                z: 13.0,
                yaw: Some(90.0),
                pitch: Some(10.0),
            }],
        );
        assert_eq!(frame_count(&frames, PACKET_RESPAWN), 1);
        assert_eq!(world.dimension_of(&alice).as_deref(), Some("qexed:xiangqi_lobby"));
        let snap = world.session_snapshot(&alice).unwrap();
        assert_eq!(snap.position, (12.0, 70.0, 13.0));
        assert_eq!(snap.yaw, 90.0);
        assert_eq!(snap.pitch, 10.0);
        // 切维度不得重复触发 PlayerJoin。
        assert_eq!(
            events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| matches!(e, ExternalEvent::PlayerJoin { .. }))
                .count(),
            1
        );
        assert!(world.switch_dimension_for(&alice, "qexed:xiangqi_lobby").is_empty());
        external_bridge::clear_test_handler();
    }

    #[test]
    fn entity_upsert_move_remove_emit_dimension_frames() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(303);
        let bob = Uuid::from_u128(304);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");

        let upsert = ExternalAction::EntityUpsert {
            key: "npc_chess".into(),
            dimension: OVERWORLD.into(),
            entity_type: "minecraft:villager".into(),
            x: 10.5,
            y: 64.0,
            z: 11.5,
            yaw: 0.0,
            pitch: 0.0,
            display_name: "棋手".into(),
            main_hand_event: "main_click".into(),
            off_hand_event: "off_click".into(),
            attack_event: "attack_hit".into(),
        };
        let frames = world.apply_external_actions(&alice, vec![upsert.clone()]);
        assert_eq!(frame_count(&frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&frames, PACKET_SET_ENTITY_DATA), 1);
        let entity_id = frames
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();
        assert!((0x4000_0000..=0x7fff_ffff).contains(&entity_id));
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_ADD_ENTITY), 1);

        // 幂等 upsert 不发帧。
        assert!(world.apply_external_actions(&alice, vec![upsert.clone()]).is_empty());
        // 重生/切维度补发当前维度实体。
        let respawn_frames = world.spawn_frames_with(&alice, "Alice", false, false);
        assert_eq!(frame_count(&respawn_frames, PACKET_ADD_ENTITY), 1);

        let moved = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityMove {
                key: "npc_chess".into(),
                dimension: OVERWORLD.into(),
                x: 20.5,
                y: 65.0,
                z: 21.5,
                yaw: 90.0,
                pitch: 0.0,
            }],
        );
        assert_eq!(frame_count(&moved, PACKET_TELEPORT_ENTITY), 1);
        assert_eq!(world.entities.lock().unwrap()["npc_chess"].x, 20.5);

        let removed = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityRemove {
                key: "npc_chess".into(),
            }],
        );
        assert_eq!(frame_count(&removed, PACKET_REMOVE_ENTITIES), 1);
        assert!(world.entities.lock().unwrap().is_empty());
        // 未知实体 remove 忽略。
        assert!(world
            .apply_external_actions(
                &alice,
                vec![ExternalAction::EntityRemove {
                    key: "missing".into()
                }]
            )
            .is_empty());
        external_bridge::clear_test_handler();
    }

    #[test]
    fn chest_container_window_moves_items_and_persists_to_block_entity() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(605);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let diamond = registry.item_id("minecraft:diamond").unwrap();
        let chest_item = registry.item_id("minecraft:chest").expect("chest item");
        let chest_state = u32::try_from(registry.item(chest_item).unwrap().block_state_id)
            .expect("chest block state");
        world.set_block_in(OVERWORLD, 8, 64, 8, chest_state);
        assert!(
            world.block_entity(OVERWORLD, 8, 64, 8).is_some(),
            "placing a chest block must create its block entity"
        );
        let mut chest = BlockEntity::chest(8, 64, 8, 27, None);
        chest.set_items(&[ItemStack::new(diamond, 5)], registry);
        let _ = world.set_block_entity(OVERWORLD, chest);

        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, crate::codec::PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&opened, PACKET_BLOCK_CHANGED_ACK), 1);
        assert!(world.active_container.lock().unwrap().contains_key(&alice));

        // 容器格 0 -> 光标。
        let click = world.handle_inbound_for(&alice, &container_click(CONTAINER_WINDOW_ID, 0, 0));
        assert_eq!(frame_count(&click, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&click, PACKET_SET_CURSOR_ITEM), 1);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.cursor.item, diamond);
        assert_eq!(snapshot.inventory.cursor.count, 5);
        assert!(
            world
                .block_entity(OVERWORLD, 8, 64, 8)
                .unwrap()
                .items(registry)[0]
                .is_empty()
        );

        // 光标 -> 容器格 1。
        let click = world.handle_inbound_for(&alice, &container_click(CONTAINER_WINDOW_ID, 1, 0));
        assert_eq!(frame_count(&click, PACKET_CONTAINER_SET_CONTENT), 1);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.inventory.cursor.is_empty());
        let stored = world.block_entity(OVERWORLD, 8, 64, 8).unwrap();
        let items = stored.items(registry);
        assert!(items[0].is_empty());
        assert_eq!(items[1].item, diamond);
        assert_eq!(items[1].count, 5);

        // 关闭窗口解除绑定。
        let mut close_body = Vec::new();
        write_varint(&mut close_body, CONTAINER_WINDOW_ID);
        let closed =
            world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close_body));
        assert!(closed.is_empty());
        assert!(!world.active_container.lock().unwrap().contains_key(&alice));

        // 破坏箱子方块同时移除方块实体。
        let air = u32::from(AIR_STATE_ID);
        assert!(world.set_block_in(OVERWORLD, 8, 64, 8, air).is_some());
        assert!(world.block_entity(OVERWORLD, 8, 64, 8).is_none());
    }

    #[test]
    fn hopper_feeds_brewing_stand_and_pulls_finished_potion() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(628);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let potion = registry.item_id("minecraft:potion").unwrap();
        let wart = registry.item_id("minecraft:nether_wart").unwrap();
        let blaze = registry.item_id("minecraft:blaze_powder").unwrap();
        let mut water = ItemStack::new(potion, 1);
        water.potion = Some("water".to_string());

        let mut upper = BlockEntity::for_block_state(
            8,
            64,
            8,
            "minecraft:hopper[facing=down,enabled=true]",
        )
        .expect("hopper");
        upper.set_items(
            &[
                water,
                ItemStack::new(wart, 1),
                ItemStack::new(blaze, 1),
            ],
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, upper);
        let mut brewing = BlockEntity::brewing(8, 63, 8);
        brewing.set_brewing_state(&BrewingState::default(), registry);
        let _ = world.set_block_entity(OVERWORLD, brewing);

        for tick in 1..=18 {
            world.on_tick_for(&alice, tick);
        }
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .brewing_state(registry);
        assert_eq!(state.bottles[0].potion.as_deref(), Some("water"));
        assert_eq!(state.ingredient.item, wart);
        // tick 18 开始时酿造已消耗烈焰粉启动，燃料转换为 20 次使用额度。
        assert_eq!(state.fuel_power, brewing::FUEL_PER_POWDER);

        let mut brewing = world.block_entity(OVERWORLD, 8, 63, 8).unwrap();
        let mut state = brewing.brewing_state(registry);
        state.brew_time = brewing::BREW_TIME_TICKS - 1;
        brewing.set_brewing_state(&state, registry);
        let _ = world.set_block_entity(OVERWORLD, brewing);
        world.on_tick_for(&alice, 19);
        let lower = BlockEntity::for_block_state(
            8,
            62,
            8,
            "minecraft:hopper[facing=down,enabled=true]",
        )
        .expect("hopper below");
        let _ = world.set_block_entity(OVERWORLD, lower);
        world.on_tick_for(&alice, 20);
        let lower_items = world
            .block_entity(OVERWORLD, 8, 62, 8)
            .unwrap()
            .items(registry);
        assert!(
            lower_items
                .iter()
                .any(|stack| stack.item == potion && stack.potion.as_deref() == Some("awkward"))
        );
    }

    #[test]
    fn hopper_feeds_furnace_and_pulls_output() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(610);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let coal = registry.item_id("minecraft:coal").unwrap();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();

        let mut hopper = BlockEntity::for_block_state(
            8,
            64,
            8,
            "minecraft:hopper[facing=down,enabled=true]",
        )
        .expect("hopper");
        hopper.set_items(
            &[ItemStack::new(raw_iron, 1), ItemStack::new(coal, 1)],
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, hopper);
        let _ = world.set_block_entity(OVERWORLD, BlockEntity::furnace(8, 63, 8, None));

        // tick 1：漏斗把粗铁推入熔炉输入槽；tick 9：把煤炭推入燃料槽。
        world.on_tick_for(&alice, 1);
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert_eq!(state.input.item, raw_iron);
        assert_eq!(state.input.count, 1);
        for tick in 2..=9 {
            world.on_tick_for(&alice, tick);
        }
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert_eq!(state.fuel.item, coal);
        assert_eq!(state.fuel.count, 1);
        let hopper_items = world
            .block_entity(OVERWORLD, 8, 64, 8)
            .unwrap()
            .items(registry);
        assert!(hopper_items.iter().all(ItemStack::is_empty));

        // 熔炼完成后产物在熔炉输出槽；下方再放一个漏斗抽取产物。
        for tick in 10..=230 {
            world.on_tick_for(&alice, tick);
        }
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert_eq!(state.output.item, iron_ingot);
        assert_eq!(state.output.count, 1);

        let _ = world.set_block_entity(
            OVERWORLD,
            BlockEntity::for_block_state(8, 62, 8, "minecraft:hopper[facing=down,enabled=true]")
                .expect("hopper below furnace"),
        );
        world.on_tick_for(&alice, 231);
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert!(state.output.is_empty());
        let lower_hopper = world
            .block_entity(OVERWORLD, 8, 62, 8)
            .unwrap()
            .items(registry);
        assert!(
            lower_hopper
                .iter()
                .any(|stack| stack.item == iron_ingot && stack.count == 1)
        );
    }

    #[test]
    fn enchanting_table_menu_enchants_and_charges_levels_and_lapis() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(617);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let lapis = registry.item_id("minecraft:lapis_lazuli").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.xp_level = 10;
            session.xp_total = 0;
            session.xp_progress = 0.0;
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(sword, 1);
        }

        let opened = world.open_enchanting_table_for(&alice, OVERWORLD, 8, 63, 8);
        assert!(opened.iter().any(|(name, _)| *name == PACKET_OPEN_SCREEN));
        world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 0, 0));
        world
            .players.lock_shard(&alice)
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = ItemStack::new(lapis, 3);
        world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 1, 0));

        let mut body = Vec::new();
        write_varint(&mut body, ENCHANTING_WINDOW_ID);
        write_varint(&mut body, 0);
        let reply = world.handle_inbound_for(
            &alice,
            &inbound(SERVERBOUND_CONTAINER_BUTTON_CLICK, &body),
        );
        assert!(reply.iter().any(|(name, _)| *name == PACKET_SET_EXPERIENCE));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.xp_level, 5);
        {
            let sessions = world.enchanting_sessions.lock().unwrap();
            let session = sessions.get(&alice).unwrap();
            assert!(!session.item.enchantments.is_empty());
            assert_eq!(session.lapis.count, 2);
        }

        let mut expensive = Vec::new();
        write_varint(&mut expensive, ENCHANTING_WINDOW_ID);
        write_varint(&mut expensive, 2);
        let refused = world.handle_inbound_for(
            &alice,
            &inbound(SERVERBOUND_CONTAINER_BUTTON_CLICK, &expensive),
        );
        assert!(refused.is_empty());

        let mut close = Vec::new();
        write_varint(&mut close, ENCHANTING_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(world.enchanting_sessions.lock().unwrap().get(&alice).is_none());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(
            snapshot
                .inventory
                .slots
                .iter()
                .any(|s| s.item == sword && !s.enchantments.is_empty())
        );
        assert!(snapshot.inventory.slots.iter().any(|s| s.item == lapis && s.count == 2));
    }

    #[test]
    fn brewing_menu_ticks_and_potion_consumption_applies_effect() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(618);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let potion_item = registry.item_id("minecraft:potion").unwrap();
        let nether_wart = registry.item_id("minecraft:nether_wart").unwrap();
        let blaze_powder = registry.item_id("minecraft:blaze_powder").unwrap();

        let mut entity = BlockEntity::brewing(8, 63, 8);
        entity.set_brewing_state(&BrewingState::default(), registry);
        world.set_block_entity(OVERWORLD, entity);
        let opened = world.open_brewing_for(&alice, OVERWORLD, 8, 63, 8);
        assert!(opened.iter().any(|(name, _)| *name == PACKET_OPEN_SCREEN));

        let mut water = ItemStack::new(potion_item, 1);
        water.potion = Some("water".to_string());
        world
            .players.lock_shard(&alice)
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = water;
        world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 0, 0));
        world
            .players.lock_shard(&alice)
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = ItemStack::new(nether_wart, 1);
        world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 3, 0));
        world
            .players.lock_shard(&alice)
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = ItemStack::new(blaze_powder, 1);
        world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 4, 0));

        let mut state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .brewing_state(registry);
        assert_eq!(state.bottles[0].potion.as_deref(), Some("water"));
        state.brew_time = brewing::BREW_TIME_TICKS - 1;
        let mut entity = BlockEntity::brewing(8, 63, 8);
        entity.set_brewing_state(&state, registry);
        world.set_block_entity(OVERWORLD, entity);
        world.tick_brewing_for(1);
        let after = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .brewing_state(registry);
        assert_eq!(after.bottles[0].potion.as_deref(), Some("awkward"));
        assert_eq!(after.fuel_power, brewing::FUEL_PER_POWDER - 1);
        assert!(after.fuel.is_empty());
        assert!(after.ingredient.is_empty());

        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.food = crate::player::MAX_FOOD;
            let mut swiftness = ItemStack::new(potion_item, 1);
            swiftness.potion = Some("swiftness".to_string());
            session.inventory.slots[0] = swiftness;
            session.inventory.selected = 0;
        }
        world.handle_inbound_for(&alice, &use_item(0, 0));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.inventory.slots[0].is_empty());
        let speed_id = effects::effect_id("speed").unwrap();
        assert!(
            world
                .effect_snapshot(&alice)
                .iter()
                .any(|effect| effect.effect_id == speed_id)
        );
    }

    #[test]
    fn worldborder_command_updates_state_broadcasts_and_damages_outside() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(620);
        let bob = Uuid::from_u128(621);
        let op = Uuid::from_u128(622);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));

        let denied = world.execute_command_for(&alice, "worldborder set 10");
        assert!(system_texts(&denied).join("\n").contains("权限"));

        let updated = world.execute_command_for(&op, "worldborder set 10");
        assert_eq!(
            frame_count(&updated, crate::codec::PACKET_INITIALIZE_BORDER),
            1
        );
        assert!(system_texts(&updated).join("\n").contains("边界大小已设为"));
        assert_eq!(world.world_border_snapshot().size, 10.0);
        let bobs = world.on_tick_for(&bob, 1);
        assert_eq!(
            frame_count(&bobs, crate::codec::PACKET_INITIALIZE_BORDER),
            1
        );

        let centered = world.execute_command_for(&op, "worldborder center 100 -50");
        assert_eq!(
            frame_count(&centered, crate::codec::PACKET_INITIALIZE_BORDER),
            1
        );
        assert_eq!(world.world_border_snapshot().center_x, 100.0);
        assert_eq!(world.world_border_snapshot().center_z, -50.0);

        let damage = world.execute_command_for(&op, "worldborder damage 0.2 5");
        assert!(system_texts(&damage).join("\n").contains("世界边界伤害"));
        let query = world.execute_command_for(&op, "worldborder get");
        let text = system_texts(&query).join("\n");
        assert!(text.contains("中心 (100.0, -50.0)"));
        assert!(text.contains("大小 10.0"));
        let warning = world.execute_command_for(&op, "worldborder warning 8 12");
        assert!(system_texts(&warning).join("\n").contains("8 格 / 12 秒"));
        assert_eq!(world.world_border_snapshot().warning_blocks, 8);
        assert_eq!(world.world_border_snapshot().warning_time, 12);

        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
            session.survival.food = 20;
        }
        world.handle_inbound_for(&alice, &move_player(120.0, 64.0, -50.0, true));
        world.on_tick_for(&alice, 10);
        assert!(world.session_snapshot(&alice).unwrap().survival.health < 20.0);
    }

    #[test]
    fn smithing_table_upgrades_diamond_gear_to_netherite() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(626);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let table_item = registry.item_id("minecraft:smithing_table").unwrap();
        let table_state =
            u32::try_from(registry.item(table_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, table_state);
        let template = registry
            .item_id("minecraft:netherite_upgrade_smithing_template")
            .unwrap();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let ingot = registry.item_id("minecraft:netherite_ingot").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(template, 1);
        }
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SCREEN), 1);
        world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 0, 0));

        let mut base = ItemStack::new(sword, 1);
        base.damage = Some(17);
        base.enchantments.push(qexed_plugin_api::ItemEnchantment {
            id: "sharpness".to_string(),
            level: 3,
        });
        {
            world
                .players.lock_shard(&alice)
                .get_mut(&alice)
                .unwrap()
                .inventory
                .cursor = base.clone();
        }
        world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 1, 0));
        {
            world
                .players.lock_shard(&alice)
                .get_mut(&alice)
                .unwrap()
                .inventory
                .cursor = ItemStack::new(ingot, 1);
        }
        world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 2, 0));
        let taken = world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 3, 0));
        assert!(!taken.is_empty());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(
            snapshot.inventory.cursor.item,
            registry.item_id("minecraft:netherite_sword").unwrap()
        );
        assert_eq!(snapshot.inventory.cursor.damage, Some(17));
        assert_eq!(
            snapshot.inventory.cursor.enchantments,
            base.enchantments
        );
        let mut close = Vec::new();
        write_varint(&mut close, SMITHING_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(world.smithing_sessions.lock().unwrap().get(&alice).is_none());
    }

    #[test]
    fn grindstone_removes_enchants_and_grants_survival_xp() {
        use qexed_plugin_api::ItemEnchantment;

        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(625);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let grindstone_item = registry.item_id("minecraft:grindstone").unwrap();
        let grindstone_state =
            u32::try_from(registry.item(grindstone_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, grindstone_state);

        let mut enchanted = ItemStack::new(sword, 1);
        enchanted.enchantments = vec![
            ItemEnchantment {
                id: "sharpness".to_string(),
                level: 3,
            },
            ItemEnchantment {
                id: "unbreaking".to_string(),
                level: 2,
            },
        ];
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            session.inventory.cursor = enchanted;
        }
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SCREEN), 1);
        world.handle_inbound_for(&alice, &container_click(GRINDSTONE_WINDOW_ID, 0, 0));
        let taken = world.handle_inbound_for(&alice, &container_click(GRINDSTONE_WINDOW_ID, 2, 0));
        assert!(taken.iter().any(|(name, _)| *name == PACKET_SET_EXPERIENCE));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.cursor.item, sword);
        assert!(snapshot.inventory.cursor.enchantments.is_empty());
        assert_eq!(snapshot.xp_total, 5);

        let mut close = Vec::new();
        write_varint(&mut close, GRINDSTONE_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(world.grindstones.lock().unwrap().get(&alice).is_none());
    }

    #[test]
    fn player_visibility_and_pvp_respect_gamerule_and_weapon_damage() {
        use qexed_plugin_api::ItemEnchantment;

        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(637);
        let bob = Uuid::from_u128(638);
        let op = Uuid::from_u128(639);
        let alice_join = world.spawn_frames_for(&alice, "Alice");
        assert_eq!(frame_count(&alice_join, PACKET_ADD_ENTITY), 0);
        let bob_join = world.spawn_frames_for(&bob, "Bob");
        assert_eq!(frame_count(&bob_join, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&bob_join, PACKET_PLAYER_INFO_UPDATE), 1);
        let alice_view = world.on_tick_for(&alice, 1);
        assert_eq!(frame_count(&alice_view, PACKET_ADD_ENTITY), 1);

        let bob_id = world.player_entity_id(&bob);
        let sword = Registry::get().item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            let mut stack = ItemStack::new(sword, 1);
            stack.enchantments.push(ItemEnchantment {
                id: "sharpness".to_string(),
                level: 2,
            });
            session.inventory.slots[0] = stack;
            session.inventory.selected = 0;
        }
        world
            .players
            .lock_shard(&bob)
            .get_mut(&bob)
            .unwrap()
            .game_mode = GameMode::Survival;
        let _ = world.set_operator_for(Some(op), "Operator", true);
        let mut attack = Vec::new();
        write_varint(&mut attack, bob_id);
        let hit = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &attack));
        assert_eq!(frame_count(&hit, PACKET_CONTAINER_SET_CONTENT), 1);
        let bob_view = world.on_tick_for(&bob, 2);
        assert_eq!(frame_count(&bob_view, PACKET_SET_HEALTH), 1);
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 9.5);
        assert!(!world.session_snapshot(&bob).unwrap().survival.dead);

        world.execute_command_for(&op, "gamerule pvp false");
        let blocked = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &attack));
        assert_eq!(frame_count(&blocked, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 9.5);
        let bob_tick3 = world.on_tick_for(&bob, 3);
        assert_eq!(
            frame_count(&bob_tick3, PACKET_SET_HEALTH),
            0,
            "frames: {:?}",
            bob_tick3.iter().map(|(name, _)| *name).collect::<Vec<_>>()
        );
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 9.5);

        world.on_exit(&bob);
        let alice_after = world.on_tick_for(&alice, 2);
        assert_eq!(frame_count(&alice_after, PACKET_REMOVE_ENTITIES), 1);
        assert_eq!(frame_count(&alice_after, PACKET_PLAYER_INFO_REMOVE), 1);
    }

    #[test]
    fn death_broadcasts_death_screen_and_system_message() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(636);
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
        }
        let reply = world.execute_command_for(&alice, "kill");
        assert_eq!(frame_count(&reply, PACKET_PLAYER_COMBAT_KILL), 1);
        assert_eq!(frame_count(&reply, PACKET_GAME_EVENT), 1);
        assert!(system_texts(&reply).join("\n").contains("died"));
    }

    #[test]
    fn beacon_pyramid_applies_primary_effect_and_consumes_payment() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(635);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let iron_block = registry.item_id("minecraft:iron_block").unwrap();
        let iron_block_state =
            u32::try_from(registry.item(iron_block).unwrap().block_state_id).unwrap();
        for dx in -1..=1 {
            for dz in -1..=1 {
                world.set_block_in(OVERWORLD, 8 + dx, 63, 8 + dz, iron_block_state);
            }
        }
        let beacon_item = registry.item_id("minecraft:beacon").unwrap();
        let beacon_state = u32::try_from(registry.item(beacon_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, beacon_state);
        assert!(world.block_entity(OVERWORLD, 8, 64, 8).is_some());
        let ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(ingot, 2);
            session.position = (8.5, 64.0, 8.5);
        }
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SCREEN), 1);
        world.handle_inbound_for(&alice, &container_click(BEACON_WINDOW_ID, 0, 0));
        let entity = world.block_entity(OVERWORLD, 8, 64, 8).unwrap();
        let state = entity.beacon_state();
        assert_eq!(state.levels, 1);
        assert_eq!(entity.items(registry)[0].count, 2);

        let mut body = Vec::new();
        body.push(1);
        write_varint(&mut body, 4);
        body.push(0);
        let applied = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_SET_BEACON, &body));
        assert!(
            applied
                .iter()
                .any(|(name, _)| *name == PACKET_UPDATE_MOB_EFFECT)
        );
        let entity = world.block_entity(OVERWORLD, 8, 64, 8).unwrap();
        let state = entity.beacon_state();
        assert_eq!(state.primary, Some(4));
        assert_eq!(state.secondary, None);
        assert_eq!(entity.items(registry)[0].count, 1);
        let strength = effects::effect_id("strength").unwrap();
        assert!(
            world
                .effect_snapshot(&alice)
                .iter()
                .any(|effect| effect.effect_id == strength)
        );
        let mut close = Vec::new();
        write_varint(&mut close, BEACON_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(world.active_beacon.lock().unwrap().get(&alice).is_none());
    }

    #[test]
    fn shift_click_moves_between_container_and_inventory() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(634);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let diamond = registry.item_id("minecraft:diamond").unwrap();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let coal = registry.item_id("minecraft:coal").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory = Inventory::empty();
            session.inventory.slots[9] = ItemStack::new(diamond, 5);
            session.inventory.slots[10] = ItemStack::new(raw_iron, 3);
            session.inventory.slots[11] = ItemStack::new(coal, 4);
        }
        let _ = world.open_ender_chest_for(&alice);
        // 末影箱 size=27：菜单槽 27 = 玩家背包索引 9。
        world.handle_inbound_for(
            &alice,
            &container_click_with_input(ENDER_CHEST_WINDOW_ID, 27, 0, 1),
        );
        {
            let snapshot = world.session_snapshot(&alice).unwrap();
            assert_eq!(snapshot.ender_chest[0].item, diamond);
            assert_eq!(snapshot.ender_chest[0].count, 5);
            assert!(snapshot.inventory.slots[9].is_empty());
        }
        world.handle_inbound_for(
            &alice,
            &container_click_with_input(ENDER_CHEST_WINDOW_ID, 0, 0, 1),
        );
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.ender_chest.iter().all(ItemStack::is_empty));
        assert!(
            snapshot
                .inventory
                .slots
                .iter()
                .any(|stack| stack.item == diamond && stack.count == 5)
        );

        let _ = world.set_block_entity(OVERWORLD, BlockEntity::furnace(8, 63, 8, None));
        let _ = world.open_furnace_for(&alice, OVERWORLD, 8, 63, 8);
        // 熔炉 size=3：菜单槽 3 = 玩家背包索引 9；4 = 10；5 = 11。
        world.handle_inbound_for(
            &alice,
            &container_click_with_input(FURNACE_WINDOW_ID, 4, 0, 1),
        );
        world.handle_inbound_for(
            &alice,
            &container_click_with_input(FURNACE_WINDOW_ID, 5, 0, 1),
        );
        let state = world
            .block_entity(OVERWORLD, 8, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert_eq!(state.input.item, raw_iron);
        assert_eq!(state.input.count, 3);
        assert_eq!(state.fuel.item, coal);
        assert_eq!(state.fuel.count, 4);
    }

    #[test]
    fn ender_chest_stores_items_per_player_and_persists() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(632);
        let bob = Uuid::from_u128(633);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let registry = Registry::get();
        let ender_item = registry.item_id("minecraft:ender_chest").unwrap();
        let ender_state = u32::try_from(registry.item(ender_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, ender_state);
        let diamond = registry.item_id("minecraft:diamond").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(diamond, 5);
        }
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        let placed = world.handle_inbound_for(&alice, &container_click(ENDER_CHEST_WINDOW_ID, 0, 0));
        assert_eq!(frame_count(&placed, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().ender_chest[0].item,
            diamond
        );
        assert_eq!(
            world.session_snapshot(&alice).unwrap().ender_chest[0].count,
            5
        );
        assert!(world.session_snapshot(&bob).unwrap().ender_chest.iter().all(ItemStack::is_empty));

        let mut close = Vec::new();
        write_varint(&mut close, ENDER_CHEST_WINDOW_ID);
        world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close));
        assert!(!world.active_ender_chest.lock().unwrap().contains(&alice));

        let snapshot = world.session_snapshot(&alice).unwrap();
        let tag = crate::player::player_data_to_nbt(&snapshot, registry);
        let mut restored = PlayerSession::new("Alice", registry);
        assert!(crate::player::apply_player_data(&tag, registry, &mut restored));
        assert_eq!(restored.ender_chest[0].item, diamond);
        assert_eq!(restored.ender_chest[0].count, 5);
    }

    #[test]
    fn bed_use_at_night_skips_to_next_day() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(631);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let bed_item = registry.item_id("minecraft:red_bed").unwrap();
        let bed_state = u32::try_from(registry.item(bed_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, bed_state);
        world.world_time.store(18_000, Ordering::Relaxed);
        let used = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&used, PACKET_SET_TIME), 1);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 24_000);
        assert!(system_texts(&used).join("\n").contains("已跳过夜晚"));

        world.world_time.store(6_000, Ordering::Relaxed);
        let day_used = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 2));
        assert_eq!(frame_count(&day_used, PACKET_SET_TIME), 0);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 6_000);
    }

    #[test]
    fn bed_use_sets_respawn_point_and_respawns_there() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(623);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let bed_item = registry.item_id("minecraft:red_bed").unwrap();
        let bed_state = u32::try_from(registry.item(bed_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, bed_state);

        let used = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&used, PACKET_BLOCK_CHANGED_ACK), 1);
        assert!(system_texts(&used).join("\n").contains("重生点"));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(
            snapshot.spawn_point,
            Some((OVERWORLD.to_string(), 8, 64, 8))
        );
        let tag = crate::player::player_data_to_nbt(&snapshot, registry);
        let mut restored = PlayerSession::new("Alice", registry);
        assert!(crate::player::apply_player_data(&tag, registry, &mut restored));
        assert_eq!(restored.spawn_point, snapshot.spawn_point);

        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.health = 0.0;
            session.survival.dead = true;
        }
        let respawn = world.respawn_for(&alice);
        assert_eq!(frame_count(&respawn, PACKET_RESPAWN), 1);
        let after = world.session_snapshot(&alice).unwrap();
        assert_eq!(after.dimension, OVERWORLD);
        assert_eq!((after.position.0, after.position.1, after.position.2), (8.5, 65.0, 8.5));

        let op = Uuid::from_u128(624);
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));
        let denied = world.execute_command_for(&alice, "spawnpoint 4 70 6");
        assert!(system_texts(&denied).join("\n").contains("权限"));
        let set = world.execute_command_for(&op, "spawnpoint 4 70 6");
        assert!(system_texts(&set).join("\n").contains("(4, 70, 6)"));
        assert_eq!(
            world.session_snapshot(&op).unwrap().spawn_point,
            Some((OVERWORLD.to_string(), 4, 70, 6))
        );
    }

    #[test]
    fn water_source_flows_down_and_sideways_on_any_tick() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(701);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let stone = r.block_state_id("minecraft:stone").unwrap();
        let water0 = r.block_state_id("minecraft:water[level=0]").unwrap();
        let water8 = r.block_state_id("minecraft:water[level=8]").unwrap();
        let air = u32::from(AIR_STATE_ID);

        for x in 4..=16 {
            for z in 4..=12 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        // 非 5 倍数 tick 放置：原版水每 5 tick 推进，队列必须保留到 tick=5。
        world.set_block_in(OVERWORLD, 8, 70, 8, water0);
        for tick in 1..=4 {
            assert!(world.tick_fluids_for(&alice, tick).is_empty());
            assert_eq!(world.get_block_in(OVERWORLD, 8, 69, 8), Some(air));
        }
        let tick5 = world.tick_fluids_for(&alice, 5);
        assert_eq!(
            tick5,
            vec![(PACKET_BLOCK_UPDATE, block_update_payload((8, 69, 8), water8))]
        );
        assert_eq!(world.get_block_in(OVERWORLD, 8, 70, 8), Some(water0));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 69, 8), Some(water8));
        assert_eq!(world.get_block_in(OVERWORLD, 9, 70, 8), Some(air));

        let mut flow_frames = tick5.clone();
        // 26.4.1 `FlowingFluid`：下落流体为 `level=8`（isFalling），不随距离递增断流。
        for tick in 10..=35 {
            flow_frames.extend(world.tick_fluids_for(&alice, tick));
        }
        for y in 64..=69 {
            assert_eq!(world.get_block_in(OVERWORLD, 8, y, 8), Some(water8));
        }
        assert_eq!(world.get_block_in(OVERWORLD, 8, 63, 8), Some(stone));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 62, 8), Some(air));

        // 落到固体底面后会向四周扩散并在边缘形成新的下落柱；断言扩散确实产生
        // 精确 block_update 帧（下落流体为 level=8，具体落点随 getSpread 斜坡搜索而定）。
        flow_frames.extend(world.tick_fluids_for(&alice, 40));
        assert!(
            flow_frames
                .iter()
                .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
                .count()
                >= 4,
            "水平扩散应广播至少 4 条 block_update"
        );
        assert_ne!(world.get_block_in(OVERWORLD, 9, 64, 8), Some(air));
        // on_tick_for 接线验证：新放置的水源在 5 倍数 tick 投递精确 block_update 帧给客户端。
        world.set_block_in(OVERWORLD, 12, 66, 8, water0);
        let tick45 = world.on_tick_for(&alice, 45);
        assert!(tick45.contains(&(
            PACKET_BLOCK_UPDATE,
            block_update_payload((12, 65, 8), water8)
        )));

        // 移除源后逐格消散为空气。
        world.set_block_in(OVERWORLD, 8, 70, 8, air);
        world.set_block_in(OVERWORLD, 12, 66, 8, air);
        for tick in 46..=200 {
            world.tick_fluids_for(&alice, tick);
        }
        assert_eq!(world.get_block_in(OVERWORLD, 8, 69, 8), Some(air));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(air));
        assert_eq!(world.get_block_in(OVERWORLD, 9, 64, 8), Some(air));
    }

    #[test]
    fn fluid_horizontal_limits_and_tick_intervals_match_vanilla() {
        let _guard = TEST_LOCK.lock().unwrap();
        let r = Registry::get();
        let stone = r.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);

        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(703);
        world.spawn_frames_for(&alice, "Alice");
        // 平台四周距水源 ≥5 格：`FlowingFluid.getSpread` 的斜坡搜索（水 4 格）不会
        // 把平台边缘虚空判为最近落水洞（原版寻洞语义）。
        for x in 3..=25 {
            for z in 3..=13 {
                world.set_block_in(OVERWORLD, x, 64, z, stone);
            }
        }
        let water_level = |level: u8| r.block_state_id(&format!("minecraft:water[level={level}]")).unwrap();
        world.set_block_in(OVERWORLD, 8, 65, 8, water_level(0));
        for tick in 1..=4 {
            assert!(world.tick_fluids_for(&alice, tick).is_empty());
        }
        let first = world.tick_fluids_for(&alice, 5);
        assert_eq!(first.len(), 4);
        for pos in [(9, 65, 8), (7, 65, 8), (8, 65, 9), (8, 65, 7)] {
            assert_eq!(world.get_block_in(OVERWORLD, pos.0, pos.1, pos.2), Some(water_level(1)));
            assert!(first.contains(&(PACKET_BLOCK_UPDATE, block_update_payload(pos, water_level(1)))));
        }
        for tick in (10..=35).step_by(5) {
            world.tick_fluids_for(&alice, tick);
        }
        // 源向每侧最多水平流 7 格（level=1..7）。
        for (dx, level) in [(1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6), (7, 7)] {
            assert_eq!(world.get_block_in(OVERWORLD, 8 + dx, 65, 8), Some(water_level(level)));
        }
        assert_eq!(world.get_block_in(OVERWORLD, 16, 65, 8), Some(air));
        assert_eq!(world.get_block_in(OVERWORLD, 0, 65, 8), Some(air));

        // 熔岩每 30 tick 推进一次（`LavaFluid.getTickDelay`：非 FAST_LAVA=30），
        // dropOff=2 → 首步 amount 6 → level=2，水平 3 格（level 2/4/6）。
        let lava_world = test_world(Menus::default());
        let bob = Uuid::from_u128(704);
        lava_world.spawn_frames_for(&bob, "Bob");
        for x in 3..=25 {
            for z in 3..=13 {
                lava_world.set_block_in(OVERWORLD, x, 64, z, stone);
            }
        }
        let lava_level = |level: u8| r.block_state_id(&format!("minecraft:lava[level={level}]")).unwrap();
        lava_world.set_block_in(OVERWORLD, 8, 65, 8, lava_level(0));
        for tick in 5..=25 {
            assert!(lava_world.tick_fluids_for(&bob, tick).is_empty());
            assert_eq!(lava_world.get_block_in(OVERWORLD, 9, 65, 8), Some(air));
        }
        let lava_first = lava_world.tick_fluids_for(&bob, 30);
        assert_eq!(lava_first.len(), 4);
        for pos in [(9, 65, 8), (7, 65, 8), (8, 65, 9), (8, 65, 7)] {
            assert_eq!(lava_world.get_block_in(OVERWORLD, pos.0, pos.1, pos.2), Some(lava_level(2)));
            assert!(lava_first.contains(&(PACKET_BLOCK_UPDATE, block_update_payload(pos, lava_level(2)))));
        }
        for tick in (60..=90).step_by(30) {
            lava_world.tick_fluids_for(&bob, tick);
        }
        assert_eq!(lava_world.get_block_in(OVERWORLD, 10, 65, 8), Some(lava_level(4)));
        assert_eq!(lava_world.get_block_in(OVERWORLD, 11, 65, 8), Some(lava_level(6)));
        assert_eq!(lava_world.get_block_in(OVERWORLD, 12, 65, 8), Some(air));
    }

    #[test]
    fn water_lava_contact_produces_obsidian_and_cobblestone() {
        let _guard = TEST_LOCK.lock().unwrap();
        let r = Registry::get();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(705);
        world.spawn_frames_for(&alice, "Alice");
        let stone = r.block_state_id("minecraft:stone").unwrap();
        let obsidian = r.block_state_id("minecraft:obsidian").unwrap();
        let cobblestone = r.block_state_id("minecraft:cobblestone").unwrap();
        let water0 = r.block_state_id("minecraft:water[level=0]").unwrap();
        let lava0 = r.block_state_id("minecraft:lava[level=0]").unwrap();
        let lava_falling = r.block_state_id("minecraft:lava[level=8]").unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, stone);
        world.set_block_in(OVERWORLD, 9, 64, 8, stone);

        // 水源 + 熔岩源 → 黑曜石（按队列顺序，熔岩格或水格转为黑曜石）。
        world.set_block_in(OVERWORLD, 8, 65, 8, water0);
        world.set_block_in(OVERWORLD, 9, 65, 8, lava0);
        let frames = world.tick_fluids_for(&alice, 5);
        let obsidian_pos = if world.get_block_in(OVERWORLD, 9, 65, 8) == Some(obsidian) {
            (9, 65, 8)
        } else {
            assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(obsidian));
            (8, 65, 8)
        };
        assert!(frames.contains(&(
            PACKET_BLOCK_UPDATE,
            block_update_payload(obsidian_pos, obsidian)
        )));

        // 水源 + 流动熔岩 → 圆石（熔岩必须由上方熔岩源持续支撑，符合原版流体状态）。
        let cobble_world = test_world(Menus::default());
        let bob = Uuid::from_u128(706);
        cobble_world.spawn_frames_for(&bob, "Bob");
        for x in 7..=12 {
            for z in 7..=9 {
                cobble_world.set_block_in(OVERWORLD, x, 64, z, stone);
            }
        }
        cobble_world.set_block_in(OVERWORLD, 9, 66, 8, lava0);
        // 主世界熔岩按原版 30 tick 流速推进（水 5 tick），下落流体在 26.4.1 为 `level=8`。
        for tick in 1..=30 {
            cobble_world.tick_fluids_for(&bob, tick);
        }
        assert_eq!(cobble_world.get_block_in(OVERWORLD, 9, 65, 8), Some(lava_falling));
        cobble_world.set_block_in(OVERWORLD, 8, 65, 8, water0);
        let cobble_frames = cobble_world.tick_fluids_for(&bob, 35);
        let cobble_at_8 = cobble_world.get_block_in(OVERWORLD, 8, 65, 8) == Some(cobblestone);
        let cobble_at_9 = cobble_world.get_block_in(OVERWORLD, 9, 65, 8) == Some(cobblestone);
        assert!(cobble_at_8 || cobble_at_9);
        let cobble_pos = if cobble_at_9 { (9, 65, 8) } else { (8, 65, 8) };
        assert!(cobble_frames.contains(&(
            PACKET_BLOCK_UPDATE,
            block_update_payload(cobble_pos, cobblestone)
        )));
    }

    #[test]
    fn underwater_air_drains_recovers_and_drowns() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(702);
        world.spawn_frames_for(&alice, "Alice");
        let water0 = Registry::get().block_state_id("minecraft:water[level=0]").unwrap();
        let stone = Registry::get().block_state_id("minecraft:stone").unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, stone);
        world.set_block_in(OVERWORLD, 8, 65, 8, water0);
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (8.5, 64.0, 8.5); // 眼睛高度 1.62 → 眼方块 y=65
        }
        assert!(world.is_underwater(&alice));
        assert_eq!(world.player_air(&alice), 300);

        // 779 无 minecraft:set_air 包；气泡条由 set_entity_data index=1 (INT/VarInt) 驱动。
        let entity_id = world.player_entity_id(&alice);
        assert_eq!(entity_id, 1);
        assert_eq!(
            tick_environment::entity_air_payload(entity_id, 300),
            vec![0x01, 0x01, 0x01, 0xAC, 0x02, 0xFF]
        );
        assert_eq!(
            tick_environment::entity_air_payload(entity_id, 299),
            vec![0x01, 0x01, 0x01, 0xAB, 0x02, 0xFF]
        );
        assert_eq!(
            tick_environment::entity_air_payload(entity_id, 0),
            vec![0x01, 0x01, 0x01, 0x00, 0xFF]
        );
        assert_eq!(
            world.air_sync_frame(&alice),
            vec![(PACKET_SET_ENTITY_DATA, tick_environment::entity_air_payload(1, 300))]
        );

        let first = world.tick_air_for(&alice, 1);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].0, PACKET_SET_ENTITY_DATA);
        assert_eq!(first[0].1, vec![0x01, 0x01, 0x01, 0xAB, 0x02, 0xFF]);
        assert_eq!(world.player_air(&alice), 299);

        // 水下每 tick -1；第 300 tick 归零（300 tick = 15 秒 @20 TPS）。
        for tick in 2..=299 {
            world.tick_air_for(&alice, tick);
        }
        assert_eq!(world.player_air(&alice), 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
        world.tick_air_for(&alice, 300);
        assert_eq!(world.player_air(&alice), 0);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);

        // 氧气归零后每 20 tick 溺水伤害 2 点；第 318 tick 不伤害，第 319 tick 扣 2。
        for tick in 301..=318 {
            world.tick_air_for(&alice, tick);
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
        world.tick_air_for(&alice, 319);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 18.0);
        for tick in 320..=339 {
            world.tick_air_for(&alice, tick);
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 16.0);

        // 离开水面后每 tick +4 恢复，最多 300（15 个气泡，75 tick = 3.75 秒回满）。
        {
            let mut players = world.players.lock_shard(&alice);
            players.get_mut(&alice).unwrap().position = (8.5, 70.0, 8.5);
        }
        assert!(!world.is_underwater(&alice));
        let recovered = world.tick_air_for(&alice, 341);
        assert_eq!(world.player_air(&alice), 4);
        assert_eq!(recovered[0].1, vec![0x01, 0x01, 0x01, 0x04, 0xFF]);
        world.tick_air_for(&alice, 342);
        assert_eq!(world.player_air(&alice), 8);
        for tick in 343..=416 {
            world.tick_air_for(&alice, tick);
        }
        assert_eq!(world.player_air(&alice), 300);
    }

    #[test]
    fn je_strength_weakness_resistance_and_exemptions() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(811);
        let bob = Uuid::from_u128(812);
        let op = Uuid::from_u128(813);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        world.spawn_frames_for(&op, "Op");
        assert!(world.set_operator_for(Some(op), "Op", true));
        {
            let mut players = world.players.lock_shard(&bob);
            players.get_mut(&bob).unwrap().game_mode = GameMode::Survival;
        }
        let r = Registry::get();
        let iron_sword = ItemStack::new(r.item_id("minecraft:iron_sword").unwrap(), 1);
        let sword_base = durability::attack_damage(&iron_sword, world.registry());
        assert!((sword_base - 7.0).abs() < 1e-6);

        // Wiki Strength：JE 每级 +3 HP；铁剑 7 HP → Strength I=10、II=13。
        world.apply_effect(&alice, effects::effect_id("strength").unwrap(), 0, 200);
        assert_eq!(world.attack_damage_bonus(&alice), 3.0);
        assert!((sword_base + world.attack_damage_bonus(&alice) - 10.0).abs() < 1e-6);
        world.apply_effect(&alice, effects::effect_id("strength").unwrap(), 1, 200);
        assert_eq!(world.attack_damage_bonus(&alice), 6.0);
        assert!((sword_base + world.attack_damage_bonus(&alice) - 13.0).abs() < 1e-6);
        world.clear_effects(&alice);

        // Wiki Weakness：JE 每级 −4 HP；铁剑 7→3 HP，空手 1−4=−3 → 钳制为 0（不命中/不击退）。
        world.apply_effect(&alice, effects::effect_id("weakness").unwrap(), 0, 200);
        assert_eq!(world.attack_damage_bonus(&alice), -4.0);
        assert!((sword_base + world.attack_damage_bonus(&alice) - 3.0).abs() < 1e-6);
        assert!((1.0 + world.attack_damage_bonus(&alice)).max(0.0) == 0.0);
        world.clear_effects(&alice);

        // Wiki Resistance：线性 20%×级，V 级完全免疫非豁免伤害。
        let resistance = effects::effect_id("resistance").unwrap();
        for (amplifier, expected_multiplier) in [(0, 0.8), (1, 0.6), (2, 0.4), (3, 0.2), (4, 0.0)] {
            world.apply_effect(&bob, resistance, amplifier, 200);
            assert!((world.incoming_damage_multiplier(&bob) - expected_multiplier).abs() < 1e-6);
        }
        let frames = world.resolve_player_hit(
            &alice,
            &bob,
            10.0 * world.incoming_damage_multiplier(&bob),
            Some((8.5, 64.0, 8.5)),
            combat::DAMAGE_TYPE_PLAYER_ATTACK,
            1,
            1,
            false,
            1,
        );
        assert!(
            frames
                .0
                .iter()
                .all(|(name, _)| *name != PACKET_SET_HEALTH),
            "Resistance V 对 10 HP 伤害应完全免疫"
        );
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 20.0);

        // Resistance I：10 HP 伤害经 0.8 减免后 8 HP → 20→12。
        world.clear_effects(&bob);
        world.apply_effect(&bob, resistance, 0, 200);
        world.resolve_player_hit(
            &alice,
            &bob,
            10.0 * world.incoming_damage_multiplier(&bob),
            Some((8.5, 64.0, 8.5)),
            combat::DAMAGE_TYPE_PLAYER_ATTACK,
            1,
            1,
            false,
            2,
        );
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 12.0);
        let bob_health_frames: Vec<Vec<u8>> = world
            .broadcasts
            .lock()
            .unwrap()
            .get(&bob)
            .map(|queue| {
                queue
                    .iter()
                    .flatten()
                    .filter(|(name, _)| *name == PACKET_SET_HEALTH)
                    .map(|(_, payload)| payload.clone())
                    .collect()
            })
            .unwrap_or_default();
        assert!(
            bob_health_frames.contains(&set_health_payload_values(12.0, 20, 5.0)),
            "Resistance I 精确 8 HP 减免须下发 set_health"
        );
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 12.0);

        // 豁免：Resistance V 无法阻止 /kill 与虚空伤害。
        world.apply_effect(&bob, resistance, 4, 200);
        world.execute_command_for(&op, "kill Bob");
        assert!(world.session_snapshot(&bob).unwrap().survival.dead);
        {
            let mut players = world.players.lock_shard(&bob);
            let session = players.get_mut(&bob).unwrap();
            session.survival.reset();
            session.death_notified = false;
            session.last_health_sent = session.survival.snapshot();
        }
        for tick in 3..=12 {
            world.on_tick_for(&bob, tick);
        }
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 20.0);
        {
            let mut players = world.players.lock_shard(&bob);
            players.get_mut(&bob).unwrap().position = (8.5, crate::codec::MIN_Y as f64 - 80.0, 8.5);
        }
        for tick in 13..=22 {
            world.on_tick_for(&bob, tick);
        }
        assert!(
            world.session_snapshot(&bob).unwrap().survival.health < 20.0,
            "虚空伤害必须豁免 Resistance V"
        );
    }

    #[test]
    fn je_effect_stacking_periodic_timing_and_absorption_pool() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(821);
        world.spawn_frames_for(&alice, "Alice");
        let regen = effects::effect_id("regeneration").unwrap();
        let absorption = effects::effect_id("absorption").unwrap();

        // 叠加：高等级不被低等级降级；同等级仅长持续覆盖短持续。
        world.apply_effect_at(&alice, regen, 1, 450, 0);
        let downgrade = world.apply_effect_at(&alice, regen, 0, 900, 0);
        assert!(downgrade.is_empty());
        assert_eq!(world.effect_snapshot(&alice)[0].amplifier, 1);
        assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 450);
        let extended = world.apply_effect_at(&alice, regen, 1, 900, 0);
        assert_eq!(extended.len(), 1);
        assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 900);
        world.clear_effects(&alice);

        // 周期自施加时刻起算：tick=7 施加 Regeneration I（50 tick/HP）→ 首次治疗 tick=57。
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.set_health(2.0);
            session.last_health_sent = session.survival.snapshot();
        }
        world.apply_effect_at(&alice, regen, 0, 900, 7);
        let mut heals = 0;
        for tick in 8..=906 {
            let frames = world.tick_effects_for(&alice, tick);
            if frames
                .iter()
                .any(|(name, _)| *name == PACKET_SET_HEALTH)
            {
                heals += 1;
                if heals == 1 {
                    assert_eq!(tick, 57, "首次再生必须精确在施加后 50 tick");
                }
            }
        }
        assert_eq!(heals, 17, "900 tick 内每 50 tick 触发一次，共 17 次精确治疗");
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 19.0);
        world.clear_effects(&alice);

        // 吸收池：每级 +4 HP 临时黄色生命，先于生命承伤、不可自然回复、到期消失。
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.set_health(20.0);
            session.last_health_sent = session.survival.snapshot();
        }
        world.apply_effect_at(&alice, absorption, 0, 2400, 0);
        assert_eq!(world.absorption_amount(&alice), 4.0);
        world.tick_effects_for(&alice, 1);
        assert_eq!(world.absorption_amount(&alice), 4.0);
        {
            let mut players = world.players.lock_shard(&alice);
            players.get_mut(&alice).unwrap().survival.damage(3.0);
        }
        world.tick_effects_for(&alice, 2);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
        assert_eq!(world.absorption_amount(&alice), 1.0);
        {
            let mut players = world.players.lock_shard(&alice);
            players.get_mut(&alice).unwrap().survival.damage(2.0);
        }
        world.tick_effects_for(&alice, 3);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 19.0);
        assert_eq!(world.absorption_amount(&alice), 0.0);
        let mut expired = ReplyFrames::new();
        for tick in 4..=2400 {
            expired = world.tick_effects_for(&alice, tick);
        }
        assert!(expired.iter().any(|(name, payload)| {
            *name == PACKET_REMOVE_MOB_EFFECT
                && payload == &remove_mob_effect_payload(world.player_entity_id(&alice), absorption)
        }));
        assert_eq!(world.absorption_amount(&alice), 0.0);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 19.0);
    }

    #[test]
    fn je_potion_drink_returns_glass_bottle() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(831);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let potion_id = r.item_id("minecraft:potion").unwrap();
        let bottle_id = r.item_id("minecraft:glass_bottle").unwrap();
        let mut potion = ItemStack::new(potion_id, 1);
        potion.potion = Some("swiftness".to_string());
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.food = 10;
            for slot in session.inventory.slots.iter_mut().skip(1) {
                *slot = ItemStack::empty();
            }
            session.inventory.slots[0] = potion;
            session.inventory.selected = 0;
        }
        world.handle_inbound_for(&alice, &use_item(0, 0));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(
            snapshot.inventory.slots[0].is_empty(),
            "slot0={:?} slot1={:?}",
            snapshot.inventory.slots[0],
            snapshot.inventory.slots[1]
        );
        assert_eq!(
            snapshot
                .inventory
                .slots
                .iter()
                .filter(|stack| stack.item == bottle_id)
                .map(|stack| stack.count)
                .sum::<i32>(),
            1,
            "Wiki Potion#Usage：饮用后返还 1 个 minecraft:glass_bottle"
        );
        assert!(world
            .effect_snapshot(&alice)
            .iter()
            .any(|e| e.effect_id == effects::effect_id("speed").unwrap()));

        // 背包满时返还空瓶改为在脚边生成 minecraft:item 实体，选中格仍为空。
        let mut another = ItemStack::new(potion_id, 1);
        another.potion = Some("swiftness".to_string());
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            for slot in session.inventory.slots.iter_mut().skip(1) {
                *slot = ItemStack::new(r.item_id("minecraft:stone").unwrap(), 64);
            }
            session.inventory.slots[0] = another;
        }
        let drops_before = world.dropped_items.snapshot().len();
        world.handle_inbound_for(&alice, &use_item(0, 1));
        assert!(world.session_snapshot(&alice).unwrap().inventory.slots[0].is_empty());
        assert_eq!(world.dropped_items.snapshot().len(), drops_before + 1);
        assert!(world
            .dropped_items
            .snapshot()
            .iter()
            .any(|drop| drop.stack.item == bottle_id));
    }

    #[test]
    fn je_fluid_source_convergence_replaceable_and_nether_lava() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(841);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let stone = r.block_state_id("minecraft:stone").unwrap();
        let water = |level: u8| r.block_state_id(&format!("minecraft:water[level={level}]")).unwrap();
        let torch = r.block_state_id("minecraft:torch").unwrap();
        for x in 1..=25 {
            for z in 1..=19 {
                world.set_block_in(OVERWORLD, x, 64, z, stone);
            }
        }
        // 两股独立水源从左右汇入 (9,65,6)：`FlowingFluid.getNewLiquid` 字节码
        // （sourceCount>=2 且下方 isSolid → getSource）使中间格在首个流体 tick
        // （tick=5）直接形成水源，不经过中间 level=1。
        world.set_block_in(OVERWORLD, 8, 65, 6, water(0));
        world.set_block_in(OVERWORLD, 10, 65, 6, water(0));
        let tick5 = world.on_tick_for(&alice, 5);
        assert_eq!(world.get_block_in(OVERWORLD, 9, 65, 6), Some(water(0)));
        assert!(tick5.contains(&(
            PACKET_BLOCK_UPDATE,
            block_update_payload((9, 65, 6), water(0))
        )));

        // 水流替换火把等非完整方块（远离无限水级联区，独立单源 → level=1）。
        world.set_block_in(OVERWORLD, 8, 65, 12, water(0));
        world.set_block_in(OVERWORLD, 9, 65, 12, torch);
        let frames = world.tick_fluids_for(&alice, 15);
        assert_eq!(world.get_block_in(OVERWORLD, 9, 65, 12), Some(water(1)));
        assert!(frames.contains(&(
            PACKET_BLOCK_UPDATE,
            block_update_payload((9, 65, 12), water(1))
        )));

        // 下界熔岩（FAST_LAVA，`LavaFluid.getTickDelay`=10）：10 tick/步、dropOff=1、
        // 水平 7 格（level=1..7）。
        let nether = "minecraft:the_nether";
        for cx in -1..=1 {
            for cz in -1..=1 {
                let data = ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                world.insert_chunk(nether, cx, cz, data);
            }
        }
        let lava = |level: u8| r.block_state_id(&format!("minecraft:lava[level={level}]")).unwrap();
        for x in 2..=20 {
            for z in 2..=14 {
                world.set_block_in(nether, x, 64, z, stone);
            }
        }
        world.set_block_in(nether, 8, 65, 8, lava(0));
        for tick in (10..=80).step_by(10) {
            world.on_tick_for(&alice, tick);
        }
        for dx in 1..=7 {
            assert_eq!(
                world.get_block_in(nether, 8 + dx, 65, 8),
                Some(lava(dx as u8)),
                "下界熔岩水平距离 {dx} 应为 level={dx}"
            );
        }
        assert_eq!(world.get_block_in(nether, 16, 65, 8), Some(AIR_STATE_ID as u32));
    }

    #[test]
    fn je_food_32_tick_eating_honey_clears_poison_and_full_hunger() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(851);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let beef = r.item_id("minecraft:beef").unwrap();
        let honey = r.item_id("minecraft:honey_bottle").unwrap();
        let bottle = r.item_id("minecraft:glass_bottle").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.food = 10;
            session.survival.saturation = 0.0;
            session.inventory.slots[0] = ItemStack::new(beef, 2);
            session.inventory.selected = 0;
        }
        world.tick_effects_for(&alice, 1);
        world.handle_inbound_for(&alice, &use_item(0, 0));
        assert_eq!(world.eating_complete_at(&alice), Some(33));
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.slots[0].count,
            2,
            "普通食物不能瞬间消耗"
        );
        for tick in 2..=32 {
            world.tick_effects_for(&alice, tick);
        }
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.slots[0].count, 2);
        assert_eq!(snapshot.survival.food, 10);
        let frames = world.tick_effects_for(&alice, 33);
        assert_eq!(world.eating_complete_at(&alice), None);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.slots[0].count, 1);
        assert_eq!(snapshot.survival.food, 13);
        assert!((snapshot.survival.saturation - 1.8).abs() < 1e-6);
        assert!(frames.iter().any(|(name, payload)| {
            *name == PACKET_SET_HEALTH
                && payload == &set_health_payload_values(20.0, 13, 1.8)
        }));
        assert!(frames.iter().any(|(name, _)| *name == crate::codec::PACKET_SOUND));

        // 饥饿 20/20 不可食用普通食物。
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = 20;
            session.survival.saturation = 5.0;
            session.last_health_sent = session.survival.snapshot();
        }
        world.handle_inbound_for(&alice, &use_item(0, 1));
        for tick in 34..=65 {
            world.tick_effects_for(&alice, tick);
        }
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.slots[0].count,
            1,
            "满饥饿时生牛肉不可食"
        );

        // 蜂蜜瓶 40 tick、满饥饿仍可食、返还玻璃瓶并清除 poison。
        let poison = effects::effect_id("poison").unwrap();
        world.apply_effect(&alice, poison, 0, 1000);
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            for slot in session.inventory.slots.iter_mut().skip(1) {
                *slot = ItemStack::empty();
            }
            session.inventory.slots[0] = ItemStack::new(honey, 1);
            session.inventory.selected = 0;
        }
        world.handle_inbound_for(&alice, &use_item(0, 2));
        assert_eq!(world.eating_complete_at(&alice), Some(105));
        for tick in 66..=104 {
            world.tick_effects_for(&alice, tick);
        }
        assert!(world.eating_complete_at(&alice).is_some());
        world.tick_effects_for(&alice, 105);
        assert!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .any(|stack| stack.item == bottle),
            "蜂蜜瓶饮用后返还空玻璃瓶"
        );
        assert!(!world.has_effect(&alice, poison), "蜂蜜瓶清除 poison");
    }

    #[test]
    fn je_drop_pickup_delays_despawn_and_merge() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(861);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let stone = r.block_state_id("minecraft:stone").unwrap();
        let item = r.item_id("minecraft:apple").unwrap();
        world.set_block_in(OVERWORLD, 8, 63, 8, stone);
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory.clear();
            session.position = (8.5, 64.0, 8.5);
        }
        let new_drop = |entity_id: i32, x: f64, count: i32, age_ticks: u64| drops::DroppedItem {
            entity_id,
            uuid: DropStore::stable_uuid(entity_id),
            dimension: OVERWORLD.to_string(),
            stack: ItemStack::new(item, count),
            x,
            y: 64.5,
            z: 8.5,
            age_ticks,
            on_ground: true,
            motion: (0.0, 0.0, 0.0),
        };

        // 自然掉落：第 9 tick 不可拾取，第 10 tick 拾取入背包并广播 remove_entities。
        let natural = new_drop(world.dropped_items.allocate_id(), 8.5, 1, 0);
        world.dropped_items.insert(natural.clone());
        for tick in 1..=9 {
            let frames = world.tick_dropped_items_for(&alice, tick);
            assert!(frames.iter().all(|(name, _)| *name != PACKET_REMOVE_ENTITIES));
            assert_eq!(world.dropped_items.snapshot().len(), 1);
        }
        let picked = world.tick_dropped_items_for(&alice, 10);
        assert!(picked.iter().any(|(name, payload)| {
            *name == PACKET_REMOVE_ENTITIES
                && payload == &remove_entities_payload(&[natural.entity_id])
        }));
        assert!(world.dropped_items.snapshot().is_empty());
        assert!(world
            .session_snapshot(&alice)
            .unwrap()
            .inventory
            .slots
            .iter()
            .any(|stack| stack.item == item));

        // 玩家抛出：第 39 tick 不可拾取，第 40 tick 才可拾取。
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory.clear();
        }
        let thrown = new_drop(world.dropped_items.allocate_id(), 8.5, 1, 0);
        world.dropped_items.insert_thrown(thrown.clone());
        for tick in 11..=50 {
            let frames = world.tick_dropped_items_for(&alice, tick);
            if tick < 50 {
                assert_eq!(world.dropped_items.snapshot().len(), 1, "tick {tick} 不应拾取抛出物");
            } else {
                assert_eq!(tick, 50);
                assert!(frames.iter().any(|(name, payload)| {
                    *name == PACKET_REMOVE_ENTITIES
                        && payload == &remove_entities_payload(&[thrown.entity_id])
                }));
            }
        }
        // 11..=50 共 40 tick：age=40 时（原版抛出冷却 40 tick）精确拾取。
        assert!(world.dropped_items.snapshot().is_empty());

        // 6000 tick 后消失并广播 remove_entities（age=5999 → 下一 tick 达 6000）。
        let far = new_drop(world.dropped_items.allocate_id(), 30.5, 1, 5999);
        world.dropped_items.insert(far.clone());
        let despawn = world.tick_dropped_items_for(&alice, 51);
        assert!(despawn.iter().any(|(name, payload)| {
            *name == PACKET_REMOVE_ENTITIES
                && payload == &remove_entities_payload(&[far.entity_id])
        }));

        // 同类可堆叠掉落物在 0.5×0.25×0.5 盒内每 40 tick 合并为一个实体，大堆叠吸收小堆叠。
        let big = new_drop(world.dropped_items.allocate_id(), 30.5, 5, 0);
        let small = new_drop(world.dropped_items.allocate_id(), 30.7, 3, 0);
        world.dropped_items.insert(big.clone());
        world.dropped_items.insert(small.clone());
        let merged = world.tick_dropped_items_for(&alice, 80);
        let survivors = world.dropped_items.snapshot();
        assert_eq!(survivors.len(), 1);
        assert_eq!(survivors[0].entity_id, big.entity_id);
        assert_eq!(survivors[0].stack.count, 8);
        assert!(merged.iter().any(|(name, payload)| {
            *name == PACKET_REMOVE_ENTITIES
                && payload == &remove_entities_payload(&[small.entity_id])
        }));
        assert!(merged.iter().any(|(name, payload)| {
            *name == PACKET_SET_ENTITY_DATA
                && payload == &crate::codec::entity_item_payload(big.entity_id, &survivors[0].stack)
        }));
    }

    #[test]
    fn natural_spawn_positions_are_block_centered_and_feet_on_support() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9901);
        world.spawn_frames_for(&alice, "Alice");
        assert_eq!(spawning::centered_spawn_position(0, 64, 0), (0.5, 64.0, 0.5));
        let grass = world
            .registry
            .block_state_id("minecraft:grass_block[snowy=false]")
            .unwrap();
        for cx in -1..=1 {
            for cz in -1..=1 {
                let sy = world.spawn_y_in(OVERWORLD, cx * 16 + 8, cz * 16 + 8);
                for lx in 0..16 {
                    for lz in 0..16 {
                        world.set_block_in(OVERWORLD, cx * 16 + lx, sy - 1, cz * 16 + lz, grass);
                    }
                }
            }
        }
        let frames = world.tick_natural_spawns_for(&alice, spawning::SPAWN_INTERVAL_TICKS);
        assert!(frames.iter().any(|(name, _)| *name == PACKET_ADD_ENTITY));
        let mobs = world.natural_mobs.snapshot_all();
        assert!(!mobs.is_empty(), "expected natural spawns on grass terrain");
        for mob in mobs {
            assert_eq!(mob.x - mob.x.floor(), 0.5, "mob x must be block center: {}", mob.x);
            assert_eq!(mob.z - mob.z.floor(), 0.5, "mob z must be block center: {}", mob.z);
            assert_eq!(mob.y.fract(), 0.0, "mob y feet must align to block top: {}", mob.y);
            let (bx, by, bz) = (mob.x.floor() as i32, mob.y as i32, mob.z.floor() as i32);
            let support = world
                .get_block_in(OVERWORLD, bx, by - 1, bz)
                .and_then(|id| world.registry.block_state_name(id))
                .unwrap();
            assert!(support.starts_with("minecraft:grass_block"), "support={support}");
            for (dy, label) in [(0, "feet"), (1, "head")] {
                let state = world
                    .get_block_in(OVERWORLD, bx, by + dy, bz)
                    .and_then(|id| world.registry.block_state_name(id))
                    .unwrap();
                assert!(
                    fire::is_air(state),
                    "{label} block at ({bx},{},{bz}) must be air, got {state}",
                    by + dy
                );
            }
            assert!(
                !(mob.x == bx as f64 || mob.z == bz as f64),
                "mob must not sit on a block corner"
            );
        }
    }

    #[test]
    fn fire_rules_match_vanilla_flammability_spread_burnout_and_gamerule() {
        let _guard = TEST_LOCK.lock().unwrap();
        // 原版 26.4.1 FireBlock.bootStrap 可燃气表（字节码核对）。
        assert!(fire::is_flammable("minecraft:oak_planks"));
        assert!(fire::is_flammable("minecraft:oak_leaves"));
        assert!(fire::is_flammable("minecraft:short_grass"));
        assert!(fire::is_flammable("minecraft:white_wool"));
        assert!(fire::is_flammable("minecraft:hay_block"));
        assert!(fire::is_flammable("minecraft:coal_block"));
        assert!(!fire::is_flammable("minecraft:grass_block[snowy=false]"));
        assert!(!fire::is_flammable("minecraft:dirt"));
        assert!(!fire::is_flammable("minecraft:coarse_dirt"));
        assert!(!fire::is_flammable("minecraft:stone"));
        assert!(!fire::is_flammable("minecraft:moss_block"));
        assert!(!fire::is_flammable("minecraft:sand"));
        assert!(!fire::is_flammable("minecraft:oak_planks[waterlogged=true]"));
        assert_eq!(fire::ignite_odds("minecraft:oak_planks"), 5);
        assert_eq!(fire::burn_odds("minecraft:oak_planks"), 20);
        assert_eq!(fire::ignite_odds("minecraft:oak_leaves"), 30);
        assert_eq!(fire::burn_odds("minecraft:oak_leaves"), 60);
        assert_eq!(fire::ignite_odds("minecraft:short_grass"), 60);
        assert_eq!(fire::burn_odds("minecraft:tnt[unstable=false]"), 100);
        assert_eq!(fire::ignite_odds("minecraft:oak_log"), 5);
        assert_eq!(fire::burn_odds("minecraft:oak_log"), 5);
        assert_eq!(fire::ignite_odds("minecraft:white_carpet"), 60);
        assert_eq!(fire::burn_odds("minecraft:white_carpet"), 20);

        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9902);
        world.spawn_frames_for(&alice, "Alice");
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let grass = world
            .registry
            .block_state_id("minecraft:grass_block[snowy=false]")
            .unwrap();
        let planks = world.registry.block_state_id("minecraft:oak_planks").unwrap();
        let fire0 = world
            .registry
            .block_state_id(crate::tools::FIRE_STATE)
            .unwrap();
        for x in 5..=12 {
            for z in 5..=12 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        // 草方块/石头坡面不可燃：火在石头基底上不会向草坡蔓延，age>3 后自行熄灭。
        for (x, z) in [(9, 8), (8, 9), (9, 9)] {
            world.set_block_in(OVERWORLD, x, 64, z, grass);
        }
        world.set_block_in(OVERWORLD, 8, 64, 8, fire0);
        for step in 1..=200_u64 {
            world.tick_fires_for(&alice, step * 20);
            for x in 6..=11 {
                for y in 64..=68 {
                    for z in 6..=11 {
                        if (x, y, z) == (8, 64, 8) {
                            continue;
                        }
                        let name = world
                            .get_block_in(OVERWORLD, x, y, z)
                            .and_then(|id| world.registry.block_state_name(id))
                            .unwrap_or("minecraft:air");
                        assert!(
                            fire::fire_age(name).is_none(),
                            "fire must not spread onto grass/stone at ({x},{y},{z}): {name}"
                        );
                    }
                }
            }
        }
        assert!(
            world
                .get_block_in(OVERWORLD, 8, 64, 8)
                .and_then(|id| world.registry.block_state_name(id))
                .is_none_or(|name| fire::fire_age(name).is_none()),
            "fire on non-flammable stone must burn out"
        );
        assert!(world.fires.lock().unwrap().is_empty());

        // 可燃木板旁：火焰按原版几率烧毁/蔓延，并推进 age（<=15）。
        let world2 = test_world(Menus::default());
        let bob = Uuid::from_u128(9903);
        world2.spawn_frames_for(&bob, "Bob");
        for x in 5..=12 {
            for z in 5..=12 {
                world2.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        world2.set_block_in(OVERWORLD, 9, 64, 8, planks);
        world2.set_block_in(OVERWORLD, 8, 64, 8, fire0);
        let mut progressed = false;
        let mut saw_age = false;
        for step in 1..=2000_u64 {
            let tick = step * 20;
            world2.tick_fires_for(&bob, tick);
            if let Some(name) = world2
                .get_block_in(OVERWORLD, 8, 64, 8)
                .and_then(|id| world2.registry.block_state_name(id))
                && let Some(age) = fire::fire_age(name)
            {
                if age > 0 {
                    saw_age = true;
                }
                assert!(age <= fire::FIRE_AGE_MAX);
            }
            let plank_name = world2
                .get_block_in(OVERWORLD, 9, 64, 8)
                .and_then(|id| world2.registry.block_state_name(id))
                .unwrap();
            if plank_name != "minecraft:oak_planks" {
                progressed = true;
                break;
            }
            'scan: for x in 5..=12 {
                for y in 64..=68 {
                    for z in 5..=12 {
                        if (x, y, z) == (8, 64, 8) {
                            continue;
                        }
                        let name = world2
                            .get_block_in(OVERWORLD, x, y, z)
                            .and_then(|id| world2.registry.block_state_name(id))
                            .unwrap_or("minecraft:air");
                        if fire::fire_age(name).is_some() {
                            progressed = true;
                            break 'scan;
                        }
                    }
                }
            }
            if progressed && saw_age {
                break;
            }
        }
        assert!(progressed, "fire adjacent to oak planks must spread or burn the plank");
        assert!(saw_age, "fire age should advance during ticking");

        // doFireTick=false：不推进 age、不烧毁、不蔓延。
        let world3 = test_world(Menus::default());
        let carol = Uuid::from_u128(9904);
        world3.spawn_frames_for(&carol, "Carol");
        world3.set_block_in(OVERWORLD, 8, 63, 8, planks);
        world3.set_block_in(OVERWORLD, 8, 64, 8, fire0);
        world3
            .set_gamerule_value("doFireTick", crate::commands::RuleValue::Bool(false))
            .unwrap();
        assert_eq!(world3.rules_snapshot().get_gamerule("doFireTick"), Some(false));
        for step in 1..=20_u64 {
            assert!(world3.tick_fires_for(&carol, step * 20).is_empty());
        }
        assert_eq!(world3.get_block_in(OVERWORLD, 8, 64, 8), Some(fire0));
        assert_eq!(world3.get_block_in(OVERWORLD, 8, 63, 8), Some(planks));
        assert_eq!(
            world3
                .get_block_in(OVERWORLD, 8, 64, 8)
                .and_then(|id| world3.registry.block_state_name(id))
                .and_then(fire::fire_age),
            Some(0)
        );
        world3
            .set_gamerule_value("doFireTick", crate::commands::RuleValue::Bool(true))
            .unwrap();

        // 雨天露天火焰熄灭；水覆盖后活跃集合清理。
        let world4 = test_world(Menus::default());
        let dave = Uuid::from_u128(9905);
        world4.spawn_frames_for(&dave, "Dave");
        world4.set_block_in(OVERWORLD, 8, 63, 8, planks);
        world4.set_block_in(OVERWORLD, 8, 64, 8, fire0);
        world4.set_weather_for(&dave, crate::weather::Weather::Rain, Some(10_000));
        for step in 1..=5_u64 {
            world4.tick_fires_for(&dave, step * 20);
        }
        assert_eq!(
            world4
                .get_block_in(OVERWORLD, 8, 64, 8)
                .and_then(|id| world4.registry.block_state_name(id)),
            Some("minecraft:air")
        );
        assert!(world4.fires.lock().unwrap().is_empty());
        world4.set_weather_for(&dave, crate::weather::Weather::Clear, None);
        world4.set_block_in(OVERWORLD, 8, 64, 8, fire0);
        let water = world4.registry.block_state_id("minecraft:water[level=0]").unwrap();
        world4.set_block_in(OVERWORLD, 8, 64, 8, water);
        world4.tick_fires_for(&dave, 120);
        assert!(world4.fires.lock().unwrap().is_empty());
        assert_eq!(world4.get_block_in(OVERWORLD, 8, 64, 8), Some(water));
    }

    #[test]
    fn suffocation_in_wall_damages_every_twenty_ticks_only_in_survival() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9911);
        let bob = Uuid::from_u128(9912);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        world.set_block_in(OVERWORLD, 8, 65, 8, stone); // 玩家眼高 1.62 → 眼方块 (8,65,8)
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (8.5, 64.0, 8.5);
            session.survival.health = 20.0;
            session.survival.dead = false;
            session.survival.food = 20;
        }
        let first = world.tick_suffocation_for(&alice, 1);
        assert!(first.is_empty(), "1 tick in wall must not damage");
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
        for tick in 2..=19 {
            assert!(world.tick_suffocation_for(&alice, tick).is_empty());
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
        let hit = world.tick_suffocation_for(&alice, 20);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 19.0);
        let damage_payload = hit
            .iter()
            .find(|(name, _)| *name == combat::PACKET_DAMAGE_EVENT)
            .map(|(_, payload)| payload.clone())
            .expect("suffocation damage_event frame");
        let mut idx = 0;
        let _entity_id = read_varint(&damage_payload, &mut idx).unwrap();
        let damage_type = read_varint(&damage_payload, &mut idx).unwrap();
        assert_eq!(damage_type, combat::DAMAGE_TYPE_IN_WALL);
        assert_eq!(combat::DAMAGE_TYPE_IN_WALL, 22);
        assert!(hit.iter().any(|(name, _)| *name == PACKET_SET_HEALTH));
        for tick in 21..=39 {
            assert!(world.tick_suffocation_for(&alice, tick).is_empty());
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 19.0);
        world.tick_suffocation_for(&alice, 40);
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 18.0);

        // 空气/水/台阶/门/玻璃等非窒息方块不造成伤害。
        let non_suffocating = [
            "minecraft:air",
            "minecraft:water[level=0]",
            "minecraft:oak_slab[type=bottom,waterlogged=false]",
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
            "minecraft:glass",
            "minecraft:oak_leaves[distance=1,persistent=false,waterlogged=false]",
        ];
        let mut tick = 41_u64;
        for name in non_suffocating {
            let state = world
                .registry
                .block_state_id(name)
                .unwrap_or_else(|| panic!("missing state {name}"));
            world.set_block_in(OVERWORLD, 8, 65, 8, state);
            for _ in 0..20 {
                let frames = world.tick_suffocation_for(&alice, tick);
                assert!(frames.is_empty(), "non-suffocating {name} must not damage");
                tick += 1;
            }
            assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 18.0);
        }

        // 创造模式不受伤；已死亡不受伤；生存低血量可被窒息致死。
        world.set_block_in(OVERWORLD, 8, 65, 8, stone);
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Creative;
        }
        for _ in 0..20 {
            assert!(world.tick_suffocation_for(&alice, tick).is_empty());
            tick += 1;
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 18.0);
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 1.0;
            session.survival.dead = false;
        }
        for _ in 0..20 {
            world.tick_suffocation_for(&alice, tick);
            tick += 1;
        }
        let snap = world.session_snapshot(&alice).unwrap();
        assert_eq!(snap.survival.health, 0.0);
        assert!(snap.survival.dead, "suffocation must kill at 0 health");

        // 与溺水系统互不冲突：bob 头部入水、无窒息方块，氧气下降且不触发窒息帧。
        {
            let water = world.registry.block_state_id("minecraft:water[level=0]").unwrap();
            world.set_block_in(OVERWORLD, 10, 64, 8, water);
            world.set_block_in(OVERWORLD, 10, 65, 8, water);
            let mut players = world.players.lock_shard(&bob);
            let session = players.get_mut(&bob).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (10.5, 64.0, 8.5);
            session.survival.health = 20.0;
            session.survival.dead = false;
        }
        let air_before = world.player_air(&bob);
        for t in 1..=10_u64 {
            assert!(world.tick_suffocation_for(&bob, t).is_empty());
            world.tick_air_for(&bob, t);
        }
        assert_eq!(world.session_snapshot(&bob).unwrap().survival.health, 20.0);
        assert!(world.player_air(&bob) < air_before, "drowning air must still drain");
    }

    #[test]
    fn placing_block_is_blocked_by_entities_and_replaces_liquids() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9921);
        let bob = Uuid::from_u128(9922);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let stone_state = world.registry.block_state_id("minecraft:stone").unwrap();
        let stone_item = world.registry.item_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);
        world.set_block_in(OVERWORLD, 8, 63, 8, stone_state);
        let set_hand = |item: u32, count: i32| {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (12.5, 64.0, 12.5);
            session.survival.dead = false;
            session.inventory.clear();
            session.inventory.set(0, ItemStack::new(item, count));
            session.inventory.selected = 0;
        };
        let set_player_pos = |uuid: &Uuid, pos: (f64, f64, f64)| {
            let mut players = world.players.lock_shard(uuid);
            players.get_mut(uuid).unwrap().position = pos;
        };
        let count_of = |uuid: &Uuid| {
            world
                .players
                .lock_shard(uuid)
                .get(uuid)
                .unwrap()
                .inventory
                .slots
                .iter()
                .filter(|s| !s.is_empty())
                .map(|s| s.count)
                .sum::<i32>()
        };

        // 目标格存在玩家：禁止放置、不消耗、回滚 ack + 原状态 block_update。
        set_hand(stone_item, 8);
        set_player_pos(&bob, (8.5, 64.0, 8.5));
        let blocked = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 1));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(air));
        assert_eq!(count_of(&alice), 8, "blocked placement must not consume item");
        assert!(blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_CHANGED_ACK && payload == &block_changed_ack_payload(1)
        }));
        assert!(blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 64, 8), air)
        }));
        assert_eq!(frame_count(&blocked, PACKET_CONTAINER_SET_SLOT), 0);

        // 移走玩家后空位放置正常成功并消耗 1。
        set_player_pos(&bob, (20.5, 64.0, 20.5));
        let placed = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 2));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone_state));
        assert_eq!(count_of(&alice), 7);
        assert!(placed.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 64, 8), stone_state)
        }));

        // 目标格存在自然生物：同样禁止放置。
        world.set_block_in(OVERWORLD, 8, 64, 8, air);
        set_hand(stone_item, 4);
        let mob_id = world.natural_mobs.allocate_id();
        world.natural_mobs.insert(spawning::NaturalMob {
            entity_id: mob_id,
            uuid: spawning::NaturalMobStore::stable_uuid(mob_id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_COW,
            hostile: false,
            x: 8.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 10.0,
            max_health: 10.0,
            bucket: region_tick_bucket(OVERWORLD, 0, 0),
        });
        let mob_blocked = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 3));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(air));
        assert_eq!(count_of(&alice), 4);
        assert!(mob_blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_CHANGED_ACK && payload == &block_changed_ack_payload(3)
        }));
        assert!(mob_blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 64, 8), air)
        }));
        world.natural_mobs.remove(OVERWORLD, mob_id);

        // 仅掉落物/经验球（blocksBuilding=false）：按原版 isUnobstructed 不阻挡。
        let item_id = world.registry.item_id("minecraft:apple").unwrap();
        let drop_id = world.dropped_items.allocate_id();
        world.dropped_items.insert(drops::DroppedItem {
            entity_id: drop_id,
            uuid: DropStore::stable_uuid(drop_id),
            dimension: OVERWORLD.to_string(),
            stack: ItemStack::new(item_id, 1),
            x: 8.5,
            y: 64.0,
            z: 8.5,
            age_ticks: 0,
            on_ground: true,
            motion: (0.0, 0.0, 0.0),
        });
        let orb_id = world.xp_orbs.allocate_id();
        world.xp_orbs.insert(crate::orbs::XpOrb {
            entity_id: orb_id,
            uuid: crate::orbs::OrbStore::stable_uuid(orb_id),
            dimension: OVERWORLD.to_string(),
            amount: 1,
            x: 8.5,
            y: 64.0,
            z: 8.5,
            age_ticks: 0,
            claimant: None,
        });
        let non_living_ok = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 4));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone_state));
        assert_eq!(count_of(&alice), 3);
        assert!(non_living_ok.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 64, 8), stone_state)
        }));

        // 栅栏细碰撞形状：实体紧贴相邻格边缘不算与目标栅栏 AABB 相交。
        world.set_block_in(OVERWORLD, 8, 64, 8, air);
        let fence_item = world.registry.item_id("minecraft:oak_fence").unwrap();
        set_hand(fence_item, 1);
        set_player_pos(&bob, (9.0, 64.0, 8.5));
        let fence = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 5));
        let fence_placed = world
            .get_block_in(OVERWORLD, 8, 64, 8)
            .and_then(|id| world.registry.block_state_name(id))
            .unwrap_or_default()
            .to_string();
        assert!(fence_placed.starts_with("minecraft:oak_fence"), "fence={fence_placed}");
        assert!(fence.iter().any(|(name, _)| *name == PACKET_BLOCK_UPDATE));

        // 双格门：上半格实体与门碰撞形状相交时整扇门拒绝放置并回滚两格。
        // 该放置 yaw 下门朝向 south，碰撞薄片位于 z∈[8.8125, 9.0]；
        // 将 Bob 放在薄片上（z=8.9）以真正与上半格碰撞形状相交。
        world.set_block_in(OVERWORLD, 8, 64, 8, air);
        world.set_block_in(OVERWORLD, 8, 65, 8, air);
        let door_item = world.registry.item_id("minecraft:oak_door").unwrap();
        set_hand(door_item, 1);
        set_player_pos(&bob, (8.5, 65.0, 8.9));
        let door_blocked = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 6));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(air));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(air));
        assert_eq!(count_of(&alice), 1);
        assert!(door_blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_CHANGED_ACK && payload == &block_changed_ack_payload(6)
        }));
        assert!(door_blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 65, 8), air)
        }));
        set_player_pos(&bob, (20.5, 64.0, 20.5));
        let door_ok = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 7));
        let lower_name = world
            .get_block_in(OVERWORLD, 8, 64, 8)
            .and_then(|id| world.registry.block_state_name(id))
            .unwrap_or_default()
            .to_string();
        let upper_name = world
            .get_block_in(OVERWORLD, 8, 65, 8)
            .and_then(|id| world.registry.block_state_name(id))
            .unwrap_or_default()
            .to_string();
        assert!(lower_name.contains("half=lower"), "door lower={lower_name}");
        assert!(upper_name.contains("half=upper"), "door upper={upper_name}");
        assert!(door_ok.iter().any(|(name, _)| *name == PACKET_BLOCK_UPDATE));

        // 液体可替换保持：水/岩浆（含流动）无实体时放置成功替换，有实体时被阻挡并回滚。
        world.set_block_in(OVERWORLD, 8, 64, 8, air);
        world.set_block_in(OVERWORLD, 8, 65, 8, air);
        let water = world.registry.block_state_id("minecraft:water[level=0]").unwrap();
        let lava_flow = world.registry.block_state_id("minecraft:lava[level=3]").unwrap();
        let stone_state_2 = world.registry.block_state_id("minecraft:stone").unwrap();
        set_hand(stone_item, 5);
        set_player_pos(&bob, (20.5, 64.0, 20.5));
        world.set_block_in(OVERWORLD, 8, 64, 8, water);
        let water_replaced = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 8));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone_state_2));
        assert_eq!(count_of(&alice), 4);
        assert!(water_replaced.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 64, 8), stone_state_2)
        }));
        world.set_block_in(OVERWORLD, 8, 64, 8, lava_flow);
        set_hand(stone_item, 5);
        let lava_replaced = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 9));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone_state_2));
        assert_eq!(count_of(&alice), 4);
        assert!(lava_replaced.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 64, 8), stone_state_2)
        }));
        // 水目标格有玩家：阻挡、保留水、不消耗、回滚当前水状态。
        world.set_block_in(OVERWORLD, 8, 64, 8, water);
        set_hand(stone_item, 5);
        set_player_pos(&bob, (8.5, 64.0, 8.5));
        let water_blocked = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 10));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(water));
        assert_eq!(count_of(&alice), 5);
        assert!(water_blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_CHANGED_ACK && payload == &block_changed_ack_payload(10)
        }));
        assert!(water_blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 64, 8), water)
        }));
        // 流动岩浆目标格有玩家：同样阻挡。
        world.set_block_in(OVERWORLD, 8, 64, 8, lava_flow);
        set_hand(stone_item, 5);
        let lava_blocked = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 11));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(lava_flow));
        assert_eq!(count_of(&alice), 5);
        assert!(lava_blocked.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_UPDATE
                && payload == &block_update_payload((8, 64, 8), lava_flow)
        }));
    }

