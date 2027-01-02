//! PlayWorld 宿主行为单元测试分片 b（从原 `tests_host` 原样迁移）。

use super::*;
use super::breaking::{SERVER_TICK_DURATION, dig_complete, required_dig_ticks};
use crate::player::BREAK_EARLY_TOLERANCE;
use crate::codec::{PACKET_OPEN_SCREEN, pack_block_pos, write_varint};
use crate::registry::AIR_STATE_ID;
use super::tests_common::*;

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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
            .players.lock_shard(&alice)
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
            let mut players = world.players.lock_shard(&alice);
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
        // 26.4.1 `Blocks.STONE_BUTTON`：20 tick（1s）后释放，第 10 tick 仍按下。
        for tick in 1..=19 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            r.block_state_name(world.get_block(8, 64, 8).unwrap()),
            Some("minecraft:stone_button[face=floor,facing=north,powered=true]")
        );
        world.on_tick_for(&alice, 20);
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
        world.set_block(7, 64, 8, state("minecraft:lever[face=wall,facing=east,powered=false]"));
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

        // 打开附着在石块侧面的拉杆 → 石块强充能 → 火把在 2 游戏刻后熄灭（反相）→ 红石粉失电。
        // 26.4.1 `RedstoneTorchBlock.neighborChanged`（186–210）只调度 `scheduleTick(..., 2)`；
        // 原测试在同 tick（tick=2）断言熄灭与字节码冲突，故按 2 tick 延迟改为 tick=3 生效。
        world.handle_inbound_for(&alice, &use_item_on(0, (7, 64, 8), 1, 1));
        world.on_tick_for(&alice, 2);
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=true]")
        );
        world.on_tick_for(&alice, 3);
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=false]")
        );
        assert_eq!(wire_power(), 0);

        // 关闭拉杆 → 同样经 2 tick 计划刻后火把重新点亮并恢复供电（tick=5）。
        world.handle_inbound_for(&alice, &use_item_on(0, (7, 64, 8), 1, 2));
        world.on_tick_for(&alice, 4);
        assert_eq!(
            r.block_state_name(world.get_block(8, 65, 8).unwrap()),
            Some("minecraft:redstone_torch[lit=false]")
        );
        world.on_tick_for(&alice, 5);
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
        world.set_block(10, 64, 8, state("minecraft:repeater[delay=2,facing=west,locked=false,powered=false]"));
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

        // 26.4.1 `RepeaterBlock.getDelay` = `DELAY * 2` = 4 游戏刻；
        // 拉杆在 world_tick=1 触发，计划刻到期于 tick=5，下游红石粉在 tick=6 得电。
        // 原测试在 tick=3 断言导通固化了「档位×1 tick」错误，与字节码冲突。
        for tick in 2..=4 {
            world.on_tick_for(&alice, tick);
            assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("false"));
        }
        world.on_tick_for(&alice, 5);
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("true"));
        world.on_tick_for(&alice, 6);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&bob);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(pickaxe, 1));
        }

        world.set_block_in(OVERWORLD, 8, 64, 8, dirt_state);
        let mut frames = Vec::new();
        // `set_block_in` 会触发邻域支撑刷新并重入 players 分片锁，
        // 因此必须通过 apply_break_unlocked 在锁外执行破坏第一阶段。
        let _ = world.apply_break_unlocked(&alice, OVERWORLD, 8, 64, 8, dirt_state, &mut frames);
        {
            let players = world.players.lock_shard(&alice);
            let session = players.get(&alice).unwrap();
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
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            let mut stack = session.inventory.get(slot);
            stack.damage = Some(1560);
            session.inventory.set(slot, stack);
        }
        let mut frames = Vec::new();
        let _ = world.apply_break_unlocked(&alice, OVERWORLD, 8, 64, 8, dirt_state, &mut frames);
        {
            let players = world.players.lock_shard(&alice);
            let session = players.get(&alice).unwrap();
            let slot = session.inventory.selected_index();
            assert!(session.inventory.get(slot).is_empty());
        }

        // 攻击实体同样消耗主手工具耐久。
        {
            let mut players = world.players.lock_shard(&alice);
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
    fn survival_mining_uses_vanilla_tick_rates_and_creative_breaks_instantly() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::clear_test_handler();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(641);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        let registry = Registry::get();
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);

        // 徒手挖石头：原版硬度 1.5 × 1.5 = 2.25s，按 25 TPS（40ms/tick）向上取整为 57 tick。
        assert_eq!(required_dig_ticks(1.5, None, None), 57);
        world.set_block_in(OVERWORLD, 8, 64, 8, stone).unwrap();
        let start = world.handle_inbound_for(&alice, &player_action(0, (8, 64, 8), 1));
        assert_eq!(frame_count(&start, PACKET_BLOCK_CHANGED_ACK), 1);
        assert_eq!(frame_count(&start, PACKET_BLOCK_UPDATE), 0);
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert_eq!(dig.position, (8, 64, 8));
        assert_eq!(
            dig.required,
            SERVER_TICK_DURATION * 57 + BREAK_EARLY_TOLERANCE
        );
        // 1~2 tick 内松开左键不能挖掉石头。
        let early = world.handle_inbound_for(&alice, &player_action(3, (8, 64, 8), 2));
        assert_eq!(frame_count(&early, PACKET_BLOCK_UPDATE), 0);
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone));

        // 石镐（速度 4.0）：15 tick = 600ms，同样不会一两帧瞬时破坏。
        let pickaxe = registry.item_id("minecraft:stone_pickaxe").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            let slot = session.inventory.selected_index();
            session.inventory.set(slot, ItemStack::new(pickaxe, 1));
        }
        assert_eq!(required_dig_ticks(1.5, Some(4.0), None), 15);
        let start = world.handle_inbound_for(&alice, &player_action(0, (8, 64, 8), 3));
        assert_eq!(frame_count(&start, PACKET_BLOCK_UPDATE), 0);
        let dig = world.session_snapshot(&alice).unwrap().pending_dig.unwrap();
        assert_eq!(
            dig.required,
            SERVER_TICK_DURATION * 15 + BREAK_EARLY_TOLERANCE
        );
        assert!(!dig_complete(&dig, dig.started + Duration::from_millis(560)));
        assert!(dig_complete(&dig, dig.started + Duration::from_millis(600)));
        let early = world.handle_inbound_for(&alice, &player_action(3, (8, 64, 8), 4));
        assert_eq!(frame_count(&early, PACKET_BLOCK_UPDATE), 0);
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(stone));

        // 达到 15 tick（600ms）后由 tick 自然推进完成挖掘（重新按住左键）。
        let _ = world.handle_inbound_for(&alice, &player_action(0, (8, 64, 8), 5));
        std::thread::sleep(Duration::from_millis(620));
        let frames = world.on_tick_for(&alice, 1);
        assert!(frame_count(&frames, PACKET_BLOCK_UPDATE) >= 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(air));
        assert!(world.session_snapshot(&alice).unwrap().pending_dig.is_none());

        // 创造模式仍瞬时破坏。
        let _ = world.set_game_mode_for(&alice, GameMode::Creative);
        world.set_block_in(OVERWORLD, 8, 64, 8, stone).unwrap();
        let creative = world.handle_inbound_for(&alice, &player_action(0, (8, 64, 8), 6));
        assert_eq!(frame_count(&creative, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(air));
    }

    #[test]
    fn survival_block_break_spawns_physical_drop_with_pickup_cooldown() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::clear_test_handler();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(642);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        let registry = Registry::get();
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        let dirt = registry.block_state_id("minecraft:dirt").unwrap();
        let dirt_item = registry.item_id("minecraft:dirt").unwrap();
        for x in 7..=9 {
            for z in 7..=9 {
                world.set_block_in(OVERWORLD, x, 63, z, stone).unwrap();
            }
        }
        world.set_block_in(OVERWORLD, 8, 64, 8, dirt).unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.position = (8.5, 64.0, 8.5);
        }

        let mut frames = Vec::new();
        let outcome = world
            .apply_break_unlocked(&alice, OVERWORLD, 8, 64, 8, dirt, &mut frames)
            .expect("break outcome");
        world.finish_break(&alice, outcome, &mut frames);

        // 掉落物实体帧（ADD_ENTITY + SET_ENTITY_DATA），冷却前不直接进背包。
        assert_eq!(frame_count(&frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&frames, PACKET_SET_ENTITY_DATA), 1);
        assert_eq!(frame_count(&frames, PACKET_CONTAINER_SET_CONTENT), 0);
        assert_eq!(
            world.get_block_in(OVERWORLD, 8, 64, 8),
            Some(u32::from(AIR_STATE_ID))
        );
        let snapshot = world.dropped_items.snapshot();
        assert_eq!(snapshot.len(), 1);
        let drop = &snapshot[0];
        assert_eq!(drop.stack.item, dirt_item);
        assert_eq!(drop.stack.count, 1);
        assert_eq!(drop.age_ticks, 0);
        assert!(!drop.on_ground);
        assert!(
            (drop.x - 8.5).abs() <= 0.1
                && (drop.y - 64.5).abs() <= 0.1
                && (drop.z - 8.5).abs() <= 0.1
        );
        assert_eq!(drop.uuid, DropStore::stable_uuid(drop.entity_id));
        assert_eq!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .pairs()
                .into_iter()
                .filter(|(id, _)| *id != 0)
                .count(),
            0
        );

        for tick in 1..drops::PICKUP_DELAY_TICKS {
            let tick_frames = world.tick_dropped_items_for(&alice, tick);
            assert_eq!(frame_count(&tick_frames, PACKET_REMOVE_ENTITIES), 0);
            assert_eq!(world.dropped_items.snapshot().len(), 1);
            assert_eq!(
                world
                    .session_snapshot(&alice)
                    .unwrap()
                    .inventory
                    .pairs()
                    .into_iter()
                    .filter(|(id, _)| *id != 0)
                    .count(),
                0
            );
        }
        let mut picked = false;
        for tick in drops::PICKUP_DELAY_TICKS..=drops::PICKUP_DELAY_TICKS + 10 {
            let tick_frames = world.tick_dropped_items_for(&alice, tick);
            if frame_count(&tick_frames, PACKET_REMOVE_ENTITIES) == 1 {
                picked = true;
                break;
            }
        }
        assert!(picked, "block drop should be picked up after cooldown");
        assert!(world.dropped_items.snapshot().is_empty());
        assert_eq!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .pairs()
                .into_iter()
                .filter(|(id, _)| *id != 0)
                .collect::<Vec<_>>(),
            vec![(dirt_item, 1)]
        );
    }

    #[test]
    fn plugin_block_drops_result_spawns_resolved_physical_drop() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(643);
        world.spawn_frames_for(&alice, "Alice");
        make_survival_with_empty_inventory(&world, &alice);
        let registry = Registry::get();
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        let diamond = registry.item_id("minecraft:diamond").unwrap();
        external_bridge::install_test_handler(move |event| match event {
            ExternalEvent::BlockDrops { .. } => vec![ExternalAction::BlockDropsResult {
                cancel: true,
                items: vec![crate::external_bridge::BlockDropItem {
                    item_id: diamond as i32,
                    item_name: "minecraft:diamond".into(),
                    count: 3,
                }],
                break_positions: vec![],
            }],
            _ => Vec::new(),
        });
        world.set_block_in(OVERWORLD, 8, 64, 8, stone).unwrap();
        let mut frames = Vec::new();
        let outcome = world
            .apply_break_unlocked(&alice, OVERWORLD, 8, 64, 8, stone, &mut frames)
            .expect("break outcome");
        world.finish_break(&alice, outcome, &mut frames);
        external_bridge::clear_test_handler();

        assert_eq!(frame_count(&frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&frames, PACKET_SET_ENTITY_DATA), 1);
        let snapshot = world.dropped_items.snapshot();
        assert_eq!(snapshot.len(), 1);
        assert_eq!(snapshot[0].stack.item, diamond);
        assert_eq!(snapshot[0].stack.count, 3);
        assert_eq!(
            world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .pairs()
                .into_iter()
                .filter(|(id, _)| *id != 0)
                .count(),
            0
        );
    }

    #[test]
    fn vanilla_button_press_duration_stone_vs_wooden() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(650);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");
        let name_at = |x: i32| {
            r.block_state_name(world.get_block(x, 64, 8).unwrap())
                .unwrap()
                .to_string()
        };

        let buttons = [
            (8, "minecraft:stone_button[face=floor,facing=north,powered=false]", 20),
            (10, "minecraft:polished_blackstone_button[face=floor,facing=north,powered=false]", 20),
            (12, "minecraft:oak_button[face=floor,facing=north,powered=false]", 30),
            (14, "minecraft:spruce_button[face=floor,facing=north,powered=false]", 30),
        ];
        for (index, (x, base, _)) in buttons.iter().enumerate() {
            world.set_block(*x, 64, 8, state(base));
            let reply = world.handle_inbound_for(&alice, &use_item_on(0, (*x, 64, 8), 1, index as i32 + 1));
            assert_eq!(frame_count(&reply, PACKET_BLOCK_CHANGED_ACK), 1);
            assert!(name_at(*x).ends_with("powered=true]"), "pressed: {}", name_at(*x));
        }
        // 26.4.1 ButtonBlock.ticksToStayPressed：石质 20 tick，木质 30 tick。
        for tick in 1..=19 {
            world.on_tick_for(&alice, tick);
        }
        for &(x, _, release_tick) in &buttons {
            assert_eq!(release_tick, if x < 11 { 20 } else { 30 });
            assert!(
                name_at(x).ends_with("powered=true]"),
                "tick 19 button at {x} must still be pressed: {}",
                name_at(x)
            );
        }
        world.on_tick_for(&alice, 20);
        assert_eq!(name_at(8), "minecraft:stone_button[face=floor,facing=north,powered=false]");
        assert_eq!(
            name_at(10),
            "minecraft:polished_blackstone_button[face=floor,facing=north,powered=false]"
        );
        assert!(name_at(12).ends_with("powered=true]"));
        assert!(name_at(14).ends_with("powered=true]"));
        for tick in 21..=29 {
            world.on_tick_for(&alice, tick);
        }
        assert!(name_at(12).ends_with("powered=true]"));
        assert!(name_at(14).ends_with("powered=true]"));
        world.on_tick_for(&alice, 30);
        assert_eq!(name_at(12), "minecraft:oak_button[face=floor,facing=north,powered=false]");
        assert_eq!(
            name_at(14),
            "minecraft:spruce_button[face=floor,facing=north,powered=false]"
        );

        // 相对按下时刻计时：tick=35 按下石按钮 → tick=54 仍按下，tick=55 释放。
        world.on_tick_for(&alice, 35);
        world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 10));
        for tick in 36..=54 {
            world.on_tick_for(&alice, tick);
        }
        assert!(name_at(8).ends_with("powered=true]"));
        world.on_tick_for(&alice, 55);
        assert!(name_at(8).ends_with("powered=false]"));
    }

    #[test]
    fn repeater_locks_only_from_output_facing_side_diode() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(651);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");
        let props_at = |x: i32, y: i32, z: i32| -> HashMap<&'static str, String> {
            let id = world.get_block(x, y, z).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.into_iter().map(|(k, v)| (k, v.to_string())).collect()
        };

        world.set_block(9, 64, 8, state("minecraft:lever[face=floor,facing=north,powered=false]"));
        // 26.4.1 二极管 facing=输入侧，输出在反方向：facing=west → 从 (9,64,8) 取输入。
        world.set_block(10, 64, 8, state("minecraft:repeater[delay=1,facing=west,locked=false,powered=false]"));
        // 侧向二极管由 (10,64,6) 红石块供电且输出指向本中继器
        // （facing=north → 输入 north，输出 south 到 (10,64,8)）→ 锁定。
        world.set_block(10, 64, 6, state("minecraft:redstone_block"));
        world.set_block(10, 64, 7, state("minecraft:comparator[facing=north,mode=compare,powered=true]"));
        world.on_tick_for(&alice, 1);
        assert_eq!(props_at(10, 64, 8).get("locked").map(String::as_str), Some("true"));

        // 点亮后输入：锁定态保持 powered=false，且不随延迟到期变化。
        world.set_block(9, 64, 8, state("minecraft:lever[face=floor,facing=north,powered=true]"));
        assert_eq!(props_at(10, 64, 8).get("locked").map(String::as_str), Some("true"));
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("false"));
        for tick in 2..=6 {
            world.on_tick_for(&alice, tick);
            assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("false"));
        }

        // 侧向二极管输出背离本中继器（facing=south，输入来自本中继器）→ 不锁定。
        world.set_block(10, 64, 7, state("minecraft:comparator[facing=south,mode=compare,powered=true]"));
        world.on_tick_for(&alice, 7);
        assert_eq!(props_at(10, 64, 8).get("locked").map(String::as_str), Some("false"));
        world.on_tick_for(&alice, 8);
        world.on_tick_for(&alice, 9);
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("true"));

        // 输出中的侧向中继器（facing=north，由 (10,64,6) 强供）同样可锁定，并冻结当前 powered=true。
        world.set_block(
            10,
            64,
            7,
            state("minecraft:repeater[delay=1,facing=north,locked=false,powered=true]"),
        );
        world.on_tick_for(&alice, 10);
        assert_eq!(props_at(10, 64, 8).get("locked").map(String::as_str), Some("true"));
        for tick in 11..=14 {
            world.on_tick_for(&alice, tick);
            assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("true"));
        }
        // 侧向二极管熄灭/转向且后输入断开 → locked 清除，后输入复位生效。
        world.set_block(9, 64, 8, state("minecraft:lever[face=floor,facing=north,powered=false]"));
        world.set_block(
            10,
            64,
            7,
            state("minecraft:repeater[delay=1,facing=south,locked=false,powered=false]"),
        );
        world.on_tick_for(&alice, 15);
        assert_eq!(props_at(10, 64, 8).get("locked").map(String::as_str), Some("false"));
        world.on_tick_for(&alice, 16);
        world.on_tick_for(&alice, 17);
        assert_eq!(props_at(10, 64, 8).get("powered").map(String::as_str), Some("false"));
    }

    #[test]
    fn wall_fence_pane_connections_follow_vanilla_full_cube_predicate() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(652);
        world.spawn_frames_for(&alice, "Alice");
        let r = Registry::get();
        for cx in 2..=3 {
            let data = ChunkData::from_nbt(&air_chunk_nbt(cx, 0), r).unwrap();
            world.insert_chunk(OVERWORLD, cx, 0, data);
        }
        let state = |name: &str| r.block_state_id(name).expect("known block state");
        let props_at = |x: i32, y: i32, z: i32| -> HashMap<&'static str, String> {
            let id = world.get_block(x, y, z).unwrap();
            let (_, props) = redstone::parse_state_name(r.block_state_name(id).unwrap());
            props.into_iter().map(|(k, v)| (k, v.to_string())).collect()
        };
        let empty_wall = "minecraft:cobblestone_wall[east=none,north=none,south=none,up=false,waterlogged=false,west=none]";
        let wall_up = empty_wall.replace("up=false", "up=true");
        let empty_fence = "minecraft:oak_fence[east=false,north=false,south=false,waterlogged=false,west=false]";
        let empty_pane = "minecraft:glass_pane[east=false,north=false,south=false,waterlogged=false,west=false]";
        let empty_bars = "minecraft:iron_bars[east=false,north=false,south=false,waterlogged=false,west=false]";
        let empty_wire = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
        let empty_nether_fence = "minecraft:nether_brick_fence[east=false,north=false,south=false,waterlogged=false,west=false]";
        let empty_spruce_fence = "minecraft:spruce_fence[east=false,north=false,south=false,waterlogged=false,west=false]";
        let empty_white_pane = "minecraft:white_stained_glass_pane[east=false,north=false,south=false,waterlogged=false,west=false]";
        let straight_rail = "minecraft:rail[shape=north_south,waterlogged=false]";
        let bottom_stairs = "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]";
        let bottom_slab = "minecraft:oak_slab[type=bottom,waterlogged=false]";

        // 完整固体判定：花/火把/铁轨/地毯/床/楼梯/台阶/墙/栅栏均非完整方块。
        for non_full in [
            "minecraft:poppy",
            "minecraft:torch",
            straight_rail,
            "minecraft:white_carpet",
            "minecraft:white_bed[facing=north,occupied=false,part=foot]",
            bottom_stairs,
            bottom_slab,
            empty_wall,
            empty_fence,
            empty_pane,
            empty_wire,
        ] {
            assert!(!tools::is_full_cube_block(non_full), "non-full: {non_full}");
        }
        for full in [
            "minecraft:stone",
            "minecraft:glass",
            "minecraft:oak_planks",
            "minecraft:oak_leaves[distance=1,persistent=false,waterlogged=false]",
        ] {
            assert!(tools::is_full_cube_block(full), "full: {full}");
        }

        // 栅栏：连接完整固体与同类木栅栏，不连花/火把/铁轨/地毯/楼梯/台阶/墙/下界砖栅栏。
        world.set_block(20, 64, 8, state(empty_fence));
        for (nb, expected) in [
            ("minecraft:stone", "true"),
            ("minecraft:poppy", "false"),
            ("minecraft:torch", "false"),
            (straight_rail, "false"),
            ("minecraft:white_carpet", "false"),
            (bottom_stairs, "false"),
            (bottom_slab, "false"),
            (empty_wall, "false"),
            (empty_spruce_fence, "true"),
            (empty_nether_fence, "false"),
            ("minecraft:oak_fence_gate[facing=north,in_wall=false,open=false,powered=false]", "true"),
        ] {
            world.set_block(21, 64, 8, state(nb));
            assert_eq!(
                props_at(20, 64, 8).get("east").map(String::as_str),
                Some(expected),
                "oak_fence east with {nb}"
            );
        }
        // 下界砖栅栏只与下界砖栅栏相连，不与木栅栏相连。
        world.set_block(22, 64, 8, state(empty_nether_fence));
        world.set_block(23, 64, 8, state(empty_nether_fence));
        assert_eq!(props_at(22, 64, 8).get("east").map(String::as_str), Some("true"));
        world.set_block(23, 64, 8, state(empty_fence));
        assert_eq!(props_at(22, 64, 8).get("east").map(String::as_str), Some("false"));

        // 玻璃板/铁栏杆：连接同类玻璃板/染色玻璃板/铁栏杆/完整固体/墙，不连栅栏。
        world.set_block(30, 64, 8, state(empty_pane));
        for (nb, expected) in [
            (empty_bars, "true"),
            (empty_white_pane, "true"),
            ("minecraft:stone", "true"),
            (empty_wall, "true"),
            (empty_fence, "false"),
            ("minecraft:poppy", "false"),
            ("minecraft:torch", "false"),
        ] {
            world.set_block(31, 64, 8, state(nb));
            assert_eq!(
                props_at(30, 64, 8).get("east").map(String::as_str),
                Some(expected),
                "glass_pane east with {nb}"
            );
        }
        world.set_block(32, 64, 8, state(empty_bars));
        world.set_block(33, 64, 8, state(empty_pane));
        assert_eq!(props_at(32, 64, 8).get("east").map(String::as_str), Some("true"));

        // 墙：相邻墙 tall，完整固体 low，铁栏杆 tall，栅栏/花/火把/铁轨 none。
        world.set_block(8, 64, 8, state(empty_wall));
        for (nb, expected) in [
            (empty_fence, "none"),
            ("minecraft:poppy", "none"),
            ("minecraft:torch", "none"),
            (straight_rail, "none"),
            ("minecraft:white_carpet", "none"),
            (bottom_stairs, "none"),
            ("minecraft:stone", "low"),
            (empty_wall, "tall"),
            (empty_bars, "tall"),
        ] {
            world.set_block(9, 64, 8, state(nb));
            assert_eq!(
                props_at(8, 64, 8).get("east").map(String::as_str),
                Some(expected),
                "wall east with {nb}"
            );
        }
        // 直线墙（东西 tall、南北 none）默认无中心柱；改为东西 low 后上方覆盖物使 up=true。
        world.set_block(7, 64, 8, state(empty_wall));
        world.set_block(9, 64, 8, state(empty_wall));
        assert_eq!(props_at(8, 64, 8).get("east").map(String::as_str), Some("tall"));
        assert_eq!(props_at(8, 64, 8).get("west").map(String::as_str), Some("tall"));
        assert_eq!(props_at(8, 64, 8).get("up").map(String::as_str), Some("false"));
        world.set_block(7, 64, 8, state("minecraft:stone"));
        world.set_block(9, 64, 8, state("minecraft:stone"));
        assert_eq!(props_at(8, 64, 8).get("east").map(String::as_str), Some("low"));
        assert_eq!(props_at(8, 64, 8).get("west").map(String::as_str), Some("low"));
        assert_eq!(props_at(8, 64, 8).get("up").map(String::as_str), Some("false"));
        for above in [
            "minecraft:stone_pressure_plate[powered=false]",
            "minecraft:torch",
            empty_wire,
            "minecraft:white_wall_banner[facing=north]",
            "minecraft:oak_sign[rotation=0,waterlogged=false]",
            wall_up.as_str(),
        ] {
            world.set_block(8, 65, 8, state(above));
            assert_eq!(
                props_at(8, 64, 8).get("up").map(String::as_str),
                Some("true"),
                "wall up with above {above}"
            );
            world.set_block(8, 65, 8, u32::from(AIR_STATE_ID));
            assert_eq!(props_at(8, 64, 8).get("up").map(String::as_str), Some("false"));
        }

        // 红石粉连接仍由 wire_state_from_getter 独占，recomputed_connection_state 不得覆盖。
        let wire = state(empty_wire);
        world.set_block(40, 64, 8, wire);
        world.set_block(41, 64, 8, state("minecraft:stone"));
        for tick in 1..=6 {
            world.on_tick_for(&alice, tick);
        }
        assert_eq!(
            r.block_state_name(world.get_block(40, 64, 8).unwrap()),
            Some(empty_wire)
        );
        world.set_block(41, 65, 8, wire);
        world.set_block(40, 64, 8, state("minecraft:stone"));
        world.set_block(40, 64, 8, wire);
        world.on_tick_for(&alice, 7);
        let wire_name = r.block_state_name(world.get_block(40, 64, 8).unwrap()).unwrap();
        assert!(wire_name.contains("east=up"), "wire climbs onto upper wire: {wire_name}");
    }

    #[test]
    fn door_placement_support_facing_hinge_and_companion_break() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known block state");
        let air = u32::from(AIR_STATE_ID);
        let getter = |x: i32, y: i32, z: i32| -> Option<String> {
            world
                .get_block_in(OVERWORLD, x, y, z)
                .and_then(|id| r.block_state_name(id))
                .map(str::to_string)
        };
        let door = state("minecraft:oak_door[facing=north,half=lower,hinge=right,open=false,powered=false]");

        // 下方空气：拒绝放置（26.4.1 DoorBlock.canSurvive）。
        assert_eq!(tools::door_place_states(r, door, 180.0, (8, 64, 8), 8.2, 8.5, getter), None);
        world.set_block(8, 63, 8, state("minecraft:stone"));
        // yaw=180 → 玩家朝向 north（DoorBlock FACING = getHorizontalDirection()，无 getOpposite）；无相邻固体/门时按瞄准点平分决定铰链。
        let (lower, upper) = tools::door_place_states(r, door, 180.0, (8, 64, 8), 8.2, 8.5, getter)
            .expect("supported door places both halves");
        let lower_name = r.block_state_name(lower).unwrap();
        let upper_name = r.block_state_name(upper).unwrap();
        assert_eq!(
            lower_name,
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]"
        );
        assert_eq!(
            upper_name,
            "minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=false]"
        );
        // 瞄准点偏另一侧 → 铰链 right。
        let (lower_right, upper_right) =
            tools::door_place_states(r, door, 180.0, (8, 64, 8), 8.8, 8.5, getter).unwrap();
        let (_, lower_props) = redstone::parse_state_name(r.block_state_name(lower_right).unwrap());
        let (_, upper_props) = redstone::parse_state_name(r.block_state_name(upper_right).unwrap());
        assert_eq!(lower_props.get("hinge"), Some(&"right"));
        assert_eq!(upper_props.get("hinge"), Some(&"right"));

        // 相邻完整固体面数较多一侧为铰链：玩家朝 north 时 cw=east → 东侧固体得 right。
        world.set_block(9, 64, 8, state("minecraft:stone"));
        let (solid_lower, _) = tools::door_place_states(r, door, 180.0, (8, 64, 8), 8.2, 8.5, getter).unwrap();
        let (_, props) = redstone::parse_state_name(r.block_state_name(solid_lower).unwrap());
        assert_eq!(props.get("hinge"), Some(&"right"));
        world.set_block(9, 64, 8, air);
        world.set_block(7, 64, 8, state("minecraft:stone"));
        let (solid_lower, _) = tools::door_place_states(r, door, 180.0, (8, 64, 8), 8.8, 8.5, getter).unwrap();
        let (_, props) = redstone::parse_state_name(r.block_state_name(solid_lower).unwrap());
        assert_eq!(props.get("hinge"), Some(&"left"));
        world.set_block(7, 64, 8, air);

        // 双门：相邻同类门把手相接、铰链相对。
        world.set_block(8, 63, 8, state("minecraft:stone"));
        world.set_block(9, 63, 8, state("minecraft:stone"));
        let (first_lower, first_upper) =
            tools::door_place_states(r, door, 180.0, (8, 64, 8), 8.2, 8.5, getter).unwrap();
        world.set_block(8, 64, 8, first_lower);
        world.set_block(8, 65, 8, first_upper);
        let (second_lower, second_upper) =
            tools::door_place_states(r, door, 180.0, (9, 64, 8), 9.5, 8.5, getter).unwrap();
        let (_, first_props) = redstone::parse_state_name(r.block_state_name(first_lower).unwrap());
        let (_, second_props) = redstone::parse_state_name(r.block_state_name(second_lower).unwrap());
        assert_eq!(first_props.get("hinge"), Some(&"left"));
        assert_eq!(second_props.get("hinge"), Some(&"right"));
        world.set_block(9, 64, 8, second_lower);
        world.set_block(9, 65, 8, second_upper);

        // 破坏上半格连带移除下半格；破坏下半格连带移除上半格。
        world.set_block(8, 65, 8, air);
        assert_eq!(world.get_block(8, 64, 8), Some(air));
        assert_eq!(world.get_block(9, 64, 8), Some(second_lower));
        world.set_block(9, 64, 8, air);
        assert_eq!(world.get_block(9, 65, 8), Some(air));
    }

    #[test]
    fn respawn_and_switch_dimension_resend_only_entities_in_tracking_box() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::clear_test_handler();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9101);
        world.spawn_frames_for(&alice, "Alice");
        let dim = "qexed:xiangqi_lobby";

        let insert_npc = |key: &str, entity_dim: &str, x: f64, z: f64, entity_id: i32| {
            world.entities.lock().unwrap().insert(
                key.to_string(),
                EntityRecord {
                    entity_id,
                    uuid: [entity_id as u8; 16],
                    key: key.to_string(),
                    dimension: entity_dim.to_string(),
                    entity_type: "minecraft:villager".into(),
                    x,
                    y: 64.0,
                    z,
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
        // 新中心 (0,0)：chunk (0,0) 与边界 chunk (4,0) 在 4 区块追踪盒内；(5,0) 与异维度在盒外。
        insert_npc("near", dim, 8.5, 8.5, 0x4000_0001);
        insert_npc("edge", dim, 4.0 * 16.0 + 8.5, 8.5, 0x4000_0002);
        insert_npc("far", dim, 5.0 * 16.0 + 8.5, 8.5, 0x4000_0003);
        insert_npc("other_dim", OVERWORLD, 8.5, 8.5, 0x4000_0004);
        world.projectiles.insert(projectiles::Projectile::launch(
            0x7000_0001,
            alice,
            dim,
            projectiles::ProjectileKind::EnderPearl,
            8.5,
            64.0,
            8.5,
            0.0,
            0.0,
        ));
        world.projectiles.insert(projectiles::Projectile::launch(
            0x7000_0002,
            alice,
            dim,
            projectiles::ProjectileKind::EnderPearl,
            5.0 * 16.0 + 8.5,
            64.0,
            8.5,
            0.0,
            0.0,
        ));

        let add_ids = |frames: &ReplyFrames| -> Vec<i32> {
            frames
                .iter()
                .filter(|(name, _)| *name == PACKET_ADD_ENTITY)
                .map(|(_, payload)| first_varint(payload))
                .collect()
        };
        let switch = world.switch_dimension_for(&alice, dim);
        let ids = add_ids(&switch);
        assert_eq!(ids.len(), 3, "switch add_entity ids: {ids:?}");
        assert!(ids.contains(&0x4000_0001), "missing near entity: {ids:?}");
        assert!(ids.contains(&0x4000_0002), "missing boundary entity: {ids:?}");
        assert!(ids.contains(&0x7000_0001), "missing near projectile: {ids:?}");
        assert!(!ids.contains(&0x4000_0003), "out-of-range entity leaked: {ids:?}");
        assert!(!ids.contains(&0x4000_0004), "other dimension leaked: {ids:?}");
        assert!(!ids.contains(&0x7000_0002), "out-of-range projectile leaked: {ids:?}");

        // 重生补发遵循同一兴趣盒；把范围外实体移入边界后应重新可见。
        let respawn = world.spawn_frames_with(&alice, "Alice", false, false);
        assert_eq!(add_ids(&respawn), ids);
        world.entities.lock().unwrap().get_mut("far").unwrap().x = 4.0 * 16.0 + 8.5;
        let respawn = world.spawn_frames_with(&alice, "Alice", false, false);
        let ids = add_ids(&respawn);
        assert_eq!(ids.len(), 4, "respawn add_entity ids: {ids:?}");
        assert!(ids.contains(&0x4000_0003), "moved-in entity missing: {ids:?}");
        world.entities.lock().unwrap().remove("far");
        let respawn = world.spawn_frames_with(&alice, "Alice", false, false);
        assert_eq!(add_ids(&respawn).len(), 3);
        external_bridge::clear_test_handler();
    }

    #[test]
    fn spawn_y_in_matches_full_column_scan() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = PlayWorld::with_menus(CoreSdk::default(), 0, None, Menus::default());
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);
        // 区块构造与编辑均维护 WORLD_SURFACE 高度图，spawn_y_in 仍按 384 层扫描保证跨维度一致。
        for cx in -2..=2 {
            for cz in -2..=2 {
                world.insert_chunk(OVERWORLD, cx, cz, ChunkData::void(cx, cz, world.registry()));
            }
        }
        assert!(!world.chunk_arc(OVERWORLD, 0, 0).unwrap().heightmaps[1].is_empty());
        let scan = |world: &PlayWorld, dim: &str, x: i32, z: i32| -> i32 {
            let mut surface = MIN_Y + 1;
            for y in (MIN_Y..MIN_Y + 384).rev() {
                if world
                    .get_block_in(dim, x, y, z)
                    .is_some_and(|state| state != AIR_STATE_ID as u32)
                {
                    surface = y + 1;
                    break;
                }
            }
            surface
        };
        let mut seed = 0x9E37_79B9_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..1000 {
            let x = (next() % 80) as i32 - 32;
            let z = (next() % 80) as i32 - 32;
            let y = MIN_Y + (next() % 384) as i32;
            world.set_block_in(OVERWORLD, x, y, z, stone);
            let expected = scan(&world, OVERWORLD, x, z);
            assert_eq!(world.spawn_y_in(OVERWORLD, x, z), expected, "at ({x}, {z})");
        }
        for cx in -2..=2 {
            for cz in -2..=2 {
                for lx in [0, 7, 15] {
                    for lz in [0, 7, 15] {
                        let x = cx * 16 + lx;
                        let z = cz * 16 + lz;
                        assert_eq!(world.spawn_y_in(OVERWORLD, x, z), scan(&world, OVERWORLD, x, z));
                        assert_eq!(world.spawn_y_in("overworld", x, z), scan(&world, OVERWORLD, x, z));
                    }
                }
            }
        }
        // 清除顶部方块后高度图同步失效，仍与 384 层扫描一致。
        for x in -32_i32..48 {
            let z = (x * 7).rem_euclid(80) - 32;
            let expected = scan(&world, OVERWORLD, x, z);
            if expected > MIN_Y + 1 {
                world.set_block_in(OVERWORLD, x, expected - 1, z, air);
                assert_eq!(
                    world.spawn_y_in(OVERWORLD, x, z),
                    scan(&world, OVERWORLD, x, z),
                    "after clearing ({x}, {z})"
                );
            }
        }
        // 高度图缺失的旧 NBT 区块回退到 384 层扫描，结果仍一致。
        let fallback = test_world(Menus::default());
        assert!(fallback.chunk_arc(OVERWORLD, 0, 0).unwrap().heightmaps[1].is_empty());
        assert_eq!(fallback.spawn_y_in(OVERWORLD, 8, 8), scan(&fallback, OVERWORLD, 8, 8));
        assert_eq!(fallback.spawn_y_in("", 8, 8), MIN_Y + 1);
    }

    #[test]
    fn high_speed_center_update_fast_path_keeps_center_and_sent_consistent() {
        let _guard = TEST_LOCK.lock().unwrap();
        external_bridge::clear_test_handler();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(9102);
        // >32 在线进入异步流送模式，触发高速跳格快路径。
        for i in 0..33u128 {
            world.spawn_frames_for(&Uuid::from_u128(9200 + i), "Peer");
        }
        world.spawn_frames_for(&alice, "Alice");
        assert_eq!(world.session_snapshot(&alice).unwrap().center, (0, 0));

        let fast = world.handle_inbound_for(&alice, &move_player(200.5, 64.0, 200.5, true));
        assert_eq!(frame_count(&fast, PACKET_FORGET_LEVEL_CHUNK), 1);
        assert!(fast.iter().any(|(name, payload)| {
            *name == PACKET_FORGET_LEVEL_CHUNK && *payload == forget_level_chunk_payload(0, 0)
        }));
        assert!(fast.iter().any(|(name, payload)| {
            *name == PACKET_SET_CHUNK_CACHE_CENTER
                && *payload == set_chunk_cache_center_payload(12, 12)
        }));
        assert_eq!(frame_count(&fast, PACKET_LEVEL_CHUNK_WITH_LIGHT), 0);
        assert_eq!(frame_count(&fast, PACKET_CHUNK_BATCH_START), 0);
        assert_eq!(world.session_snapshot(&alice).unwrap().center, (12, 12));
        {
            let players = world.players.lock_shard(&alice);
            assert!(players.get(&alice).unwrap().sent.is_empty());
        }
        // 中心不变时无流送帧；高速跳回时重新下发缓存中心且无多余卸载帧。
        let same = world.handle_inbound_for(&alice, &move_player(205.5, 64.0, 200.5, true));
        assert_eq!(frame_count(&same, PACKET_SET_CHUNK_CACHE_CENTER), 0);
        let back = world.handle_inbound_for(&alice, &move_player(8.5, 64.0, 8.5, true));
        assert_eq!(frame_count(&back, PACKET_FORGET_LEVEL_CHUNK), 0);
        assert!(back.iter().any(|(name, payload)| {
            *name == PACKET_SET_CHUNK_CACHE_CENTER
                && *payload == set_chunk_cache_center_payload(0, 0)
        }));
        assert_eq!(world.session_snapshot(&alice).unwrap().center, (0, 0));
        external_bridge::clear_test_handler();
    }

    #[test]
    fn fence_self_placement_and_surrounded_break_do_not_deadlock() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(641);
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock_shard(&alice);
            if let Some(session) = players.get_mut(&alice) {
                session.game_mode = GameMode::Creative;
            }
        }
        let r = Registry::get();
        let state = |name: &str| r.block_state_id(name).expect("known state");
        let name = |x: i32, y: i32, z: i32| -> String {
            r.block_state_name(world.get_block(x, y, z).unwrap())
                .unwrap_or_default()
                .to_string()
        };
        let empty_fence =
            "minecraft:oak_fence[east=false,north=false,south=false,waterlogged=false,west=false]";

        // 新放置的栅栏自身也要按邻域重算连接，而不是只有旧栅栏更新。
        world.set_block(9, 64, 8, state(empty_fence));
        world.set_block(8, 64, 8, state(empty_fence));
        assert!(name(8, 64, 8).contains("east=true"), "{}", name(8, 64, 8));
        assert!(name(9, 64, 8).contains("west=true"), "{}", name(9, 64, 8));

        // 四周都是栅栏时拆除中心栅栏：邻域连接更新绝不能重入持锁的 set_block_in。
        world.set_block(8, 64, 7, state(empty_fence));
        world.set_block(8, 64, 9, state(empty_fence));
        world.set_block(7, 64, 8, state(empty_fence));
        world.set_block(8, 64, 8, state(empty_fence));
        let frames = world.handle_inbound_for(&alice, &player_action(0, (8, 64, 8), 99));
        assert!(frames.iter().any(|(name, _)| *name == PACKET_BLOCK_UPDATE));
        assert_eq!(world.get_block(8, 64, 8), Some(AIR_STATE_ID as u32));
        assert!(name(8, 64, 7).contains("south=false"), "{}", name(8, 64, 7));
        assert!(name(8, 64, 9).contains("north=false"), "{}", name(8, 64, 9));
        assert!(name(7, 64, 8).contains("east=false"), "{}", name(7, 64, 8));
        let _ = state;
    }

    #[test]
    fn furnace_family_updates_lit_block_state_and_emits_block_update() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(6411);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let beef = registry.item_id("minecraft:beef").unwrap();
        let oak_planks = registry.item_id("minecraft:oak_planks").unwrap();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        let cooked_beef = registry.item_id("minecraft:cooked_beef").unwrap();
        let state_id = |name: &str| registry.block_state_id(name).expect("known state");

        let cases = [
            (4, "minecraft:furnace", raw_iron),
            (8, "minecraft:blast_furnace", raw_iron),
            (12, "minecraft:smoker", beef),
        ];
        let mut on_ids = Vec::new();
        let mut off_ids = Vec::new();
        for &(x, base, input) in &cases {
            let off = state_id(&format!("{base}[facing=north,lit=false]"));
            let on = state_id(&format!("{base}[facing=north,lit=true]"));
            on_ids.push(on);
            off_ids.push(off);
            assert!(world.set_block_in(OVERWORLD, x, 64, 4, off).is_some());
            let _ = world.set_furnace_state_at(
                OVERWORLD,
                x,
                64,
                4,
                &FurnaceState {
                    input: ItemStack::new(input, 1),
                    // 一格橡木木板 = 300 tick 连续燃烧（普通炉 200 tick 熔炼，高炉/烟熏炉 100 tick）。
                    fuel: ItemStack::new(oak_planks, 1),
                    ..FurnaceState::default()
                },
            );
        }

        // 第 1 tick 点火：三种炉子 lit 均变 true，并各返回一条 block_update。
        let started = world.on_tick_for(&alice, 1);
        for &(x, base, _) in &cases {
            let expected = state_id(&format!("{base}[facing=north,lit=true]"));
            assert_eq!(
                world.get_block_in(OVERWORLD, x, 64, 4),
                Some(expected),
                "{base} lit after ignition"
            );
        }
        let updates: Vec<u32> = started
            .iter()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .map(|(_, payload)| block_update_state(payload))
            .collect();
        assert_eq!(updates.len(), 3, "one lit block_update per furnace on ignition");
        for id in &on_ids {
            assert!(updates.contains(id), "missing lit=true state {id}");
        }

        // 持续燃烧期间不重复广播方块状态。
        let steady = world.on_tick_for(&alice, 2);
        assert_eq!(frame_count(&steady, PACKET_BLOCK_UPDATE), 0);

        for tick in 3..=100 {
            let frames = world.on_tick_for(&alice, tick);
            assert_eq!(
                frame_count(&frames, PACKET_BLOCK_UPDATE),
                0,
                "unexpected block_update at steady tick {tick}"
            );
        }
        assert_eq!(
            world.furnace_state_at(OVERWORLD, 8, 64, 4).unwrap().output.item,
            iron_ingot
        );
        assert_eq!(
            world.furnace_state_at(OVERWORLD, 12, 64, 4).unwrap().output.item,
            cooked_beef
        );
        assert!(world.furnace_state_at(OVERWORLD, 4, 64, 4).unwrap().output.is_empty());

        for tick in 101..=200 {
            let frames = world.on_tick_for(&alice, tick);
            assert_eq!(
                frame_count(&frames, PACKET_BLOCK_UPDATE),
                0,
                "unexpected block_update at steady tick {tick}"
            );
        }
        assert_eq!(
            world.furnace_state_at(OVERWORLD, 4, 64, 4).unwrap().output.item,
            iron_ingot
        );

        for tick in 201..=299 {
            let frames = world.on_tick_for(&alice, tick);
            assert_eq!(
                frame_count(&frames, PACKET_BLOCK_UPDATE),
                0,
                "unexpected block_update at steady tick {tick}"
            );
        }
        // 第 300 tick 木板烧尽：三炉同 tick 熄灭。
        let finished = world.on_tick_for(&alice, 300);
        for &(x, base, _) in &cases {
            let expected = state_id(&format!("{base}[facing=north,lit=false]"));
            assert_eq!(
                world.get_block_in(OVERWORLD, x, 64, 4),
                Some(expected),
                "{base} unlit after fuel exhaustion"
            );
        }
        assert_eq!(
            world.furnace_state_at(OVERWORLD, 4, 64, 4).unwrap().output.item,
            iron_ingot
        );
        let updates: Vec<u32> = finished
            .iter()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .map(|(_, payload)| block_update_state(payload))
            .collect();
        assert_eq!(updates.len(), 3, "one lit block_update per furnace on burnout");
        for id in &off_ids {
            assert!(updates.contains(id), "missing lit=false state {id}");
        }
    }

    #[test]
    fn sealed_furnace_skips_lit_state_update_but_still_smelts() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(6412);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let stick = registry.item_id("minecraft:stick").unwrap();
        let iron_ingot = registry.item_id("minecraft:iron_ingot").unwrap();
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        let air = u32::from(AIR_STATE_ID);
        let off = registry
            .block_state_id("minecraft:furnace[facing=north,lit=false]")
            .unwrap();
        let (x, y, z) = (8, 64, 8);
        for (dx, dy, dz) in redstone::NEIGHBORS {
            world.set_block_in(OVERWORLD, x + dx, y + dy, z + dz, stone);
        }
        world.set_block_in(OVERWORLD, x, y, z, off);
        let _ = world.set_furnace_state_at(
            OVERWORLD,
            x,
            y,
            z,
            &FurnaceState {
                input: ItemStack::new(raw_iron, 1),
                fuel: ItemStack::new(stick, 2),
                ..FurnaceState::default()
            },
        );

        let started = world.on_tick_for(&alice, 1);
        assert_eq!(
            world.get_block_in(OVERWORLD, x, y, z),
            Some(off),
            "sealed furnace must keep original lit state"
        );
        assert_eq!(
            frame_count(&started, PACKET_BLOCK_UPDATE),
            0,
            "sealed furnace must not emit lit block_update"
        );
        let burning = world.furnace_state_at(OVERWORLD, x, y, z).unwrap();
        assert!(burning.burn_time > 0);
        assert!(burning.cook_time > 0);

        for tick in 2..=200 {
            let frames = world.on_tick_for(&alice, tick);
            assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 0);
        }
        assert_eq!(world.get_block_in(OVERWORLD, x, y, z), Some(off));
        let state = world.furnace_state_at(OVERWORLD, x, y, z).unwrap();
        assert_eq!(state.output.item, iron_ingot);
        assert_eq!(state.output.count, 1);
        assert!(state.input.is_empty());
        assert_eq!(state.burn_time, 0);

        // 解除封闭后仍可打开熔炉并看到产物，说明优化不影响 BlockEntity 数据与后续取出。
        assert!(world.set_block_in(OVERWORLD, x - 1, y, z, air).is_some());
        let opened = world.open_furnace_for(&alice, OVERWORLD, x, y, z);
        assert!(opened.iter().any(|(name, _)| *name == PACKET_OPEN_SCREEN));
        assert_eq!(
            world.furnace_state_at(OVERWORLD, x, y, z).unwrap().output.item,
            iron_ingot
        );
    }

    #[test]
    fn furnace_lit_update_not_skipped_with_air_or_transparent_neighbor() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(6413);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let stick = registry.item_id("minecraft:stick").unwrap();
        let stone = registry.block_state_id("minecraft:stone").unwrap();
        let glass = registry.block_state_id("minecraft:glass").unwrap();
        let off = registry
            .block_state_id("minecraft:furnace[facing=north,lit=false]")
            .unwrap();
        let on = registry
            .block_state_id("minecraft:furnace[facing=north,lit=true]")
            .unwrap();
        let air = u32::from(AIR_STATE_ID);

        // (4,64,4) 仅 +X 邻居为空气；(12,64,4) 仅 +X 邻居为玻璃：
        // 玻璃虽为完整碰撞立方体但透光不遮挡，两种情况都必须正常更新 lit。
        for (fx, open_neighbor) in [(4, air), (12, glass)] {
            let (x, y, z) = (fx, 64, 4);
            for (dx, dy, dz) in redstone::NEIGHBORS {
                world.set_block_in(OVERWORLD, x + dx, y + dy, z + dz, stone);
            }
            world.set_block_in(OVERWORLD, x + 1, y, z, open_neighbor);
            world.set_block_in(OVERWORLD, x, y, z, off);
            let _ = world.set_furnace_state_at(
                OVERWORLD,
                x,
                y,
                z,
                &FurnaceState {
                    input: ItemStack::new(raw_iron, 1),
                    fuel: ItemStack::new(stick, 1),
                    ..FurnaceState::default()
                },
            );
        }

        let frames = world.on_tick_for(&alice, 1);
        assert_eq!(world.get_block_in(OVERWORLD, 4, 64, 4), Some(on));
        assert_eq!(world.get_block_in(OVERWORLD, 12, 64, 4), Some(on));
        let lit_updates = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .filter(|(_, payload)| block_update_state(payload) == on)
            .count();
        assert_eq!(lit_updates, 2, "air and glass neighbors must not trigger skip");
    }

    #[test]
    fn furnace_lava_bucket_returns_empty_bucket_only_when_consumed() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(6414);
        world.spawn_frames_for(&alice, "Alice");
        let registry = Registry::get();
        let raw_iron = registry.item_id("minecraft:raw_iron").unwrap();
        let lava_bucket = registry.item_id("minecraft:lava_bucket").unwrap();
        let bucket = registry.item_id("minecraft:bucket").unwrap();
        let off = registry
            .block_state_id("minecraft:furnace[facing=north,lit=false]")
            .unwrap();
        let on = registry
            .block_state_id("minecraft:furnace[facing=north,lit=true]")
            .unwrap();

        // A：暴露熔炉点燃并实际消耗 1 个岩浆桶 -> 燃料槽立即变为 1 个空桶，燃烧时长保持 20000 tick。
        let (ax, ay, az) = (8, 64, 8);
        world.set_block_in(OVERWORLD, ax, ay, az, off);
        let _ = world.set_furnace_state_at(
            OVERWORLD,
            ax,
            ay,
            az,
            &FurnaceState {
                input: ItemStack::new(raw_iron, 1),
                fuel: ItemStack::new(lava_bucket, 1),
                ..FurnaceState::default()
            },
        );
        let before = world.furnace_state_at(OVERWORLD, ax, ay, az).unwrap();
        assert_eq!(before.fuel.item, lava_bucket);
        assert_eq!(before.fuel.count, 1, "untouched fuel slot keeps lava bucket");

        // B：未消耗前手动取出燃料槽，拿到的是岩浆桶本体，不得提前返还空桶。
        let (bx, by, bz) = (4, 64, 4);
        world.set_block_in(OVERWORLD, bx, by, bz, off);
        let _ = world.set_furnace_state_at(
            OVERWORLD,
            bx,
            by,
            bz,
            &FurnaceState {
                fuel: ItemStack::new(lava_bucket, 1),
                ..FurnaceState::default()
            },
        );
        let _ = world.open_furnace_for(&alice, OVERWORLD, bx, by, bz);
        let taken = world.handle_inbound_for(&alice, &container_click(FURNACE_WINDOW_ID, 1, 0));
        assert!(taken.iter().any(|(name, _)| *name == PACKET_CONTAINER_SET_CONTENT));
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert_eq!(snapshot.inventory.cursor.item, lava_bucket);
        assert_eq!(snapshot.inventory.cursor.count, 1);
        assert!(world.furnace_state_at(OVERWORLD, bx, by, bz).unwrap().fuel.is_empty());
        assert!(world.dropped_items.snapshot().is_empty());

        // C：没有可熔炼输入时不消耗燃料，岩浆桶保持不变。
        let (cx, cy, cz) = (12, 64, 4);
        world.set_block_in(OVERWORLD, cx, cy, cz, off);
        let _ = world.set_furnace_state_at(
            OVERWORLD,
            cx,
            cy,
            cz,
            &FurnaceState {
                fuel: ItemStack::new(lava_bucket, 1),
                ..FurnaceState::default()
            },
        );

        // D：异常堆叠 2 个岩浆桶：消耗 1 个后槽内保留 1 个岩浆桶，多余空桶掉落到熔炉坐标，避免覆盖/复制。
        let (dx, dy, dz) = (12, 64, 8);
        world.set_block_in(OVERWORLD, dx, dy, dz, off);
        let _ = world.set_furnace_state_at(
            OVERWORLD,
            dx,
            dy,
            dz,
            &FurnaceState {
                input: ItemStack::new(raw_iron, 1),
                fuel: ItemStack::new(lava_bucket, 2),
                ..FurnaceState::default()
            },
        );

        let started = world.on_tick_for(&alice, 1);
        let state_a = world.furnace_state_at(OVERWORLD, ax, ay, az).unwrap();
        assert_eq!(state_a.fuel.item, bucket);
        assert_eq!(state_a.fuel.count, 1);
        assert_eq!(state_a.burn_time_total, 20000);
        assert_eq!(state_a.burn_time, 19999);
        assert_eq!(world.get_block_in(OVERWORLD, ax, ay, az), Some(on));
        assert!(
            started
                .iter()
                .any(|(name, payload)| *name == PACKET_BLOCK_UPDATE
                    && block_update_state(payload) == on),
            "lava bucket ignition must broadcast lit=true"
        );

        let state_c = world.furnace_state_at(OVERWORLD, cx, cy, cz).unwrap();
        assert_eq!(state_c.fuel.item, lava_bucket);
        assert_eq!(state_c.fuel.count, 1);
        assert_eq!(state_c.burn_time, 0);

        let state_d = world.furnace_state_at(OVERWORLD, dx, dy, dz).unwrap();
        assert_eq!(state_d.fuel.item, lava_bucket);
        assert_eq!(state_d.fuel.count, 1);
        let dropped = world.dropped_items.snapshot();
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].stack.item, bucket);
        assert_eq!(dropped[0].stack.count, 1);

        // 继续燃烧时不重复返还/复制空桶。
        let _ = world.on_tick_for(&alice, 2);
        let state_a = world.furnace_state_at(OVERWORLD, ax, ay, az).unwrap();
        assert_eq!(state_a.fuel.item, bucket);
        assert_eq!(state_a.fuel.count, 1);
        assert_eq!(state_a.burn_time, 19998);
        assert_eq!(world.dropped_items.snapshot().len(), 1);
    }
