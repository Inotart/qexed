//! 隔离端到端验证 MIT 大厅原生 DLL 插件在真实 `qexed_server` 中的绑定与派发。
//!
//! 覆盖：
//! - 独立临时 `QEXED_ROOT` / `QEXED_PLUGINS_DIR` 与随机空闲端口启动真实 `qexed_server`，
//!   放置 `qexed.lobby.native` 的 `plugin.toml`、已编译 DLL 与 `config/lobby.toml`，
//!   设置 `QEXED_PLAY_EVENT_SERVICE=qexed.lobby.native`：断言插件发现/启用/无失败、
//!   `install_external_bridge` 绑定成功、`Done (` 且无 panic，随后 stdin `stop` 干净退出；
//! - 同目录 DLL 经内核 `NativeLoader` 在进程内由 `install_external_bridge` 绑定，
//!   通过 `external_bridge::dispatch_batch` 发送 `ExternalEvent::Command` /
//!   `ExternalEvent::PluginMessage`，验证真实 `qexed_native_call("dispatch")` 返回预期
//!   `EventBatch → ActionBatch`（`/server` 服务器列表、`/lobby` 提示与 `GetServers` 回显）；
//! - `QEXED_PLAY_EVENT_SERVICE=qexed.lobby.acl.native` 同样绑定并拒绝无权限 `/gamemode`。
//! - `QEXED_PLAY_EVENT_SERVICES=qexed.lobby.acl.native,qexed.lobby.native` 同时启用两个
//!   大厅 DLL 的多消费者扇出：断言两者均被绑定，ACL 拒绝 `/gamemode creative` 并短路
//!   后续 sink，`/server` 返回大厅服务器列表、`/lobby` 返回用法提示。
//!
//! 扇出语义（见 `qexed_play_world::external_bridge` 模块文档）：按服务名顺序对每条事件
//! 派发，合并 `ActionBatch`；`Command`/`Chat` 事件任一 sink 返回非空动作（拒绝哨兵）
//! 时短路后续 sink，权限/过滤类服务应排在前面。
//!
//! 记录的运行期限制（与插件 README 审计一致）：
//! - **游戏内事件触发**：桥接仅在 `PlayWorld` 处理在线玩家事件（Command/Chat/Join/PluginMessage 等）
//!   时派发；控制台/RCON 命令以 nil UUID 执行，不经过 `ExternalEvent::Command`。
//!   本测试用真实服务端进程验证绑定/启动/插件清单，用进程内 `CoreSdk::call_remote` →
//!   `NativeRemoteService` → DLL `qexed_native_call("dispatch")` 验证动作批次，避免触碰用户窗口与 5 服。
//! - 客户端命令树/Tab 补全裁剪（E4）、全服广播与 Leave 动作消费（E11）、代理入站状态透传（E5）
//!   等属宿主 ABI 缺口，本测试不作越界断言。

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use qexed_play_world::external_bridge::{self, ExternalAction, ExternalEvent, ExternalPlayer};
use qexed_plugin::PluginManager;
use qexed_rcon::{RconPacket, TYPE_AUTH, TYPE_AUTH_RESPONSE, TYPE_EXEC, read_packet, write_packet};
use tokio::net::TcpStream as AsyncTcpStream;
use tokio::sync::Mutex;

const LOBBY_ID: &str = "qexed.lobby.native";
const ACL_ID: &str = "qexed.lobby.acl.native";
const LOBBY_LIB: &str = "qexed_lobby_native";
const ACL_LIB: &str = "qexed_lobby_acl_native";
const RCON_PASSWORD: &str = "lobby-bridge-e2e-pass";

/// 三项测试共享进程级 `QEXED_PLAY_EVENT_SERVICE` 环境变量与 `external_bridge` 单例，
/// 即使不传 `--test-threads=1` 也须串行执行；使用异步 Mutex 避免持同步锁跨 await。
static TEST_LOCK: Mutex<()> = Mutex::const_new(());

