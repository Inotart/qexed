//! PlayWorld 宿主行为单元测试分片 d（从原 `tests_host` 原样迁移）。

use super::*;
use crate::codec::{write_varint};
use crate::registry::AIR_STATE_ID;
use std::sync::Mutex as StdMutex;
use super::tests_common::*;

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
            let mut players = world.players.lock_shard(&alice);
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
        // 26.4.1 `LivingEntity.die`：立即发 entity_event(id,3) 并结算掉落，
        // 20 tick 死亡动画结束后才 broadcast remove_entities。
        assert!(attack_frames
            .iter()
            .any(|(name, _)| *name == PACKET_ENTITY_EVENT));
        assert!(world.natural_mobs.get(OVERWORLD, target.entity_id).is_some());
        let snapshot = world.session_snapshot(&alice).unwrap();
        assert!(snapshot.inventory.slots.iter().any(|s| !s.is_empty()));
        let mut removal = Vec::new();
        for tick in 1..=25 {
            removal.extend(world.tick_natural_mob_ai_for(&alice, tick, None));
            if world.natural_mobs.get(OVERWORLD, target.entity_id).is_none() {
                break;
            }
        }
        assert!(removal
            .iter()
            .any(|(name, _)| *name == PACKET_REMOVE_ENTITIES));
        assert!(world.natural_mobs.get(OVERWORLD, target.entity_id).is_none());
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
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.inventory.set(0, ItemStack::new(flint, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 13.5);
        }
        // 原版 Java：点燃 TNT 立即把方块变为空气并生成 primed TNT 实体（fuse=80 tick）。
        let resp = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 9));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(AIR_STATE_ID as u32));
        assert_eq!(frame_count(&resp, PACKET_BLOCK_UPDATE), 1);
        assert_eq!(frame_count(&resp, PACKET_ADD_ENTITY), 1, "primed TNT entity");
        assert_eq!(frame_count(&resp, PACKET_SET_ENTITY_DATA), 1, "fuse + block_state metadata");
        assert_eq!(frame_count(&resp, crate::codec::PACKET_SOUND), 1, "entity.tnt.primed");
        let mut detonated = false;
        for tick in 1..=explosions::FUSE_TICKS {
            let frames = world.on_tick_for(&alice, tick);
            if frames.iter().any(|(name, _)| *name == explosions::PACKET_EXPLODE) {
                detonated = true;
                break;
            }
        }
        assert!(detonated, "primed TNT must explode at fuse=0");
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
            let mut players = world.players.lock_shard(&alice);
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
        // 白天露天灼烧：阳光灼烧致死 → 26.4.1 `tickDeath` 20 tick 死亡动画后移除尸体。
        world.rules_snapshot();
        for i in 1..=60 {
            world.tick_natural_mob_ai_for(&alice, 40 + i * 20, None);
            if world.natural_mobs.get(OVERWORLD, id).is_none() {
                break;
            }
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
            let mut players = world.players.lock_shard(&alice);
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

        // 等待冷却并推进重力（0.98 空气阻力下 Q 抛出水平飞行后落地），玩家走近后拾取回背包。
        let mut picked = false;
        for tick in 1..=40 {
            if let Some(drop) = world.dropped_items.snapshot().into_iter().next() {
                let mut players = world.players.lock_shard(&alice);
                if let Some(session) = players.get_mut(&alice) {
                    session.position = (drop.x, drop.y - 0.5, drop.z);
                }
            }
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
            let mut players = world.players.lock_shard(&alice);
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
    fn repeater_right_click_cycles_delay_one_to_four() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(832);
        world.spawn_frames_for(&alice, "Alice");
        let r1 = world
            .registry
            .block_state_id("minecraft:repeater[delay=1,facing=north,locked=false,powered=false]")
            .unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, r1).unwrap();
        for expected in [2, 3, 4, 1] {
            let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, expected));
            assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
            let name = world
                .get_block_in(OVERWORLD, 8, 64, 8)
                .and_then(|id| world.registry.block_state_name(id))
                .unwrap()
                .to_string();
            assert!(
                name.contains(&format!("delay={expected}")),
                "repeater delay should cycle to {expected}: {name}"
            );
        }
    }

    #[test]
    fn thrown_item_follows_vanilla_parabola() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(830);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 7..=11 {
            for z in 7..=12 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        world.spawn_frames_for(&alice, "Alice");
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory.set(0, ItemStack::new(stone, 2));
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 8.5);
            session.yaw = 0.0; // 面向 +Z
            session.pitch = 0.0;
        }
        let _ = world.handle_inbound_for(&alice, &player_action(5, (0, 0, 0), 1));
        let drop = world.dropped_items.snapshot().pop().unwrap();
        // 原版：yaw=0 面向 +Z，初速 look*0.24 + 向上 0.08，生成在眼睛前方 0.6 格。
        assert!((drop.x - 8.5).abs() < 0.001);
        assert!((drop.y - 65.2).abs() < 0.001);
        assert!((drop.z - 9.1).abs() < 0.001);
        assert_eq!(drop.motion, (0.0, 0.08, 0.24));
        let z0 = drop.z;
        let _ = world.tick_dropped_items_for(&alice, 1);
        let drop = world.dropped_items.snapshot().pop().unwrap();
        assert!((drop.z - (z0 + 0.24)).abs() < 0.001, "first tick advances by initial speed");
        assert!((drop.motion.2 - 0.2352).abs() < 0.001, "horizontal drag is 0.98 per tick (Entity.getAirDrag)");
        let z1 = drop.z;
        let _ = world.tick_dropped_items_for(&alice, 2);
        let drop = world.dropped_items.snapshot().pop().unwrap();
        assert!(drop.z > z1 + 0.2, "item keeps flying forward");
        assert!(drop.motion.2 < 0.24, "horizontal speed decays");
    }

    #[test]
    fn oriented_placement_matches_player_facing_and_places_full_door() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(831);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, stone).unwrap();
        world.spawn_frames_for(&alice, "Alice");
        let furnace_item = world.registry.item_id("minecraft:furnace").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory.set(0, ItemStack::new(furnace_item, 1));
            session.inventory.selected = 0;
            session.position = (8.5, 65.0, 11.5);
            session.yaw = 180.0; // 面向 -Z(north)
        }
        // direction=1 → +Y，放置于 (8,65,8)
        let _ = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 1));
        let placed = world
            .get_block_in(OVERWORLD, 8, 65, 8)
            .and_then(|id| world.registry.block_state_name(id))
            .unwrap()
            .to_string();
        assert!(placed.starts_with("minecraft:furnace["), "placed furnace: {placed}");
        assert!(placed.contains("facing=south"), "furnace front faces player at north: {placed}");

        let door_item = world.registry.item_id("minecraft:oak_door").unwrap();
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory.set(0, ItemStack::new(door_item, 1));
            session.inventory.selected = 0;
        }
        world.set_block_in(OVERWORLD, 10, 64, 8, stone).unwrap();
        let _ = world.handle_inbound_for(&alice, &use_item_on(0, (10, 64, 8), 1, 2));
        let lower = world
            .get_block_in(OVERWORLD, 10, 65, 8)
            .and_then(|id| world.registry.block_state_name(id))
            .unwrap()
            .to_string();
        let upper = world
            .get_block_in(OVERWORLD, 10, 66, 8)
            .and_then(|id| world.registry.block_state_name(id))
            .unwrap()
            .to_string();
        assert!(lower.contains("half=lower") && lower.contains("facing=north"), "door bottom: {lower}");
        assert!(upper.contains("half=upper") && upper.contains("facing=north"), "door top: {upper}");
    }

    #[test]
    fn walls_and_fences_update_connection_shape_on_neighbor_change() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let stone_wall = world
            .registry
            .block_state_id("minecraft:cobblestone_wall[east=none,north=none,south=none,up=false,waterlogged=false,west=none]")
            .unwrap();
        let cobble_wall = world
            .registry
            .block_state_id("minecraft:mossy_cobblestone_wall[east=none,north=none,south=none,up=false,waterlogged=false,west=none]")
            .unwrap_or(stone_wall);
        world.set_block_in(OVERWORLD, 8, 64, 8, stone_wall).unwrap();
        world.set_block_in(OVERWORLD, 9, 64, 8, cobble_wall).unwrap();
        let updated = world
            .get_block_in(OVERWORLD, 8, 64, 8)
            .and_then(|id| world.registry.block_state_name(id))
            .unwrap()
            .to_string();
        assert!(updated.contains("east=tall"), "wall should connect to adjacent wall: {updated}");

        let fence = world
            .registry
            .block_state_id("minecraft:oak_fence[east=false,north=false,south=false,waterlogged=false,west=false]")
            .unwrap();
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        world.set_block_in(OVERWORLD, 8, 65, 8, fence).unwrap();
        world.set_block_in(OVERWORLD, 9, 65, 8, stone).unwrap();
        let updated_fence = world
            .get_block_in(OVERWORLD, 8, 65, 8)
            .and_then(|id| world.registry.block_state_name(id))
            .unwrap()
            .to_string();
        assert!(updated_fence.contains("east=true"), "fence should connect to solid neighbor: {updated_fence}");
    }

    #[test]
    fn player_info_update_includes_skin_properties() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(828);
        let bob = Uuid::from_u128(829);
        let prop = qexed_packet::net_types::ProfileProperty {
            name: "textures".into(),
            value: "eyJ0ZXh0dXJlcyI6e319".into(),
            signature: Some("c2lnbmF0dXJl".into()),
        };
        world.spawn_frames_with_properties_for(&alice, "Alice", &[prop]);
        world.spawn_frames_for(&bob, "Bob");
        let frames = world.player_spawn_entity_frames(&alice);
        let info = frames
            .iter()
            .map(|(name, payload)| (name, payload.as_slice()))
            .find(|(name, payload)| {
                **name == PACKET_PLAYER_INFO_UPDATE
                    && payload.len() >= 18
                    && &payload[2..18] == alice.as_bytes()
            })
            .map(|(_, payload)| payload)
            .expect("Alice PlayerInfoUpdate should be emitted to Bob");
        // 1 字节 actions 位集 + VarInt entries=1 + 16B UUID + String("Alice") + VarInt properties=1
        let mut pos = 1 + 1 + 16;
        assert_eq!(crate::codec::read_string(info, &mut pos).as_deref(), Some("Alice"));
        assert_eq!(crate::codec::read_varint(info, &mut pos), Some(1));
        assert_eq!(crate::codec::read_string(info, &mut pos).as_deref(), Some("textures"));
        assert_eq!(
            crate::codec::read_string(info, &mut pos).as_deref(),
            Some("eyJ0ZXh0dXJlcyI6e319")
        );
        assert_eq!(crate::codec::read_u8(info, &mut pos), Some(1));
        assert_eq!(
            crate::codec::read_string(info, &mut pos).as_deref(),
            Some("c2lnbmF0dXJl")
        );
    }

    #[test]
    fn falling_into_water_cancels_fall_damage() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(827);
        world.spawn_frames_for(&alice, "Alice");
        let water = world
            .registry
            .block_state_id("minecraft:water[level=0]")
            .or_else(|| world.registry.block_state_id("minecraft:water"))
            .unwrap();
        world.set_block_in(OVERWORLD, 8, 64, 8, water);
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.game_mode = GameMode::Survival;
            session.position = (8.5, 75.0, 8.5);
            session.survival.fall_start_y = Some(75.0);
        }
        let frames = world.handle_inbound_for(&alice, &move_player(8.5, 64.5, 8.5, false));
        assert!(
            !frames.iter().any(|(name, _)| *name == PACKET_SET_HEALTH),
            "landing in water should not apply fall damage"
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
            let mut players = world.players.lock_shard(&alice);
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

    #[test]
    fn sparse_section_matches_full_chunk_data() {
        let _guard = TEST_LOCK.lock().unwrap();
        let registry = Registry::get();
        let nbt = air_chunk_nbt(1, 2);
        let full = ChunkData::from_nbt(&nbt, registry).unwrap();
        let sparse = crate::nbt_chunk::SparseSection::from_slice(&nbt, 4, registry).unwrap();
        assert_eq!(sparse.blocks.len(), crate::codec::SECTION_VOLUME);
        for x in (0..16).step_by(5) {
            for z in (0..16).step_by(5) {
                for y in (64..80).step_by(4) {
                    assert_eq!(
                        sparse.block(x, y, z),
                        full.block(x, y, z),
                        "sparse mismatch at ({x},{y},{z})"
                    );
                }
            }
        }
    }

    #[test]
    fn sparse_chunk_cache_stores_sections_without_loading_full_chunk() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let section = world.sparse_chunks.section(
            OVERWORLD, 625, 625, 4,
            || Some(air_chunk_nbt(625, 625)),
            world.registry,
        );
        assert!(section.is_some(), "sparse cache should decode target section");
        assert_eq!(section.unwrap().blocks.len(), crate::codec::SECTION_VOLUME);
        assert!(world.chunk_arc(OVERWORLD, 625, 625).is_none());
        assert_eq!(world.sparse_chunk_count(), 1);
        // 同区块另一高度段命中同一份 NBT，不再重复加载。
        let upper = world.sparse_chunks.section(
            OVERWORLD, 625, 625, 5,
            || panic!("NBT should be cached per chunk"),
            world.registry,
        );
        assert!(upper.is_some());
        assert_eq!(world.sparse_chunk_count(), 1);
    }

    #[test]
    fn invisible_snowball_is_culled_but_visible_one_survives() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(723);
        world.spawn_frames_for(&alice, "Alice");
        world.launch_projectile(
            &alice, OVERWORLD, "minecraft:snowball", 10000.5, 64.5, 10000.5, 0.0, 0.0,
        );
        assert_eq!(world.projectiles.snapshot().len(), 1);
        assert!(world.tick_projectiles_for(&alice, 1).is_empty());
        assert!(world.projectiles.snapshot().is_empty(), "invisible snowball should be culled");

        world.launch_projectile(&alice, OVERWORLD, "minecraft:snowball", 9.5, 65.5, 9.5, 0.0, 0.0);
        assert_eq!(world.projectiles.snapshot().len(), 1);
        world.tick_projectiles_for(&alice, 2);
        assert_eq!(world.projectiles.snapshot().len(), 1, "visible snowball should survive");
    }

    #[test]
    fn claimed_xp_orb_pickup_does_not_deadlock_and_grants_experience() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(724);
        world.spawn_frames_for(&alice, "Alice");
        for i in 100..145 {
            world.spawn_frames_for(&Uuid::from_u128(i), &format!("bulk_{i}"));
        }
        world.spawn_xp_orb_for(&alice, OVERWORLD, 8.0, 64.0, 8.0, 7, &mut Vec::new());
        assert_eq!(world.xp_orbs.snapshot().len(), 1);
        assert_eq!(world.xp_orbs.snapshot()[0].claimant, Some(alice));
        // 由非 claimant 驱动 tick，确保拾取分支持锁顺序不会自死锁。
        for tick in 1..=14 {
            world.tick_xp_orbs_for(&Uuid::from_u128(100), tick);
        }
        assert!(world.xp_orbs.snapshot().is_empty());
        assert_eq!(world.session_snapshot(&alice).unwrap().xp_total, 7);
    }

    #[test]
    fn mob_ai_faces_target_and_falls_under_gravity() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(725);
        world.spawn_frames_for(&alice, "Alice");
        let zombie = spawning::NaturalMob {
            entity_id: 0x5000_0100,
            uuid: [0u8; 16],
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_ZOMBIE,
            hostile: true,
            x: 8.5,
            y: 70.0,
            z: 12.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 20.0,
            max_health: 20.0,
            bucket: 0,
        };
        world.natural_mobs.insert(zombie);
        // 每 tick AI 推进重力与追击朝向，而非每 20 tick 才动一次。
        world.tick_natural_mob_ai_for(&alice, 1, Some(vec![0]));
        let mob = world.natural_mobs.get(OVERWORLD, 0x5000_0100).unwrap();
        assert!(mob.y < 70.0, "mob should fall under gravity");
        assert!(mob.yaw.abs() > 1.0, "hostile mob should face target");
    }

    #[test]
    fn dropped_item_pickup_preserves_item_components() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(726);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 7..=10 {
            for z in 7..=10 {
                world.set_block_in(OVERWORLD, x, 63, z, stone);
            }
        }
        world.spawn_frames_for(&alice, "Alice");
        let mut enchanted = ItemStack::new(stone, 1);
        enchanted.name = "Excalibur".into();
        enchanted.lore = vec!["Legendary".into()];
        enchanted.enchantments.push(qexed_plugin_api::ItemEnchantment {
            id: "minecraft:sharpness".into(),
            level: 5,
        });
        enchanted.custom_model_data = Some(1234);
        enchanted.damage = Some(7);
        {
            let mut players = world.players.lock_shard(&alice);
            let session = players.get_mut(&alice).unwrap();
            session.inventory.set(0, enchanted.clone());
            session.inventory.selected = 0;
            session.position = (8.5, 64.0, 8.5);
            session.yaw = 0.0;
        }
        let frames = world.handle_inbound_for(&alice, &player_action(5, (0, 0, 0), 1));
        assert_eq!(frame_count(&frames, PACKET_ADD_ENTITY), 1);
        assert_eq!(frame_count(&frames, PACKET_SET_ENTITY_DATA), 1);
        assert_eq!(world.dropped_items.snapshot().len(), 1);
        assert_eq!(world.dropped_items.snapshot()[0].stack.name, "Excalibur");
        let mut picked = false;
        for tick in 1..=40 {
            if let Some(drop) = world.dropped_items.snapshot().into_iter().next() {
                let mut players = world.players.lock_shard(&alice);
                if let Some(session) = players.get_mut(&alice) {
                    session.position = (drop.x, drop.y - 0.5, drop.z);
                }
            }
            let frames = world.tick_dropped_items_for(&alice, tick);
            if frames.iter().any(|(name, _)| *name == PACKET_REMOVE_ENTITIES) {
                picked = true;
                break;
            }
        }
        assert!(picked, "dropped item should be picked up");
        let restored = world.session_snapshot(&alice).unwrap().inventory.slots[0].clone();
        assert_eq!(restored.item, enchanted.item);
        assert_eq!(restored.count, 1);
        assert_eq!(restored.name, "Excalibur");
        assert_eq!(restored.lore, vec!["Legendary".to_string()]);
        assert_eq!(restored.enchantments, enchanted.enchantments);
        assert_eq!(restored.custom_model_data, Some(1234));
        assert_eq!(restored.damage, Some(7));
    }

    fn queued_block_updates_for(world: &PlayWorld, uuid: &Uuid) -> Vec<Vec<u8>> {
        let guard = world.broadcasts.lock().unwrap();
        let Some(queue) = guard.get(uuid) else {
            return Vec::new();
        };
        queue
            .iter()
            .flatten()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .map(|(_, payload)| payload.clone())
            .collect()
    }

    fn door_props_at(
        world: &PlayWorld,
        x: i32,
        y: i32,
        z: i32,
    ) -> HashMap<String, String> {
        let id = world.get_block_in(OVERWORLD, x, y, z).unwrap();
        let name = world.registry.block_state_name(id).unwrap();
        let (_, props) = redstone::parse_state_name(name);
        props
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn first_sound_name(frames: &ReplyFrames) -> Option<String> {
        frames.iter().find_map(|(id, payload)| {
            if *id != crate::codec::PACKET_SOUND {
                return None;
            }
            let mut pos = 0;
            if crate::codec::read_varint(payload, &mut pos) != Some(0) {
                return None;
            }
            crate::codec::read_string(payload, &mut pos)
        })
    }

    #[test]
    fn door_right_click_syncs_both_halves_and_broadcasts_updates() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(1910);
        let bob = Uuid::from_u128(1911);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let state = |name: &str| world.registry.block_state_id(name).unwrap();

        let lower_closed = state(
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
        );
        let upper_closed = state(
            "minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=false]",
        );
        let lower_open = state(
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=true,powered=false]",
        );
        let upper_open = state(
            "minecraft:oak_door[facing=north,half=upper,hinge=left,open=true,powered=false]",
        );
        world.set_block_in(OVERWORLD, 8, 64, 8, lower_closed);
        world.set_block_in(OVERWORLD, 8, 65, 8, upper_closed);
        world.broadcasts.lock().unwrap().remove(&bob);
        world.broadcasts.lock().unwrap().remove(&alice);

        // 右键下半格：两半格 open 同时翻转，actor 返回帧与同维度其他玩家都收到两帧。
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 501));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(lower_open));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(upper_open));
        let updates: Vec<_> = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .map(|(_, payload)| payload.clone())
            .collect();
        assert_eq!(updates.len(), 2, "door open should emit exactly two block updates");
        assert!(updates.contains(&block_update_payload((8, 64, 8), lower_open)));
        assert!(updates.contains(&block_update_payload((8, 65, 8), upper_open)));
        assert!(frames.iter().any(|(name, payload)| {
            *name == PACKET_BLOCK_CHANGED_ACK && payload == &block_changed_ack_payload(501)
        }));
        assert_eq!(
            first_sound_name(&frames).as_deref(),
            Some("minecraft:block.wooden_door.open")
        );
        // 操作者只通过返回帧收到一次开门音效，广播队列不得再投递同一帧（避免双声）。
        assert_eq!(
            frames
                .iter()
                .filter(|(name, _)| *name == crate::codec::PACKET_SOUND)
                .count(),
            1
        );
        assert!(
            queued_block_updates_for(&world, &alice).is_empty(),
            "actor must not receive duplicate door block updates from broadcast queue"
        );
        let queued = queued_block_updates_for(&world, &bob);
        assert!(queued.contains(&block_update_payload((8, 64, 8), lower_open)));
        assert!(queued.contains(&block_update_payload((8, 65, 8), upper_open)));

        // 再右键上半格：两半格同步关闭。
        world.broadcasts.lock().unwrap().remove(&bob);
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, 65, 8), 1, 502));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(lower_closed));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(upper_closed));
        let updates: Vec<_> = frames
            .iter()
            .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
            .map(|(_, payload)| payload.clone())
            .collect();
        assert_eq!(updates.len(), 2, "door close should emit exactly two block updates");
        assert!(updates.contains(&block_update_payload((8, 64, 8), lower_closed)));
        assert!(updates.contains(&block_update_payload((8, 65, 8), upper_closed)));
        assert_eq!(
            first_sound_name(&frames).as_deref(),
            Some("minecraft:block.wooden_door.close")
        );
        let queued = queued_block_updates_for(&world, &bob);
        assert!(queued.contains(&block_update_payload((8, 64, 8), lower_closed)));
        assert!(queued.contains(&block_update_payload((8, 65, 8), upper_closed)));

        // 铜门可手动开关并同步两半；铁门不能手动开关（26.4.1 canOpenByHand=false）。
        let copper_lower_closed = state(
            "minecraft:copper_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
        );
        let copper_upper_closed = state(
            "minecraft:copper_door[facing=north,half=upper,hinge=left,open=false,powered=false]",
        );
        let copper_lower_open = state(
            "minecraft:copper_door[facing=north,half=lower,hinge=left,open=true,powered=false]",
        );
        let copper_upper_open = state(
            "minecraft:copper_door[facing=north,half=upper,hinge=left,open=true,powered=false]",
        );
        world.set_block_in(OVERWORLD, 10, 64, 8, copper_lower_closed);
        world.set_block_in(OVERWORLD, 10, 65, 8, copper_upper_closed);
        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (10, 64, 8), 1, 503));
        assert_eq!(world.get_block_in(OVERWORLD, 10, 64, 8), Some(copper_lower_open));
        assert_eq!(world.get_block_in(OVERWORLD, 10, 65, 8), Some(copper_upper_open));
        assert_eq!(
            first_sound_name(&frames).as_deref(),
            Some("minecraft:block.copper_door.open")
        );

        let iron_lower = state(
            "minecraft:iron_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
        );
        let iron_upper = state(
            "minecraft:iron_door[facing=north,half=upper,hinge=left,open=false,powered=false]",
        );
        world.set_block_in(OVERWORLD, 12, 64, 8, iron_lower);
        world.set_block_in(OVERWORLD, 12, 65, 8, iron_upper);
        let _ = world.handle_inbound_for(&alice, &use_item_on(0, (12, 64, 8), 1, 504));
        assert_eq!(world.get_block_in(OVERWORLD, 12, 64, 8), Some(iron_lower));
        assert_eq!(world.get_block_in(OVERWORLD, 12, 65, 8), Some(iron_upper));
    }

    #[test]
    fn redstone_power_cycle_syncs_both_door_halves() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(1920);
        let bob = Uuid::from_u128(1921);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let state = |name: &str| world.registry.block_state_id(name).unwrap();

        let lever_off = state("minecraft:lever[face=floor,facing=north,powered=false]");
        let lower_closed = state(
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
        );
        let upper_closed = state(
            "minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=false]",
        );
        let lower_powered = state(
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=true,powered=true]",
        );
        let upper_powered = state(
            "minecraft:oak_door[facing=north,half=upper,hinge=left,open=true,powered=true]",
        );
        world.set_block_in(OVERWORLD, 7, 64, 8, lever_off);
        world.set_block_in(OVERWORLD, 8, 64, 8, lower_closed);
        world.set_block_in(OVERWORLD, 8, 65, 8, upper_closed);
        world.broadcasts.lock().unwrap().remove(&bob);

        // 拉杆拉下 → 红石充能：上下半格 open/powered 同步为 true 且都广播。
        let _ = world.handle_inbound_for(&alice, &use_item_on(0, (7, 64, 8), 1, 601));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(lower_powered));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(upper_powered));
        let queued = queued_block_updates_for(&world, &bob);
        assert!(queued.contains(&block_update_payload((8, 64, 8), lower_powered)));
        assert!(queued.contains(&block_update_payload((8, 65, 8), upper_powered)));

        // 拉杆复位 → 断电：上下半格 open/powered 同步为 false 且都广播。
        world.broadcasts.lock().unwrap().remove(&bob);
        let _ = world.handle_inbound_for(&alice, &use_item_on(0, (7, 64, 8), 1, 602));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(lower_closed));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(upper_closed));
        assert_eq!(door_props_at(&world, 8, 64, 8).get("open").map(String::as_str), Some("false"));
        assert_eq!(door_props_at(&world, 8, 64, 8).get("powered").map(String::as_str), Some("false"));
        assert_eq!(door_props_at(&world, 8, 65, 8).get("open").map(String::as_str), Some("false"));
        assert_eq!(door_props_at(&world, 8, 65, 8).get("powered").map(String::as_str), Some("false"));
        let queued = queued_block_updates_for(&world, &bob);
        assert!(queued.contains(&block_update_payload((8, 64, 8), lower_closed)));
        assert!(queued.contains(&block_update_payload((8, 65, 8), upper_closed)));

        // 红石信号贴在门上半格旁时也能驱动上下两半。
        let lever_on_upper_side = state("minecraft:lever[face=floor,facing=north,powered=false]");
        let upper_door = state(
            "minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=false]",
        );
        let lower_door = state(
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
        );
        let lever_upper_pos = (9, 65, 8);
        world.set_block_in(OVERWORLD, 9, 65, 8, lever_on_upper_side);
        world.set_block_in(OVERWORLD, 10, 64, 8, lower_door);
        world.set_block_in(OVERWORLD, 10, 65, 8, upper_door);
        let _ = world.handle_inbound_for(
            &alice,
            &use_item_on(0, lever_upper_pos, 1, 603),
        );
        assert_eq!(
            door_props_at(&world, 10, 64, 8).get("open").map(String::as_str),
            Some("true")
        );
        assert_eq!(
            door_props_at(&world, 10, 64, 8).get("powered").map(String::as_str),
            Some("true")
        );
        assert_eq!(
            door_props_at(&world, 10, 65, 8).get("open").map(String::as_str),
            Some("true")
        );
        assert_eq!(
            door_props_at(&world, 10, 65, 8).get("powered").map(String::as_str),
            Some("true")
        );
    }

    #[test]
    fn trapdoor_and_fence_gate_right_click_remain_single_block_updates() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(1930);
        world.spawn_frames_for(&alice, "Alice");
        let state = |name: &str| world.registry.block_state_id(name).unwrap();

        let trap_closed = state(
            "minecraft:oak_trapdoor[facing=north,half=top,open=false,powered=false,waterlogged=false]",
        );
        let trap_open = state(
            "minecraft:oak_trapdoor[facing=north,half=top,open=true,powered=false,waterlogged=false]",
        );
        let gate_closed =
            state("minecraft:oak_fence_gate[facing=north,in_wall=false,open=false,powered=false]");
        let gate_open =
            state("minecraft:oak_fence_gate[facing=north,in_wall=false,open=true,powered=false]");
        world.set_block_in(OVERWORLD, 8, 64, 8, trap_closed);
        world.set_block_in(OVERWORLD, 8, 65, 8, trap_closed);
        world.set_block_in(OVERWORLD, 10, 64, 8, gate_closed);
        world.set_block_in(OVERWORLD, 10, 65, 8, gate_closed);

        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, 701));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(trap_open));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(trap_closed));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);

        let frames = world.handle_inbound_for(&alice, &use_item_on(0, (10, 64, 8), 1, 702));
        assert_eq!(world.get_block_in(OVERWORLD, 10, 64, 8), Some(gate_open));
        assert_eq!(world.get_block_in(OVERWORLD, 10, 65, 8), Some(gate_closed));
        assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
    }

    #[test]
    fn door_repeated_toggles_emit_no_duplicate_or_extra_updates() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(1940);
        let bob = Uuid::from_u128(1941);
        world.spawn_frames_for(&alice, "Alice");
        world.spawn_frames_for(&bob, "Bob");
        let state = |name: &str| world.registry.block_state_id(name).unwrap();

        let lower_closed = state(
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=false,powered=false]",
        );
        let upper_closed = state(
            "minecraft:oak_door[facing=north,half=upper,hinge=left,open=false,powered=false]",
        );
        let lower_open = state(
            "minecraft:oak_door[facing=north,half=lower,hinge=left,open=true,powered=false]",
        );
        let upper_open = state(
            "minecraft:oak_door[facing=north,half=upper,hinge=left,open=true,powered=false]",
        );
        world.set_block_in(OVERWORLD, 8, 64, 8, lower_closed);
        world.set_block_in(OVERWORLD, 8, 65, 8, upper_closed);

        for (sequence, expected_lower, expected_upper) in [
            (801, lower_open, upper_open),
            (802, lower_closed, upper_closed),
        ] {
            world.broadcasts.lock().unwrap().remove(&bob);
            let frames =
                world.handle_inbound_for(&alice, &use_item_on(0, (8, 64, 8), 1, sequence));
            assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(expected_lower));
            assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(expected_upper));
            let updates: Vec<_> = frames
                .iter()
                .filter(|(name, _)| *name == PACKET_BLOCK_UPDATE)
                .map(|(_, payload)| payload.clone())
                .collect();
            assert_eq!(updates.len(), 2, "no duplicate block updates per toggle");
            assert_eq!(
                updates
                    .iter()
                    .filter(|p| **p == block_update_payload((8, 64, 8), expected_lower))
                    .count(),
                1
            );
            assert_eq!(
                updates
                    .iter()
                    .filter(|p| **p == block_update_payload((8, 65, 8), expected_upper))
                    .count(),
                1
            );
            let queued = queued_block_updates_for(&world, &bob);
            assert_eq!(
                queued
                    .iter()
                    .filter(|p| {
                        **p == block_update_payload((8, 64, 8), expected_lower)
                            || **p == block_update_payload((8, 65, 8), expected_upper)
                    })
                    .count(),
                2
            );
        }

        // 红石队列收敛后不应再产生额外门更新帧。
        let settled = world.tick_redstone_for(&alice, 1);
        assert_eq!(frame_count(&settled, PACKET_BLOCK_UPDATE), 0);
        assert_eq!(world.get_block_in(OVERWORLD, 8, 64, 8), Some(lower_closed));
        assert_eq!(world.get_block_in(OVERWORLD, 8, 65, 8), Some(upper_closed));
    }

    fn park_player_far(world: &Arc<PlayWorld>, uuid: &Uuid) {
        let mut players = world.players.lock_shard(uuid);
        let session = players.get_mut(uuid).unwrap();
        session.position = (500.5, 64.0, 500.5);
        session.center = (31, 31);
    }

    #[test]
    fn living_entity_gravity_matches_vanilla_acceleration_and_terminal_velocity() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(3001);
        world.spawn_frames_for(&alice, "Alice");
        park_player_far(&world, &alice);
        let id = world.natural_mobs.allocate_id();
        world.natural_mobs.insert(spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_COW,
            hostile: false,
            x: 8.5,
            y: 70.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 10.0,
            max_health: 10.0,
            bucket: 0,
        });
        assert_eq!(world.natural_mobs.vertical_velocity(OVERWORLD, id), 0.0);
        let mut expected_y = 70.0;
        let mut expected_vy = 0.0;
        let mut first_drop = 0.0;
        let mut tenth_drop = 0.0;
        let mut twentieth_drop = 0.0;
        for tick in 1..=500 {
            let prev_y = expected_y;
            world.tick_natural_mob_ai_for(&alice, tick, Some(vec![0]));
            let mob = world.natural_mobs.get(OVERWORLD, id).unwrap();
            expected_vy =
                (expected_vy - spawning::LIVING_GRAVITY) * spawning::LIVING_VERTICAL_DRAG;
            expected_y += expected_vy;
            assert!(
                (mob.y - expected_y).abs() < 1e-9,
                "tick {tick}: mob.y={} expected={expected_y}",
                mob.y
            );
            assert!(
                (world.natural_mobs.vertical_velocity(OVERWORLD, id) - expected_vy).abs() < 1e-9,
                "tick {tick}: stored vy mismatch"
            );
            let drop = prev_y - mob.y;
            match tick {
                1 => first_drop = drop,
                10 => tenth_drop = drop,
                20 => twentieth_drop = drop,
                _ => {}
            }
        }
        assert!(
            (first_drop - 0.08 * 0.98).abs() < 1e-9,
            "first tick displacement ≈ 0.0784, got {first_drop}"
        );
        assert!(tenth_drop > first_drop * 2.0, "must accelerate by tick 10");
        assert!(twentieth_drop > tenth_drop, "must keep accelerating by tick 20");
        assert!((spawning::LIVING_TERMINAL_VELOCITY + 3.92).abs() < 1e-9);
        let terminal = world.natural_mobs.vertical_velocity(OVERWORLD, id);
        assert!(
            (terminal - spawning::LIVING_TERMINAL_VELOCITY).abs() < 1e-3,
            "terminal velocity got {terminal}"
        );
        // 速度重置（传送/击退/重生）后必须重新从 0 开始积分。
        world.natural_mobs.reset_velocity(OVERWORLD, id);
        assert_eq!(world.natural_mobs.vertical_velocity(OVERWORLD, id), 0.0);
    }

    #[test]
    fn living_entity_lands_on_block_top_and_resets_vertical_velocity() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(3002);
        world.spawn_frames_for(&alice, "Alice");
        park_player_far(&world, &alice);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 4..=12 {
            for z in 4..=12 {
                world.set_block_in(OVERWORLD, x, 60, z, stone);
            }
        }
        let id = world.natural_mobs.allocate_id();
        world.natural_mobs.insert(spawning::NaturalMob {
            entity_id: id,
            uuid: spawning::NaturalMobStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            entity_type: spawning::ENTITY_ZOMBIE,
            hostile: true,
            x: 8.5,
            y: 70.0,
            z: 8.5,
            yaw: 0.0,
            pitch: 0.0,
            health: 20.0,
            max_health: 20.0,
            bucket: 0,
        });
        let mut landed = false;
        // 夜间 tick 区间避免白天灼烧干扰。
        for tick in 13_001..=13_080 {
            world.tick_natural_mob_ai_for(&alice, tick, Some(vec![0]));
            let mob = world.natural_mobs.get(OVERWORLD, id).unwrap();
            if (mob.y - 61.0).abs() < 1e-9 {
                assert_eq!(world.natural_mobs.vertical_velocity(OVERWORLD, id), 0.0);
                landed = true;
            }
            assert!(mob.y >= 61.0 - 1e-9, "mob tunnelled through floor: {}", mob.y);
        }
        assert!(landed, "mob must land with feet aligned to block top (y=61.0)");
        let mob = world.natural_mobs.get(OVERWORLD, id).unwrap();
        assert!((mob.y - 61.0).abs() < 1e-9);
        assert_eq!(world.natural_mobs.vertical_velocity(OVERWORLD, id), 0.0);
    }

    #[test]
    fn item_entity_gravity_and_terminal_velocity_match_vanilla() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(3003);
        world.spawn_frames_for(&alice, "Alice");
        park_player_far(&world, &alice);
        let item = world.registry.item_id("minecraft:apple").unwrap();
        let id = world.dropped_items.allocate_id();
        world.dropped_items.insert(drops::DroppedItem {
            entity_id: id,
            uuid: DropStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            stack: ItemStack::new(item, 1),
            x: 8.5,
            y: 70.0,
            z: 8.5,
            age_ticks: 0,
            on_ground: false,
            motion: (0.0, 0.0, 0.0),
        });
        assert!((drops::GRAVITY_PER_TICK - 0.04).abs() < 1e-12);
        assert!((drops::AIR_DRAG - 0.98).abs() < 1e-12);
        assert!((drops::TERMINAL_VELOCITY + 1.96).abs() < 1e-12);
        let mut expected_y = 70.0;
        let mut motion_y = 0.0;
        let mut first_drop = 0.0;
        let mut twentieth_drop = 0.0;
        for tick in 1..=30 {
            let prev_y = expected_y;
            world.tick_dropped_items_for(&alice, tick);
            let drop = world.dropped_items.snapshot().into_iter().next().unwrap();
            motion_y -= drops::GRAVITY_PER_TICK;
            expected_y += motion_y;
            motion_y *= drops::AIR_DRAG;
            assert!((drop.y - expected_y).abs() < 1e-9, "tick {tick}: y={}", drop.y);
            assert!((drop.motion.1 - motion_y).abs() < 1e-9, "tick {tick}: vy={}", drop.motion.1);
            if tick == 1 {
                first_drop = prev_y - drop.y;
            }
            if tick == 20 {
                twentieth_drop = prev_y - drop.y;
            }
        }
        assert!((first_drop - 0.04).abs() < 1e-9);
        assert!(twentieth_drop > first_drop * 5.0, "item must accelerate");
        // 保持在高空继续积分到终端速度（每 tick 复位 y 避免触碰世界底消失阈值）。
        for step in 0..500 {
            let tick = 31 + step;
            world.tick_dropped_items_for(&alice, tick);
            let (mut drop, meta) = world
                .dropped_items
                .snapshot_with_meta()
                .into_iter()
                .next()
                .unwrap();
            motion_y -= drops::GRAVITY_PER_TICK;
            motion_y *= drops::AIR_DRAG;
            assert!((drop.motion.1 - motion_y).abs() < 1e-9);
            drop.y = 300.0;
            drop.motion.0 = 0.0;
            drop.motion.2 = 0.0;
            world.dropped_items.replace_all(vec![(drop, meta)]);
        }
        assert!(
            (motion_y - drops::TERMINAL_VELOCITY).abs() < 1e-3,
            "item terminal velocity got {motion_y}"
        );
    }

    #[test]
    fn item_entity_lands_on_ground_and_stops() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(3004);
        world.spawn_frames_for(&alice, "Alice");
        park_player_far(&world, &alice);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 4..=12 {
            for z in 4..=12 {
                world.set_block_in(OVERWORLD, x, 60, z, stone);
            }
        }
        let item = world.registry.item_id("minecraft:apple").unwrap();
        let id = world.dropped_items.allocate_id();
        world.dropped_items.insert(drops::DroppedItem {
            entity_id: id,
            uuid: DropStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            stack: ItemStack::new(item, 1),
            x: 8.5,
            y: 70.0,
            z: 8.5,
            age_ticks: 0,
            on_ground: false,
            motion: (0.0, 0.0, 0.0),
        });
        for tick in 1..=80 {
            world.tick_dropped_items_for(&alice, tick);
            let drop = world.dropped_items.snapshot().into_iter().next().unwrap();
            assert!(drop.y >= 61.5 - 1e-9, "drop tunnelled through floor: {}", drop.y);
        }
        let drop = world.dropped_items.snapshot().into_iter().next().unwrap();
        assert!((drop.y - 61.5).abs() < 1e-9, "drop rest y={}", drop.y);
        assert_eq!(drop.motion, (0.0, 0.0, 0.0));
        assert!(drop.on_ground);
    }

    #[test]
    fn experience_orb_gravity_terminal_velocity_and_landing_match_vanilla() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(3005);
        world.spawn_frames_for(&alice, "Alice");
        park_player_far(&world, &alice);
        let id = world.xp_orbs.allocate_id();
        world.xp_orbs.insert(orbs::XpOrb {
            entity_id: id,
            uuid: OrbStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            amount: 5,
            x: 8.5,
            y: 70.0,
            z: 8.5,
            age_ticks: 0,
            claimant: None,
        });
        assert!((orbs::GRAVITY_PER_TICK - 0.03).abs() < 1e-12);
        assert!((orbs::AIR_DRAG - 0.98).abs() < 1e-12);
        assert!((orbs::TERMINAL_VELOCITY + 1.47).abs() < 1e-12);
        let mut expected_y = 70.0;
        let mut motion_y = 0.0;
        let mut first_drop = 0.0;
        for tick in 1..=500 {
            let prev_y = expected_y;
            world.tick_xp_orbs_for(&alice, tick);
            let orb = world.xp_orbs.snapshot().into_iter().next().unwrap();
            motion_y -= orbs::GRAVITY_PER_TICK;
            expected_y += motion_y;
            motion_y *= orbs::AIR_DRAG;
            assert!((orb.y - expected_y).abs() < 1e-9, "tick {tick}: y={}", orb.y);
            assert!(
                (world.xp_orbs.vertical_velocity(OVERWORLD, id) - motion_y).abs() < 1e-9,
                "tick {tick}: stored vy mismatch"
            );
            if tick == 1 {
                first_drop = prev_y - orb.y;
            }
        }
        assert!((first_drop - 0.03).abs() < 1e-9);
        assert!(
            (motion_y - orbs::TERMINAL_VELOCITY).abs() < 1e-3,
            "orb terminal velocity got {motion_y}"
        );

        // 落地：对齐支撑方块顶面 (+0.3 约定) 并清零速度。
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(3006);
        world.spawn_frames_for(&alice, "Alice");
        park_player_far(&world, &alice);
        let stone = world.registry.block_state_id("minecraft:stone").unwrap();
        for x in 4..=12 {
            for z in 4..=12 {
                world.set_block_in(OVERWORLD, x, 60, z, stone);
            }
        }
        let id = world.xp_orbs.allocate_id();
        world.xp_orbs.insert(orbs::XpOrb {
            entity_id: id,
            uuid: OrbStore::stable_uuid(id),
            dimension: OVERWORLD.to_string(),
            amount: 5,
            x: 8.5,
            y: 70.0,
            z: 8.5,
            age_ticks: 0,
            claimant: None,
        });
        for tick in 1..=80 {
            world.tick_xp_orbs_for(&alice, tick);
            let orb = world.xp_orbs.snapshot().into_iter().next().unwrap();
            assert!(orb.y >= 61.3 - 1e-9, "orb tunnelled through floor: {}", orb.y);
        }
        let orb = world.xp_orbs.snapshot().into_iter().next().unwrap();
        assert!((orb.y - 61.3).abs() < 1e-9, "orb rest y={}", orb.y);
        assert_eq!(world.xp_orbs.vertical_velocity(OVERWORLD, id), 0.0);
    }

    #[test]
    fn projectile_gravity_drag_and_terminal_velocity_match_vanilla_bytecode() {
        use crate::projectiles::{Projectile, ProjectileKind};
        assert!((ProjectileKind::Arrow.gravity() - 0.05).abs() < 1e-12);
        assert!((ProjectileKind::Snowball.gravity() - 0.03).abs() < 1e-12);
        assert!((ProjectileKind::Egg.gravity() - 0.03).abs() < 1e-12);
        assert!((ProjectileKind::EnderPearl.gravity() - 0.03).abs() < 1e-12);
        for kind in [
            ProjectileKind::Arrow,
            ProjectileKind::Snowball,
            ProjectileKind::Egg,
            ProjectileKind::EnderPearl,
        ] {
            assert!((kind.air_drag() - 0.99).abs() < 1e-12);
        }
        // Arrow: 先 move，再 *0.99，再 -0.05；终端速度 -0.05/(1-0.99) = -5.0。
        let mut arrow = Projectile::launch(
            1,
            Uuid::nil(),
            OVERWORLD,
            ProjectileKind::Arrow,
            8.5,
            70.0,
            8.5,
            0.0,
            0.0,
        );
        arrow.vx = 0.0;
        arrow.vy = 0.0;
        arrow.vz = 0.0;
        arrow.step();
        assert!((arrow.vy + 0.05).abs() < 1e-12);
        for _ in 0..1000 {
            arrow.step();
        }
        let arrow_terminal = -0.05 / (1.0 - 0.99);
        assert!(
            (arrow.vy - arrow_terminal).abs() < 1e-3,
            "arrow terminal vy={}",
            arrow.vy
        );
        // Throwable（雪球/鸡蛋/末影珍珠）：先 -0.03 再 *0.99 再 move；终端速度 -2.97。
        for kind in [
            ProjectileKind::Snowball,
            ProjectileKind::Egg,
            ProjectileKind::EnderPearl,
        ] {
            let mut p = Projectile::launch(
                2,
                Uuid::nil(),
                OVERWORLD,
                kind,
                8.5,
                70.0,
                8.5,
                0.0,
                0.0,
            );
            p.vx = 0.0;
            p.vy = 0.0;
            p.vz = 0.0;
            let y0 = p.y;
            p.step();
            assert!((p.vy + 0.03 * 0.99).abs() < 1e-12, "{kind:?} first vy");
            assert!((p.y - (y0 - 0.03 * 0.99)).abs() < 1e-12, "{kind:?} first dy");
            for _ in 0..1000 {
                p.step();
            }
            let terminal = -0.03 * 0.99 / (1.0 - 0.99);
            assert!(
                (p.vy - terminal).abs() < 1e-3,
                "{kind:?} terminal vy={}",
                p.vy
            );
        }
    }

    #[test]
    fn primed_tnt_falls_with_vanilla_gravity_and_drag() {
        let _guard = TEST_LOCK.lock().unwrap();
        let world = test_world(Menus::default());
        let alice = Uuid::from_u128(3007);
        world.spawn_frames_for(&alice, "Alice");
        let tnt = world
            .registry
            .block_state_id("minecraft:tnt[unstable=false]")
            .unwrap();
        world.set_block_in(OVERWORLD, 8, 100, 8, tnt);
        let _ = world.prime_tnt_for(&alice, OVERWORLD, 8, 100, 8);
        let mut prev_y = 100.5;
        let mut vy = 0.0;
        for tick in 1..=5 {
            let frames = world.tick_tnt_fuses_for(&alice, tick);
            let teleport = frames
                .iter()
                .find(|(name, _)| *name == PACKET_TELEPORT_ENTITY)
                .expect("falling TNT should emit teleport_entity");
            let mut idx = 0;
            let _id = crate::codec::read_varint(&teleport.1, &mut idx).unwrap();
            let _x = crate::codec::read_f64_be(&teleport.1, &mut idx).unwrap();
            let y = crate::codec::read_f64_be(&teleport.1, &mut idx).unwrap();
            // 原版 26.4.1 `PrimedTnt#tick`：先 applyGravity(vy -= 0.04)，
            // 再按未乘空气阻力的 vy 移动并落地检测，最后 vy *= 0.98。
            vy -= 0.04;
            let expected_y = prev_y + vy;
            vy *= 0.98;
            assert!(
                (y - expected_y).abs() < 1e-9,
                "tick {tick}: TNT y={y} expected={expected_y}"
            );
            assert!(y < prev_y);
            prev_y = y;
        }
        // 推进到引信结束以移除静态表中的实体，避免后续测试复用同一 world 地址时残留。
        for tick in 6..=explosions::FUSE_TICKS {
            world.tick_tnt_fuses_for(&alice, tick);
        }
    }
