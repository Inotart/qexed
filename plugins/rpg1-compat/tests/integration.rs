//! 集成测试：用真实 `EventBatch` JSON 帧驱动 `dispatch`，断言 `ActionBatch` 输出。

use std::io::Cursor;

use qexed_plugin::process::{
    OP_CALL, PROTOCOL_VERSION, STATUS_OK, decode_process_response, encode_call_request,
    encode_process_response, read_process_frame, write_process_frame,
};
use qexed_plugin_api::{ActionBatch, DISPATCH_METHOD, EventBatch, ExternalAction, ExternalEvent, ExternalPlayer};
use qexed_rpg1_compat::pyrpc::{PYRPC_CHANNEL, decode_mod_event};
use qexed_rpg1_compat::runtime::{Runtime, dispatch, dispatch_bytes};
use serde_json::{Value, json};

fn alice() -> ExternalPlayer {
    ExternalPlayer {
        uuid: "00000000-0000-0000-0000-000000000001".into(),
        username: "Alice".into(),
        entity_id: 7,
        dimension: "minecraft:overworld".into(),
        language: "zh-CN".into(),
        game_mode: 0,
        x: 0.0,
        y: 64.0,
        z: 0.0,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}

fn npc_interact() -> ExternalEvent {
    ExternalEvent::NpcInteract {
        player: alice(),
        key: "boss_goblin".into(),
        entity_id: 1234,
        dimension: "minecraft:overworld".into(),
        x: 4.0,
        y: 64.0,
        z: 4.0,
        yaw: 0.0,
        pitch: 0.0,
        action: "attack".into(),
        hand: "main_hand".into(),
        configured_event: "attack".into(),
    }
}

fn action_json(action: &ExternalAction) -> Value {
    serde_json::to_value(action).expect("serialize action")
}

fn find_system_message(actions: &[ExternalAction], needle: &str) -> bool {
    actions.iter().any(|a| matches!(a, ExternalAction::SystemMessage(s) if s.contains(needle)))
}

#[test]
fn join_and_entitylevel_set_produce_meta_and_player_kv() {
    let mut runtime = Runtime::default();
    let batch = EventBatch::from_json(
        format!(
            r#"{{"events":[
                {{"PlayerJoin":{{"player":{}}}}},
                {{"Command":{{"player":{},"command":"/entitylevel set 7"}}}}
            ]}}"#,
            serde_json::to_string(&alice()).unwrap(),
            serde_json::to_string(&alice()).unwrap()
        )
        .as_bytes(),
    )
    .expect("valid EventBatch JSON");
    let actions = dispatch(&mut runtime, &batch).actions;
    assert!(find_system_message(&actions, "-> 7"));
    let meta = actions
        .iter()
        .rev()
        .find(|a| matches!(action_json(a)["SetPlayerMeta"]["value"], Value::Object(_)) && action_json(a)["SetPlayerMeta"]["namespace"] == "qexed:entity_level")
        .expect("player level meta");
    assert_eq!(action_json(meta)["SetPlayerMeta"]["value"], json!({"Int": 7}));
    let broadcast = actions
        .iter()
        .rev()
        .find(|a| matches!(a, ExternalAction::SendPluginMessage { channel, .. } if channel == "qexed:entity_meta"))
        .expect("entity_meta broadcast");
    match broadcast {
        ExternalAction::SendPluginMessage { data, viewer, .. } => {
            assert_eq!(data, b"00000000-0000-0000-0000-000000000001|7||false");
            assert!(viewer.is_none());
        }
        _ => unreachable!(),
    }
    // 等级变化传播到 level_stats 饥饿池 KV。
    assert!(actions.iter().any(|a| action_json(a)["SetPlayerMeta"]["key"] == "hunger_pool"));
}

