//! 示例插件集成测试：钩子聚合生效、统计字段、品牌覆盖、冷事件与经 `Door` 的端到端 Status。

use std::sync::Arc;
use std::time::Duration;

use qexed_auth::{AuthConfig, Authenticator};
use qexed_door::{ConnectionHooks, Door};
use qexed_kernel::{EventPriority, LoginSucceeded, PluginId};
use qexed_login::{LoginHooks, LoginOutcome};
use qexed_packet::net_types::GameProfile;
use qexed_play::PlayHooks;
use qexed_plugin::{PluginManager, StaticLoader};
use qexed_plugin_example::{ExamplePlugin, ExampleState};
use qexed_status::ServerSettings;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;

fn encode_varint(mut value: u32, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

fn write_string(text: &str, out: &mut Vec<u8>) {
    encode_varint(text.len() as u32, out);
    out.extend_from_slice(text.as_bytes());
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    encode_varint(payload.len() as u32, &mut out);
    out.extend_from_slice(payload);
    out
}

fn handshake_frame(protocol: i32, next_state: i32) -> Vec<u8> {
    let mut payload = Vec::new();
    encode_varint(0, &mut payload); // packet id 0 = minecraft:intention
    encode_varint(protocol as u32, &mut payload);
    write_string("localhost", &mut payload);
    payload.extend_from_slice(&25565_u16.to_be_bytes());
    encode_varint(next_state as u32, &mut payload);
    frame(&payload)
}

async fn read_varint<R: AsyncReadExt + Unpin>(reader: &mut R) -> std::io::Result<i32> {
    let mut result: u32 = 0;
    let mut shift = 0;
    loop {
        let byte = reader.read_u8().await?;
        result |= ((byte & 0x7f) as u32) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift >= 35 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "varint too long",
            ));
        }
    }
    Ok(result as i32)
}

async fn read_packet<R: AsyncReadExt + Unpin>(reader: &mut R) -> std::io::Result<Vec<u8>> {
    let len = read_varint(reader).await? as usize;
    let mut payload = vec![0_u8; len];
    reader.read_exact(&mut payload).await?;
    Ok(payload)
}

