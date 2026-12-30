//! PlayWorld 宿主行为单元测试分片 c（从原 `tests_host` 原样迁移）。

use super::*;
use crate::codec::{write_varint};
use crate::registry::AIR_STATE_ID;
use std::sync::Mutex as StdMutex;
use super::tests_common::*;

    #[test]
    fn golden_apple_applies_effects_and_milk_clears_them() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(627);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let golden_apple = registry.item_id("minecraft:golden_apple").unwrap();
        let milk = registry.item_id("minecraft:milk_bucket").unwrap();
        let bucket = registry.item_id("minecraft:bucket").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            session.inventory.slots[0] = ItemStack::new(golden_apple, 1);
            session.inventory.selected = 0;
            session.survival.food = 10;
        }
        world.handle_inbound_for(&alice, &use_item(0, 0));
        let effects_list = world.effect_snapshot(&alice);
        assert!(
            effects_list
                .iter()
                .any(|effect| effect.effect_id == effects::effect_id("absorption").unwrap())
        );
        assert!(
            effects_list
                .iter()
                .any(|effect| effect.effect_id == effects::effect_id("regeneration").unwrap())
        );
        assert!(world.session_snapshot(&alice).unwrap().inventory.slots[0].is_empty());

        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = crate::player::MAX_FOOD;
            session.inventory.slots[0] = ItemStack::new(milk, 1);
        }
        world.handle_inbound_for(&alice, &use_item(0, 1));
        assert!(world.effect_snapshot(&alice).is_empty());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(
            snapshot
                .inventory
                .slots
                .iter()
                .any(|stack| stack.item == bucket && stack.count == 1)
        );
    }

    #[test]
    fn food_consumption_restores_food_and_consumes_selected_stack() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(608);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let apple = registry.item_id("minecraft:apple").expect("apple item");
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.food = 10;
            session.survival.saturation = 0.0;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(apple, 2));
        }

        let reply = world.handle_inbound_for(&alice, &use_item(0, 1));
        assert_eq!(frame_count(&reply, PACKET_SET_HEALTH), 1);
        assert_eq!(frame_count(&reply, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&reply, PACKET_BLOCK_CHANGED_ACK), 1);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.survival.food, 14);
        assert!(snapshot.survival.saturation >= 2.4 - f32::EPSILON);
        assert_eq!(
            snapshot.inventory.get(snapshot.inventory.selected_index()).count,
            1
        );

        // 再次进食：饥饿值 18，物品耗尽。
        let reply = world.handle_inbound_for(&alice, &use_item(0, 2));
        assert_eq!(frame_count(&reply, PACKET_SET_HEALTH), 1);
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.survival.food, 18);
        assert!(
            snapshot
                .inventory
                .get(snapshot.inventory.selected_index())
                .is_empty()
        );

        // 饥饿值已满时不消耗食物。
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = crate::player::MAX_FOOD;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(apple, 1));
        }
        let reply = world.handle_inbound_for(&alice, &use_item(0, 3));
        assert!(reply.is_empty());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(
            snapshot.inventory.get(snapshot.inventory.selected_index()).count,
            1
        );

        // 非食物不触发消耗。
        let stone = registry.item_id("minecraft:stone").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = 10;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(stone, 1));
        }
        let reply = world.handle_inbound_for(&alice, &use_item(0, 4));
        assert!(reply.is_empty());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.survival.food, 10);
    }

    #[test]
    fn hopper_pulls_pushes_and_respects_cooldown() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(607);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let diamond = registry.item_id("minecraft:diamond").unwrap();

        let mut top = BlockEntity::chest(8, 65, 8, 27, None);
        top.set_items(&[ItemStack::new(diamond, 3)], registry);
        let _ = world.set_block_entity(OVERWORLD, top);
        let _ = world.set_block_entity(OVERWORLD, BlockEntity::for_block_state(8, 64, 8, "minecraft:hopper[facing=down,enabled=true]").expect("hopper"));
        let _ = world.set_block_entity(OVERWORLD, BlockEntity::chest(8, 63, 8, 27, None));

        let counts = || {
            let top = world
                .block_entity(OVERWORLD, 8, 65, 8)
                .unwrap()
                .items(registry);
            let hopper = world
                .block_entity(OVERWORLD, 8, 64, 8)
                .unwrap()
                .items(registry);
            let bottom = world
                .block_entity(OVERWORLD, 8, 63, 8)
                .unwrap()
                .items(registry);
            let count = |items: &[ItemStack]| -> i32 {
                items
                    .iter()
                    .filter(|stack| stack.item == diamond)
                    .map(|stack| stack.count)
                    .sum()
            };
            (count(&top), count(&hopper), count(&bottom))
        };

        // tick 1：空漏斗从上方箱子抽取 1 个，并设置 8 tick 冷却。
        world.on_tick_for(&alice, 1);
        assert_eq!(counts(), (2, 1, 0));
        assert_eq!(
            world
                .block_entity(OVERWORLD, 8, 64, 8)
                .unwrap()
                .hopper_cooldown(),
            8
        );

        // tick 2..8：冷却递减，不传输。
        for tick in 2..=8 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(counts(), (2, 1, 0));

        // tick 9：冷却归零，向下方箱子输出 1 个。
        world.on_tick_for(&alice, 9);
        assert_eq!(counts(), (2, 0, 1));

        // tick 10..17：再次冷却归零后从上方抽取 1 个。
        for tick in 10..=17 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(counts(), (1, 1, 1));

        // 重复 tick 不重复推进。
        world.on_tick_for(&alice, 17);
        assert_eq!(counts(), (1, 1, 1));
    }

    #[test]
    fn furnace_and_crafting_table_open_on_use_item_on() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(606);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();

        // 放置熔炉方块自动创建方块实体；右键打开熔炉窗口并绑定坐标。
        let furnace_item = registry.item_id("minecraft:furnace").expect("furnace item");
        let furnace_state = u32::try_from(registry.item(furnace_item).unwrap().block_state_id)
            .expect("furnace block state");
        world.set_block_in(OVERWORLD, 8, 64, 8, furnace_state);
        assert!(world.block_entity(OVERWORLD, 8, 64, 8).is_some());
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, crate::codec::PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&opened, PACKET_BLOCK_CHANGED_ACK), 1);
        assert!(world.active_furnace.lock().unwrap().contains_key(&alice));

        let mut close_body = Vec::new();
        write_varint(&mut close_body, FURNACE_WINDOW_ID);
        let clicked = world.handle_inbound_for(&alice, &container_click(FURNACE_WINDOW_ID, 4, 0));
        assert_eq!(frame_count(&clicked, PACKET_CONTAINER_SET_CONTENT), 1);
        let closed =
            world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CONTAINER_CLOSE, &close_body));
        assert!(closed.is_empty());
        assert!(!world.active_furnace.lock().unwrap().contains_key(&alice));

        // 工作台方块右键打开 3×3 工作台窗口。
        let table_item = registry
            .item_id("minecraft:crafting_table")
            .expect("crafting table item");
        let table_state = u32::try_from(registry.item(table_item).unwrap().block_state_id)
            .expect("crafting table block state");
        world.set_block_in(OVERWORLD, 9, 64, 8, table_state);
        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (9, 64, 8), 1, 2));
        assert_eq!(frame_count(&opened, crate::codec::PACKET_OPEN_SCREEN), 1);
        assert_eq!(frame_count(&opened, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(frame_count(&opened, PACKET_BLOCK_CHANGED_ACK), 1);
    }

    #[test]
    fn entity_behavior_tick_moves_damages_and_removes_managed_entities() {
        struct TestBehavior;
        impl qexed_sdk_core::Behavior for TestBehavior {
            fn tick_batch(&self, ctx: &mut BehaviorCtx<'_>, entities: &mut [EntityState]) {
                for (index, entity) in entities.iter_mut().enumerate() {
                    if !entity.alive {
                        continue;
                    }
                    entity.pos[0] += 1.0;
                    entity.yaw = 45.0;
                    if ctx.tick == 2 && index == 0 {
                        ctx.commands.push(CoreCommand::Damage {
                            entity_id: entity.entity_id,
                            amount: 100.0,
                            source_raw_id: entity.type_raw_id,
                        });
                    }
                }
            }
        }

        let _guard = TEST_LOCK.lock().unwrap();
        let core = CoreSdk::new();
        let world = PlayWorld::with_menus(core.clone(), 0, None, Menus::default());
        for cx in -1..=1 {
            for cz in -1..=1 {
                let data = ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                world.insert_chunk(OVERWORLD, cx, cz, data);
            }
        }
        let alice = Uuid::from_u128(503);
        let bob = Uuid::from_u128(504);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");

        let raw_id = RawId::new(
            u32::try_from(
                world
                    .registry
                    .entity_type_id("minecraft:zombie")
                    .expect("zombie entity type"),
            )
            .expect("entity type id"),
        );
        let plugin = qexed_kernel::PluginId::new("test.ai");
        core.register_behavior(
            &plugin,
            raw_id,
            qexed_sdk_core::SlotKind::Tick,
            qexed_sdk_core::BehaviorOp::Replace,
            1000,
            Arc::new(TestBehavior),
        )
        .expect("register behavior");
        assert!(core.resolve_behaviors().diagnostics.is_empty());

        for (key, x) in [("z1", 10.5), ("z2", 20.5)] {
            world.apply_external_actions(
                &alice,
                vec![ExternalAction::EntityUpsert {
                    key: key.to_string(),
                    dimension: OVERWORLD.to_string(),
                    entity_type: "minecraft:zombie".to_string(),
                    x,
                    y: 64.0,
                    z: 8.5,
                    yaw: 0.0,
                    pitch: 0.0,
                    display_name: String::new(),
                    main_hand_event: String::new(),
                    off_hand_event: String::new(),
                    attack_event: String::new(),
                }],
            );
        }

        // tick=1：实体批量 AI 移动 +1 格，两玩家均收到 teleport_entity（同 tick 只推进一次）。
        let alice_tick = world.on_tick_for(&alice, 1);
        assert_eq!(frame_count(&alice_tick, PACKET_TELEPORT_ENTITY), 2);
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_TELEPORT_ENTITY), 2);
        {
            let entities = world.entities.lock().unwrap();
            assert_eq!(entities["z1"].x, 11.5);
            assert_eq!(entities["z2"].x, 21.5);
            assert_eq!(entities["z1"].yaw, 45.0);
        }

        // tick=2：行为发 Damage 命令击杀其中一个实体并广播 remove_entities。
        let killed = world.on_tick_for(&alice, 2);
        assert_eq!(frame_count(&killed, PACKET_REMOVE_ENTITIES), 1);
        assert_eq!(frame_count(&killed, PACKET_TELEPORT_ENTITY), 1);
        let entities = world.entities.lock().unwrap();
        assert_eq!(entities.len(), 1);
        let survivor = entities.values().next().unwrap();
        assert!(
            survivor.x == 12.5 || survivor.x == 22.5,
            "unexpected survivor x: {}",
            survivor.x
        );
        drop(entities);

        // 无新 tick 时不重复推进。
        let repeated = world.on_tick_for(&alice, 2);
        assert_eq!(frame_count(&repeated, PACKET_TELEPORT_ENTITY), 0);
        assert_eq!(frame_count(&repeated, PACKET_REMOVE_ENTITIES), 0);
    }

    #[test]
    fn block_step_use_item_on_and_npc_interact_route_to_bridge() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::BlockStep { .. } => {
                    vec![ExternalAction::SystemMessage("stepped".into())]
                }
                ExternalEvent::UseItemOn { hand, .. } => {
                    vec![ExternalAction::SystemMessage(format!("used:{hand}"))]
                }
                ExternalEvent::NpcInteract { configured_event, .. } => {
                    vec![ExternalAction::SystemMessage(format!("npc:{configured_event}"))]
                }
                _ => Vec::new(),
            }
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(305);
        world.spawn_frames_for(&alice, "Alice");
        events.lock().unwrap().clear();

        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        world.set_block_in(OVERWORLD, 8, -64, 8, stone).unwrap();

        let step = world.handle_inbound_for(&alice, &move_player(8.5, -63.0, 8.5, true));
        assert!(system_texts(&step).contains(&"stepped".to_string()));
        let step_events: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::BlockStep { .. }))
            .cloned()
            .collect();
        assert_eq!(step_events.len(), 1);
        assert!(matches!(
            &step_events[0],
            ExternalEvent::BlockStep { x: 8, y: -64, z: 8, block_state, .. }
                if *block_state == stone
        ));
        // 同一格不重复触发。
        let repeat = world.handle_inbound_for(&alice, &move_player(8.5, -63.0, 8.5, true));
        assert!(!system_texts(&repeat).contains(&"stepped".to_string()));

        // UseItemOn：插件返回动作时取消原版放置并补 block_changed_ack。
        let click = world.handle_inbound_for(&alice, &use_item_on(1, (8, -64, 8), 1, 7));
        assert!(system_texts(&click).contains(&"used:off_hand".to_string()));
        assert_eq!(frame_count(&click, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(frame_count(&click, PACKET_BLOCK_UPDATE), 0);
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            ExternalEvent::UseItemOn { hand, sequence: 7, .. } if hand == "off_hand"
        )));

        // 实体交互：main_hand / off_hand / attack 分别按配置事件派发。
        let upsert = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityUpsert {
                key: "npc_token".into(),
                dimension: OVERWORLD.into(),
                entity_type: "minecraft:villager".into(),
                x: 9.5,
                y: 64.0,
                z: 9.5,
                yaw: 0.0,
                pitch: 0.0,
                display_name: "Token".into(),
                main_hand_event: "main_click".into(),
                off_hand_event: "off_click".into(),
                attack_event: "attack_hit".into(),
            }],
        );
        let entity_id = upsert
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();

        let interact_frame = |entity_id: i32, hand: i32| {
            let mut body = Vec::new();
            write_varint(&mut body, entity_id);
            write_varint(&mut body, hand);
            body.extend_from_slice(&[0u8; 24]);
            inbound(SERVERBOUND_INTERACT, &body)
        };
        let main = world.handle_inbound_for(&alice, &interact_frame(entity_id, 0));
        assert!(system_texts(&main).contains(&"npc:main_click".to_string()));
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            ExternalEvent::NpcInteract { action, hand, configured_event, .. }
                if action == "main_click" && hand == "main_hand" && configured_event == "main_click"
        )));

        let off = world.handle_inbound_for(&alice, &interact_frame(entity_id, 1));
        assert!(system_texts(&off).contains(&"npc:off_click".to_string()));

        let mut attack = Vec::new();
        write_varint(&mut attack, entity_id);
        let hit = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &attack));
        assert!(system_texts(&hit).contains(&"npc:attack_hit".to_string()));
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            ExternalEvent::NpcInteract { hand, .. } if hand == "attack"
        )));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn player_attack_block_break_and_death_route_to_bridge() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        let attack_mode = Arc::new(StdMutex::new(0u8));
        let mode = attack_mode.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::PlayerAttack {
                    target_entity_id, ..
                } => {
                    let mut actions = vec![ExternalAction::SystemMessage("attack_hook".into())];
                    let result = match *mode.lock().unwrap() {
                        0 => ExternalAction::EntityAttackResult {
                            entity_id: target_entity_id,
                            cancel: false,
                            damage: Some(5.0),
                            knockback: None,
                            fire_ticks: None,
                        },
                        1 => ExternalAction::EntityAttackResult {
                            entity_id: target_entity_id,
                            cancel: true,
                            damage: Some(5.0),
                            knockback: None,
                            fire_ticks: None,
                        },
                        _ => ExternalAction::EntityAttackResult {
                            entity_id: target_entity_id,
                            cancel: false,
                            damage: None,
                            knockback: None,
                            fire_ticks: None,
                        },
                    };
                    actions.push(result);
                    actions
                }
                ExternalEvent::BlockBreak { .. } => {
                    vec![ExternalAction::SystemMessage("break_hook".into())]
                }
                ExternalEvent::NpcInteract { configured_event, .. } => {
                    vec![ExternalAction::SystemMessage(format!("npc:{configured_event}"))]
                }
                ExternalEvent::PlayerDeath { .. } => {
                    vec![ExternalAction::SystemMessage("death_hook".into())]
                }
                _ => Vec::new(),
            }
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(315);
        let bob = Uuid::from_u128(316);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let sword = world.registry.item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(sword, 3));
        }
        events.lock().unwrap().clear();

        let upsert = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityUpsert {
                key: "npc_target".into(),
                dimension: OVERWORLD.into(),
                entity_type: "minecraft:villager".into(),
                x: 10.5,
                y: 64.0,
                z: 10.5,
                yaw: 0.0,
                pitch: 0.0,
                display_name: "Target".into(),
                main_hand_event: "main_click".into(),
                off_hand_event: "off_click".into(),
                attack_event: "attack_hit".into(),
            }],
        );
        let entity_id = upsert
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();
        let entity_uuid = world.entities.lock().unwrap()["npc_target"].uuid;
        assert_eq!(world.entities.lock().unwrap()["npc_target"].health, 20.0);

        let attack_frame = |entity_id: i32| {
            let mut body = Vec::new();
            write_varint(&mut body, entity_id);
            inbound(SERVERBOUND_ATTACK, &body)
        };
        let hit = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert!(system_texts(&hit).contains(&"attack_hook".to_string()));
        // 原有 NpcInteract attack_event 行为保留。
        assert!(system_texts(&hit).contains(&"npc:attack_hit".to_string()));
        let attack_events: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::PlayerAttack { .. }))
            .cloned()
            .collect();
        assert_eq!(attack_events.len(), 1);
        assert!(matches!(
            &attack_events[0],
            ExternalEvent::PlayerAttack {
                target,
                target_entity_id,
                target_uuid,
                target_player: None,
                weapon_item,
                weapon_count,
                damage,
                knockback,
                fire_ticks,
                ..
            } if target == "minecraft:villager"
                && *target_entity_id == entity_id
                && *target_uuid == entity_uuid
                && weapon_item == "minecraft:diamond_sword"
                && *weapon_count == 3
                && *damage == 1.0
                && *knockback == 0.0
                && *fire_ticks == 0
        ));
        assert_eq!(world.entities.lock().unwrap()["npc_target"].health, 15.0);

        // cancel:true 时插件动作仍执行，但不扣血。
        *attack_mode.lock().unwrap() = 1;
        let canceled = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert!(system_texts(&canceled).contains(&"attack_hook".to_string()));
        assert!(system_texts(&canceled).contains(&"npc:attack_hit".to_string()));
        assert_eq!(world.entities.lock().unwrap()["npc_target"].health, 15.0);

        // 再命中三次扣至 0，实体移除并向同维度玩家广播 remove_entities。
        *attack_mode.lock().unwrap() = 0;
        let mut remove_frames = Vec::new();
        for _ in 0..3 {
            remove_frames.extend(world.handle_inbound_for(&alice, &attack_frame(entity_id)));
        }
        assert!(world.entities.lock().unwrap().is_empty());
        assert_eq!(frame_count(&remove_frames, PACKET_REMOVE_ENTITIES), 1);
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_REMOVE_ENTITIES), 1);

        // 生存破坏方块派发 BlockBreak，并应用插件返回的动作。
        events.lock().unwrap().clear();
        let grass = world.registry.block_state_id("minecraft:short_grass").unwrap();
        world.set_block_in(OVERWORLD, 8, -64, 8, grass).unwrap();
        let broken = world.handle_inbound_for(&alice, &player_action(0, (8, -64, 8), 10));
        assert!(system_texts(&broken).contains(&"break_hook".to_string()));
        let break_events: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::BlockBreak { .. }))
            .cloned()
            .collect();
        assert_eq!(break_events.len(), 1);
        assert!(matches!(
            &break_events[0],
            ExternalEvent::BlockBreak {
                x: 8,
                y: -64,
                z: 8,
                block_state,
                block_name,
                ..
            } if *block_state == grass && block_name == "minecraft:short_grass"
        ));
        // STOP_DESTROY_BLOCK 完成挖掘路径同样派发。
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        world.set_block_in(OVERWORLD, 9, -64, 9, stone).unwrap();
        let _ = world.handle_inbound_for(&alice, &player_action(0, (9, -64, 9), 11));
        std::thread::sleep(std::time::Duration::from_millis(80));
        let _ = world.handle_inbound_for(&alice, &player_action(3, (9, -64, 9), 12));
        assert_eq!(
            events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| matches!(e, ExternalEvent::BlockBreak { .. }))
                .count(),
            2
        );

        // 死亡派发 PlayerDeath，保留死亡聊天与 respawn 行为。
        events.lock().unwrap().clear();
        let kill = world.apply_external_actions(&alice, vec![ExternalAction::DamagePlayer(100.0)]);
        assert!(system_texts(&kill).contains(&"death_hook".to_string()));
        assert!(events.lock().unwrap().iter().any(|e| matches!(
            e,
            ExternalEvent::PlayerDeath { player, cause }
                if player.username == "Alice" && cause == "unknown"
        )));
        let _ = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CLIENT_COMMAND, &[0]));
        let _ = world.execute_command_for(&alice, "/kill");
        assert_eq!(
            events
                .lock()
                .unwrap()
                .iter()
                .filter(|e| matches!(e, ExternalEvent::PlayerDeath { .. }))
                .count(),
            2
        );
        external_bridge::clear_test_handler();
    }

    #[test]
    fn entity_attack_result_keeps_following_actions() {
        let _guard = TEST_LOCK.lock().unwrap();
        let attack_mode = Arc::new(StdMutex::new(0u8));
        let mode = attack_mode.clone();
        external_bridge::install_test_handler(move |event| match event {
            ExternalEvent::PlayerAttack {
                target_entity_id, ..
            } => match *mode.lock().unwrap() {
                0 => vec![
                    ExternalAction::EntityAttackResult {
                        entity_id: target_entity_id,
                        cancel: true,
                        damage: Some(5.0),
                        knockback: None,
                        fire_ticks: None,
                    },
                    ExternalAction::SystemMessage("after-cancel".into()),
                ],
                1 => vec![
                    ExternalAction::EntityAttackResult {
                        entity_id: target_entity_id,
                        cancel: false,
                        damage: Some(5.0),
                        knockback: None,
                        fire_ticks: None,
                    },
                    ExternalAction::SystemMessage("after-hit".into()),
                ],
                _ => vec![
                    ExternalAction::SetBlock {
                        dimension: OVERWORLD.into(),
                        x: 12,
                        y: 64,
                        z: 12,
                        block: "minecraft:stone".into(),
                    },
                    ExternalAction::EntityAttackResult {
                        entity_id: target_entity_id,
                        cancel: true,
                        damage: Some(5.0),
                        knockback: None,
                        fire_ticks: None,
                    },
                    ExternalAction::SystemMessage("tail".into()),
                ],
            },
            _ => Vec::new(),
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(317);
        world.spawn_frames_for(&alice, "Alice");
        let upsert = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityUpsert {
                key: "npc_chain".into(),
                dimension: OVERWORLD.into(),
                entity_type: "minecraft:villager".into(),
                x: 10.5,
                y: 64.0,
                z: 10.5,
                yaw: 0.0,
                pitch: 0.0,
                display_name: "Chain".into(),
                main_hand_event: String::new(),
                off_hand_event: String::new(),
                attack_event: String::new(),
            }],
        );
        let entity_id = upsert
            .iter()
            .find(|(name, _)| *name == PACKET_ADD_ENTITY)
            .map(|(_, payload)| first_varint(payload))
            .unwrap();
        let attack_frame = |entity_id: i32| {
            let mut body = Vec::new();
            write_varint(&mut body, entity_id);
            inbound(SERVERBOUND_ATTACK, &body)
        };

        // cancel:true 只跳过扣血，不丢后续 SystemMessage。
        let canceled = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert_eq!(world.entities.lock().unwrap()["npc_chain"].health, 20.0);
        assert!(system_texts(&canceled).contains(&"after-cancel".to_string()));

        // cancel:false 扣血后仍处理后续 SystemMessage。
        *attack_mode.lock().unwrap() = 1;
        let hit = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert_eq!(world.entities.lock().unwrap()["npc_chain"].health, 15.0);
        assert!(system_texts(&hit).contains(&"after-hit".to_string()));

        // SetBlock 在 EntityAttackResult 之前：编辑块先 flush，后续 tail 消息不丢失。
        *attack_mode.lock().unwrap() = 2;
        let chained = world.handle_inbound_for(&alice, &attack_frame(entity_id));
        assert_eq!(world.entities.lock().unwrap()["npc_chain"].health, 15.0);
        assert!(system_texts(&chained).contains(&"tail".to_string()));
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        assert_eq!(world.get_block_in(OVERWORLD, 12, 64, 12), Some(stone));
        assert_eq!(frame_count(&chained, PACKET_BLOCK_UPDATE), 1);
        external_bridge::clear_test_handler();
    }

    #[test]
    fn cross_dimension_teleport_streams_target_chunks_without_default_spawn() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = PlayWorld::with_menus(CoreSdk::default(), 1, None, Menus::default());
        let alice = Uuid::from_u128(310);
        world.spawn_frames_for(&alice, "Alice");
        let dim = "qexed:tictactoe_game";
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();

        // 在目标相邻区块 (128,128) 预放方块，验证后续 tick 能继续下发该缓存区块。
        assert_eq!(
            world.set_block_in(dim, 2048, -51, 2048, stone),
            Some(u32::from(AIR_STATE_ID))
        );

        let frames = world.apply_external_actions(
            &alice,
            vec![ExternalAction::Teleport {
                dimension: dim.into(),
                x: 2049.5,
                y: -51.0,
                z: 2046.5,
                yaw: Some(90.0),
                pitch: Some(-5.0),
            }],
        );
        assert_eq!(frame_count(&frames, PACKET_RESPAWN), 1);
        assert_eq!(frame_count(&frames, PACKET_CHUNK_BATCH_START), 1);
        assert_eq!(frame_count(&frames, PACKET_CHUNK_BATCH_FINISHED), 1);
        assert_eq!(frame_count(&frames, PACKET_FORGET_LEVEL_CHUNK), 0);
        assert_eq!(frame_count(&frames, PACKET_LEVEL_CHUNK_WITH_LIGHT), 1);
        let chunk_coords: Vec<(i32, i32)> = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_LEVEL_CHUNK_WITH_LIGHT)
            .map(|(_, payload)| {
                (
                    i32::from_be_bytes(payload[0..4].try_into().unwrap()),
                    i32::from_be_bytes(payload[4..8].try_into().unwrap()),
                )
            })
            .collect();
        assert_eq!(chunk_coords, vec![(128, 127)]);
        assert_eq!(
            frames
                .iter()
                .find(|(name, _)| *name == PACKET_CHUNK_BATCH_FINISHED)
                .map(|(_, payload)| payload.as_slice()),
            Some(&[1][..])
        );

        let pos_payload = frames
            .iter()
            .find(|(name, _)| *name == PACKET_PLAYER_POSITION)
            .map(|(_, payload)| payload.as_slice())
            .unwrap();
        let mut idx = 1; // teleportId varint
        assert_eq!(read_f64_be(pos_payload, &mut idx), Some(2049.5));
        assert_eq!(read_f64_be(pos_payload, &mut idx), Some(-51.0));
        assert_eq!(read_f64_be(pos_payload, &mut idx), Some(2046.5));
        for _ in 0..3 {
            assert_eq!(read_f64_be(pos_payload, &mut idx), Some(0.0));
        }
        assert_eq!(read_f32_be(pos_payload, &mut idx), Some(90.0));
        assert_eq!(read_f32_be(pos_payload, &mut idx), Some(-5.0));

        let snap = world.session_snapshot(&alice).unwrap();
        assert_eq!(snap.dimension, dim);
        assert_eq!(snap.center, (128, 127));
        assert_eq!(snap.position, (2049.5, -51.0, 2046.5));
        assert_eq!(snap.yaw, 90.0);
        assert_eq!(snap.pitch, -5.0);
        assert_eq!(snap.sent, HashSet::from([(128, 127)]));

        // 后续 tick 从后台队列下发目标周围区块（含预编辑的 (128,128)），无 (0,0) 出生区块。
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut streamed: Vec<(i32, i32)> = Vec::new();
        loop {
            for (name, payload) in world.on_tick_for(&alice, 1) {
                if name == PACKET_LEVEL_CHUNK_WITH_LIGHT {
                    streamed.push((
                        i32::from_be_bytes(payload[0..4].try_into().unwrap()),
                        i32::from_be_bytes(payload[4..8].try_into().unwrap()),
                    ));
                }
            }
            if world.pending_count() == 0 && world.ready_len() == 0 {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "background chunk generation timed out");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(streamed.contains(&(128, 128)), "expected adjacent chunk: {streamed:?}");
        assert!(!streamed.contains(&(0, 0)), "unexpected default spawn chunk: {streamed:?}");
        assert_eq!(world.get_block_in(dim, 2048, -51, 2048), Some(stone));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn edit_regions_protect_custom_dimension_players_and_plugins() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let alice = Uuid::from_u128(311);
        world.spawn_frames_for(&alice, "Alice");
        let dim = "qexed:test_arena";
        let _ = world.switch_dimension_for(&alice, dim);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);

        assert_eq!(world.set_block_in(dim, 8, -52, 8, stone), Some(air));

        // 自定义维度默认只读：创造模式 START/STOP 破坏、UseItemOn 放置均被拒绝并回滚。
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 1));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        let update = frames
            .iter()
            .find(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .map(|(_, payload)| block_update_state(payload))
            .unwrap();
        assert_eq!(update, stone);
        assert_eq!(world.get_block_in(dim, 8, -52, 8), Some(stone));
        let frames = world.handle_inbound_for(&alice, &player_action(3, (8, -52, 8), 2));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(dim, 8, -52, 8), Some(stone));
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, -52, 8), 1, 3));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(world.get_block_in(dim, 8, -51, 8), Some(air));

        // 显式注册全禁止区域（allow_plugin_write=true）：玩家仍拒绝，插件可写。
        world.register_edit_region(edit_region(
            "arena", dim, (0, -60, 0), (16, -40, 16), false, false, true,
        ));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 4));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(dim, 8, -52, 8), Some(stone));
        let frames = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetBlock {
                dimension: dim.into(),
                x: 8,
                y: -51,
                z: 8,
                block: "minecraft:stone".into(),
            }],
        );
        assert_eq!(world.get_block_in(dim, 8, -51, 8), Some(stone));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);

        // allow_plugin_write=false 区域拒绝插件编辑；vs allow=true 区域最保守优先。
        world.register_edit_region(edit_region(
            "no_plugin", dim, (9, -60, 0), (9, -40, 16), false, false, false,
        ));
        let _ = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetBlock {
                dimension: dim.into(),
                x: 9,
                y: -51,
                z: 8,
                block: "minecraft:stone".into(),
            }],
        );
        assert_eq!(world.get_block_in(dim, 9, -51, 8), Some(air));

        // 同维度同 id 覆盖更新为允许玩家破坏/放置后生效。
        world.register_edit_region(edit_region(
            "arena", dim, (0, -60, 0), (16, -40, 16), true, true, true,
        ));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 5));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(dim, 8, -52, 8), Some(air));
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, -54, 8), 1, 6));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(dim, 8, -53, 8), Some(stone));
        // (9,-51,8) 仍受 no_plugin 保护，玩家与插件均不可写。
        assert!(!world.player_can_break(dim, 9, -51, 8));
        assert!(!world.plugin_can_write(dim, 9, -51, 8));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn edit_regions_restrict_vanilla_dimension_without_breaking_defaults() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let alice = Uuid::from_u128(312);
        world.spawn_frames_for(&alice, "Alice");
        // 注入原版主世界全空气区块（测试用 CoreSdk 无区块引擎）。
        world.insert_chunk(OVERWORLD, 0, 0, ChunkData::void(0, 0, world.registry()));
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);

        // 原版维度默认允许玩家破坏/放置（无区域保护）。
        assert_eq!(world.set_block_in(OVERWORLD, 8, -52, 8, stone), Some(air));
        assert!(world.player_can_break(OVERWORLD, 8, -52, 8));
        assert!(world.player_can_place(OVERWORLD, 8, -51, 8));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 1));
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(air));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, -53, 8), 1, 2));
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);

        // 原版维度注册 allow=false 区域后拒绝玩家破坏/放置与插件写入。
        world.register_edit_region(edit_region(
            "protected", OVERWORLD, (8, -60, 8), (8, -40, 8), false, false, false,
        ));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, -52, 8), 3));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, -53, 8), 1, 4));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
        let _ = world.apply_external_actions(
            &alice,
            vec![ExternalAction::BreakBlock {
                dimension: OVERWORLD.into(),
                x: 8,
                y: -52,
                z: 8,
            }],
        );
        assert_eq!(world.get_block_in(OVERWORLD, 8, -52, 8), Some(stone));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn custom_dimension_void_chunks_work_without_chunk_source() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        // CoreSdk::default() 的 NoopChunkSource 对任何 generate_chunk_in 均报错。
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let air = u32::from(AIR_STATE_ID);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();

        // 原版维度仍依赖引擎，失败时不产出区块帧。
        assert!(world.chunk_in(OVERWORLD, 0, 0).is_err());
        let alice = Uuid::from_u128(309);
        let spawn = world.spawn_frames_for(&alice, "Alice");
        assert_eq!(frame_count(&spawn, PACKET_LEVEL_CHUNK_WITH_LIGHT), 0);

        // 自定义维度即时 void 区块，无需引擎；负 y 场景与出生偏移 chunk 均为空气。
        let dim = "qexed:test_lobby";
        assert!(world.chunk_in(dim, 0, -1).is_ok());
        assert_eq!(world.get_block_in(dim, 0, -52, -24), Some(air));
        assert_eq!(world.get_block_in(dim, 8, 64, 8), Some(air));

        // 插件 world_set_blocks 编辑可读且维度隔离，主世界仍无缓存。
        assert_eq!(world.set_block_in(dim, 3, -52, -24, stone), Some(air));
        assert_eq!(world.get_block_in(dim, 3, -52, -24), Some(stone));
        assert_eq!(world.get_block_in("qexed:other_lobby", 3, -52, -24), Some(air));
        assert!(world.chunk_in(OVERWORLD, 0, -1).is_err());

        // 切维度/入服帧不依赖区块引擎，直接下发 void 初始区块。
        let switch = world.switch_dimension_for(&alice, dim);
        assert_eq!(frame_count(&switch, PACKET_RESPAWN), 1);
        assert_eq!(frame_count(&switch, PACKET_LEVEL_CHUNK_WITH_LIGHT), 1);
        let finished = switch
            .iter()
            .find(|(name, _)| *name == PACKET_CHUNK_BATCH_FINISHED)
            .map(|(_, payload)| payload.as_slice())
            .unwrap();
        assert_eq!(finished, &[1]);
        external_bridge::clear_test_handler();
    }

    #[test]
    fn spawn_frames_tolerate_chunk_generation_failure() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event);
            Vec::new()
        });
        // CoreSdk::default() 的 NoopChunkSource 会在 chunk_in 时返回错误。
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let alice = Uuid::from_u128(308);
        let frames = world.spawn_frames_for(&alice, "Alice");
        assert_eq!(frame_count(&frames, PACKET_LEVEL_CHUNK_WITH_LIGHT), 0);
        assert_eq!(frame_count(&frames, PACKET_CHUNK_BATCH_START), 1);
        let finished = frames
            .iter()
            .find(|(name, _)| *name == PACKET_CHUNK_BATCH_FINISHED)
            .map(|(_, payload)| payload.as_slice())
            .unwrap();
        assert_eq!(finished, &[0]);
        assert_eq!(frame_count(&frames, PACKET_PLAYER_POSITION), 1);
        let event_names: Vec<String> = events
            .lock()
            .unwrap()
            .iter()
            .map(|event| format!("{event:?}"))
            .collect();
        assert_eq!(event_names.len(), 1, "events: {event_names:?}");
        assert!(matches!(
            events.lock().unwrap().first(),
            Some(ExternalEvent::PlayerJoin { .. })
        ));

        // 切维度时若引擎失败同样不 panic，且不会补发 PlayerJoin；
        // 自定义维度走 void 区块而不依赖引擎，因此仍可下发初始区块。
        let switch = world.switch_dimension_for(&alice, "qexed:chess_lobby");
        assert_eq!(frame_count(&switch, PACKET_RESPAWN), 1);
        assert_eq!(frame_count(&switch, PACKET_LEVEL_CHUNK_WITH_LIGHT), 1);
        let event_names: Vec<String> = events
            .lock()
            .unwrap()
            .iter()
            .map(|event| format!("{event:?}"))
            .collect();
        assert_eq!(event_names.len(), 1, "events: {event_names:?}");
        external_bridge::clear_test_handler();
    }

    #[test]
    fn batch_block_edits_flush_before_teleport_and_set_players_visible() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::install_test_handler(|_| Vec::new());
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(306);
        let bob = Uuid::from_u128(307);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");

        let mut actions = Vec::new();
        for x in 0..32 {
            for z in 0..8 {
                actions.push(ExternalAction::SetBlock {
                    dimension: OVERWORLD.into(),
                    x,
                    y: 64,
                    z,
                    block: "minecraft:stone".into(),
                });
            }
        }
        actions.push(ExternalAction::Teleport {
            dimension: String::new(),
            x: 1.5,
            y: 65.0,
            z: 1.5,
            yaw: None,
            pitch: None,
        });
        let frames = world.apply_external_actions(&alice, actions);
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 256);
        let last_update = frames
            .iter()
            .rposition(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .unwrap();
        let teleport = frames
            .iter()
            .position(|(name, _)| *name == PACKET_PLAYER_POSITION)
            .unwrap();
        assert!(last_update < teleport, "block edits must precede teleport");
        assert_eq!(
            world.get_block_in(OVERWORLD, 31, 64, 7),
            Some(world.registry.block_state_id("minecraft:stone").unwrap())
        );
        assert_ne!(
            world.get_block_in(OVERWORLD, 0, 64, 0),
            Some(u32::from(AIR_STATE_ID))
        );
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_BLOCK_UPDATE), 256);

        let hidden = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetPlayersVisible { visible: false }],
        );
        assert_eq!(frame_count(&hidden, PACKET_PLAYER_INFO_REMOVE), 1);
        assert!(world.hidden_players.lock().unwrap().contains(&alice));
        let shown = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetPlayersVisible { visible: true }],
        );
        assert_eq!(frame_count(&shown, PACKET_PLAYER_INFO_UPDATE), 1);
        assert!(!world.hidden_players.lock().unwrap().contains(&alice));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn mining_speed_result_adjusts_pending_dig_duration() {
        let _guard = TEST_LOCK.lock().unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        let speed = Arc::new(StdMutex::new(Some(4.0_f32)));
        let speed_ref = speed.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::MiningSpeed { .. } => speed_ref
                    .lock()
                    .unwrap()
                    .map(|speed| ExternalAction::MiningSpeedResult { speed })
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            }
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(321);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        events.lock().unwrap().clear();
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);
        world.set_block_in(OVERWORLD, 8, -64, 8, stone).unwrap();

        let _ = world.handle_inbound_for(&alice, &player_action(0, (8, -64, 8), 1));
        let mining: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::MiningSpeed { .. }))
            .cloned()
            .collect();
        assert_eq!(mining.len(), 1);
        assert!(matches!(
            &mining[0],
            ExternalEvent::MiningSpeed {
                x: 8,
                y: -64,
                z: 8,
                block_state,
                block_name,
                hardness,
                speed: reported_speed,
                ..
            } if *block_state == stone
                && block_name == "minecraft:stone"
                && (*hardness - 1.5).abs() < 0.001
                && (*reported_speed - 1.0).abs() < 0.001
        ));
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert_eq!(dig.position, (8, -64, 8));
        assert!(dig.required >= MIN_BREAK_DURATION);
        assert!(
            dig.required < Duration::from_millis(450),
            "speed 4.0 should shorten 1.5s hardness dig: {:?}",
            dig.required
        );

        std::thread::sleep(Duration::from_millis(420));
        let broken = world.handle_inbound_for(&alice, &player_action(3, (8, -64, 8), 2));
        assert_eq!(frame_count(&broken, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -64, 8), Some(air));

        // 插件未给出有效速度时回退原硬度公式（stone = 1.5s）。
        *speed.lock().unwrap() = None;
        world.set_block_in(OVERWORLD, 9, -64, 9, stone).unwrap();
        let _ = world.handle_inbound_for(&alice, &player_action(0, (9, -64, 9), 3));
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert!(
            dig.required >= Duration::from_millis(1450),
            "fallback must use hardness: {:?}",
            dig.required
        );
        assert_eq!(world.get_block_in(OVERWORLD, 9, -64, 9), Some(stone));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn block_drops_result_replaces_and_appends_builtin_drop() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let cobblestone = world.registry.item_id("minecraft:cobblestone").unwrap();
        let diamond = world.registry.item_id("minecraft:diamond").unwrap();
        let events = Arc::new(StdMutex::new(Vec::<ExternalEvent>::new()));
        let recorded = events.clone();
        let cancel = Arc::new(StdMutex::new(true));
        let cancel_ref = cancel.clone();
        external_bridge::install_test_handler(move |event| {
            recorded.lock().unwrap().push(event.clone());
            match event {
                ExternalEvent::MiningSpeed { .. } => {
                    vec![ExternalAction::MiningSpeedResult { speed: 100.0 }]
                }
                ExternalEvent::BlockDrops { .. } => {
                    vec![ExternalAction::BlockDropsResult {
                        cancel: *cancel_ref.lock().unwrap(),
                        items: vec![
                            crate::external_bridge::BlockDropItem {
                                item_id: diamond as i32,
                                item_name: "minecraft:diamond".into(),
                                count: 3,
                            },
                            crate::external_bridge::BlockDropItem {
                                item_id: -1,
                                item_name: "minecraft:unknown_fake_item".into(),
                                count: 2,
                            },
                        ],
                        break_positions: vec![crate::external_bridge::BlockDropPosition {
                            x: 8,
                            y: -64,
                            z: 8,
                        }],
                    }]
                }
                _ => Vec::new(),
            }
        });
        let alice = Uuid::from_u128(322);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        events.lock().unwrap().clear();
        let air = u32::from(AIR_STATE_ID);
        world.set_block_in(OVERWORLD, 8, -64, 8, stone).unwrap();

        // speed 100.0 使 1.5s 硬度夹到 MIN_BREAK_DURATION，配合容差即时完成挖掘。
        let broken = world.handle_inbound_for(&alice, &player_action(0, (8, -64, 8), 1));
        assert_eq!(frame_count(&broken, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -64, 8), Some(air));
        let drops_events: Vec<_> = events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| matches!(e, ExternalEvent::BlockDrops { .. }))
            .cloned()
            .collect();
        assert_eq!(drops_events.len(), 1);
        assert!(matches!(
            &drops_events[0],
            ExternalEvent::BlockDrops {
                x: 8,
                y: -64,
                z: 8,
                block_state,
                block_name,
                default_item,
                default_item_id,
                ..
            } if *block_state == stone
                && block_name == "minecraft:stone"
                && default_item == "minecraft:cobblestone"
                && *default_item_id == Some(cobblestone as i32)
        ));
        let pairs = world.session_snapshot(&alice).unwrap().inventory.pairs();
        assert_eq!(
            pairs
                .iter()
                .filter(|(id, _)| *id == diamond)
                .map(|(_, count)| *count)
                .sum::<i32>(),
            3
        );
        assert!(!pairs.iter().any(|(id, _)| *id == cobblestone));

        // cancel:false 时在内置掉落基础上追加插件物品。
        *cancel.lock().unwrap() = false;
        world.set_block_in(OVERWORLD, 9, -64, 9, stone).unwrap();
        let _ = world.handle_inbound_for(&alice, &player_action(0, (9, -64, 9), 2));
        let pairs = world.session_snapshot(&alice).unwrap().inventory.pairs();
        assert_eq!(
            pairs
                .iter()
                .filter(|(id, _)| *id == cobblestone)
                .map(|(_, count)| *count)
                .sum::<i32>(),
            1
        );
        assert_eq!(
            pairs
                .iter()
                .filter(|(id, _)| *id == diamond)
                .map(|(_, count)| *count)
                .sum::<i32>(),
            6
        );
        external_bridge::clear_test_handler();
    }

    #[test]
    fn block_drops_without_bridge_falls_back_to_builtin_drop() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::clear_test_handler();
        assert!(!external_bridge::has_sink());
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(323);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        let dirt = world.registry.block_state_id("minecraft:dirt").unwrap();
        let dirt_item = world.registry.item_id("minecraft:dirt").unwrap();
        let air = u32::from(AIR_STATE_ID);
        world.set_block_in(OVERWORLD, 8, -64, 8, dirt).unwrap();

        let _ = world.handle_inbound_for(&alice, &player_action(0, (8, -64, 8), 1));
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert!(
            dig.required >= Duration::from_millis(450),
            "no-bridge dig must follow hardness: {:?}",
            dig.required
        );
        std::thread::sleep(Duration::from_millis(450));
        let broken = world.handle_inbound_for(&alice, &player_action(3, (8, -64, 8), 2));
        assert_eq!(frame_count(&broken, PACKET_CONTAINER_SET_CONTENT), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, -64, 8), Some(air));
        let pairs = world.session_snapshot(&alice).unwrap().inventory.pairs();
        assert_eq!(
            pairs
                .iter()
                .filter(|(id, _)| *id == dirt_item)
                .map(|(_, count)| *count)
                .sum::<i32>(),
            1
        );
    }

    #[test]
    fn custom_payload_inbound_and_outbound_roundtrip() {
        use crate::codec::{parse_custom_payload, write_string};
        let _guard = TEST_LOCK.lock().unwrap();
        let observed = Arc::new(StdMutex::new(Vec::<(String, Vec<u8>)>::new()));
        let record = observed.clone();
        external_bridge::install_test_handler(move |event| match event {
            ExternalEvent::PluginMessage { channel, data, .. } => {
                record
                    .lock()
                    .unwrap()
                    .push((channel.clone(), data.clone()));
                vec![ExternalAction::SendPluginMessage {
                    channel: "qexed:entity_meta".into(),
                    data: format!("reply:{}", data.len()).into_bytes(),
                    viewer: None,
                }]
            }
            _ => Vec::new(),
        });
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(330);
        let bob = Uuid::from_u128(331);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");

        let mut body = Vec::new();
        write_string(&mut body, "floodgate:netease");
        body.extend_from_slice(&[0x92, 0x01, 0x02]);
        let frames =
            world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CUSTOM_PAYLOAD, &body));
        assert_eq!(
            *observed.lock().unwrap(),
            vec![("floodgate:netease".to_string(), vec![0x92, 0x01, 0x02])]
        );
        let outbound: Vec<_> = frames
            .iter()
            .filter(|(id, _)| *id == PACKET_CUSTOM_PAYLOAD)
            .collect();
        assert_eq!(outbound.len(), 1);
        assert_eq!(
            parse_custom_payload(&outbound[0].1),
            Some(("qexed:entity_meta".to_string(), &b"reply:3"[..]))
        );
        let bob_queue = world.broadcasts.lock().unwrap();
        let bob_batch = bob_queue[&bob].front().unwrap();
        assert_eq!(
            parse_custom_payload(&bob_batch[0].1),
            Some(("qexed:entity_meta".to_string(), &b"reply:3"[..]))
        );
        drop(bob_queue);

        // viewer 定向：只投递目标玩家，不进入当前事件玩家帧。
        let targeted = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SendPluginMessage {
                channel: "floodgate:form".into(),
                data: b"{}".to_vec(),
                viewer: Some(bob.to_string()),
            }],
        );
        assert_eq!(frame_count(&targeted, PACKET_CUSTOM_PAYLOAD), 0);
        let bob_queue = world.broadcasts.lock().unwrap();
        let last = bob_queue[&bob].back().unwrap();
        assert_eq!(
            parse_custom_payload(&last[0].1),
            Some(("floodgate:form".to_string(), &b"{}"[..]))
        );
        external_bridge::clear_test_handler();
    }