#[test]
fn entitymodel_info_emits_upsert_with_cet_name() {
    let mut runtime = Runtime::default();
    let frames = EventBatch {
        events: vec![
            npc_interact(),
            ExternalEvent::Command {
                player: alice(),
                command: "/entitymodel set qexed:zombie".into(),
            },
            ExternalEvent::Command {
                player: alice(),
                command: "/entitymodel info".into(),
            },
        ],
    };
    let actions = dispatch(&mut runtime, &frames).actions;
    assert!(find_system_message(&actions, "§6[Model] §f类型=minecraft:zombie"));
    let upsert = actions
        .iter()
        .find(|a| matches!(a, ExternalAction::EntityUpsert { key, .. } if key == "boss_goblin"))
        .expect("entity upsert");
    assert_eq!(action_json(upsert)["EntityUpsert"]["display_name"], "@cet_zombie@");
    let meta = actions
        .iter()
        .find(|a| action_json(a)["SetEntityMeta"]["key"] == "model_id")
        .expect("model_id meta");
    assert_eq!(action_json(meta)["SetEntityMeta"]["value"], json!({"String": "qexed:zombie"}));
}

#[test]
fn hudinfo_commands_emit_zlib_messagepack_and_json_equivalent() {
    let mut runtime = Runtime::default();
    let frames = EventBatch {
        events: vec![
            ExternalEvent::Command {
                player: alice(),
                command: "/hudinfo pos off".into(),
            },
            ExternalEvent::Command {
                player: alice(),
                command: "/hudinfo gameplay 测试玩法".into(),
            },
        ],
    };
    let actions = dispatch(&mut runtime, &frames).actions;
    let pyrpc = actions
        .iter()
        .rev()
        .find(|a| matches!(a, ExternalAction::SendPluginMessage { channel, viewer, .. } if channel == PYRPC_CHANNEL && viewer.as_deref() == Some(&alice().uuid)))
        .expect("pyrpc message");
    match pyrpc {
        ExternalAction::SendPluginMessage { data, .. } => {
            assert_eq!(&data[..2], &[0x78, 0x9c]); // zlib header
            let (event, payload) = decode_mod_event(data).expect("decode zlib messagepack");
            assert_eq!(event, "qexed_hudinfo");
            assert_eq!(payload["gameplay"], "测试玩法");
            assert_eq!(payload["gameplay_visible"], true);
        }
        _ => unreachable!(),
    }
    let plain = actions
        .iter()
        .rev()
        .find(|a| matches!(a, ExternalAction::SendPluginMessage { channel, .. } if channel == "qexed_hudinfo"))
        .expect("plain json channel");
    match plain {
        ExternalAction::SendPluginMessage { data, .. } => {
            assert_eq!(serde_json::from_slice::<Value>(data).unwrap()["pos_visible"], false);
        }
        _ => unreachable!(),
    }
    assert!(find_system_message(&actions, "玩法: §e测试玩法"));
}

#[test]
fn level_stats_bow_compensation_and_hunger_pool() {
    let mut runtime = Runtime::default();
    let frames = EventBatch {
        events: vec![
            ExternalEvent::Command {
                player: alice(),
                command: "/entitylevel set 21".into(),
            },
            ExternalEvent::PlayerAttack {
                player: alice(),
                target: "minecraft:zombie".into(),
                target_entity_id: 99,
                target_uuid: [0; 16],
                target_player: None,
                weapon_item: "minecraft:bow".into(),
                weapon_count: 1,
                damage: 6.0,
                knockback: 0.0,
                fire_ticks: 0,
            },
            ExternalEvent::PluginMessage {
                player: alice(),
                channel: "qexed:level_stats_food".into(),
                data: br#"{"food":20,"consume":true}"#.to_vec(),
            },
            ExternalEvent::PluginMessage {
                player: alice(),
                channel: "qexed:level_stats_food".into(),
                data: br#"{"food":20,"target_food":19}"#.to_vec(),
            },
        ],
    };
    let actions = dispatch(&mut runtime, &frames).actions;
    let attack = actions
        .iter()
        .find(|a| matches!(a, ExternalAction::EntityAttackResult { .. }))
        .expect("bow EntityAttackResult at lv21");
    // 21 级：attack_damage = 1 + 0.5*20 = 11 → bonus = 10 → 箭伤 6+10=16。
    assert_eq!(action_json(attack)["EntityAttackResult"]["damage"], 16.0);
    let pools: Vec<Value> = actions
        .iter()
        .filter(|a| action_json(a)["SetPlayerMeta"]["key"] == "hunger_pool")
        .map(|a| action_json(a)["SetPlayerMeta"]["value"].clone())
        .collect();
    assert!(pools.contains(&json!({"Int": 1})), "pools={pools:?}");
    assert!(pools.contains(&json!({"Int": 0})), "pools={pools:?}");
}

