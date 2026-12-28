//! 管理命令（OP / 白名单 / 封禁 / 踢出）、OP 权限门禁与登录准入集成测试。

use std::path::PathBuf;

use bytes::BytesMut;
use qexed_packet::net_types::GameProfile;
use qexed_play_world::PlayWorld;
use qexed_play_world::codec::{
    PACKET_DISCONNECT, PACKET_SYSTEM_CHAT, SERVERBOUND_CHAT_COMMAND, read_varint, write_string,
    write_varint,
};
use qexed_play_world::GameMode;
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_world_plugin::VanillaWorldPlugin;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_admin_cmd_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn manager_with_vanilla() -> PluginManager {
    let root = temp_dir("manager");
    let loader = StaticLoader::new();
    loader
        .register_builtin(VanillaWorldPlugin::manifest(), || {
            Box::new(VanillaWorldPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(root.clone());
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "unexpected failures: {:?}", report.failures);
    manager
}

fn chat_command(input: &str) -> BytesMut {
    let mut body = Vec::new();
    write_string(&mut body, input);
    let mut out = Vec::new();
    write_varint(&mut out, SERVERBOUND_CHAT_COMMAND);
    out.extend_from_slice(&body);
    BytesMut::from(&out[..])
}

fn system_text(frames: &[(&'static str, Vec<u8>)]) -> String {
    let mut out = String::new();
    for (name, payload) in frames {
        if *name == PACKET_SYSTEM_CHAT {
            let mut pos = 2;
            if let Some(len) = read_varint(payload, &mut pos)
                && let Ok(text) = std::str::from_utf8(&payload[pos..pos + len as usize])
            {
                out.push_str(text);
                out.push('\n');
            }
        }
    }
    out
}

fn player(id: u128, name: &str) -> GameProfile {
    GameProfile {
        uuid: uuid::Uuid::from_u128(id),
        username: name.to_string(),
        properties: Vec::new(),
    }
}

#[test]
fn admin_commands_manage_operators_whitelist_and_bans() {
    let manager = manager_with_vanilla();
    let admin_dir = temp_dir("admin");
    let world = PlayWorld::with_admin(manager.core(), 0, None, Some(admin_dir.clone()), false);
    let alice = player(1, "Alice");
    let bob = player(2, "Bob");
    let carol = player(3, "Carol");
    for p in [&alice, &bob, &carol] {
        world.spawn_frames_for(&p.uuid, &p.username);
    }

    // 非 OP 玩家不能执行管理/作弊命令。
    let denied = world.handle_inbound_for(&alice.uuid, &chat_command("gamemode survival"));
    assert!(system_text(&denied).contains("权限"), "expected permission denial");
    assert_eq!(
        world.session_snapshot(&alice.uuid).unwrap().game_mode,
        GameMode::Creative
    );
    let denied = world.handle_inbound_for(&alice.uuid, &chat_command("op Bob"));
    assert!(system_text(&denied).contains("权限"));
    assert!(!world.admin_snapshot().is_operator(&bob.uuid, "Bob"));

    // 授予 Alice OP 后即可执行；Alice 可在线授予 Bob OP。
    assert!(world.set_operator_for(Some(alice.uuid), "Alice", true));
    let reply = world.handle_inbound_for(&alice.uuid, &chat_command("gamemode survival"));
    assert_eq!(
        world.session_snapshot(&alice.uuid).unwrap().game_mode,
        GameMode::Survival
    );
    assert!(system_text(&reply).contains("游戏模式"));

    let reply = world.handle_inbound_for(&alice.uuid, &chat_command("op Bob"));
    assert!(system_text(&reply).contains("Bob"));
    assert!(world.admin_snapshot().is_operator(&bob.uuid, "Bob"));
    assert!(admin_dir.join("ops.json").exists());

    // 白名单：开关、添加、列表、移除。
    let reply = world.handle_inbound_for(&bob.uuid, &chat_command("whitelist on"));
    assert!(system_text(&reply).contains("白名单"));
    assert!(world.admin_snapshot().whitelist_enabled());
    let reply = world.handle_inbound_for(&bob.uuid, &chat_command("whitelist add Carol"));
    assert!(system_text(&reply).contains("Carol"));
    let reply = world.handle_inbound_for(&bob.uuid, &chat_command("whitelist list"));
    assert!(system_text(&reply).contains("Carol"));
    assert!(admin_dir.join("whitelist.json").exists());

    // 封禁 / 解封。
    let reply = world.handle_inbound_for(&bob.uuid, &chat_command("ban Carol griefing"));
    assert!(system_text(&reply).contains("已封禁"));
    let snapshot = world.admin_snapshot();
    assert!(snapshot.is_banned(&carol.uuid, "Carol"));
    assert_eq!(
        snapshot
            .ban_entry(&carol.uuid, "Carol")
            .map(|entry| entry.reason.as_str()),
        Some("griefing")
    );
    assert!(admin_dir.join("banned-players.json").exists());

    // 在线被封禁目标在下一次 tick 收到 disconnect 帧（26.4.1 Component NBT）。
    let carol_tick = world.on_tick_for(&carol.uuid, 1);
    let disconnect = carol_tick
        .iter()
        .find(|(name, _)| *name == PACKET_DISCONNECT)
        .expect("banned online player must receive disconnect");
    assert_eq!(disconnect.1.first().copied(), Some(0x08));

    // 登录准入：白名单开启 -> Carol 被拒；加入白名单 -> 通过；封禁优先。
    assert!(world.login_rejection(&carol.uuid, "Carol").is_some());
    let reply = world.handle_inbound_for(&bob.uuid, &chat_command("whitelist add Carol"));
    assert!(system_text(&reply).contains("已在白名单"));
    let rejection = world.login_rejection(&carol.uuid, "Carol");
    assert!(
        rejection
            .as_deref()
            .is_some_and(|text| text.contains("banned") && text.contains("griefing")),
        "unexpected rejection: {rejection:?}"
    );
    let reply = world.handle_inbound_for(&bob.uuid, &chat_command("pardon Carol"));
    assert!(system_text(&reply).contains("解封"));
    assert!(world.login_rejection(&carol.uuid, "Carol").is_none());

    let reply = world.handle_inbound_for(&bob.uuid, &chat_command("whitelist remove Carol"));
    assert!(system_text(&reply).contains("移出白名单"));
    assert!(world.login_rejection(&carol.uuid, "Carol").is_some());
    let reply = world.handle_inbound_for(&bob.uuid, &chat_command("whitelist off"));
    assert!(system_text(&reply).contains("关闭"));
    assert!(world.login_rejection(&carol.uuid, "Carol").is_none());

    // 取消 OP。
    let reply = world.handle_inbound_for(&alice.uuid, &chat_command("deop Bob"));
    assert!(system_text(&reply).contains("取消"));
    assert!(!world.admin_snapshot().is_operator(&bob.uuid, "Bob"));
    let denied = world.handle_inbound_for(&bob.uuid, &chat_command("time set 1000"));
    assert!(system_text(&denied).contains("权限"));

    // 踢出在线玩家；离线目标提示。
    let reply = world.handle_inbound_for(&alice.uuid, &chat_command("kick Bob bye"));
    assert!(system_text(&reply).contains("踢出"));
    let bob_tick = world.on_tick_for(&bob.uuid, 2);
    let disconnect = bob_tick
        .iter()
        .find(|(name, _)| *name == PACKET_DISCONNECT)
        .expect("kicked player must receive disconnect");
    assert_eq!(disconnect.1.first().copied(), Some(0x08));
    let reply = world.handle_inbound_for(&alice.uuid, &chat_command("kick Nobody"));
    assert!(system_text(&reply).contains("不在线"));
}

#[test]
fn admin_files_reload_from_save_dir() {
    let manager = manager_with_vanilla();
    let admin_dir = temp_dir("reload");
    let alice = player(11, "ReloadAlice");
    let bob = player(12, "ReloadBob");
    {
        let world = PlayWorld::with_admin(manager.core(), 0, None, Some(admin_dir.clone()), true);
        world.spawn_frames_for(&alice.uuid, &alice.username);
        assert!(world.set_operator_for(Some(alice.uuid), "ReloadAlice", true));
        world.set_whitelist_enabled(true);
        assert!(world.add_whitelist_for(&alice.uuid, "ReloadAlice"));
        assert!(world.ban_for(&bob.uuid, "ReloadBob", "test", "console"));
    }
    let world = PlayWorld::with_admin(manager.core(), 0, None, Some(admin_dir.clone()), true);
    let snapshot = world.admin_snapshot();
    assert!(snapshot.is_operator(&alice.uuid, "ReloadAlice"));
    assert!(snapshot.is_whitelisted(&alice.uuid, "ReloadAlice"));
    assert!(snapshot.is_banned(&bob.uuid, "ReloadBob"));
    assert!(snapshot.whitelist_enabled());
    assert!(world.login_rejection(&bob.uuid, "ReloadBob").is_some());
}
