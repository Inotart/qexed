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
        // 默认背包为空；显式放入石头以验证允许区域的真实放置路径。
        let stone_item = world.registry.item_id("minecraft:stone").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory.set(0, ItemStack::new(stone_item, 64));
        }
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
        // 默认背包为空；显式放入石头以验证允许区域的真实放置路径。
        let stone_item = world.registry.item_id("minecraft:stone").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory.set(0, ItemStack::new(stone_item, 64));
        }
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
        assert!(dig.required >= Duration::from_millis(50));
        assert!(
            dig.required >= Duration::from_millis(500) && dig.required < Duration::from_millis(750),
            "speed 4.0 should shorten 1.5s hardness dig to vanilla ~15 ticks: {:?}",
            dig.required
        );

        std::thread::sleep(Duration::from_millis(700));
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
                            y: 64,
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
        {
            let mut players = world.players.lock_shard(&alice);
            players.get_mut(&alice).unwrap().position = (8.5, 65.0, 8.5);
        }
        events.lock().unwrap().clear();
        let air = u32::from(AIR_STATE_ID);
        for gx in 7..=10 {
            for gz in 7..=10 {
                world.set_block_in(OVERWORLD, gx, 63, gz, stone).unwrap();
            }
        }
        world.set_block_in(OVERWORLD, 8, 64, 8, stone).unwrap();

        // 生存模式按原版挖掘：START_DESTROY 仅开进度，完成后生成物理掉落物（不直接进背包）。
        let _ = world.handle_inbound_for(&alice, &player_action(0, (8, 64, 8), 1));
        std::thread::sleep(Duration::from_millis(700));
        let broken = world.handle_inbound_for(&alice, &player_action(3, (8, 64, 8), 2));
        assert_eq!(frame_count(&broken, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&broken, PACKET_SET_ENTITY_DATA), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(air));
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
                y: 64,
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
        assert!(world
            .session_snapshot(&alice)
            .unwrap()
            .inventory
            .pairs()
            .iter()
            .all(|(id, _)| *id != diamond));
        for tick in 1..=30 {
            world.tick_dropped_items_for(&alice, tick);
        }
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
        world.set_block_in(OVERWORLD, 9, 64, 9, stone).unwrap();
        let _ = world.handle_inbound_for(&alice, &player_action(0, (9, 64, 9), 3));
        std::thread::sleep(Duration::from_millis(700));
        let _ = world.handle_inbound_for(&alice, &player_action(3, (9, 64, 9), 4));
        for tick in 31..=60 {
            world.tick_dropped_items_for(&alice, tick);
        }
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
        {
            let mut players = world.players.lock_shard(&alice);
            players.get_mut(&alice).unwrap().position = (8.5, 65.0, 8.5);
        }
        let dirt = world.registry.block_state_id("minecraft:dirt").unwrap();
        let dirt_item = world.registry.item_id("minecraft:dirt").unwrap();
        let air = u32::from(AIR_STATE_ID);
        for gx in 7..=10 {
            for gz in 7..=10 {
                world.set_block_in(OVERWORLD, gx, 63, gz, dirt).unwrap();
            }
        }
        world.set_block_in(OVERWORLD, 8, 64, 8, dirt).unwrap();

        let _ = world.handle_inbound_for(&alice, &player_action(0, (8, 64, 8), 1));
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert!(
            dig.required >= Duration::from_millis(450),
            "no-bridge dig must follow hardness: {:?}",
            dig.required
        );
        std::thread::sleep(Duration::from_millis(950));
        let broken = world.handle_inbound_for(&alice, &player_action(3, (8, 64, 8), 2));
        assert_eq!(frame_count(&broken, PACKET_ADD_ENTITY), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(air));
        for tick in 1..=30 {
            world.tick_dropped_items_for(&alice, tick);
        }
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


    fn enchanting_data_map(frames: &ReplyFrames) -> std::collections::BTreeMap<i16, i16> {
        let mut map = std::collections::BTreeMap::new();
        for (id, payload) in frames {
            if *id != crate::codec::PACKET_CONTAINER_SET_DATA {
                continue;
            }
            let len = payload.len();
            let property = i16::from_be_bytes([payload[len - 4], payload[len - 3]]);
            let value = i16::from_be_bytes([payload[len - 2], payload[len - 1]]);
            assert_eq!(map.insert(property, value), None, "duplicate property {property}");
        }
        map
    }

    fn enchant_button_frame(button: i32) -> bytes::BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, ENCHANTING_WINDOW_ID);
        write_varint(&mut body, button);
        inbound(SERVERBOUND_CONTAINER_BUTTON_CLICK, &body)
    }

    #[test]
    fn enchanting_table_clues_respect_26_4_1_item_restrictions() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(1701);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let pickaxe = registry.item_id("minecraft:diamond_pickaxe").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.xp_level = 30;
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(pickaxe, 1);
        }
        let opened = world.open_enchanting_table_for(&alice, OVERWORLD, 8, 63, 8);
        let data = enchanting_data_map(&opened);
        assert_eq!(data.len(), 10);
        // 空槽与原版一致：等级需求和提示均为 0/-1。
        for prop in 0..=2 {
            assert_eq!(data[&prop], 0);
        }
        for prop in 4..=9 {
            assert_eq!(data[&prop], -1);
        }

        let placed = world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 0, 0));
        let data = enchanting_data_map(&placed);
        assert_eq!(data.len(), 10);
        assert_eq!(data[&0], 5);
        assert_eq!(data[&1], 15);
        assert_eq!(data[&2], 25);

        let ench = world.enchanting_sessions.lock().unwrap();
        let ench = ench.get(&alice).unwrap();
        for index in 0..enchanting::OPTION_COUNT {
            let (registry_id, level) = ench.option_clue(index).expect("clue for pickaxe option");
            assert_eq!(data[&(4 + index as i16)], registry_id as i16);
            assert_eq!(data[&(7 + index as i16)], level as i16);
            assert!((1..=5).contains(&level), "clue level must be 1-based");
            let name = enchantment::REGISTRY_ORDER
                .get(registry_id as usize)
                .copied()
                .expect("26.4.1 registry id");
            assert!(
                enchantment::enchantment_for_item(name, "minecraft:diamond_pickaxe").is_some(),
                "pickaxe must not receive {name}"
            );
            assert!(!matches!(name, "sharpness" | "protection" | "luck_of_the_sea" | "mending"));
            assert_ne!(registry_id, 33); // sharpness
            assert_ne!(registry_id, 28); // protection
            assert_ne!(registry_id, 20); // luck_of_the_sea

            let rolled = ench.roll_option(index).expect("roll");
            assert_eq!(rolled.enchantments[0].id, name);
            assert_eq!(rolled.enchantments[0].level, level);
            for e in &rolled.enchantments {
                let def = enchantment::enchantment_for_item(&e.id, "minecraft:diamond_pickaxe")
                    .unwrap_or_else(|| panic!("pickaxe got illegal {}", e.id));
                assert!(!def.treasure);
                assert!((1..=def.max_level).contains(&e.level));
            }
            for (i, a) in rolled.enchantments.iter().enumerate() {
                for b in &rolled.enchantments[i + 1..] {
                    assert_ne!(a.id, b.id);
                    assert!(!enchantment::enchantments_conflict(&a.id, &b.id));
                }
            }
        }
    }

    #[test]
    fn enchanting_button_costs_exact_xp_levels_and_lapis_per_option() {
        let _guard = TEST_LOCK.lock().unwrap();
        // 26.4.1 原版：第 1/2/3 档消耗 1/2/3 青金石与对应的等级需求；不足则整笔拒绝。
        for &(button, cost_levels, lapis_cost, start_xp, start_lapis, expect_levels, expect_lapis) in &[
            (0, 5, 1, 30, 3, Some(25), Some(2)),
            (1, 15, 2, 15, 2, Some(0), Some(0)),
            (1, 15, 2, 14, 2, None, None),
            (1, 15, 2, 30, 1, None, None),
            (2, 25, 3, 25, 3, Some(0), Some(0)),
            (2, 25, 3, 24, 3, None, None),
            (2, 25, 3, 30, 2, None, None),
        ] {
            let world = test_world(Menus::default());
            let alice = Uuid::from_u128(1710 + button as u128 + start_xp as u128);
            world.spawn_frames_for(&alice, "Alice");
            let registry = Registry::get();
            let sword = registry.item_id("minecraft:diamond_sword").unwrap();
            let lapis = registry.item_id("minecraft:lapis_lazuli").unwrap();
            {
                let mut players = world.players.lock_shard(&alice);
                let session = players.get_mut(&alice).unwrap();
                session.game_mode = GameMode::Survival;
                session.xp_level = start_xp;
                session.inventory = Inventory::empty();
                session.inventory.cursor = ItemStack::new(sword, 1);
            }
            world.open_enchanting_table_for(&alice, OVERWORLD, 8, 63, 8);
            world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 0, 0));
            world
                .players
                .lock_shard(&alice)
                .get_mut(&alice)
                .unwrap()
                .inventory
                .cursor = ItemStack::new(lapis, start_lapis);
            world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 1, 0));
            assert_eq!(
                world.enchanting_sessions.lock().unwrap().get(&alice).unwrap().options[button as usize]
                    .unwrap().cost_levels,
                cost_levels
            );
            assert_eq!(
                world.enchanting_sessions.lock().unwrap().get(&alice).unwrap().options[button as usize]
                    .unwrap().lapis_cost,
                lapis_cost
            );

            let reply = world.handle_inbound_for(&alice, &enchant_button_frame(button));
            match (expect_levels, expect_lapis) {
                (Some(xp), Some(left)) => {
                    assert_eq!(frame_count(&reply, PACKET_SET_EXPERIENCE), 1);
                    assert_eq!(world.session_snapshot(&alice).unwrap().xp_level, xp);
                    let ench = world.enchanting_sessions.lock().unwrap();
                    let ench = ench.get(&alice).unwrap();
                    assert_eq!(ench.lapis.count, left);
                    assert!(!ench.item.enchantments.is_empty());
                    assert!(ench.used);
                    assert_eq!(enchanting_data_map(&reply)[&4], -1);
                    assert_eq!(enchanting_data_map(&reply)[&7], -1);
                }
                _ => {
                    assert!(reply.is_empty(), "button {button} should be refused");
                    assert_eq!(world.session_snapshot(&alice).unwrap().xp_level, start_xp);
                    let ench = world.enchanting_sessions.lock().unwrap();
                    let ench = ench.get(&alice).unwrap();
                    assert_eq!(ench.lapis.count, start_lapis);
                    assert!(ench.item.enchantments.is_empty());
                    assert!(!ench.used);
                }
            }
        }
    }

    #[test]
    fn enchanting_button_cannot_reapply_same_option_on_same_item() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(1702);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let lapis = registry.item_id("minecraft:lapis_lazuli").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.xp_level = 30;
            session.inventory = Inventory::empty();
            session.inventory.cursor = ItemStack::new(sword, 1);
        }
        world.open_enchanting_table_for(&alice, OVERWORLD, 8, 63, 8);
        world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 0, 0));
        world
            .players
            .lock_shard(&alice)
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = ItemStack::new(lapis, 3);
        world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 1, 0));

        let first = world.handle_inbound_for(&alice, &enchant_button_frame(0));
        assert_eq!(frame_count(&first, PACKET_SET_EXPERIENCE), 1);
        let before = {
            let sessions = world.enchanting_sessions.lock().unwrap();
            let ench = sessions.get(&alice).unwrap();
            assert!(ench.used);
            assert!(ench.options.iter().all(Option::is_none));
            assert!(!ench.item.enchantments.is_empty());
            assert!(ench.item.enchantments.iter().all(|e| {
                enchantment::enchantment_for_item(&e.id, "minecraft:diamond_sword").is_some()
            }));
            ench.item.enchantments.clone()
        };
        assert_eq!(world.session_snapshot(&alice).unwrap().xp_level, 25);
        let data = enchanting_data_map(&first);
        for prop in 0..=2 {
            assert_eq!(data[&prop], 0);
        }
        for prop in 4..=9 {
            assert_eq!(data[&prop], -1);
        }

        // 重复点击同一选项与切换其他选项都必须被拒绝（不扣经验、不扣青金石、不叠加附魔）。
        for button in 0..enchanting::OPTION_COUNT as i32 {
            let reply = world.handle_inbound_for(&alice, &enchant_button_frame(button));
            assert!(reply.is_empty(), "button {button} must not reapply enchantment");
        }
        {
            let sessions = world.enchanting_sessions.lock().unwrap();
            let ench = sessions.get(&alice).unwrap();
            assert_eq!(ench.item.enchantments, before);
            assert_eq!(ench.lapis.count, 2);
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().xp_level, 25);

        // 取回物品后重新放入，开启新的一轮附魔：可再附魔但绝不重复/冲突叠加。
        let enchanted_item = world.enchanting_sessions.lock().unwrap().get(&alice).unwrap().item.clone();
        world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 0, 0));
        world
            .players
            .lock_shard(&alice)
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = enchanted_item;
        world.handle_inbound_for(&alice, &container_click(ENCHANTING_WINDOW_ID, 0, 0));
        let (round2_button, round2_cost, round2_lapis) = {
            let sessions = world.enchanting_sessions.lock().unwrap();
            let ench = sessions.get(&alice).unwrap();
            assert!(!ench.used);
            let button = (0..enchanting::OPTION_COUNT)
                .find(|&i| ench.roll_option(i).is_some())
                .expect("at least one option can add new enchantments");
            let option = ench.options[button].unwrap();
            (button as i32, option.cost_levels, option.lapis_cost)
        };
        {
            let mut players = world.players.lock_shard(&alice);
            players.get_mut(&alice).unwrap().xp_level = round2_cost;
            let mut sessions = world.enchanting_sessions.lock().unwrap();
            sessions.get_mut(&alice).unwrap().lapis = ItemStack::new(lapis, round2_lapis);
        }
        let second = world.handle_inbound_for(&alice, &enchant_button_frame(round2_button));
        assert_eq!(frame_count(&second, PACKET_SET_EXPERIENCE), 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().xp_level, 0);
        {
            let sessions = world.enchanting_sessions.lock().unwrap();
            let ench = sessions.get(&alice).unwrap();
            assert_eq!(ench.lapis.count, 0);
            let enchants = &ench.item.enchantments;
            for (i, a) in enchants.iter().enumerate() {
                assert!(enchantment::enchantment_for_item(&a.id, "minecraft:diamond_sword").is_some());
                for b in &enchants[i + 1..] {
                    assert_ne!(a.id, b.id, "duplicate enchantment {}", a.id);
                    assert!(
                        !enchantment::enchantments_conflict(&a.id, &b.id),
                        "conflicting enchantments {} and {}",
                        a.id,
                        b.id
                    );
                }
            }
        }
    }

    /// 在世界中设置 5 类实体（每类：盒内近处、4 区块边界、盒外 5 区块、异维度）。
    fn seed_plan_c_entities(world: &PlayWorld, dim: &str, alice: Uuid) {
        let stone = Registry::get().item_id("minecraft:stone").unwrap();
        let far_x = 5.0 * 16.0 + 8.5;
        {
            let mut entities = world.entities.lock().unwrap();
            let mut insert_npc = |key: &str, entity_dim: &str, x: f64, entity_id: i32| {
                entities.insert(
                    key.to_string(),
                    EntityRecord {
                        entity_id,
                        uuid: [entity_id as u8; 16],
                        key: key.to_string(),
                        dimension: entity_dim.to_string(),
                        entity_type: "minecraft:villager".into(),
                        x,
                        y: 64.0,
                        z: 8.5,
                        yaw: 0.0,
                        pitch: 0.0,
                        display_name: key.to_string(),
                        main_hand_event: String::new(),
                        off_hand_event: String::new(),
                        attack_event: String::new(),
                        health: 20.0,
                        max_health: 20.0,
                        attack_damage: 1.0,
                        armor: 0.0,
                        meta: BTreeMap::new(),
                    },
                );
            };
            insert_npc("npc_near", dim, 8.5, 0x4000_0001);
            insert_npc("npc_edge", dim, 4.0 * 16.0 + 8.5, 0x4000_0002);
            insert_npc("npc_far", dim, far_x, 0x4000_0003);
            insert_npc("npc_other_dim", OVERWORLD, 8.5, 0x4000_0004);
        }
        let make_mob = |id: i32, entity_dim: &str, x: f64| spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: entity_dim.to_string(),
            entity_type: spawning::ENTITY_PIG,
            hostile: false,
            x,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 10.0,
            max_health: 10.0,
            bucket: 0,
        };
        world.natural_mobs.insert(make_mob(0x5000_0001, dim, 8.5));
        world.natural_mobs.insert(make_mob(0x5000_0002, dim, far_x));
        world.natural_mobs.insert(make_mob(0x5000_0003, OVERWORLD, 8.5));

        let make_drop = |id: i32, entity_dim: &str, x: f64| drops::DroppedItem {
            entity_id: id,
            uuid: drops::DropStore::stable_uuid(id),
            dimension: entity_dim.to_string(),
            stack: ItemStack::new(stone, 1),
            x,
            y: 64.0,
            z: 8.5,
            age_ticks: 0,
            on_ground: true,
            motion: (0.0, 0.0, 0.0),
        };
        world.dropped_items.insert(make_drop(0x6000_0001, dim, 8.5));
        world.dropped_items.insert(make_drop(0x6000_0002, dim, far_x));
        world.dropped_items.insert(make_drop(0x6000_0003, OVERWORLD, 8.5));

        let make_proj = |id: i32, entity_dim: &str, x: f64| projectiles::Projectile::launch(
            id,
            alice,
            entity_dim,
            projectiles::ProjectileKind::EnderPearl,
            x,
            64.0,
            8.5,
            0.0,
            0.0,
        );
        world.projectiles.insert(make_proj(0x7000_0001, dim, 8.5));
        world.projectiles.insert(make_proj(0x7000_0002, dim, far_x));
        world.projectiles.insert(make_proj(0x7000_0003, OVERWORLD, 8.5));

        let make_orb = |id: i32, entity_dim: &str, x: f64| orbs::XpOrb {
            entity_id: id,
            uuid: orbs::OrbStore::stable_uuid(id),
            dimension: entity_dim.to_string(),
            amount: 5,
            x,
            y: 64.0,
            z: 8.5,
            age_ticks: 0,
            claimant: None,
        };
        world.xp_orbs.insert(make_orb(0x7500_0001, dim, 8.5));
        world.xp_orbs.insert(make_orb(0x7500_0002, dim, far_x));
        world.xp_orbs.insert(make_orb(0x7500_0003, OVERWORLD, 8.5));
    }

    #[test]
    fn switch_dimension_for_frames_byte_equal_to_legacy_double_scan() {
        let _guard = TEST_LOCK.lock().unwrap();
        let alice = Uuid::from_u128(633);
        let dim = dimension::THE_NETHER;
        let world = test_world(Menus::default());
        world.spawn_frames_for(&alice, "Alice");
        seed_plan_c_entities(&world, dim, alice);

        let actual = world.switch_dimension_for(&alice, dim);

        // 在同一世界实例上复现优化前的 switch_dimension_for（同一 HashMap 迭代序）：
        // 还原切维前置会话状态后，两次 384 层 spawn_y_in 扫描 + 全量 snapshot 过滤。
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.dimension = OVERWORLD.to_string();
            session.sent.clear();
            session.center = (0, 0);
            session.pending_dig = None;
            session.survival.fall_start_y = None;
        }
        let spawn_y = world.spawn_y_in(dim, 8, 8);
        let (mode, username) = {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.dimension = dim.to_string();
            session.sent.clear();
            session.center = (0, 0);
            session.pending_dig = None;
            session.survival.fall_start_y = None;
            session.position = (8.5, spawn_y as f64, 8.5);
            session.yaw = 0.0;
            session.pitch = 0.0;
            session.death_notified = false;
            session.last_health_sent = session.survival.snapshot();
            (session.game_mode, session.username.clone())
        };
        let mut expected = vec![(
            PACKET_RESPAWN,
            respawn_payload_in(dim, mode.as_u8(), 3),
        )];
        expected.extend(world.spawn_frames_with(&alice, &username, false, false));
        assert_eq!(actual, expected, "switch_dimension_for frames diverged");
        assert!(
            actual.contains(&(
                PACKET_SET_DEFAULT_SPAWN_POSITION,
                set_default_spawn_position_payload(8, spawn_y, 8)
            )),
            "cached spawn_y must match the 384-layer scan"
        );
        assert_eq!(frame_count(&actual, PACKET_ADD_ENTITY), 6);
    }

    #[test]
    fn entity_spawn_frames_in_for_each_matches_legacy_snapshot_frames() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(634);
        world.spawn_frames_for(&alice, "Alice");
        let dim = dimension::THE_NETHER;
        seed_plan_c_entities(&world, dim, alice);

        let (cx, cz) = (0, 0);
        let in_range = |entity_dim: &str, x: f64, z: f64| {
            if entity_dim != dim {
                return false;
            }
            let ecx = (x.floor() as i64).div_euclid(16);
            let ecz = (z.floor() as i64).div_euclid(16);
            (ecx - cx as i64).abs() <= PLAYER_TRACKING_CHUNKS as i64
                && (ecz - cz as i64).abs() <= PLAYER_TRACKING_CHUNKS as i64
        };
        let mut expected = ReplyFrames::new();
        {
            let entities = world.entities.lock().unwrap();
            for record in entities
                .values()
                .filter(|e| in_range(&e.dimension, e.x, e.z))
            {
                let type_id = world
                    .registry
                    .entity_type_id(&record.entity_type)
                    .unwrap_or(145);
                expected.push((
                    PACKET_ADD_ENTITY,
                    add_entity_payload(
                        record.entity_id,
                        &record.uuid,
                        type_id,
                        record.x,
                        record.y,
                        record.z,
                        record.yaw,
                        record.pitch,
                        record.yaw,
                    ),
                ));
                expected.push((
                    PACKET_SET_ENTITY_DATA,
                    entity_custom_name_payload(record.entity_id, &record.display_name),
                ));
            }
        }
        for mob in world
            .natural_mobs
            .snapshot_all()
            .into_iter()
            .filter(|m| in_range(&m.dimension, m.x, m.z))
        {
            expected.extend(mob.spawn_frames());
        }
        for drop in world
            .dropped_items
            .snapshot()
            .into_iter()
            .filter(|d| in_range(&d.dimension, d.x, d.z))
        {
            expected.extend(drop.spawn_frames());
        }
        for proj in world
            .projectiles
            .snapshot()
            .into_iter()
            .filter(|p| in_range(&p.dimension, p.x, p.z))
        {
            expected.extend(proj.spawn_frames());
        }
        for orb in world
            .xp_orbs
            .snapshot()
            .into_iter()
            .filter(|o| in_range(&o.dimension, o.x, o.z))
        {
            expected.extend(orb.spawn_frames());
        }
        let actual = world.entity_spawn_frames_in(dim, cx, cz);
        assert_eq!(actual, expected, "entity spawn frames diverged");
        assert_eq!(frame_count(&actual, PACKET_ADD_ENTITY), 6);
    }

    fn death_test_sound_name(payload: &[u8]) -> Option<String> {
        let mut idx = 0;
        if read_varint(payload, &mut idx)? != 0 {
            return None;
        }
        read_string(payload, &mut idx)
    }

    #[test]
    fn mob_death_emits_event3_sound_keeps_corpse_20_ticks_and_is_attack_guarded() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(8801);
        let bob = Uuid::from_u128(8802);
        world.spawn_frames_for(&alice, "Alice");
        let sword = world.registry.item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory.set(0, ItemStack::new(sword, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 8.5);
        }
        let id = world.natural_mobs.allocate_id();
        world.natural_mobs.insert(spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_COW,
            hostile: false,
            x: 8.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 2.0,
            max_health: 10.0,
            bucket: 0,
        });
        let mut body = Vec::new();
        write_varint(&mut body, id);
        let attack = inbound(SERVERBOUND_ATTACK, &body);
        let kill = world.handle_inbound_for(&alice, &attack);
        let death_events: Vec<_> = kill
            .iter()
            .filter(|(name, payload)| {
                *name == PACKET_ENTITY_EVENT
                    && *payload == entity_event_payload(id, combat::ENTITY_EVENT_DEATH)
            })
            .collect();
        assert_eq!(death_events.len(), 1, "必须立即发送唯一一次 entity_event(id,3)");
        assert_eq!(frame_count(&kill, PACKET_REMOVE_ENTITIES), 0, "不得立即移除实体");
        assert!(
            kill.iter()
                .filter(|(name, _)| *name == crate::codec::PACKET_SOUND)
                .any(|(_, payload)| {
                    death_test_sound_name(payload).as_deref()
                        == Some("minecraft:entity.cow.death")
                }),
            "必须播放原版 cow 死亡音效"
        );
        assert!(world.natural_mobs.get(OVERWORLD, id).is_some());
        assert!(world.natural_mobs.is_dead(OVERWORLD, id));
        assert_eq!(world.natural_mobs.death_time(OVERWORLD, id), Some(0));
        assert_eq!(world.natural_mobs.get(OVERWORLD, id).unwrap().health, 0.0);
        // die 时立即掉落与经验球，而非移除时。
        assert_eq!(world.xp_orbs.snapshot().len(), 1);
        assert!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .any(|s| !s.is_empty()),
            "die 时必须立即结算掉落"
        );

        // 死亡动画期间再次攻击：不重复触发死亡事件/音效，也不提前移除。
        let again = world.handle_inbound_for(&alice, &attack);
        assert!(again.is_empty(), "已死亡实体不可再被攻击");
        assert_eq!(frame_count(&again, PACKET_ENTITY_EVENT), 0);
        assert_eq!(world.natural_mobs.death_time(OVERWORLD, id), Some(0));

        // 晚加入/其他客户端扫描追踪可见性不崩溃。
        let _ = world.spawn_frames_for(&bob, "Bob");

        for tick in 1..=19u64 {
            let frames = world.tick_natural_mob_ai_for(&alice, tick, None);
            assert_eq!(
                frame_count(&frames, PACKET_REMOVE_ENTITIES),
                0,
                "deathTime={tick} 不得提前 remove_entities"
            );
            assert!(world.natural_mobs.get(OVERWORLD, id).is_some());
            assert_eq!(world.natural_mobs.death_time(OVERWORLD, id), Some(tick as u32));
        }
        let final_frames = world.tick_natural_mob_ai_for(&alice, 20, None);
        assert!(
            final_frames.contains(&(
                PACKET_REMOVE_ENTITIES,
                remove_entities_payload(&[id]),
            )),
            "第 20 tick 必须发送 remove_entities"
        );
        assert!(
            final_frames.contains(&(
                PACKET_ENTITY_EVENT,
                entity_event_payload(id, combat::ENTITY_EVENT_POOF),
            )),
            "原版 tickDeath(20) 同时广播 event 60"
        );
        assert!(world.natural_mobs.get(OVERWORLD, id).is_none());
        assert_eq!(world.natural_mobs.death_time(OVERWORLD, id), None);
    }

    #[test]
    fn player_death_sends_event3_sound_and_combat_kill_without_remove() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(8803);
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
        }
        let reply = world.execute_command_for(&alice, "kill");
        let entity_id = world.player_entity_id(&alice);
        assert!(reply.contains(&(
            PACKET_ENTITY_EVENT,
            entity_event_payload(entity_id, combat::ENTITY_EVENT_DEATH),
        )));
        assert!(reply.contains(&(
            PACKET_PLAYER_COMBAT_KILL,
            player_combat_kill_payload(entity_id, "Alice died"),
        )));
        assert!(
            reply
                .iter()
                .filter(|(name, _)| *name == crate::codec::PACKET_SOUND)
                .any(|(_, payload)| {
                    death_test_sound_name(payload).as_deref()
                        == Some(combat::SOUND_PLAYER_DEATH)
                })
        );
        assert_eq!(frame_count(&reply, PACKET_SET_HEALTH), 1);
        assert_eq!(frame_count(&reply, PACKET_REMOVE_ENTITIES), 0);
        assert!(world.session_snapshot(&alice).unwrap().survival.dead);

        // 后续 tick 不重复发送死亡事件/音效。
        let next = world.on_tick_for(&alice, 1);
        assert_eq!(frame_count(&next, PACKET_ENTITY_EVENT), 0);
        assert!(
            next.iter()
                .filter(|(name, _)| *name == crate::codec::PACKET_SOUND)
                .all(|(_, payload)| {
                    death_test_sound_name(payload).as_deref() != Some(combat::SOUND_PLAYER_DEATH)
                })
        );

        // 重生语义不回归。
        let respawn = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_CLIENT_COMMAND, &[0]));
        assert!(respawn.iter().any(|(name, _)| *name == PACKET_RESPAWN));
        assert!(!world.session_snapshot(&alice).unwrap().survival.dead);
    }

    #[test]
    fn kill_command_mob_death_uses_animation_and_delays_remove_20_ticks() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(8804);
        world.spawn_frames_for(&alice, "Alice");
        assert!(world.set_operator_for(Some(alice), "Alice", true));
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (8.5, 64.0, 8.5);
        }
        let summon = world.execute_command_for(&alice, "/summon cow 8 64 8");
        assert!(!summon.is_empty());
        let mobs = world.natural_mobs.snapshot_all();
        assert_eq!(mobs.len(), 1);
        let id = mobs[0].entity_id;

        let kill = world.execute_command_for(&alice, "/kill @e[type=cow]");
        assert!(kill.contains(&(
            PACKET_ENTITY_EVENT,
            entity_event_payload(id, combat::ENTITY_EVENT_DEATH),
        )));
        assert!(
            kill.iter()
                .filter(|(name, _)| *name == crate::codec::PACKET_SOUND)
                .any(|(_, payload)| {
                    death_test_sound_name(payload).as_deref()
                        == Some("minecraft:entity.cow.death")
                })
        );
        assert_eq!(frame_count(&kill, PACKET_REMOVE_ENTITIES), 0);
        assert!(world.natural_mobs.get(OVERWORLD, id).is_some());
        assert!(world.natural_mobs.is_dead(OVERWORLD, id));
        assert_eq!(world.natural_mobs.death_time(OVERWORLD, id), Some(0));
        assert_eq!(world.xp_orbs.snapshot().len(), 1);
        assert!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .any(|s| !s.is_empty()),
            "/kill 时立即结算掉落"
        );

        // 已进入死亡动画的实体不重复触发死亡事件/音效。
        let again = world.execute_command_for(&alice, "/kill @e[type=cow]");
        assert_eq!(frame_count(&again, PACKET_ENTITY_EVENT), 0);
        assert_eq!(frame_count(&again, PACKET_REMOVE_ENTITIES), 0);
        assert_eq!(world.natural_mobs.death_time(OVERWORLD, id), Some(0));

        for tick in 1..=19u64 {
            let frames = world.tick_natural_mob_ai_for(&alice, tick, None);
            assert_eq!(frame_count(&frames, PACKET_REMOVE_ENTITIES), 0);
            assert_eq!(world.natural_mobs.death_time(OVERWORLD, id), Some(tick as u32));
        }
        let final_frames = world.tick_natural_mob_ai_for(&alice, 20, None);
        assert!(final_frames.contains(&(
            PACKET_ENTITY_EVENT,
            entity_event_payload(id, combat::ENTITY_EVENT_POOF),
        )));
        assert!(final_frames.contains(&(
            PACKET_REMOVE_ENTITIES,
            remove_entities_payload(&[id]),
        )));
        assert!(world.natural_mobs.get(OVERWORLD, id).is_none());
    }