#[test]
fn nameplate_cast_and_bossbar_from_json_frames() {
    let mut runtime = Runtime::default();
    let frames = EventBatch::from_json(
        format!(
            r#"{{"events":[
                {},
                {{"PluginMessage":{{"player":{{
                "uuid":"00000000-0000-0000-0000-000000000001","username":"Alice",
                "entity_id":7,"dimension":"minecraft:overworld","language":"zh-CN",
                "game_mode":0,"x":0.0,"y":64.0,"z":0.0,"yaw":0.0,"pitch":0.0,"on_ground":true
            }},"channel":"qexed:nameplate_meta","data":[123,34,101,105,100,34,58,34,98,111,115,115,95,103,111,98,108,105,110,34,44,34,103,117,97,114,100,34,58,34,103,117,97,114,100,34,125]}}}},
                {{"Command":{{"player":{{
                "uuid":"00000000-0000-0000-0000-000000000001","username":"Alice",
                "entity_id":7,"dimension":"minecraft:overworld","language":"zh-CN",
                "game_mode":0,"x":0.0,"y":64.0,"z":0.0,"yaw":0.0,"pitch":0.0,"on_ground":true
            }},"command":"/np cast 火球 2 0"}}}}
            ]}}"#,
            serde_json::to_string(&npc_interact()).unwrap()
        )
        .as_bytes(),
    )
    .unwrap();
    let actions = dispatch(&mut runtime, &frames).actions;
    assert!(find_system_message(&actions, "可打断=false"));
    let plain_cast = actions
        .iter()
        .find(|a| matches!(a, ExternalAction::SendPluginMessage { channel, data, .. } if channel == "qexed_nameplate" && String::from_utf8_lossy(data).contains("\"action\":\"cast\"")))
        .expect("cast payload");
    match plain_cast {
        ExternalAction::SendPluginMessage { data, .. } => {
            let value: Value = serde_json::from_slice(data).unwrap();
            assert_eq!(value["duration_ms"], 2000);
            assert_eq!(value["interruptible"], false);
        }
        _ => unreachable!(),
    }
    // 施法到点（2s = 40 tick）：这里用 tick=100（起始 tick=0 → deadline 40）触发 cast_end。
    let tick_actions = dispatch(
        &mut runtime,
        &EventBatch {
            events: vec![ExternalEvent::PlayerTick {
                tick: 100,
                player: alice(),
            }],
        },
    )
    .actions;
    assert!(tick_actions.iter().any(|a| matches!(a, ExternalAction::SendPluginMessage { channel, data, .. } if channel == "qexed_nameplate" && String::from_utf8_lossy(data).contains("cast_end"))));
    assert!(tick_actions
        .iter()
        .any(|a| matches!(a, ExternalAction::BossBar { title, color, .. } if title.starts_with("附魔下界合金守卫") && color == "yellow")));
}

#[test]
fn process_call_frame_roundtrip_matches_host() {
    let batch = EventBatch {
        events: vec![ExternalEvent::Command {
            player: alice(),
            command: "/entitylevel get".into(),
        }],
    };
    let request = encode_call_request(42, DISPATCH_METHOD, &batch.to_json());
    assert_eq!(request[0], PROTOCOL_VERSION);
    assert_eq!(request[5], OP_CALL);
    let mut runtime = Runtime::default();
    let payload = &request[6 + 2 + DISPATCH_METHOD.len()..];
    let reply_bytes = dispatch_bytes(&mut runtime, payload).expect("dispatch");
    let response = encode_process_response(42, STATUS_OK, &reply_bytes);
    let mut wire = Vec::new();
    write_process_frame(&mut wire, &response).unwrap();
    let mut cursor = Cursor::new(wire);
    let frame = read_process_frame(&mut cursor).unwrap().unwrap();
    let decoded = decode_process_response(&frame).unwrap();
    assert_eq!(decoded.seq, 42);
    assert!(decoded.is_ok());
    let actions = ActionBatch::from_json(&decoded.body).unwrap();
    assert!(find_system_message(&actions.actions, "= 1"));
}