struct TestServer {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout_path: PathBuf,
    stderr_path: PathBuf,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl TestServer {
    /// 通过 stdin 发送 `stop` 触发服务端优雅退出；超时则强杀并失败。
    fn stop_cleanly(&mut self) {
        if let Some(stdin) = self.stdin.as_mut() {
            let _ = stdin.write_all(b"stop\n");
            let _ = stdin.flush();
        }
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(status) = self
                .child
                .try_wait()
                .expect("poll qexed_server exit status")
            {
                assert!(status.success(), "qexed_server exited abnormally: {status}");
                return;
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!("qexed_server did not exit cleanly after `stop`");
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("free port")
        .local_addr()
        .unwrap()
        .port()
}

fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_lobby_native_bridge_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../")
        .canonicalize()
        .expect("workspace root")
}

fn lib_file_name(entry: &str) -> String {
    format!(
        "{}{}{}",
        std::env::consts::DLL_PREFIX,
        entry,
        std::env::consts::DLL_SUFFIX
    )
}

/// 定位（必要时编译）独立 workspace 产出的 cdylib。
fn compiled_native_lib(plugin_dir: &str, entry: &str) -> PathBuf {
    let file = lib_file_name(entry);
    let target_debug = workspace_root().join("target/debug");
    let path = target_debug.join(&file);
    if path.is_file() {
        return path;
    }
    let manifest = workspace_root().join("plugins").join(plugin_dir).join("Cargo.toml");
    let status = Command::new("cargo")
        .args(["build", "--offline", "--locked", "--manifest-path"])
        .arg(&manifest)
        .status()
        .expect("build native lobby plugin");
    assert!(status.success(), "failed to build {manifest:?}");
    assert!(path.is_file(), "native library missing: {}", path.display());
    path
}

fn install_native_plugin(
    root: &Path,
    plugin_dir: &str,
    id: &str,
    entry: &str,
    dll: &Path,
    configs: &[(&str, &str)],
) {
    let dir = root.join("plugins").join(id);
    let config_dir = dir.join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    let manifest = workspace_root()
        .join("plugins")
        .join(plugin_dir)
        .join("plugin.toml");
    std::fs::copy(manifest, dir.join("plugin.toml")).unwrap();
    std::fs::copy(dll, dir.join(lib_file_name(entry))).unwrap();
    for (name, content) in configs {
        std::fs::write(config_dir.join(name), content).unwrap();
    }
}

const LOBBY_TEST_CONFIG: &str = r#"
enable = true
status_channel = "qexed:lobby_status"

[status_menu]
enable_status_menu = false
menu_id = ""
bungeecord_channel = "bungeecord:main"
send_get_servers_response = true
send_server_name_response = true

[[servers.list]]
id = "lobby"
display_name = "大厅"
status = "online"

[[servers.list]]
id = "survival"
display_name = "生存"
status = "offline"
"#;

fn start_server_with_services(
    root: &Path,
    service: Option<&str>,
    services: &[&str],
    game_port: u16,
    rcon_port: u16,
) -> TestServer {
    std::fs::write(
        root.join("server.properties"),
        format!(
            "server-ip=127.0.0.1\nserver-port={game_port}\nmotd=qexed lobby bridge e2e\nonline-mode=false\nmax-players=20\nnetwork-compression-threshold=-1\nenable-rcon=true\nrcon.port={rcon_port}\nrcon.password={RCON_PASSWORD}\nlevel-name=world\n"
        ),
    )
    .unwrap();
    let stdout_path = root.join("server.out.log");
    let stderr_path = root.join("server.err.log");
    let stdout = std::fs::File::create(&stdout_path).unwrap();
    let stderr = std::fs::File::create(&stderr_path).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_qexed_server"));
    command
        .current_dir(root)
        .env("QEXED_ROOT", root)
        .env("QEXED_CONFIG_ROOT", root)
        .env("QEXED_PLUGINS_DIR", root.join("plugins"))
        .env("QEXED_BIND", format!("127.0.0.1:{game_port}"))
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .env("QEXED_TICK_INTERVAL_MS", "50")
        .env_remove("QEXED_PLAY_EVENT_SERVICE")
        .env_remove("QEXED_PLAY_EVENT_SERVICES");
    if let Some(service) = service {
        command.env("QEXED_PLAY_EVENT_SERVICE", service);
    }
    if !services.is_empty() {
        command.env("QEXED_PLAY_EVENT_SERVICES", services.join(","));
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn qexed_server");
    let stdin = child.stdin.take();
    let server = TestServer {
        child,
        stdin,
        stdout_path,
        stderr_path,
    };
    assert!(
        wait_for_port(game_port, Duration::from_secs(30)),
        "server did not bind 127.0.0.1:{game_port}; stderr:\n{}",
        std::fs::read_to_string(&server.stderr_path).unwrap_or_default()
    );
    server
}

fn start_server(root: &Path, service: &str, game_port: u16, rcon_port: u16) -> TestServer {
    start_server_with_services(root, Some(service), &[], game_port, rcon_port)
}

fn wait_for_port(port: u16, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

fn wait_for_log(path: &Path, needle: &str, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if text.contains(needle) {
            return text;
        }
        if Instant::now() >= deadline {
            panic!("log did not contain `{needle}` within {timeout:?}:\n{text}");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn assert_server_clean(log: &str, stderr_path: &Path, service: &str) {
    assert_server_clean_with_count(log, stderr_path, service, 1);
}

fn assert_server_clean_with_count(log: &str, stderr_path: &Path, label: &str, native_count: usize) {
    // 内建 21 个（17 → 21：perf.report / permission / code_of_conduct / language）+ native dll。
    let expected = 21 + native_count;
    assert!(
        log.contains(&format!(
            "plugins: discovered={expected} enabled={expected} failed=0"
        )),
        "builtins + native dll must load cleanly: {log}"
    );
    assert!(
        log.contains("qexed_server external event bridge active"),
        "install_external_bridge must bind `{label}`: {log}"
    );
    assert!(log.contains("Done ("), "server must reach Done: {log}");
    assert!(
        !log.contains("qexed_server plugin error"),
        "unexpected plugin error: {log}"
    );
    assert!(
        !log.contains("panicked"),
        "server must not panic: {log}"
    );
    let stderr = std::fs::read_to_string(stderr_path).unwrap_or_default();
    assert!(!stderr.contains("panicked"), "server stderr panic: {stderr}");
}

async fn rcon_plugins(port: u16) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut stream = loop {
        match AsyncTcpStream::connect(("127.0.0.1", port)).await {
            Ok(stream) => break stream,
            Err(err) if Instant::now() < deadline => {
                let _ = err;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(err) => panic!("connect rcon 127.0.0.1:{port}: {err}"),
        }
    };
    write_packet(
        &mut stream,
        &RconPacket {
            id: 1,
            kind: TYPE_AUTH,
            body: RCON_PASSWORD.to_string(),
        },
    )
    .await
    .unwrap();
    let auth = read_packet(&mut stream).await.unwrap().expect("auth response");
    assert_eq!(auth.kind, TYPE_AUTH_RESPONSE);
    write_packet(
        &mut stream,
        &RconPacket {
            id: 2,
            kind: TYPE_EXEC,
            body: "plugins".to_string(),
        },
    )
    .await
    .unwrap();
    let response = read_packet(&mut stream)
        .await
        .unwrap()
        .expect("plugins response");
    response.body
}

fn sample_player(uuid_tail: &str, name: &str) -> ExternalPlayer {
    ExternalPlayer {
        uuid: format!("00000000-0000-0000-0000-{uuid_tail}"),
        username: name.to_string(),
        entity_id: 1,
        dimension: "minecraft:overworld".to_string(),
        language: "zh_cn".to_string(),
        game_mode: 0,
        x: 8.5,
        y: 64.0,
        z: 8.5,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}

fn set_event_service(service: &str) {
    // 测试以 `--test-threads=1` 运行，环境变量仅在本测试进程内短时生效。
    unsafe { std::env::set_var("QEXED_PLAY_EVENT_SERVICE", service) };
    unsafe { std::env::remove_var("QEXED_PLAY_EVENT_SERVICES") };
}

fn set_event_services(services: &[&str]) {
    unsafe { std::env::set_var("QEXED_PLAY_EVENT_SERVICES", services.join(",")) };
    unsafe { std::env::remove_var("QEXED_PLAY_EVENT_SERVICE") };
}

#[tokio::test]
async fn lobby_native_real_server_binds_and_dispatches_event_batch() {
    let _guard = TEST_LOCK.lock().await;
    let dll = compiled_native_lib("lobby-native", LOBBY_LIB);
    let root = temp_root("lobby_server");
    install_native_plugin(
        &root,
        "lobby-native",
        LOBBY_ID,
        LOBBY_LIB,
        &dll,
        &[("lobby.toml", LOBBY_TEST_CONFIG)],
    );
    let game_port = free_port();
    let rcon_port = free_port();
    let mut server = start_server(&root, LOBBY_ID, game_port, rcon_port);
    let log = wait_for_log(&server.stdout_path, "Done (", Duration::from_secs(40));
    assert_server_clean(&log, &server.stderr_path, LOBBY_ID);
    assert!(log.contains("[native:qexed.lobby.native]"), "{log}");
    let plugins = rcon_plugins(rcon_port).await;
    assert!(plugins.contains(LOBBY_ID), "RCON plugins: {plugins}");
    server.stop_cleanly();
    assert!(
        !std::fs::read_to_string(&server.stdout_path)
            .unwrap_or_default()
            .contains("panicked")
    );

    // 同一隔离目录中的真实 DLL 经 NativeLoader → RemoteService → dispatch_batch 派发。
    set_event_service(LOBBY_ID);
    let mut manager = PluginManager::new(&root);
    let report = manager
        .load_all(&root.join("plugins"))
        .clone();
    assert!(!report.has_errors(), "native load failures: {:?}", report.failures);
    assert!(report.is_enabled(LOBBY_ID));
    assert!(qexed_play_plugin::install_external_bridge(&manager.core()));
    assert!(external_bridge::has_sink());
    // 未知服务不会覆盖已安装的单桥接。
    assert!(!external_bridge::install(
        manager.core(),
        Some("qexed.lobby.missing")
    ));
    assert!(external_bridge::has_sink());

    let player = sample_player("000000000001", "Alice");
    let actions = external_bridge::dispatch_batch(vec![
        ExternalEvent::Command {
            player: player.clone(),
            command: "/server".to_string(),
        },
        ExternalEvent::Command {
            player: player.clone(),
            command: "/lobby".to_string(),
        },
    ]);
    assert_eq!(
        actions,
        vec![
            ExternalAction::SystemMessage("可用服务器 (1/2)：".to_string()),
            ExternalAction::SystemMessage("大厅 (lobby)：在线".to_string()),
            ExternalAction::SystemMessage("生存 (survival)：离线".to_string()),
            ExternalAction::SystemMessage("可用服务器 (1/2)：".to_string()),
            ExternalAction::SystemMessage("大厅 (lobby)：在线".to_string()),
            ExternalAction::SystemMessage("生存 (survival)：离线".to_string()),
            ExternalAction::SystemMessage("用法：/lobby [status|refresh]".to_string()),
        ]
    );
    let mut get_servers = Vec::new();
    get_servers.extend_from_slice(&10_u16.to_be_bytes());
    get_servers.extend_from_slice(b"GetServers");
    let plugin_actions = external_bridge::dispatch_batch(vec![ExternalEvent::PluginMessage {
        player: sample_player("000000000001", "Alice"),
        channel: "bungeecord:main".to_string(),
        data: get_servers,
    }]);
    assert_eq!(plugin_actions.len(), 1, "actions={plugin_actions:?}");
    match &plugin_actions[0] {
        ExternalAction::SendPluginMessage { channel, data, viewer } => {
            assert_eq!(channel, "bungeecord:main");
            assert_eq!(viewer.as_deref(), Some("00000000-0000-0000-0000-000000000001"));
            let text = String::from_utf8_lossy(data);
            assert!(text.contains("lobby"), "GetServers response: {text}");
            assert!(text.contains("survival"), "GetServers response: {text}");
        }
        other => panic!("expected SendPluginMessage, got {other:?}"),
    }

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    external_bridge::uninstall();
    assert!(!external_bridge::has_sink());
    unsafe { std::env::remove_var("QEXED_PLAY_EVENT_SERVICE") };
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn lobby_acl_native_real_server_binds_and_denies_gamemode() {
    let _guard = TEST_LOCK.lock().await;
    let dll = compiled_native_lib("lobby-acl-native", ACL_LIB);
    let acl_sources = workspace_root().join("plugins/lobby-acl-native/config");
    let permissions = std::fs::read_to_string(acl_sources.join("permissions.toml")).unwrap();
    let chat = std::fs::read_to_string(acl_sources.join("chat.toml")).unwrap();
    let root = temp_root("acl_server");
    install_native_plugin(
        &root,
        "lobby-acl-native",
        ACL_ID,
        ACL_LIB,
        &dll,
        &[("permissions.toml", permissions.as_str()), ("chat.toml", chat.as_str())],
    );
    let game_port = free_port();
    let rcon_port = free_port();
    let mut server = start_server(&root, ACL_ID, game_port, rcon_port);
    let log = wait_for_log(&server.stdout_path, "Done (", Duration::from_secs(40));
    assert_server_clean(&log, &server.stderr_path, ACL_ID);
    assert!(log.contains("[native:qexed.lobby.acl.native]"), "{log}");
    let plugins = rcon_plugins(rcon_port).await;
    assert!(plugins.contains(ACL_ID), "RCON plugins: {plugins}");
    server.stop_cleanly();

    set_event_service(ACL_ID);
    let mut manager = PluginManager::new(&root);
    let report = manager
        .load_all(&root.join("plugins"))
        .clone();
    assert!(!report.has_errors(), "native load failures: {:?}", report.failures);
    assert!(report.is_enabled(ACL_ID));
    assert!(qexed_play_plugin::install_external_bridge(&manager.core()));
    assert!(external_bridge::has_sink());
    // 单桥接：切到未知服务失败，仍保持 ACL 服务。
    assert!(!external_bridge::install(
        manager.core(),
        Some("qexed.lobby.missing")
    ));

    let player = sample_player("000000000001", "Alice");
    let denied = external_bridge::dispatch_batch(vec![ExternalEvent::Command {
        player: player.clone(),
        command: "/gamemode creative".to_string(),
    }]);
    assert_eq!(
        denied,
        vec![ExternalAction::SystemMessage(
            "你没有权限执行 /gamemode creative（组：default，浅屿闲游）。".to_string()
        )]
    );
    let allowed = external_bridge::dispatch_batch(vec![ExternalEvent::Command {
        player,
        command: "/lobby".to_string(),
    }]);
    assert!(allowed.is_empty(), "allowed command must pass through: {allowed:?}");

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    external_bridge::uninstall();
    assert!(!external_bridge::has_sink());
    unsafe { std::env::remove_var("QEXED_PLAY_EVENT_SERVICE") };
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn lobby_native_and_acl_native_fanout_binds_both_and_enforces_acl_precedence() {
    let _guard = TEST_LOCK.lock().await;
    let lobby_dll = compiled_native_lib("lobby-native", LOBBY_LIB);
    let acl_dll = compiled_native_lib("lobby-acl-native", ACL_LIB);
    let acl_sources = workspace_root().join("plugins/lobby-acl-native/config");
    let permissions = std::fs::read_to_string(acl_sources.join("permissions.toml")).unwrap();
    let chat = std::fs::read_to_string(acl_sources.join("chat.toml")).unwrap();
    let root = temp_root("fanout_server");
    install_native_plugin(
        &root,
        "lobby-native",
        LOBBY_ID,
        LOBBY_LIB,
        &lobby_dll,
        &[("lobby.toml", LOBBY_TEST_CONFIG)],
    );
    install_native_plugin(
        &root,
        "lobby-acl-native",
        ACL_ID,
        ACL_LIB,
        &acl_dll,
        &[("permissions.toml", permissions.as_str()), ("chat.toml", chat.as_str())],
    );

    let game_port = free_port();
    let rcon_port = free_port();
    let mut server = start_server_with_services(
        &root,
        None,
        &[ACL_ID, LOBBY_ID],
        game_port,
        rcon_port,
    );
    let log = wait_for_log(&server.stdout_path, "Done (", Duration::from_secs(40));
    assert_server_clean_with_count(&log, &server.stderr_path, "acl+lobby fanout", 2);
    assert!(log.contains("[native:qexed.lobby.native]"), "{log}");
    assert!(log.contains("[native:qexed.lobby.acl.native]"), "{log}");
    assert!(
        log.contains(&format!(
            "qexed_server external event bridge fanout: {ACL_ID}, {LOBBY_ID}"
        )),
        "both services must be bound in order: {log}"
    );
    let plugins = rcon_plugins(rcon_port).await;
    assert!(plugins.contains(LOBBY_ID), "RCON plugins: {plugins}");
    assert!(plugins.contains(ACL_ID), "RCON plugins: {plugins}");
    server.stop_cleanly();
    assert!(
        !std::fs::read_to_string(&server.stdout_path)
            .unwrap_or_default()
            .contains("panicked")
    );

    set_event_services(&[ACL_ID, LOBBY_ID]);
    let mut manager = PluginManager::new(&root);
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(!report.has_errors(), "native load failures: {:?}", report.failures);
    assert!(report.is_enabled(LOBBY_ID));
    assert!(report.is_enabled(ACL_ID));
    assert!(qexed_play_plugin::install_external_bridge(&manager.core()));
    assert!(external_bridge::has_sink());
    assert!(external_bridge::is_fanout());
    assert_eq!(
        external_bridge::bound_services(),
        vec![ACL_ID.to_string(), LOBBY_ID.to_string()]
    );
    // 无效服务名只告警一次，不破坏已绑定 sinks。
    assert!(!external_bridge::add_sink(
        &manager.core(),
        "qexed.lobby.missing"
    ));
    assert_eq!(
        external_bridge::bound_services(),
        vec![ACL_ID.to_string(), LOBBY_ID.to_string()]
    );

    let player = sample_player("000000000001", "Alice");
    let denied = external_bridge::dispatch_batch(vec![ExternalEvent::Command {
        player: player.clone(),
        command: "/gamemode creative".to_string(),
    }]);
    assert_eq!(
        denied,
        vec![ExternalAction::SystemMessage(
            "你没有权限执行 /gamemode creative（组：default，浅屿闲游）。".to_string()
        )],
        "ACL rejection must short-circuit downstream lobby sink"
    );
    let server_list = external_bridge::dispatch_batch(vec![ExternalEvent::Command {
        player: player.clone(),
        command: "/server".to_string(),
    }]);
    assert_eq!(
        server_list,
        vec![
            ExternalAction::SystemMessage("可用服务器 (1/2)：".to_string()),
            ExternalAction::SystemMessage("大厅 (lobby)：在线".to_string()),
            ExternalAction::SystemMessage("生存 (survival)：离线".to_string()),
        ]
    );
    let lobby_usage = external_bridge::dispatch_batch(vec![ExternalEvent::Command {
        player,
        command: "/lobby".to_string(),
    }]);
    assert_eq!(
        lobby_usage,
        vec![
            ExternalAction::SystemMessage("可用服务器 (1/2)：".to_string()),
            ExternalAction::SystemMessage("大厅 (lobby)：在线".to_string()),
            ExternalAction::SystemMessage("生存 (survival)：离线".to_string()),
            ExternalAction::SystemMessage("用法：/lobby [status|refresh]".to_string()),
        ]
    );

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    external_bridge::clear();
    assert!(!external_bridge::has_sink());
    assert!(external_bridge::bound_services().is_empty());
    unsafe { std::env::remove_var("QEXED_PLAY_EVENT_SERVICE") };
    unsafe { std::env::remove_var("QEXED_PLAY_EVENT_SERVICES") };
    let _ = std::fs::remove_dir_all(&root);
}