fn temp_base(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_example_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

#[test]
fn example_plugin_registers_hooks_and_reports_stats() {
    let base = temp_base("hooks");
    let state = Arc::new(ExampleState::new());
    let loader = StaticLoader::new();
    let plugin_state = state.clone();
    loader
        .register_builtin(ExamplePlugin::manifest(), move || {
            Box::new(ExamplePlugin::with_state(plugin_state.clone()))
        })
        .unwrap();
    assert_eq!(ExamplePlugin::manifest().id, ExamplePlugin::ID);

    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(report.is_enabled(ExamplePlugin::ID), "report: {report:?}");
    assert!(!report.has_errors(), "report: {report:?}");

    // 订阅统一冷事件：登录成功应发布 LoginSucceeded。
    let events = manager.shared().events().clone();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen_login = seen.clone();
    events.subscribe::<LoginSucceeded, _>(EventPriority::Normal, move |event| {
        seen_login.lock().unwrap().push(event.protocol);
    });

    let hooks = manager.hooks();
    assert_eq!(hooks.plugin_ids(), vec![PluginId::new(ExamplePlugin::ID)]);

    // 实时 tick：`manager.run_tick()` 驱动系统并发布 TickEvent，示例插件计数递增。
    assert_eq!(state.server_ticks(), 0);
    let report0 = manager.run_tick();
    let report1 = manager.run_tick();
    assert_eq!((report0.tick, report1.tick), (0, 1));
    assert_eq!(state.server_ticks(), 2);
    assert_eq!(manager.tick(), 2);

    let status = ConnectionHooks::status_hooks(&hooks).expect("status hooks");
    let mut response = serde_json::json!({"version": {"name": "qexed"}});
    status.on_status_response(779, &mut response);
    assert_eq!(response["qexed_example"]["status_requests"], 1);
    assert_eq!(response["qexed_example"]["login_successes"], 0);
    assert_eq!(response["qexed_example"]["server_ticks"], 2);

    let login = ConnectionHooks::login_hooks(&hooks).expect("login hooks");
    let mut username = "Alex".to_string();
    login.on_username(779, &mut username);
    assert_eq!(state.usernames(), vec!["Alex".to_string()]);
    LoginHooks::on_login_success(&hooks, 779, &LoginOutcome::Disconnected);
    assert_eq!(state.login_successes(), 1);
    assert_eq!(*seen.lock().unwrap(), vec![779]);

    let configuration =
        ConnectionHooks::configuration_hooks(&hooks).expect("configuration hooks");
    assert_eq!(configuration.server_brand(), "qexed-example");

    let play = ConnectionHooks::play_hooks(&hooks).expect("play hooks");
    let profile = GameProfile::default();
    let mut baseline = Vec::new();
    PlayHooks::on_play_enter(&hooks, 779, &profile, &mut baseline);
    PlayHooks::on_play_exit(&hooks, 779);
    assert!(play.tick_interval().is_none());
    assert_eq!(state.play_entries(), 1);
    assert_eq!(state.play_exits(), 1);

    // 连接生命周期观测器由 HookRegistry 转发。
    let peer: std::net::SocketAddr = "127.0.0.1:25565".parse().unwrap();
    ConnectionHooks::on_connection_open(&hooks, peer);
    ConnectionHooks::on_connection_close(&hooks, peer);
    assert_eq!(state.connections_opened(), 1);
    assert_eq!(state.connections_closed(), 1);

    // 退出清理：插件 cleanup 移除全部钩子与 TickEvent 订阅。
    assert!(manager.shutdown().is_empty());
    assert!(manager.hooks().is_empty());
    assert!(manager.host().list().is_empty());
    // 卸载后 tick 不再驱动示例插件。
    manager.run_tick();
    assert_eq!(state.server_ticks(), 2);
    let _ = std::fs::remove_dir_all(&base);
}

#[tokio::test]
async fn status_connection_served_through_door_with_example_plugin() {
    let base = temp_base("door");
    let loader = StaticLoader::new();
    loader
        .register_builtin(ExamplePlugin::manifest(), || Box::new(ExamplePlugin::new()))
        .unwrap();
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&base.join("plugins")).clone();
    assert!(report.is_enabled(ExamplePlugin::ID), "report: {report:?}");

    let settings = ServerSettings {
        motd: "Example Plugin Test".to_string(),
        online_mode: false,
        io_timeout: Duration::from_secs(4),
        ..ServerSettings::default()
    };
    let authenticator =
        Arc::new(Authenticator::new_mojang(AuthConfig::default()).expect("authenticator"));
    let hooks: Arc<dyn ConnectionHooks> = Arc::new(manager.hooks());
    let door = Door::bind_with_hooks("127.0.0.1:0", settings, authenticator, hooks)
        .await
        .expect("bind_with_hooks");
    let addr = door.local_addr().expect("local_addr");
    let (tx, rx) = watch::channel(false);
    let handle = tokio::spawn(async move { door.run(rx).await });

    let mut stream = TcpStream::connect(addr).await.expect("connect");
    stream
        .write_all(&handshake_frame(779, 1))
        .await
        .expect("send handshake");
    // status_request：packet id 0，空载荷。
    stream.write_all(&[0x01, 0x00]).await.expect("send status_request");
    stream.flush().await.expect("flush");

    let payload = tokio::time::timeout(Duration::from_secs(5), read_packet(&mut stream))
        .await
        .expect("timeout waiting status_response")
        .expect("read status_response");
    // payload = VarInt(id=0) + String(json)
    let mut slice = &payload[..];
    assert_eq!(slice[0], 0, "status_response packet id");
    slice = &slice[1..];
    // 解码字符串长度 VarInt。
    let mut len: usize = 0;
    let mut shift = 0;
    let mut idx = 0;
    loop {
        let byte = slice[idx];
        idx += 1;
        len |= ((byte & 0x7f) as usize) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    let json_text = std::str::from_utf8(&slice[idx..idx + len]).expect("utf8 json");
    let json: serde_json::Value = serde_json::from_str(json_text).expect("status json");
    assert_eq!(json["qexed_example"]["status_requests"], 1);
    assert_eq!(json["qexed_example"]["connections_opened"], 1);

    // ping_request（id 1, i64=42）→ pong_response 回显。
    let mut ping = Vec::new();
    encode_varint(1, &mut ping);
    ping.extend_from_slice(&42_i64.to_be_bytes());
    stream.write_all(&frame(&ping)).await.expect("send ping");
    stream.flush().await.expect("flush");
    let pong = tokio::time::timeout(Duration::from_secs(5), read_packet(&mut stream))
        .await
        .expect("timeout waiting pong")
        .expect("read pong");
    assert_eq!(pong[0], 1);
    assert_eq!(&pong[1..9], &42_i64.to_be_bytes());

    drop(stream);
    let _ = tx.send(true);
    let result = tokio::time::timeout(Duration::from_secs(3), handle)
        .await
        .expect("door stop timeout")
        .expect("door join");
    result.expect("door run");

    // 清理钩子并确认插件清理逻辑正常。
    manager.shutdown();
    assert!(manager.hooks().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}
