//! PlayWorld 宿主行为单元测试（从 world.rs 原样迁移）。

use super::*;

    use crate::codec::{PACKET_OPEN_SCREEN, SERVERBOUND_MOVE_PLAYER_POS, pack_block_pos, write_varint};
    use crate::menus::MenuActionKind;
    use crate::registry::AIR_STATE_ID;
    use std::sync::Mutex as StdMutex;

    static TEST_LOCK: StdMutex<()> = StdMutex::new(());

    /// 仅含 `xPos/zPos/sections` 的全空气 779 区块 NBT，供无插件引擎单元测试使用。
    fn air_chunk_nbt(cx: i32, cz: i32) -> Vec<u8> {
        let mut root = HashMap::new();
        root.insert("xPos".to_string(), qexed_nbt::Tag::Int(cx));
        root.insert("zPos".to_string(), qexed_nbt::Tag::Int(cz));
        root.insert(
            "sections".to_string(),
            qexed_nbt::Tag::List(
                qexed_nbt::ListHeader {
                    tag_id: 0x0a,
                    length: 0,
                },
                Vec::new().into(),
            ),
        );
        qexed_nbt::named::to_vec("", &qexed_nbt::Tag::Compound(root.into())).unwrap()
    }

    fn test_world(menus: Menus) -> Arc<PlayWorld> {
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, menus);
        for dim in [OVERWORLD, "qexed:xiangqi_lobby"] {
            for cx in -1..=1 {
                for cz in -1..=1 {
                    let data =
                        ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                    world.insert_chunk(dim, cx, cz, data);
                }
            }
        }
        world
    }

    fn test_world_with_save(save: std::path::PathBuf) -> Arc<PlayWorld> {
        let world = PlayWorld::with_menus_admin(
            CoreSdk::default(),
            0,
            Some(save.clone()),
            Menus::default(),
            Some(save),
            false,
        );
        for dim in [OVERWORLD, "qexed:xiangqi_lobby"] {
            for cx in -1..=1 {
                for cz in -1..=1 {
                    let data =
                        ChunkData::from_nbt(&air_chunk_nbt(cx, cz), world.registry()).unwrap();
                    world.insert_chunk(dim, cx, cz, data);
                }
            }
        }
        world
    }

    fn inbound(id: i32, body: &[u8]) -> BytesMut {
        let mut out = Vec::new();
        write_varint(&mut out, id);
        out.extend_from_slice(body);
        BytesMut::from(&out[..])
    }

    fn container_click(container_id: i32, slot: i16, button: u8) -> BytesMut {
        container_click_with_input(container_id, slot, button, 0)
    }

    fn container_click_with_input(
        container_id: i32,
        slot: i16,
        button: u8,
        input: i32,
    ) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, container_id);
        write_varint(&mut body, 0);
        body.extend_from_slice(&slot.to_be_bytes());
        body.push(button);
        write_varint(&mut body, input);
        inbound(SERVERBOUND_CONTAINER_CLICK, &body)
    }

    fn move_player(x: f64, y: f64, z: f64, on_ground: bool) -> BytesMut {
        let mut body = Vec::new();
        body.extend_from_slice(&x.to_be_bytes());
        body.extend_from_slice(&y.to_be_bytes());
        body.extend_from_slice(&z.to_be_bytes());
        body.push(u8::from(on_ground));
        inbound(SERVERBOUND_MOVE_PLAYER_POS, &body)
    }

    fn use_item(hand: i32, sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, hand);
        write_varint(&mut body, sequence);
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        body.extend_from_slice(&0.0_f32.to_bits().to_be_bytes());
        inbound(SERVERBOUND_USE_ITEM, &body)
    }

    fn use_item_on(hand: i32, pos: (i32, i32, i32), direction: u8, sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, hand);
        body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
        body.push(direction);
        for _ in 0..3 {
            body.extend_from_slice(&0.5_f32.to_bits().to_be_bytes());
        }
        body.push(0);
        body.push(0);
        write_varint(&mut body, sequence);
        inbound(SERVERBOUND_USE_ITEM_ON, &body)
    }

    fn frame_count(frames: &ReplyFrames, name: &'static str) -> usize {
        frames.iter().filter(|(id, _)| *id == name).count()
    }

    /// 从 JSON 构造外部动作，同时验证中性桥协议兼容。
    fn action_from_json(json: &str) -> ExternalAction {
        qexed_plugin_api::ActionBatch::from_json(format!(r#"{{"actions":[{json}]}}"#).as_bytes())
            .unwrap()
            .actions
            .remove(0)
    }

    fn system_texts(frames: &ReplyFrames) -> Vec<String> {
        frames
            .iter()
            .filter(|(id, _)| *id == PACKET_SYSTEM_CHAT)
            .filter_map(|(_, payload)| {
                let mut pos = 2;
                let len = read_varint(payload, &mut pos)? as usize;
                std::str::from_utf8(&payload[pos..pos + len])
                    .ok()
                    .map(str::to_string)
            })
            .collect()
    }

    fn first_varint(payload: &[u8]) -> i32 {
        let mut pos = 0;
        read_varint(payload, &mut pos).unwrap()
    }

    fn menu_config() -> Menus {
        Menus::from_toml(
            r#"
[menus]
enable = true

[[menus.chests]]
id = "xiangqi_select"
title = "中国象棋"
rows = 3

[[menus.chests.items]]
slot = 10
item = "red_concrete"
name = "开始人机对弈"
[menus.chests.items.action]
kind = "command"
target = "/xiangqi bot"

[[menus.chests.items]]
slot = 14
item = "paper"
name = "更多"
[menus.chests.items.action]
kind = "open_menu"
target = "sub_menu"

[[menus.chests]]
id = "sub_menu"
title = "子菜单"
rows = 3

[[menus.chests.items]]
slot = 10
item = "paper"
name = "返回"
[menus.chests.items.action]
kind = "transfer"
target = "127.0.0.1:25566"
message = "正在跳转"
"#,
        )
        .unwrap()
    }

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
            let mut players = world.players.lock().unwrap();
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
            .players
            .lock()
            .unwrap()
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
            .players
            .lock()
            .unwrap()
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = water;
        world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 0, 0));
        world
            .players
            .lock()
            .unwrap()
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = ItemStack::new(nether_wart, 1);
        world.handle_inbound_for(&alice, &container_click(BREWING_WINDOW_ID, 3, 0));
        world
            .players
            .lock()
            .unwrap()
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
                .players
                .lock()
                .unwrap()
                .get_mut(&alice)
                .unwrap()
                .inventory
                .cursor = base.clone();
        }
        world.handle_inbound_for(&alice, &container_click(SMITHING_WINDOW_ID, 1, 0));
        {
            world
                .players
                .lock()
                .unwrap()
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            players.get_mut(&bob).unwrap().game_mode = GameMode::Survival;
            let _ = world.set_operator_for(Some(op), "Operator", true);
        }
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
    fn command_suggestion_request_returns_matches_packet() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(630);
        world.spawn_frames_for(&alice, "Alice");
        let join_frames = world.spawn_frames_for(&alice, "Alice");
        assert_eq!(frame_count(&join_frames, PACKET_COMMANDS), 1);

        let mut body = Vec::new();
        write_varint(&mut body, 7);
        crate::codec::write_string(&mut body, "/gamemode s");
        let reply = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_COMMAND_SUGGESTION, &body));
        assert_eq!(frame_count(&reply, PACKET_COMMAND_SUGGESTIONS), 1);
        let (_, payload) = reply
            .iter()
            .find(|(name, _)| *name == PACKET_COMMAND_SUGGESTIONS)
            .unwrap();
        let mut cursor = 0;
        assert_eq!(read_varint(payload, &mut cursor), Some(7));
        assert_eq!(read_varint(payload, &mut cursor), Some(10));
        assert_eq!(read_varint(payload, &mut cursor), Some(1));
        assert_eq!(read_varint(payload, &mut cursor), Some(2));
        assert_eq!(
            read_string(payload, &mut cursor).as_deref(),
            Some("survival")
        );
    }

    #[test]
    fn bone_meal_grows_crop_and_consumes_item() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(629);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let wheat = registry.block_state_id("minecraft:wheat[age=0]").unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, wheat);
        let bone_meal = registry.item_id("minecraft:bone_meal").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory = Inventory::empty();
            session.inventory.slots[0] = ItemStack::new(bone_meal, 2);
            session.inventory.selected = 0;
        }
        let reply = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 5));
        assert_eq!(frame_count(&reply, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(frame_count(&reply, PACKET_BLOCK_CHANGED_ACK), 1);
        let state = world.get_block_in(OVERWORLD, 8, 64, 8).unwrap();
        let name = registry.block_state_name(state).unwrap();
        let age: u8 = name
            .split("age=")
            .nth(1)
            .unwrap()
            .trim_end_matches(']')
            .parse()
            .unwrap();
        assert!((2..=5).contains(&age));
        assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots[0].count, 1);

        let ripe = registry.block_state_id("minecraft:wheat[age=7]").unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, ripe);
        let reply = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 6));
        assert_eq!(frame_count(&reply, PACKET_BLOCK_UPDATE), 0);
        assert_eq!(frame_count(&reply, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots[0].count, 1);
    }

    #[test]
    fn sign_edit_opens_editor_and_persists_lines() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(619);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sign_item = registry.item_id("minecraft:oak_sign").unwrap();
        let sign_state = u32::try_from(registry.item(sign_item).unwrap().block_state_id).unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, sign_state);
        assert!(world.block_entity(OVERWORLD, 8, 64, 8).is_some());

        let opened = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(frame_count(&opened, PACKET_OPEN_SIGN_EDITOR), 1);
        assert_eq!(frame_count(&opened, PACKET_BLOCK_CHANGED_ACK), 1);

        let mut body = Vec::new();
        body.extend_from_slice(&pack_block_pos(8, 64, 8).to_be_bytes());
        for line in ["Hello", "", "A|B", "line4"] {
            crate::codec::write_string(&mut body, line);
        }
        write_varint(&mut body, 1);
        let updated = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_SIGN_UPDATE, &body));
        assert!(
            updated
                .iter()
                .any(|(name, _)| *name == block_entities::PACKET_BLOCK_ENTITY_DATA)
        );
        let entity = world.block_entity(OVERWORLD, 8, 64, 8).unwrap();
        assert_eq!(entity.sign_lines(), ["Hello", "", "A|B", "line4"]);
    }

    #[test]
    fn anvil_combines_tools_renames_and_charges_levels() {
        use qexed_plugin_api::ItemEnchantment;

        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(616);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let sword = registry.item_id("minecraft:diamond_sword").unwrap();
        let mut left = ItemStack::new(sword, 1);
        left.damage = Some(100);
        left.enchantments.push(ItemEnchantment {
            id: "sharpness".to_string(),
            level: 1,
        });
        let mut right = ItemStack::new(sword, 1);
        right.damage = Some(100);
        right.enchantments.push(ItemEnchantment {
            id: "sharpness".to_string(),
            level: 1,
        });
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.xp_level = 10;
            session.xp_total = 0;
            session.xp_progress = 0.0;
            session.inventory.cursor = left;
        }

        let opened = world.open_anvil_for(&alice, OVERWORLD, 8, 63, 8);
        assert!(opened.iter().any(|(name, _)| *name == PACKET_OPEN_SCREEN));
        assert_eq!(ANVIL_WINDOW_ID, 24);
        assert_eq!(anvil::ANVIL_MENU_TYPE, 9);

        world.handle_inbound_for(&alice, &container_click(ANVIL_WINDOW_ID, 0, 0));
        world
            .players
            .lock()
            .unwrap()
            .get_mut(&alice)
            .unwrap()
            .inventory
            .cursor = right;
        world.handle_inbound_for(&alice, &container_click(ANVIL_WINDOW_ID, 1, 0));

        let mut body = Vec::new();
        crate::codec::write_string(&mut body, "Excalibur");
        let renamed = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_RENAME_ITEM, &body));
        assert!(renamed.iter().any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT));

        let taken = world.handle_inbound_for(&alice, &container_click(ANVIL_WINDOW_ID, 2, 0));
        assert!(taken.iter().any(|(name, _)| *name == PACKET_SET_EXPERIENCE));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.cursor.item, sword);
        assert_eq!(snapshot.inventory.cursor.name, "Excalibur");
        assert_eq!(snapshot.inventory.cursor.damage, None);
        assert_eq!(
            snapshot.inventory.cursor.enchantments,
            vec![ItemEnchantment {
                id: "sharpness".to_string(),
                level: 2,
            }]
        );
        // base 2 + sharpness 升级 2 + 改名 1 = 5 级。
        assert_eq!(snapshot.xp_level, 5);
        assert_eq!(snapshot.xp_total, 55);
    }

    #[test]
    fn taking_smelting_output_grants_survival_experience() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(615);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
        }
        let mut furnace = BlockEntity::furnace(8, 63, 8, None);
        furnace.set_furnace_state(
            &FurnaceState {
                output: ItemStack::new(iron_ingot, 2),
                ..FurnaceState::default()
            },
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, furnace);
        let _ = world.open_furnace_for(&alice, OVERWORLD, 8, 63, 8);
        let reply = world.handle_inbound_for(&alice, &container_click(FURNACE_WINDOW_ID, 2, 0));
        assert!(
            reply
                .iter()
                .any(|(name, _)| *name == PACKET_SET_EXPERIENCE)
        );
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.xp_total, 1, "0.7 * 2 rounded to 1 experience");
        assert_eq!(snapshot.inventory.cursor.item, iron_ingot);
        assert_eq!(snapshot.inventory.cursor.count, 2);
    }

    #[test]
    fn blast_furnace_and_smoker_cook_at_double_speed() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(614);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        let beef = registry.item_id("minecraft:beef").unwrap();
        let cooked_beef = registry.item_id("minecraft:cooked_beef").unwrap();
        let coal = registry.item_id("minecraft:coal").unwrap();

        let mut blast = BlockEntity::for_block_state(
            8,
            63,
            8,
            "minecraft:blast_furnace[facing=north,lit=false]",
        )
        .expect("blast furnace");
        blast.set_furnace_state(
            &FurnaceState {
                input: ItemStack::new(raw_iron, 1),
                fuel: ItemStack::new(coal, 1),
                ..FurnaceState::default()
            },
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, blast);

        let mut smoker = BlockEntity::for_block_state(
            9,
            63,
            8,
            "minecraft:smoker[facing=north,lit=false]",
        )
        .expect("smoker");
        smoker.set_furnace_state(
            &FurnaceState {
                input: ItemStack::new(beef, 1),
                fuel: ItemStack::new(coal, 1),
                ..FurnaceState::default()
            },
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, smoker);

        let mut furnace = BlockEntity::furnace(10, 63, 8, None);
        furnace.set_furnace_state(
            &FurnaceState {
                input: ItemStack::new(raw_iron, 1),
                fuel: ItemStack::new(coal, 1),
                ..FurnaceState::default()
            },
            registry,
        );
        let _ = world.set_block_entity(OVERWORLD, furnace);

        for tick in 1..=100 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            world
                .block_entity(OVERWORLD, 8, 63, 8)
                .unwrap()
                .furnace_state(registry)
                .output
                .item,
            iron_ingot
        );
        assert_eq!(
            world
                .block_entity(OVERWORLD, 9, 63, 8)
                .unwrap()
                .furnace_state(registry)
                .output
                .item,
            cooked_beef
        );
        let control = world
            .block_entity(OVERWORLD, 10, 63, 8)
            .unwrap()
            .furnace_state(registry);
        assert!(control.output.is_empty());
        assert_eq!(control.cook_time, 100);

        for tick in 101..=200 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            world
                .block_entity(OVERWORLD, 10, 63, 8)
                .unwrap()
                .furnace_state(registry)
                .output
                .item,
            iron_ingot
        );
    }

    #[test]
    fn redstone_lever_propagates_through_wire_to_lamp() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(616);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");
        let power = |x: i32| -> u8 {
            let id = world.get_block(x, 64, 8).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.get("power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        let lit = |x: i32| -> bool {
            let id = world.get_block(x, 64, 8).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.get("lit") == Some(&"true")
        };

        world.set_block(8, 64, 8, state("minecraft:lever[face=floor,facing=north,powered=false]"));
        for x in 9..=11 {
            world.set_block(x, 64, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
        }
        world.set_block(12, 64, 8, state("minecraft:redstone_lamp[lit=false]"));

        let toggled = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(
            toggled
                .iter()
                .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
                .count(),
            1
        );
        assert_eq!(
            r.block_state_name(world.get_block(8, 64, 8).unwrap()),
            Some("minecraft:lever[face=floor,facing=north,powered=true]")
        );
        world.on_tick_for(&alice, 1);
        assert_eq!((power(9), power(10), power(11)), (15, 14, 13));
        assert!(lit(12));

        // 关闭拉杆后信号归零、红石灯熄灭。
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 2));
        world.on_tick_for(&alice, 2);
        assert_eq!((power(9), power(10), power(11)), (0, 0, 0));
        assert!(!lit(12));
    }

    #[test]
    fn redstone_button_auto_releases_and_plate_activates_lamp() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(617);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");

        world.set_block(8, 64, 8, state("minecraft:stone_button[face=floor,facing=north,powered=false]"));
        world.set_block(8, 65, 8, state("minecraft:redstone_lamp[lit=false]"));
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        assert_eq!(
            r.block_state_name(world.get_block(8, 64, 8).unwrap()),
            Some("minecraft:stone_button[face=floor,facing=north,powered=true]")
        );
        for tick in 1..=10 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            r.block_state_name(world.get_block(8, 64, 8).unwrap()),
            Some("minecraft:stone_button[face=floor,facing=north,powered=false]")
        );

        // 压力板：玩家踩上后通电并点亮相邻红石灯（脚下方块为 y=63）。
        world.set_block(8, 63, 8, state("minecraft:stone_pressure_plate[powered=false]"));
        world.set_block(9, 63, 8, state("minecraft:redstone_lamp[lit=false]"));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(
            r.block_state_name(world.get_block(8, 63, 8).unwrap()),
            Some("minecraft:stone_pressure_plate[powered=true]")
        );
        for tick in 11..=12 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            r.block_state_name(world.get_block(9, 63, 8).unwrap()),
            Some("minecraft:redstone_lamp[lit=true]")
        );
        // 玩家离开后压力板复位并熄灭红石灯。
        world.handle_inbound_for(&alice, &move_player(24.5, 64.0, 8.5, true));
        assert_eq!(
            r.block_state_name(world.get_block(8, 63, 8).unwrap()),
            Some("minecraft:stone_pressure_plate[powered=false]")
        );
        for tick in 13..=14 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            r.block_state_name(world.get_block(9, 63, 8).unwrap()),
            Some("minecraft:redstone_lamp[lit=false]")
        );
    }

    #[test]
    fn redstone_torch_inverts_adjacent_power_and_feeds_wire() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(618);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");

        world.set_block(8, 64, 8, state("minecraft:stone"));
        world.set_block(8, 65, 8, state("minecraft:redstone_torch[lit=true]"));
        world.set_block(9, 65, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
        world.set_block(9, 66, 8, state("minecraft:stone"));
        world.set_block(8, 65, 9, state("minecraft:lever[face=wall,facing=north,powered=false]"));
        world.on_tick_for(&alice, 1);
        let wire_power = || -> u8 {
            let id = world.get_block(9, 65, 8).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.get("power").and_then(|v| v.parse().ok()).unwrap_or(0)
        };
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=true]")
        );
        let torch_signal = redstone::strong_signal(
            r.block_state_name(world.get_block_in(OVERWORLD, 8, 65, 8).unwrap())
                .unwrap(),
        );
        assert_eq!(torch_signal, 15);
        assert_eq!(
            wire_power(),
            15,
            "lit redstone torch powers adjacent wire; wire={:?}",
            r.block_state_name(world.get_block(9, 65, 8).unwrap())
        );

        // 打开相邻拉杆 → 火把熄灭（反相）→ 红石粉失电。
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 65, 9), 1, 1));
        world.on_tick_for(&alice, 2);
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=false]")
        );
        assert_eq!(wire_power(), 0);

        // 关闭拉杆 → 火把重新点亮并恢复供电。
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 65, 9), 1, 2));
        world.on_tick_for(&alice, 3);
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=true]")
        );
        assert_eq!(wire_power(), 15);
    }

    #[test]
    fn redstone_repeater_delays_and_powered_door_opens() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(619);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");
        let props_at = |x: i32, y: i32, z: i32| -> HashMap<&'static str, String> {
            let id = world.get_block(x, y, z).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.into_iter().map(|(k, v)| (k, v.to_string())).collect()
        };

        world.set_block(8, 64, 8, state("minecraft:lever[face=floor,facing=north,powered=false]"));
        world.set_block(9, 64, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
        world.set_block(10, 64, 8, state("minecraft:repeater[delay=2,facing=east,locked=false,powered=false]"));
        world.set_block(11, 64, 8, state("minecraft:redstone_wire[east=up,north=up,power=0,south=up,west=up]"));
        world.set_block(12, 64, 8, state("minecraft:redstone_lamp[lit=false]"));
        world.set_block(8, 65, 8, state("minecraft:iron_door[facing=north,half=lower,hinge=left,open=false,powered=false]"));

        world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        world.on_tick_for(&alice, 1);
        assert_eq!(props_at(9, 64, 8).get("power").map(String::as_str), Some("15"));
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("false"));
        assert_eq!(props_at(11, 64, 8).get("power").map(String::as_str), Some("0"));
        assert_eq!(props_at(8, 65, 8).get("opened").map(String::as_str), None);
        assert_eq!(props_at(8, 65, 8).get("open").map(String::as_str), Some("true"));
        assert_eq!(props_at(8, 65, 8).get("powered").map(String::as_str), Some("true"));

        world.on_tick_for(&alice, 2);
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("false"));
        world.on_tick_for(&alice, 3);
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("true"));
        world.on_tick_for(&alice, 4);
        assert_eq!(props_at(11, 64, 8).get("power").map(String::as_str), Some("15"));
        assert_eq!(props_at(12, 64, 8).get("lit").map(String::as_str), Some("true"));
    }

    #[test]
    fn async_persist_flushes_dirty_chunks_and_survives_reload() {
        let _guard = TEST_LOCK.lock().unwrap();
        let save = std::env::temp_dir().join(format!(
            "qexed-async-persist-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&save);
        let world = test_world_with_save(save.clone());
        let alice = Uuid::from_u128(630);
        world.spawn_frames_for(&alice, "Alice");
        let stone = world.registry().block_state_id("minecraft:stone").unwrap();
        world.set_block(8, 64, 8, stone);

        let flushed = world.flush_dirty_chunks();
        assert!(
            save.join("region").join("r.0.0.mca").exists(),
            "flushed={flushed} dirty={} region_dir={:?}",
            world.dirty_chunk_count(),
            save.join("region")
        );
        assert_eq!(world.flush_dirty_chunks(), 0, "no duplicate writes after flush");
        world.on_exit(&alice);
        assert_eq!(world.dirty_chunk_count(), 0);

        let reloaded = test_world_with_save(save.clone());
        for shard in &reloaded.chunks {
            shard.lock().unwrap().clear();
        }
        reloaded.spawn_frames_for(&alice, "Alice");
        assert_eq!(reloaded.get_block(8, 64, 8), Some(stone));
        let _ = std::fs::remove_dir_all(&save);
    }

    #[test]
    fn water_spreads_horizontally_and_drains_without_source() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(621);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let stone = r.block_state_id("minecraft:stone").unwrap();
        let water0 = r.block_state_id("minecraft:water[level=0]").unwrap();
        let air = u32::from(AIR_STATE_ID);

        world.set_block(8, 63, 8, stone);
        world.set_block(8, 64, 8, water0);
        let frames = world.on_tick_for(&alice, 5);
        assert!(
            frames
                .iter()
                .any(|(name, _)| *name == PACKET_BLOCK_UPDATE)
        );
        assert_eq!(world.get_block(8, 64, 8), Some(water0));
        assert_eq!(world.get_block(9, 64, 8), r.block_state_id("minecraft:water[level=1]"));
        assert_eq!(world.get_block(8, 63, 8), Some(stone));

        // 移除源方块后，流动方块在无上游支撑时消散为空气。
        world.set_block(8, 64, 8, air);
        world.on_tick_for(&alice, 10);
        assert_eq!(world.get_block(9, 64, 8), Some(air));
    }

    #[test]
    fn random_tick_grows_sampled_crops_once_per_tick() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(620);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let wheat0 = r.block_state_id("minecraft:wheat[age=0]").unwrap();

        // 找到首个有随机刻命中的 tick 与采样点。
        let mut target = None;
        for tick in 1..=32_u64 {
            for (index, (x, y, z)) in
                random_ticks::sample_positions(tick, 0, 0, world.seed, 3).into_iter().enumerate()
            {
                let roll = random_ticks::pseudo_rand(
                    tick ^ ((x as u64) << 32) ^ ((z as u64) << 16) ^ (index as u64) ^ (world.seed as u64),
                );
                if (roll & 3) == 0 {
                    target = Some((tick, x, y, z));
                    break;
                }
            }
            if target.is_some() {
                break;
            }
        }
        let (tick, x, y, z) = target.expect("a sampled crop growth within 32 ticks");
        world.set_block(x, y, z, wheat0);
        let frames = world.on_tick_for(&alice, tick);
        assert!(
            frames
                .iter()
                .any(|(name, _)| *name == PACKET_BLOCK_UPDATE)
        );
        assert_eq!(
            r.block_state_name(world.get_block(x, y, z).unwrap()),
            Some("minecraft:wheat[age=1]")
        );
        // 同一 tick 不重复推进。
        world.on_tick_for(&alice, tick);
        assert_eq!(
            r.block_state_name(world.get_block(x, y, z).unwrap()),
            Some("minecraft:wheat[age=1]")
        );

        // 直接催熟到成熟后不再变化。
        let ripe = r.block_state_id("minecraft:wheat[age=7]").unwrap();
        world.set_block(x, y, z, ripe);
        assert!(!world.grow_crop_at(OVERWORLD, x, y, z));
        assert_eq!(world.get_block(x, y, z), Some(ripe));
    }

    #[test]
    fn rules_commands_and_gameplay_effects() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(611);
        let bob = Uuid::from_u128(612);
        let op = Uuid::from_u128(613);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));

        // 权限门禁：非 OP 不能修改规则。
        let denied = world.execute_command_for(&alice, "difficulty hard");
        assert!(system_texts(&denied).join("\n").contains("权限"));
        assert_eq!(world.rules_snapshot().difficulty_name(), "normal");

        // 难度查询/设置/非法值。
        let query = world.execute_command_for(&op, "difficulty");
        assert!(system_texts(&query).join("\n").contains("normal"));
        let set = world.execute_command_for(&op, "difficulty hard");
        assert!(system_texts(&set).join("\n").contains("hard"));
        assert_eq!(world.rules_snapshot().difficulty_name(), "hard");
        let bad = world.execute_command_for(&op, "difficulty nightmare");
        assert!(system_texts(&bad).join("\n").contains("无效难度"));
        assert!(world.set_difficulty("nightmare").is_err());

        // gamerule 设置/查询/列表/未知规则。
        let set = world.execute_command_for(&op, "gamerule naturalRegeneration false");
        assert!(system_texts(&set).join("\n").contains("false"));
        assert!(!world.rules_snapshot().natural_regeneration);
        let query = world.execute_command_for(&op, "gamerule naturalRegeneration");
        assert!(system_texts(&query).join("\n").contains("false"));
        let list = world.execute_command_for(&op, "gamerule");
        let list_text = system_texts(&list).join("\n");
        assert!(
            list_text.contains("keepInventory"),
            "gamerule list output: {list_text:?}"
        );
        assert!(list_text.contains("randomTickSpeed = 3"));
        let speed = world.execute_command_for(&op, "gamerule randomTickSpeed 6");
        assert!(system_texts(&speed).join("\n").contains("6"));
        assert_eq!(world.rules_snapshot().random_tick_speed, 6);
        let bad_speed = world.execute_command_for(&op, "gamerule randomTickSpeed true");
        assert!(system_texts(&bad_speed).join("\n").contains("需要整数值"));
        let query_speed = world.execute_command_for(&op, "gamerule randomTickSpeed");
        assert!(system_texts(&query_speed).join("\n").contains("6"));
        let unknown = world.execute_command_for(&op, "gamerule bogus true");
        assert!(system_texts(&unknown).join("\n").contains("未知游戏规则"));

        // fallDamage=false 时落地不掉血；开启后正常计算摔落伤害。
        world.execute_command_for(&op, "gamerule fallDamage false");
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
            session.survival.food = 20;
        }
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            20.0
        );
        world.execute_command_for(&op, "gamerule fallDamage true");
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert!(world.session_snapshot(&alice).unwrap().survival.health < 20.0);

        // naturalRegeneration=false 不回血；开启后 80 tick 回复 1 点。
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.health = 10.0;
            session.survival.food = 20;
            session.survival.regen_ticks = 0;
            session.survival.fall_start_y = None;
        }
        for tick in 1..=90 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            10.0
        );
        world.execute_command_for(&op, "gamerule naturalRegeneration true");
        for tick in 91..=190 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            world.session_snapshot(&alice).unwrap().survival.health,
            11.0
        );

        // doDaylightCycle=false 时时间冻结（仍下发 set_time）。
        world.execute_command_for(&op, "gamerule doDaylightCycle false");
        world.world_time.store(1000, Ordering::Relaxed);
        let frozen = world.on_tick_for(&op, 25);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 1000);
        assert!(frozen.iter().any(|(name, _)| *name == PACKET_SET_TIME));
        world.execute_command_for(&op, "gamerule doDaylightCycle true");
        let advanced = world.on_tick_for(&op, 50);
        assert_eq!(world.world_time.load(Ordering::Relaxed), 1020);
        assert!(advanced.iter().any(|(name, _)| *name == PACKET_SET_TIME));

        // keepInventory=false 死亡清空背包；true 时保留。
        let apple = world.registry.item_id("minecraft:apple").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.health = 20.0;
            session.survival.dead = false;
            session.death_notified = false;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(apple, 2));
        }
        let _ = world.execute_command_for(&alice, "kill");
        assert!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .all(ItemStack::is_empty)
        );
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&bob).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
            session.survival.dead = false;
            session.death_notified = false;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(apple, 2));
        }
        world.execute_command_for(&op, "gamerule keepInventory true");
        let _ = world.execute_command_for(&bob, "kill");
        let bob_session = world.session_snapshot(&bob).unwrap();
        assert!(
            bob_session
                .inventory
                .slots
                .iter()
                .any(|stack| stack.item == apple && stack.count == 2)
        );
    }

    #[test]
    fn enchant_command_applies_component_to_selected_item() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(631);
        world.spawn_frames_for(&alice, "Alice");
        assert!(world.set_operator_for(Some(alice), "Alice", true));
        let sword = world.registry().item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(sword, 1));
        }
        let reply = world.execute_command_for(&alice, "enchant sharpness 9");
        assert!(
            reply
                .iter()
                .any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
        );
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.get(snapshot.inventory.selected_index());
        assert_eq!(stack.enchantments.len(), 1);
        assert_eq!(stack.enchantments[0].id, "sharpness");
        assert_eq!(stack.enchantments[0].level, 5);

        let denied = world.execute_command_for(&alice, "enchant fortune 3");
        assert!(system_texts(&denied).join("\n").contains("无法将"));
        assert_eq!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .get(snapshot.inventory.selected_index())
                .enchantments
                .len(),
            1
        );

        let _ = world.execute_command_for(&alice, "enchant unbreaking 3");
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.get(snapshot.inventory.selected_index());
        assert_eq!(stack.enchantments.len(), 2);
    }

    #[test]
    fn effect_commands_apply_periodic_effects_and_expire() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(624);
        let op = Uuid::from_u128(625);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));
        assert!(world.set_operator_for(Some(alice), "Alice", true));
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 10.0;
            session.survival.food = 20;
        }

        let applied = world.execute_command_for(&op, "effect give Alice regeneration 10 1");
        assert!(
            applied
                .iter()
                .any(|(name, _)| *name == PACKET_SYSTEM_CHAT)
        );
        assert_eq!(world.effect_snapshot(&alice).len(), 1);
        assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 200);
        let first_tick = world.on_tick_for(&alice, 1);
        assert!(
            first_tick
                .iter()
                .any(|(name, _)| *name == PACKET_UPDATE_MOB_EFFECT)
        );
        for tick in 2..=25 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 11.0);
        assert_eq!(world.effect_snapshot(&alice)[0].remaining_ticks, 175);

        // 力量提升攻击伤害，清除后恢复默认。
        world.execute_command_for(&op, "effect give Alice strength 10 0");
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 1.5);
        let cleared = world.execute_command_for(&alice, "effect clear");
        assert!(
            cleared
                .iter()
                .any(|(name, _)| *name == PACKET_REMOVE_MOB_EFFECT)
        );
        assert!(world.effect_snapshot(&alice).is_empty());
        assert_eq!(world.session_snapshot(&alice).unwrap().attack_damage, 1.0);

        // 瞬间治疗立即回血，不进入活跃效果表。
        world.execute_command_for(&op, "effect give Alice instant_health 0 2");
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
        assert!(world.effect_snapshot(&alice).is_empty());

        // 效果到期发送 remove_mob_effect。
        let applied = world.apply_effect(&alice, 0, 0, 3);
        assert_eq!(
            applied
                .iter()
                .filter(|(name, _)| *name == PACKET_UPDATE_MOB_EFFECT)
                .count(),
            1
        );
        let mut expired = Vec::new();
        for tick in 26..=28 {
            expired.extend(world.tick_effects_for(&alice, tick));
        }
        assert_eq!(
            expired
                .iter()
                .filter(|(name, _)| *name == PACKET_REMOVE_MOB_EFFECT)
                .count(),
            1
        );
        assert!(world.effect_snapshot(&alice).is_empty());
    }

    #[test]
    fn difficulty_scales_fall_damage_and_disables_starvation_in_peaceful() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(622);
        let op = Uuid::from_u128(623);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.survival.health = 20.0;
            session.survival.food = 20;
            session.survival.fall_start_y = None;
        }

        // 和平模式：摔落与饥饿不造成伤害。
        world.execute_command_for(&op, "difficulty peaceful");
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.survival.food = 0;
            session.survival.saturation = 0.0;
        }
        for tick in 1..=90 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);

        // 简单模式：摔落伤害按 0.5 倍缩放（16 格落差 → 13 点 × 0.5 = 6.5）。
        world.execute_command_for(&op, "difficulty easy");
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 13.5);

        // 困难模式：摔落伤害按 1.5 倍缩放（至少 1 点）。
        world.execute_command_for(&op, "difficulty hard");
        {
            let mut players = world.players.lock().unwrap();
            players.get_mut(&alice).unwrap().survival.health = 20.0;
        }
        world.handle_inbound_for(&alice, &move_player(8.5, 80.0, 8.5, false));
        world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 0.5);
    }

    #[test]
    fn tool_wear_on_mining_and_attack_breaks_at_durability_limit() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(609);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let pickaxe = registry
            .item_id("minecraft:diamond_pickaxe")
            .expect("diamond pickaxe");
        let dirt_state = registry.block_state_id("minecraft:dirt").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(pickaxe, 1));
        }

        world.set_block_in(OVERWORLD, 8, 64, 8, dirt_state);
        let mut frames = Vec::new();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let _ = world.apply_break(&alice, session, 8, 64, 8, dirt_state, &mut frames);
            assert_eq!(
                session
                    .inventory
                    .get(session.inventory.selected_index())
                    .damage,
                Some(1)
            );
        }
        assert!(
            frames
                .iter()
                .any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
        );

        // 达到耐久上限后工具损坏并从槽位移除。
        world.set_block_in(OVERWORLD, 8, 64, 8, dirt_state);
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            let mut stack = session.inventory.get(slot);
            stack.damage = Some(1560);
            session.inventory.set(slot, stack);
            let mut frames = Vec::new();
            let _ = world.apply_break(&alice, session, 8, 64, 8, dirt_state, &mut frames);
            assert!(session.inventory.get(slot).is_empty());
        }

        // 攻击实体同样消耗主手工具耐久。
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(pickaxe, 1));
        }
        let mut body = Vec::new();
        write_varint(&mut body, 99);
        let reply = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &body));
        assert!(
            reply
                .iter()
                .any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
        );
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(
            snapshot
                .inventory
                .get(snapshot.inventory.selected_index())
                .damage,
            Some(1)
        );
    }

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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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
            let mut players = world.players.lock().unwrap();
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

    fn player_action(action: i32, pos: (i32, i32, i32), sequence: i32) -> BytesMut {
        let mut body = Vec::new();
        write_varint(&mut body, action);
        body.extend_from_slice(&pack_block_pos(pos.0, pos.1, pos.2).to_be_bytes());
        body.push(1);
        write_varint(&mut body, sequence);
        inbound(SERVERBOUND_PLAYER_ACTION, &body)
    }

    fn edit_region(
        id: &str,
        dimension: &str,
        min: (i32, i32, i32),
        max: (i32, i32, i32),
        allow_player_break: bool,
        allow_player_place: bool,
        allow_plugin_write: bool,
    ) -> EditRegion {
        EditRegion {
            id: id.into(),
            dimension: dimension.into(),
            min_x: min.0,
            max_x: max.0,
            min_y: min.1,
            max_y: max.1,
            min_z: min.2,
            max_z: max.2,
            allow_player_break,
            allow_player_place,
            allow_plugin_write,
            runtime_only: true,
        }
    }

    fn block_update_state(payload: &[u8]) -> u32 {
        let mut pos = 8;
        read_varint(payload, &mut pos).unwrap() as u32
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

    fn make_survival_with_empty_inventory(world: &Arc<PlayWorld>, uuid: &Uuid) {
        let _ = world.set_game_mode_for(uuid, GameMode::Survival);
        let mut players = world.players.lock().unwrap();
        let session = players.get_mut(uuid).unwrap();
        let size = session.inventory.pairs().len();
        for slot in 0..size {
            session.inventory.set(slot, ItemStack::empty());
        }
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

    #[test]
    fn entity_and_player_meta_attributes_and_health_roundtrip() {
        use crate::player::{load_player_data, save_player_data};
        let _guard = TEST_LOCK.lock().unwrap();
        let deaths = Arc::new(StdMutex::new(Vec::<String>::new()));
        let record_deaths = deaths.clone();
        external_bridge::install_test_handler(move |event| match event {
            ExternalEvent::PlayerDeath { player, .. } => {
                record_deaths.lock().unwrap().push(player.username.clone());
                vec![ExternalAction::SystemMessage("death-hook".into())]
            }
            _ => Vec::new(),
        });
        let world = PlayWorld::with_save_dir(CoreSdk::default(), 0, Some(std::env::temp_dir().join(
            format!("qexed_p03_world_{}", std::process::id()),
        )));
        let alice = Uuid::from_u128(340);
        world.spawn_frames_for(&alice, "Alice");

        let upsert = world.apply_external_actions(
            &alice,
            vec![ExternalAction::EntityUpsert {
                key: "boss_goblin".into(),
                dimension: OVERWORLD.into(),
                entity_type: "minecraft:zombie".into(),
                x: 10.5,
                y: 64.0,
                z: 10.5,
                yaw: 0.0,
                pitch: 0.0,
                display_name: "Goblin".into(),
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
        let uuid_str = Uuid::from_bytes(world.entities.lock().unwrap()["boss_goblin"].uuid).to_string();

        let frames = world.apply_external_actions(
            &alice,
            vec![
                action_from_json(
                    r#"{"SetEntityMeta":{"entity_uuid":"boss_goblin","namespace":"entity_level","key":"entity_level","value":{"Int":7}}}"#,
                ),
                action_from_json(&format!(
                    r#"{{"SetEntityMeta":{{"entity_uuid":"{uuid_str}","namespace":"qexed","key":"display","value":{{"String":"哥布林"}}}}}}"#
                )),
                ExternalAction::SetEntityAttributes {
                    entity_uuid: "boss_goblin".into(),
                    max_health: Some(100.0),
                    health: None,
                    attack_damage: Some(12.5),
                    armor: Some(4.0),
                    heal_to_max: false,
                    keep_health_ratio: true,
                },
                ExternalAction::SetHealth {
                    entity_uuid: "boss_goblin".into(),
                    player_uuid: String::new(),
                    health: 60.0,
                },
            ],
        );
        {
            let entities = world.entities.lock().unwrap();
            let record = &entities["boss_goblin"];
            assert_eq!(record.health, 60.0);
            assert_eq!(record.max_health, 100.0);
            assert_eq!(record.attack_damage, 12.5);
            assert_eq!(record.armor, 4.0);
            assert_eq!(
                record.meta.get("entity_level:entity_level"),
                Some(&serde_json::json!({"Int": 7}))
            );
            assert_eq!(
                record.meta.get("qexed:display"),
                Some(&serde_json::json!({"String": "哥布林"}))
            );
        }
        let health_frames: Vec<_> = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_SET_ENTITY_DATA)
            .collect();
        assert_eq!(health_frames.len(), 2);
        assert_eq!(health_frames[0].1, entity_health_payload(entity_id, 100.0));
        assert_eq!(health_frames[1].1, entity_health_payload(entity_id, 60.0));

        let killed = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetHealth {
                entity_uuid: "boss_goblin".into(),
                player_uuid: String::new(),
                health: 0.0,
            }],
        );
        assert!(world.entities.lock().unwrap().is_empty());
        assert_eq!(killed.len(), 1);
        assert_eq!(killed[0].0, PACKET_REMOVE_ENTITIES);
        assert_eq!(killed[0].1, remove_entities_payload(&[entity_id]));

        // 玩家命名空间 KV + 属性 + 生命同步，并写入存档再重载恢复。
        let player_frames = world.apply_external_actions(
            &alice,
            vec![
                action_from_json(
                    r#"{"SetPlayerMeta":{"player_uuid":"","namespace":"entity_level","key":"entity_level","value":{"Int":9}}}"#,
                ),
                action_from_json(
                    r#"{"SetPlayerMeta":{"player_uuid":"","namespace":"qexed","key":"temp","value":{"String":"drop"}}}"#,
                ),
                ExternalAction::SetPlayerMeta {
                    player_uuid: String::new(),
                    namespace: "qexed".into(),
                    key: "temp".into(),
                    value: None,
                },
                ExternalAction::SetPlayerAttributes {
                    player_uuid: String::new(),
                    max_health: Some(50.0),
                    attack_damage: Some(6.0),
                    health: Some(42.0),
                    keep_health_ratio: false,
                },
            ],
        );
        assert!(player_frames
            .iter()
            .any(|(name, payload)| *name == PACKET_SET_HEALTH
                && *payload == set_health_payload_values(42.0, 20, 5.0)));
        {
            let session = world.session_snapshot(&alice).unwrap();
            assert_eq!(session.survival.max_health, 50.0);
            assert_eq!(session.survival.health, 42.0);
            assert_eq!(session.attack_damage, 6.0);
            assert_eq!(session.meta.len(), 1);
            assert_eq!(
                session.meta.get("entity_level:entity_level"),
                Some(&serde_json::json!({"Int": 9}))
            );
        }
        let dir = world.save_dir().unwrap().to_path_buf();
        save_player_data(&dir, &alice, world.registry(), &world.session_snapshot(&alice).unwrap())
            .unwrap();
        let mut restored = crate::player::PlayerSession::new("Alice", world.registry());
        assert!(load_player_data(&dir, &alice, world.registry(), &mut restored));
        assert_eq!(restored.survival.max_health, 50.0);
        assert_eq!(restored.survival.health, 42.0);
        assert_eq!(restored.attack_damage, 6.0);
        assert_eq!(
            restored.meta.get("entity_level:entity_level"),
            Some(&serde_json::json!({"Int": 9}))
        );

        let dead = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetHealth {
                entity_uuid: String::new(),
                player_uuid: String::new(),
                health: 0.0,
            }],
        );
        assert!(dead.iter().any(|(name, _)| *name == PACKET_PLAYER_COMBAT_KILL));
        assert_eq!(*deaths.lock().unwrap(), vec!["Alice".to_string()]);
        external_bridge::clear_test_handler();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn give_item_applies_extensions_and_title_actionbar_frames() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::clear_test_handler();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(350);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);

        let give = action_from_json(
            r#"{"GiveItem":{"item":"minecraft:diamond_sword","count":1,
                "name":"万魂幡","lore":["第一行","第二行"],
                "enchantments":[{"id":"minecraft:sharpness","level":5}],
                "custom_model_data":1234,"damage":7}}"#,
        );
        let frames = world.apply_external_actions(&alice, vec![give]);
        let content = frames
            .iter()
            .find(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT)
            .map(|(_, payload)| payload.as_slice())
            .unwrap();
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.get(0);
        let stack_payload = set_cursor_item_payload(&stack);
        assert!(
            stack_payload.windows(4).any(|w| w == [5, 0, 3, 7]),
            "payload={:02x?}",
            stack_payload
        );
        assert!(content
            .windows(stack_payload.len())
            .any(|w| w == stack_payload.as_slice()));
        let snapshot = world.session_snapshot(&alice).unwrap();
        let stack = snapshot.inventory.get(0);
        assert_eq!(stack.item, world.registry.item_id("minecraft:diamond_sword").unwrap());
        assert_eq!(stack.name, "万魂幡");
        assert_eq!(stack.lore, vec!["第一行", "第二行"]);
        assert_eq!(stack.enchantments.len(), 1);
        assert_eq!(stack.enchantments[0].id, "minecraft:sharpness");
        assert_eq!(stack.enchantments[0].level, 5);
        assert_eq!(stack.custom_model_data, Some(1234));
        assert_eq!(stack.damage, Some(7));

        let legacy_title = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetTitle("Legend".into())],
        );
        assert_eq!(frame_count(&legacy_title, PACKET_SYSTEM_CHAT), 0);
        assert_eq!(frame_count(&legacy_title, PACKET_SET_TITLE_TEXT), 1);
        assert_eq!(frame_count(&legacy_title, PACKET_SET_TITLES_ANIMATION), 1);
        assert_eq!(
            legacy_title
                .iter()
                .find(|(name, _)| *name == PACKET_SET_TITLE_TEXT)
                .unwrap()
                .1,
            set_title_text_payload("Legend")
        );

        let full_title = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetTitleFull {
                title: "Boss".into(),
                subtitle: "Phase 2".into(),
                fade_in: 5,
                stay: 40,
                fade_out: 10,
                clear: true,
            }],
        );
        let names: Vec<_> = full_title.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec![
                PACKET_CLEAR_TITLES,
                PACKET_SET_TITLES_ANIMATION,
                PACKET_SET_SUBTITLE_TEXT,
                PACKET_SET_TITLE_TEXT,
            ]
        );
        assert_eq!(
            full_title[1].1,
            set_titles_animation_payload(5, 40, 10)
        );
        assert_eq!(full_title[2].1, set_subtitle_text_payload("Phase 2"));
        assert_eq!(full_title[3].1, set_title_text_payload("Boss"));

        let actionbar = world.apply_external_actions(
            &alice,
            vec![ExternalAction::SetActionBar {
                text: "HP 30/50".into(),
            }],
        );
        assert_eq!(actionbar.len(), 1);
        assert_eq!(actionbar[0].0, PACKET_SET_ACTION_BAR_TEXT);
        assert_eq!(actionbar[0].1, set_action_bar_text_payload("HP 30/50"));
    }

    #[test]
    fn weather_command_broadcasts_level_events_and_syncs_joiners() {
        use crate::weather::{EVENT_BEGIN_RAIN, EVENT_BEGIN_THUNDER, EVENT_END_RAIN, EVENT_END_THUNDER};
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(700);
        let bob = Uuid::from_u128(701);
        let op = Uuid::from_u128(702);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        world.spawn_frames_for(&op, "Operator");
        assert!(world.set_operator_for(Some(op), "Operator", true));

        let denied = world.execute_command_for(&alice, "weather rain 30");
        assert!(system_texts(&denied).join("\n").contains("权限"));
        assert!(world.weather_frames_for().is_empty());

        let rain = world.execute_command_for(&op, "weather rain 30");
        assert_eq!(frame_count(&rain, PACKET_LEVEL_EVENT), 1);
        assert_eq!(
            rain.iter()
                .find(|(name, _)| *name == PACKET_LEVEL_EVENT)
                .unwrap()
                .1,
            level_event_payload(EVENT_BEGIN_RAIN, (0, 0, 0), 0, true)
        );
        // 其他在线玩家通过广播队列收到同一事件。
        let bob_tick = world.on_tick_for(&bob, 1);
        assert_eq!(frame_count(&bob_tick, PACKET_LEVEL_EVENT), 1);
        // 新入服玩家同步当前天气。
        let carol = Uuid::from_u128(703);
        let join = world.spawn_frames_for(&carol, "Carol");
        assert_eq!(frame_count(&join, PACKET_LEVEL_EVENT), 1);
        assert_eq!(
            join.iter()
                .find(|(name, _)| *name == PACKET_LEVEL_EVENT)
                .unwrap()
                .1,
            level_event_payload(EVENT_BEGIN_RAIN, (0, 0, 0), 0, true)
        );

        // Rain -> Thunder 只补发 begin thunder。
        let thunder = world.execute_command_for(&op, "weather thunder 5");
        assert_eq!(frame_count(&thunder, PACKET_LEVEL_EVENT), 1);
        assert_eq!(
            thunder[0].1,
            level_event_payload(EVENT_BEGIN_THUNDER, (0, 0, 0), 0, true)
        );

        // 30 秒（600 tick）后自动结束天气，发送 end thunder + end rain。
        let mut last_events = ReplyFrames::new();
        for tick in 2..=602 {
            let frames = world.tick_weather_for(&op, tick);
            let events: ReplyFrames = frames
                .into_iter()
                .filter(|(name, _)| *name == PACKET_LEVEL_EVENT)
                .collect();
            if !events.is_empty() {
                last_events = events;
            }
        }
        assert_eq!(last_events.len(), 2);
        assert_eq!(last_events[0].1, level_event_payload(EVENT_END_THUNDER, (0, 0, 0), 0, true));
        assert_eq!(last_events[1].1, level_event_payload(EVENT_END_RAIN, (0, 0, 0), 0, true));
        assert!(world.weather_frames_for().is_empty());
    }

    #[test]
    fn folia_region_partition_parallel_writes_and_chunk_shards() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let empty = u32::from(AIR_STATE_ID);
        // 预生成跨多个 Folia 区域与缓存分片的区块，并行从不同区域写入。
        std::thread::scope(|scope| {
            for rx in 0..2 {
                for rz in 0..2 {
                    let world = world.clone();
                    scope.spawn(move || {
                        let cx = rx * region::REGION_CHUNKS;
                        let cz = rz * region::REGION_CHUNKS;
                        world.insert_chunk(
                            OVERWORLD,
                            cx,
                            cz,
                            ChunkData::void(cx, cz, world.registry()),
                        );
                        let x = cx * 16 + 3;
                        let z = cz * 16 + 5;
                        assert_eq!(world.set_block_in(OVERWORLD, x, 60, z, stone), Some(empty));
                        assert_eq!(world.get_block_in(OVERWORLD, x, 60, z), Some(stone));
                    });
                }
            }
        });
        for rx in 0..2 {
            for rz in 0..2 {
                let x = rx * region::REGION_CHUNKS * 16 + 3;
                let z = rz * region::REGION_CHUNKS * 16 + 5;
                assert_eq!(world.get_block_in(OVERWORLD, x, 60, z), Some(stone));
            }
        }
        // 同一区域内并发写同一坐标：区域所有权锁保证写时复制无数据竞争。
        std::thread::scope(|scope| {
            for _ in 0..4 {
                let world = world.clone();
                scope.spawn(move || {
                    let _ = world.set_block_in(OVERWORLD, 8, 61, 8, stone);
                });
            }
        });
        assert_eq!(world.get_block_in(OVERWORLD, 8, 61, 8), Some(stone));
    }

    #[test]
    fn natural_mobs_spawn_and_drop_loot_when_attacked() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(740);
        world.spawn_frames_for(&alice, "Alice");
        let grass = world
            .registry
            .block_state_id("minecraft:grass_block[snowy=false]")
            .unwrap();
        for cx in -2..=2 {
            for cz in -2..=2 {
                let sy = world.spawn_y_in(OVERWORLD, cx * 16 + 8, cz * 16 + 8);
                for lx in 0..16 {
                    for lz in 0..16 {
                        world.set_block_in(
                            OVERWORLD,
                            cx * 16 + lx,
                            sy - 1,
                            cz * 16 + lz,
                            grass,
                        );
                    }
                }
            }
        }
        let frames = world.tick_natural_spawns_for(&alice, spawning::SPAWN_INTERVAL_TICKS);
        let add_frames: ReplyFrames = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_ADD_ENTITY)
            .cloned()
            .collect();
        assert!(!add_frames.is_empty(), "expected natural mob add_entity frames");
        let mobs = world.natural_mobs.snapshot_all();
        assert!(!mobs.is_empty());
        let target = mobs[0].clone();
        assert!(spawning::is_natural_mob(target.entity_type));
        assert!(target.health > 0.0);

        // 高伤害武器（钻石剑）一击击杀，掉落物入背包。
        let sword = world.registry.item_id("minecraft:diamond_sword").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            let mut stack = ItemStack::new(sword, 1);
            stack.damage = Some(0);
            session.inventory.set(0, stack);
            session.inventory.selected = 0;
        }
        let mut attack_body = Vec::new();
        write_varint(&mut attack_body, target.entity_id);
        let attack = inbound(SERVERBOUND_ATTACK, &attack_body);
        let attack_frames = world.handle_inbound_for(&alice, &attack);
        assert!(attack_frames
            .iter()
            .any(|(name, _)| *name == PACKET_REMOVE_ENTITIES));
        assert!(world.natural_mobs.get(OVERWORLD, target.entity_id).is_none());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.inventory.slots.iter().any(|s| !s.is_empty()));
    }

    #[test]
    fn flint_and_steel_ignites_tnt_fuse_and_explodes_surrounding_blocks() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(800);
        world.spawn_frames_for(&alice, "Alice");
        let tnt = world
            .registry
            .block_state_id("minecraft:tnt[unstable=false]")
            .unwrap();
        let unstable = world
            .registry
            .block_state_id(explosions::TNT_UNSTABLE_STATE)
            .unwrap();
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let flint = world
            .registry
            .item_id("minecraft:flint_and_steel")
            .unwrap();
        for x in 4..=12 {
            for z in 4..=12 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        world.set_block_in(OVERWORLD, 8, 64, 8, tnt);
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory.set(0, ItemStack::new(flint, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 13.5);
        }
        let resp = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 9));
        assert!(resp.iter().any(|(n, _)| *n == PACKET_BLOCK_UPDATE));
        let names: Vec<&str> = resp.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            world.get_block_in(OVERWORLD, 8, 64, 8),
            Some(unstable),
            "frames={names:?} fuses={}",
            world.tnt_fuses.lock().unwrap().len()
        );
        assert_eq!(world.tnt_fuses.lock().unwrap().len(), 1);
        let mut detonated = false;
        for tick in 1..=explosions::FUSE_TICKS {
            let frames = world.tick_tnt_fuses_for(&alice, tick);
            if !frames.is_empty() {
                detonated = true;
                break;
            }
        }
        assert!(detonated);
        assert!(world.tnt_fuses.lock().unwrap().is_empty());
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(AIR_STATE_ID as u32));
        assert_eq!(world.get_block_in(OVERWORLD, 9, 63, 8), Some(AIR_STATE_ID as u32));
        assert_eq!(world.get_block_in(OVERWORLD, 5, 63, 5), Some(stone));
    }

    #[test]
    fn mob_kill_spawns_xp_orb_that_grants_experience_on_pickup() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(790);
        world.spawn_frames_for(&alice, "Alice");
        let sword = world.registry.item_id("minecraft:diamond_sword").unwrap();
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
            health: 6.0,
            max_health: 10.0,
            bucket: 0,
        });
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory.set(0, ItemStack::new(sword, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 8.5);
        }
        let mut body = Vec::new();
        write_varint(&mut body, id);
        let kill = world.handle_inbound_for(&alice, &inbound(SERVERBOUND_ATTACK, &body));
        let names: Vec<&str> = kill.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            frame_count(&kill, PACKET_ADD_ENTITY),
            1,
            "frames={names:?} mobs={} orbs={} bridge={}",
            world.natural_mobs.snapshot_all().len(),
            world.xp_orbs.snapshot().len(),
            external_bridge::has_sink()
        );
        assert_eq!(world.xp_orbs.snapshot().len(), 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().xp_total, 0);
        let mut picked = false;
        for tick in 1..=30 {
            let frames = world.tick_xp_orbs_for(&alice, tick);
            if frames
                .iter()
                .any(|(name, _)| *name == PACKET_SET_EXPERIENCE)
            {
                picked = true;
                break;
            }
        }
        assert!(picked, "xp orb should grant experience");
        assert!(world.xp_orbs.snapshot().is_empty());
        assert!(world.session_snapshot(&alice).unwrap().xp_total > 0);
    }

    #[test]
    fn bow_projectile_damages_natural_mob_on_impact() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(780);
        world.spawn_frames_for(&alice, "Alice");
        let bow = world.registry.item_id("minecraft:bow").unwrap();
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory.set(0, ItemStack::new(bow, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 12.5);
            session.yaw = 0.0;
            session.pitch = 0.0;
        }
        let id = world.natural_mobs.allocate_id();
        world.natural_mobs.insert(spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_ZOMBIE,
            hostile: true,
            x: 8.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 20.0,
            max_health: 20.0,
            bucket: 0,
        });
        let fired = world.handle_inbound_for(&alice, &use_item(0, 7));
        let names: Vec<&str> = fired.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            frame_count(&fired, PACKET_ADD_ENTITY),
            1,
            "frames={names:?} projectiles={}",
            world.projectiles.snapshot().len()
        );
        assert_eq!(world.projectiles.snapshot().len(), 1);
        let mut hit = false;
        for tick in 1..=8 {
            let frames = world.tick_projectiles_for(&alice, tick);
            if frames
                .iter()
                .any(|(name, _)| *name == PACKET_SET_ENTITY_DATA)
            {
                hit = true;
                break;
            }
        }
        assert!(hit, "arrow should hit the zombie");
        assert_eq!(world.natural_mobs.get(OVERWORLD, id).unwrap().health, 14.0);
        assert!(world.projectiles.snapshot().is_empty());
    }

    #[test]
    fn summon_command_spawns_official_mob_with_op_gate() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(770);
        let op = Uuid::from_u128(771);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&op, "Op");
        assert!(world.set_operator_for(Some(op), "Op", true));
        assert!(system_texts(&world.execute_command_for(&alice, "summon zombie 8 64 8"))
            .join("\n")
            .contains("权限"));
        let frames = world.execute_command_for(&op, "summon zombie 8 64 8");
        assert_eq!(frame_count(&frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&frames, PACKET_SET_ENTITY_DATA), 1);
        let mobs = world.natural_mobs.snapshot_all();
        assert_eq!(mobs.len(), 1);
        assert_eq!(mobs[0].entity_type, spawning::ENTITY_ZOMBIE);
        assert!(mobs[0].hostile);
        assert_eq!(mobs[0].max_health, 20.0);
        assert!(system_texts(&world.execute_command_for(&op, "summon bogus 8 64 8"))
            .join("\n")
            .contains("未知生物"));
    }

    #[test]
    fn natural_mob_ai_chases_players_and_burns_in_daylight() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(750);
        world.spawn_frames_for(&alice, "Alice");
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 8..=11 {
            for z in 7..=9 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        let id = world.natural_mobs.allocate_id();
        let zombie = spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_ZOMBIE,
            hostile: true,
            x: 10.5,
            y: 64.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 20.0,
            max_health: 20.0,
            bucket: region_tick_bucket(OVERWORLD, 0, 0),
        };
        world.natural_mobs.insert(zombie);
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (8.5, 64.0, 8.5);
            session.survival.health = 20.0;
        }
        let frames = world.tick_natural_mob_ai_for(&alice, 20, None);
        let frame_names: Vec<&str> = frames.iter().map(|(name, _)| *name).collect();
        assert!(
            frames
                .iter()
                .any(|(name, _)| *name == PACKET_TELEPORT_ENTITY),
            "frames={frame_names:?} mob={:?}",
            world.natural_mobs.get(OVERWORLD, id)
        );
        let moved = world.natural_mobs.get(OVERWORLD, id).unwrap();
        assert!(moved.x < 10.5, "zombie should move toward player");
        // 紧贴玩家时造成近战伤害。
        let mut close = world.natural_mobs.remove(OVERWORLD, id).unwrap();
        close.x = 9.0;
        world.natural_mobs.insert(close);
        let hit = world.tick_natural_mob_ai_for(&alice, 40, None);
        assert!(hit.iter().any(|(name, _)| *name == PACKET_SET_HEALTH));
        assert!(world.session_snapshot(&alice).unwrap().survival.health < 20.0);
        // 白天露天灼烧：20 次 AI tick（400 tick）后僵尸被 sunlight 烧死。
        world.rules_snapshot();
        for i in 1..=22 {
            world.tick_natural_mob_ai_for(&alice, 40 + i * 20, None);
        }
        assert!(world.natural_mobs.get(OVERWORLD, id).is_none());
    }

    #[test]
    fn dropped_items_fall_and_pick_up_after_delay() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(760);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 7..=10 {
            for z in 7..=10 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.inventory.set(0, ItemStack::new(stone, 3));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 8.5);
            session.yaw = 0.0;
        }
        let drop_frames = world.handle_inbound_for(&alice, &player_action(5, (0, 0, 0), 1));
        assert_eq!(frame_count(&drop_frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&drop_frames, PACKET_SET_ENTITY_DATA), 1);
        assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots[0].count, 2);
        assert_eq!(world.dropped_items.snapshot().len(), 1);

        // 等待冷却并推进重力，掉落物停在地面后被玩家拾取回背包。
        let mut picked = false;
        for tick in 1..=40 {
            let frames = world.tick_dropped_items_for(&alice, tick);
            if frames
                .iter()
                .any(|(name, _)| *name == PACKET_REMOVE_ENTITIES)
            {
                picked = true;
                break;
            }
        }
        assert!(picked, "dropped item should be picked up");
        assert!(world.dropped_items.snapshot().is_empty());
        assert_eq!(world.session_snapshot(&alice).unwrap().inventory.slots[0].count, 3);
    }

    #[test]
    fn climbing_ladder_cancels_fall_damage() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(820);
        world.spawn_frames_for(&alice, "Alice");
        let ladder = world
            .registry
            .block_state_id("minecraft:ladder[facing=north,waterlogged=false]")
            .unwrap_or_else(|| {
                world
                    .registry
                    .block_state_id("minecraft:ladder[facing=south,waterlogged=false]")
                    .unwrap()
            });
        world.set_block_in(OVERWORLD, 8, 64, 7, ladder);
        world.set_block_in(OVERWORLD, 8, 65, 7, ladder);
        {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (8.5, 70.0, 8.5);
            session.survival.fall_start_y = Some(70.0);
        }
        let frames = world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, false));
        assert!(
            !frames
                .iter()
                .any(|(name, _)| *name == PACKET_SET_HEALTH),
            "ladder climb should not apply fall damage"
        );
        assert_eq!(world.session_snapshot(&alice).unwrap().survival.health, 20.0);
    }

    #[test]
    fn right_click_toggles_door_trapdoor_and_fence_gate_open_state() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(810);
        world.spawn_frames_for(&alice, "Alice");
        for (name, expected) in [
            (
                "minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=true]",
                "minecraft:oak_door[facing=north,half=upper,hinge=left,open=true,powered=true]",
            ),
            (
                "minecraft:oak_trapdoor[facing=north,half=top,open=false,powered=true,waterlogged=true]",
                "minecraft:oak_trapdoor[facing=north,half=top,open=true,powered=true,waterlogged=true]",
            ),
            (
                "minecraft:oak_fence_gate[facing=north,in_wall=true,open=false,powered=true]",
                "minecraft:oak_fence_gate[facing=north,in_wall=true,open=true,powered=true]",
            ),
        ] {
            let closed = world.registry.block_state_id(name).unwrap();
            let opened = world.registry.block_state_id(expected).unwrap();
            world.set_block_in(OVERWORLD, 8, 64, 8, closed);
            let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 11));
            assert!(frames
                .iter()
                .any(|(id, payload)| *id == PACKET_BLOCK_UPDATE && payload == &block_update_payload((8, 64, 8), opened)));
            assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(opened));
        }
    }

    #[test]
    fn player_join_only_sends_entities_within_tracking_range() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        for i in 0..20_u128 {
            let uuid = Uuid::from_u128(900 + i);
            world.spawn_frames_for(&uuid, &format!("P{i}"));
        }
        // 把前 18 名玩家移到 32 区块之外（超出 4 区块追踪范围）。
        for i in 0..18_u128 {
            let uuid = Uuid::from_u128(900 + i);
            world.update_center_for(&uuid, 20 + i as i32, 0);
        }
        let newcomer = Uuid::from_u128(999);
        let frames = world.spawn_frames_for(&newcomer, "New");
        let add_count = frame_count(&frames, PACKET_ADD_ENTITY);
        assert_eq!(add_count, 2, "only 2 nearby players should be sent");
    }

    #[test]
    fn folia_tick_slot_assignment_covers_all_region_buckets() {
        for count in [1_usize, 2, 4, 8, 16, 32] {
            let mut slots = HashMap::new();
            let uuids: Vec<Uuid> = (0..count)
                .map(|i| Uuid::from_u128(900 + i as u128))
                .collect();
            for uuid in &uuids {
                claim_player_slot(&mut slots, uuid);
            }
            assert_eq!(slots.len(), count.min(TICK_BUCKETS));
            let mut covered = HashSet::new();
            for uuid in &uuids {
                covered.extend(owned_tick_buckets(&slots, uuid));
            }
            assert_eq!(
                covered.len(),
                TICK_BUCKETS,
                "count={count} covered={}",
                covered.len()
            );
        }
    }

    #[test]
    fn buckets_place_and_collect_fluids_and_flint_ignites_fire() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(710);
        world.spawn_frames_for(&alice, "Alice");
        let water_bucket = world.registry.item_id("minecraft:water_bucket").unwrap();
        let empty_bucket = world.registry.item_id("minecraft:bucket").unwrap();
        let flint = world.registry.item_id("minecraft:flint_and_steel").unwrap();
        let water = world.registry.block_state_id("minecraft:water[level=0]").unwrap();
        let planks = world.registry.block_state_id("minecraft:oak_planks").unwrap();
        let fire = world
            .registry
            .block_state_id(crate::tools::FIRE_STATE)
            .unwrap();
        world.set_block_in(OVERWORLD, 8, 63, 8, planks);

        let select = |world: &PlayWorld, item: u32| {
            let mut players = world.players.lock().unwrap();
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            let mut stack = ItemStack::empty();
            stack.item = item;
            stack.count = 1;
            session.inventory.set(0, stack);
            session.inventory.selected = 0;
        };
        select(&world, water_bucket);
        let placed = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 100));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(water));
        assert_eq!(frame_count(&placed, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(frame_count(&placed, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.slots[0].item,
            empty_bucket
        );

        // 空桶右键水源：收集为空气并返还水桶。
        select(&world, empty_bucket);
        let collected = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 101));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(AIR_STATE_ID as u32));
        assert_eq!(frame_count(&collected, PACKET_BLOCK_UPDATE), 1);
        assert!(collected
            .iter()
            .any(|(name, payload)| *name == PACKET_BLOCK_CHANGED_ACK
                && payload == &block_changed_ack_payload(101)));
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.slots[0].item,
            water_bucket
        );

        // 打火石在可燃气方块上点火，生存消耗 1 点耐久。
        select(&world, flint);
        let ignited = world.handle_inbound_for(&alice, &use_item_on(0, (8, 63, 8), 1, 102));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(fire));
        assert_eq!(frame_count(&ignited, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(
            world.session_snapshot(&alice).unwrap().inventory.slots[0].damage,
            Some(1)
        );
    }

    #[test]
    fn fire_ages_spreads_and_extinguishes_in_rain() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(720);
        let op = Uuid::from_u128(721);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&op, "Op");
        assert!(world.set_operator_for(Some(op), "Op", true));
        let planks = world.registry.block_state_id("minecraft:oak_planks").unwrap();
        let fire0 = world
            .registry
            .block_state_id(crate::tools::FIRE_STATE)
            .unwrap();
        for x in 8..=10 {
            world.set_block_in(OVERWORLD, x, 63, 8, planks);
        }
        world.set_block_in(OVERWORLD, 8, 64, 8, fire0);
        assert!(world
            .fires
            .lock()
            .unwrap()
            .contains(&(OVERWORLD.to_string(), 8, 64, 8)));

        let mut advanced = false;
        for tick in 20..=400 {
            let frames = world.tick_fires_for(&alice, tick);
            if !frames.is_empty() {
                advanced = true;
                break;
            }
        }
        assert!(advanced, "fire should age or spread over ticks");

        // 下雨时露天火焰熄灭并从活跃集合移除。
        world.set_weather_for(&op, crate::weather::Weather::Rain, Some(10_000));
        for tick in 401..=460 {
            world.tick_fires_for(&alice, tick);
        }
        assert!(world.fires.lock().unwrap().is_empty());
    }
