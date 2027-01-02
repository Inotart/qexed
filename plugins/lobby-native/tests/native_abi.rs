//! 真实加载 `cargo build` 产出的 cdylib，验证 T1 Native ABI v1 与 `dispatch` 行为。
//! 全程仅使用内存中的宿主回调，不涉及任何 TCP/网络。

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use libloading::Library;
use qexed_native_abi::{
    NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeAbiVersionFn, NativeCallFn, NativeCreateFn,
    NativeDescribeFn, NativeDestroyFn, NativeHostApi, NativeLifecycleFn, NativeTickFn,
    call_output_two_phase, describe_strings, str_from_raw,
};
use qexed_plugin_api::{
    ActionBatch, DISPATCH_METHOD, EventBatch, ExternalAction, ExternalEvent, ExternalPlayer,
};

const CONFIG_NAME: &str = "lobby";
const PLUGIN_ID: &str = "qexed.lobby.native";
const UUID: &str = "00000000-0000-0000-0000-000000000001";

const TEST_CONFIG: &str = r#"
enable = true
default_lobby = "lobby"
proxy_server_id = "lobby"
status_refresh_interval_ms = 100
config_poll_interval_ms = 60000
status_channel = "qexed:lobby_status"

[preflight]
enable = true
block_unavailable = true
strict_known_servers = true
block_same_server = true
require_proxy = false

[status_menu]
enable_status_menu = true
menu_id = "lobby_status_menu"
bungeecord_channel = "bungeecord:main"
send_get_servers_response = true
send_server_name_response = true

[boss_bar]
enable = true
id = "qexed_lobby_status"
title = "大厅 · {online_servers}/{total_servers} · {player}"
color = "blue"
overlay = "notched_6"
interval_ms = 1000

[announcement]
enable = true
interval_ms = 500
action_bar = "欢迎 {player} · {servers}"
titles = []

[guard]
enable = true
warn_on_exit = true
warning_message = "你已离开大厅保护区域"

[[guard.regions]]
id = "lobby_arena"
dimension = "minecraft:overworld"
min_x = 0
max_x = 100
min_y = 0
max_y = 100
min_z = 0
max_z = 100

[npc]
upsert_on_join = true
unknown_interaction_message = true

[[npc.entities]]
key = "signin"
dimension = "minecraft:overworld"
entity_type = "minecraft:villager"
x = 10.0
y = 64.0
z = 10.0
display_name = "签到"
main_hand_event = "signin"

[[npc.interactions]]
key = "signin"
action = "signin"
kind = "message"
message = "欢迎 {player} 签到！"

[[npc.interactions]]
key = "portal"
action = "goto_survival"
kind = "proxy_connect"
target = "survival"

[[npc.interactions]]
key = "guide"
action = "move"
kind = "teleport"
dimension = "minecraft:overworld"
x = 20.0
y = 70.0
z = 20.0
message = "传送完成"

[[servers.list]]
id = "lobby"
display_name = "大厅"
status = "online"

[[servers.list]]
id = "survival"
display_name = "生存服"
status = "online"
aliases = ["smp"]

[[servers.list]]
id = "creative"
display_name = "创造服"
status = "offline"
"#;

/// 宿主侧测试上下文：统计核心 `PluginConfigRead` 事件注入次数。
#[derive(Debug)]
struct HostCtx {
    config_events: AtomicUsize,
}

impl HostCtx {
    fn new() -> Self {
        Self {
            config_events: AtomicUsize::new(0),
        }
    }
}

static LAST_LOGS: OnceLock<Mutex<Vec<(u8, String)>>> = OnceLock::new();

fn shared_logs() -> &'static Mutex<Vec<(u8, String)>> {
    LAST_LOGS.get_or_init(|| Mutex::new(Vec::new()))
}

unsafe extern "C" fn host_log(level: u8, ptr: *const u8, len: usize) {
    if let Some(text) = unsafe { str_from_raw(ptr, len) } {
        let mut logs = shared_logs().lock().unwrap_or_else(|e| e.into_inner());
        logs.push((level, text.to_string()));
    }
}

/// 宿主事件桥模拟：按核心 `PluginConfigRead` 协议向插件注入规范化 JSON。
unsafe fn inject_config_read(
    plugin: &Loaded,
    host: &HostCtx,
    handle: *mut c_void,
    toml_config: &str,
) {
    let json = qexed_kernel::config_host::toml_to_json(toml_config).expect("core TOML→JSON");
    let code = unsafe {
        (plugin.on_config_read)(
            handle,
            PLUGIN_ID.as_ptr(),
            PLUGIN_ID.len(),
            CONFIG_NAME.as_ptr(),
            CONFIG_NAME.len(),
            json.as_ptr(),
            json.len(),
            std::ptr::null(),
            0,
        )
    };
    assert_eq!(code, NATIVE_OK, "PluginConfigRead event must be accepted");
    host.config_events.fetch_add(1, Ordering::SeqCst);
}

/// 定位 cargo 实际产出的动态库（Windows `.dll` / Linux `.so`）。
fn library_path() -> PathBuf {
    let file = format!(
        "{}qexed_lobby_native{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    );
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(deps) = exe.parent()
        && let Some(target_debug) = deps.parent()
    {
        dirs.push(target_debug.to_path_buf());
        if let Some(target) = target_debug.parent() {
            dirs.push(target.join("release"));
        }
    }
    if let Ok(target) = std::env::var("CARGO_TARGET_DIR") {
        dirs.push(PathBuf::from(target).join("debug"));
    }
    dirs.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug"),
    );
    for dir in dirs {
        let candidate = dir.join(&file);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("compiled cdylib not found: {file}");
}

struct Loaded {
    _library: Library,
    abi_version: NativeAbiVersionFn,
    describe: NativeDescribeFn,
    create: NativeCreateFn,
    register: NativeLifecycleFn,
    enable: NativeLifecycleFn,
    disable: NativeLifecycleFn,
    unload: NativeLifecycleFn,
    destroy: NativeDestroyFn,
    tick: NativeTickFn,
    call: NativeCallFn,
    on_config_read: unsafe extern "C" fn(
        *mut c_void,
        *const u8,
        usize,
        *const u8,
        usize,
        *const u8,
        usize,
        *const u8,
        usize,
    ) -> i32,
}

impl Loaded {
    fn open() -> Self {
        unsafe {
            let library = Library::new(library_path()).expect("load compiled cdylib");
            fn sym<T: Copy>(library: &Library, name: &str) -> T {
                let symbol = unsafe { library.get::<T>(name.as_bytes()) }
                    .unwrap_or_else(|err| panic!("missing symbol `{name}`: {err}"));
                *symbol
            }
            Self {
                abi_version: sym(&library, "qexed_native_abi_version"),
                describe: sym(&library, "qexed_native_describe"),
                create: sym(&library, "qexed_native_create"),
                register: sym(&library, "qexed_native_register"),
                enable: sym(&library, "qexed_native_enable"),
                disable: sym(&library, "qexed_native_disable"),
                unload: sym(&library, "qexed_native_unload"),
                destroy: sym(&library, "qexed_native_destroy"),
                tick: sym(&library, "qexed_native_tick"),
                call: sym(&library, "qexed_native_call"),
                on_config_read: sym(&library, "qexed_native_on_config_read"),
                _library: library,
            }
        }
    }
}

struct Harness {
    host: Box<HostCtx>,
    plugin: Loaded,
    handle: *mut c_void,
}

impl Harness {
    fn new(config: &str) -> Self {
        let plugin = Loaded::open();
        assert_eq!(unsafe { (plugin.abi_version)() }, NATIVE_ABI_VERSION);
        let info = unsafe { (plugin.describe)() };
        assert_eq!(info.abi_version, NATIVE_ABI_VERSION);
        assert_eq!(
            unsafe { describe_strings(&info) },
            Some(("qexed.lobby.native", "0.1.0"))
        );
        let host = Box::new(HostCtx::new());
        let host_ptr = (&*host as *const HostCtx).cast_mut().cast::<c_void>();
        let mut api = NativeHostApi::new(host_ptr);
        api.log = Some(host_log);
        let handle = unsafe { (plugin.create)(&api) };
        assert!(!handle.is_null(), "create returned null");
        unsafe { inject_config_read(&plugin, &host, handle, config) };
        assert_eq!(unsafe { (plugin.register)(handle) }, NATIVE_OK);
        assert_eq!(unsafe { (plugin.enable)(handle) }, NATIVE_OK);
        assert!(
            host.config_events.load(Ordering::SeqCst) >= 1,
            "register must consume core PluginConfigRead event"
        );
        Self {
            host,
            plugin,
            handle,
        }
    }

    fn call_raw(&self, method: &str, req: &[u8]) -> Vec<u8> {
        let method = method.as_bytes();
        unsafe {
            call_output_two_phase(|out, cap| {
                (self.plugin.call)(
                    self.handle,
                    method.as_ptr(),
                    method.len(),
                    req.as_ptr(),
                    req.len(),
                    out,
                    cap,
                )
            })
            .expect("qexed_native_call succeeded")
        }
    }

    fn dispatch(&self, events: Vec<ExternalEvent>) -> Vec<ExternalAction> {
        let payload = EventBatch { events }.to_json();
        let out = self.call_raw(DISPATCH_METHOD, &payload);
        ActionBatch::from_json(&out)
            .expect("dispatch returned valid ActionBatch JSON")
            .actions
    }

    fn state(&self) -> serde_json::Value {
        let raw = self.call_raw("state", &[]);
        serde_json::from_slice(&raw).expect("valid state JSON")
    }

    fn tick(&self, tick: u64, delta_ms: u32) {
        unsafe { (self.plugin.tick)(self.handle, tick, delta_ms) };
    }

    fn shutdown(self) {
        assert_eq!(unsafe { (self.plugin.disable)(self.handle) }, NATIVE_OK);
        assert_eq!(unsafe { (self.plugin.unload)(self.handle) }, NATIVE_OK);
        unsafe { (self.plugin.destroy)(self.handle) };
    }
}

fn player() -> ExternalPlayer {
    ExternalPlayer {
        uuid: UUID.to_string(),
        username: "Alice".to_string(),
        entity_id: 7,
        dimension: "minecraft:overworld".to_string(),
        language: "zh-CN".to_string(),
        game_mode: 0,
        x: 10.0,
        y: 64.0,
        z: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}

fn messages(actions: &[ExternalAction]) -> Vec<String> {
    actions
        .iter()
        .filter_map(|action| match action {
            ExternalAction::SystemMessage(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn abi_version_describe_registration_and_invalid_call() {
    let h = Harness::new(TEST_CONFIG);
    assert_eq!(h.state()["id"], "qexed.lobby.native");
    assert_eq!(h.state()["enabled"], true);
    assert_eq!(h.state()["config_loaded"], true);
    assert_eq!(h.state()["total_servers"], 3);
    assert_eq!(h.call_raw("ping", &[]), b"pong");
    let bad = b"not-json";
    let code = unsafe {
        (h.plugin.call)(
            h.handle,
            DISPATCH_METHOD.as_ptr(),
            DISPATCH_METHOD.len(),
            bad.as_ptr(),
            bad.len(),
            std::ptr::null_mut(),
            0,
        )
    };
    assert_eq!(code, NATIVE_ERR, "malformed EventBatch must fail");
    h.shutdown();
}

#[test]
fn dispatch_command_events() {
    let h = Harness::new(TEST_CONFIG);

    let actions = h.dispatch(vec![ExternalEvent::Command {
        player: player(),
        command: "lobby status".to_string(),
    }]);
    let texts = messages(&actions);
    assert!(texts.iter().any(|t| t.contains("可用服务器 (2/3)")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("survival")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("creative") && t.contains("离线")), "{texts:?}");

    let actions = h.dispatch(vec![ExternalEvent::Command {
        player: player(),
        command: "/lobby".to_string(),
    }]);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, ExternalAction::OpenMenu(id) if id == "lobby_status_menu")),
        "{actions:?}"
    );

    let actions = h.dispatch(vec![ExternalEvent::Command {
        player: player(),
        command: "lobby refresh".to_string(),
    }]);
    assert!(messages(&actions).iter().any(|t| t.contains("大厅状态已刷新")));
    assert!(actions
        .iter()
        .any(|a| matches!(a, ExternalAction::BossBar { .. })));

    let actions = h.dispatch(vec![ExternalEvent::Command {
        player: player(),
        command: "server smp".to_string(),
    }]);
    assert!(
        actions.iter().any(|a| matches!(
            a,
            ExternalAction::ProxyConnect { server, .. } if server == "survival"
        )),
        "{actions:?}"
    );

    let actions = h.dispatch(vec![ExternalEvent::Command {
        player: player(),
        command: "server creative".to_string(),
    }]);
    assert!(messages(&actions).iter().any(|t| t.contains("离线")));
    assert!(!actions
        .iter()
        .any(|a| matches!(a, ExternalAction::ProxyConnect { .. })));

    let actions = h.dispatch(vec![ExternalEvent::Command {
        player: player(),
        command: "server lobby".to_string(),
    }]);
    assert!(messages(&actions).iter().any(|t| t.contains("你已经在服务器")));

    let actions = h.dispatch(vec![ExternalEvent::Command {
        player: player(),
        command: "server ghost".to_string(),
    }]);
    assert!(messages(&actions).iter().any(|t| t.contains("未知服务器")));

    let actions = h.dispatch(vec![ExternalEvent::Command {
        player: player(),
        command: "help".to_string(),
    }]);
    assert!(actions.is_empty(), "unrelated commands must not be intercepted");
    h.shutdown();
}

#[test]
fn dispatch_join_plugin_message_and_npc_events() {
    let h = Harness::new(TEST_CONFIG);

    let actions = h.dispatch(vec![ExternalEvent::PlayerJoin {
        player: player(),
    }]);
    assert!(
        actions.iter().any(|a| matches!(
            a,
            ExternalAction::RegisterEditRegion { id, .. } if id == "lobby_arena"
        )),
        "{actions:?}"
    );
    assert!(
        actions.iter().any(|a| matches!(
            a,
            ExternalAction::EntityUpsert { key, .. } if key == "signin"
        )),
        "{actions:?}"
    );
    assert!(actions
        .iter()
        .any(|a| matches!(a, ExternalAction::BossBar { title, .. } if title.contains("Alice"))));
    assert!(
        actions.iter().any(|a| matches!(
            a,
            ExternalAction::SetActionBar { text } if text.contains("欢迎 Alice")
        )),
        "{actions:?}"
    );

    // 自定义状态通道更新 creative=online。
    let actions = h.dispatch(vec![ExternalEvent::PluginMessage {
        player: player(),
        channel: "qexed:lobby_status".to_string(),
        data: b"creative=online".to_vec(),
    }]);
    assert_eq!(h.state()["online_servers"], 3);
    assert!(actions
        .iter()
        .any(|a| matches!(a, ExternalAction::BossBar { progress, .. } if (*progress - 1.0).abs() < 1e-6)));

    // bungeecord:main GetServers 请求回显 Java writeUTF 载荷。
    let mut request = Vec::new();
    request.extend_from_slice(&10u16.to_be_bytes());
    request.extend_from_slice(b"GetServers");
    let actions = h.dispatch(vec![ExternalEvent::PluginMessage {
        player: player(),
        channel: "bungeecord:main".to_string(),
        data: request,
    }]);
    let reply = actions.iter().find_map(|a| match a {
        ExternalAction::SendPluginMessage { data, .. } => Some(data.clone()),
        _ => None,
    });
    let reply = reply.expect("GetServers response");
    assert_eq!(&reply[0..2], &10u16.to_be_bytes());
    assert_eq!(&reply[2..12], b"GetServers");
    assert_eq!(&reply[12..14], &5u16.to_be_bytes());
    assert_eq!(&reply[14..19], b"lobby");

    // bungeecord:main ServerName 请求回显本服 proxy_server_id。
    let mut name_request = Vec::new();
    name_request.extend_from_slice(&10u16.to_be_bytes());
    name_request.extend_from_slice(b"ServerName");
    let actions = h.dispatch(vec![ExternalEvent::PluginMessage {
        player: player(),
        channel: "bungeecord:main".to_string(),
        data: name_request,
    }]);
    let name_reply = actions.iter().find_map(|a| match a {
        ExternalAction::SendPluginMessage { data, viewer, .. }
            if viewer.as_deref() == Some(UUID) =>
        {
            Some(data.clone())
        }
        _ => None,
    });
    let name_reply = name_reply.expect("ServerName response");
    assert_eq!(&name_reply[0..2], &10u16.to_be_bytes());
    assert_eq!(&name_reply[2..12], b"ServerName");
    assert_eq!(&name_reply[12..14], &5u16.to_be_bytes());
    assert_eq!(&name_reply[14..19], b"lobby");

    // NPC 交互：消息 / 跨服 / 传送 / 未配置。
    let actions = h.dispatch(vec![ExternalEvent::NpcInteract {
        player: player(),
        key: "signin".to_string(),
        entity_id: 1,
        dimension: "minecraft:overworld".to_string(),
        x: 10.0,
        y: 64.0,
        z: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        action: "signin".to_string(),
        hand: "main_hand".to_string(),
        configured_event: "signin".to_string(),
    }]);
    assert!(messages(&actions).iter().any(|t| t == "欢迎 Alice 签到！"));

    let actions = h.dispatch(vec![ExternalEvent::NpcInteract {
        player: player(),
        key: "portal".to_string(),
        entity_id: 2,
        dimension: "minecraft:overworld".to_string(),
        x: 10.0,
        y: 64.0,
        z: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        action: "goto_survival".to_string(),
        hand: "main_hand".to_string(),
        configured_event: String::new(),
    }]);
    assert!(actions.iter().any(|a| matches!(
        a,
        ExternalAction::ProxyConnect { server, .. } if server == "survival"
    )));

    let actions = h.dispatch(vec![ExternalEvent::NpcInteract {
        player: player(),
        key: "guide".to_string(),
        entity_id: 3,
        dimension: "minecraft:overworld".to_string(),
        x: 10.0,
        y: 64.0,
        z: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        action: "move".to_string(),
        hand: "main_hand".to_string(),
        configured_event: String::new(),
    }]);
    assert!(actions.iter().any(|a| matches!(
        a,
        ExternalAction::Teleport { x, y, z, .. } if *x == 20.0 && *y == 70.0 && *z == 20.0
    )));

    let actions = h.dispatch(vec![ExternalEvent::NpcInteract {
        player: player(),
        key: "missing".to_string(),
        entity_id: 4,
        dimension: "minecraft:overworld".to_string(),
        x: 10.0,
        y: 64.0,
        z: 10.0,
        yaw: 0.0,
        pitch: 0.0,
        action: "unknown".to_string(),
        hand: "main_hand".to_string(),
        configured_event: String::new(),
    }]);
    assert!(messages(&actions).iter().any(|t| t.contains("该 NPC 交互尚未配置")));
    h.shutdown();
}

#[test]
fn tick_refresh_and_unload_cleanup() {
    let h = Harness::new(TEST_CONFIG);
    h.dispatch(vec![ExternalEvent::PlayerJoin {
        player: player(),
    }]);
    assert_eq!(h.state()["players"], 1);

    h.tick(1, 1000);
    assert_eq!(h.state()["ticks"], 1);
    assert_eq!(h.state()["now_ms"], 1000);
    assert!(h.state()["pending"].as_u64().unwrap_or(0) >= 1);

    let actions = h.dispatch(vec![ExternalEvent::PlayerTick {
        tick: 1,
        player: player(),
    }]);
    assert!(
        actions.iter().any(|a| matches!(
            a,
            ExternalAction::SetActionBar { text } if text.contains("欢迎 Alice")
        )),
        "{actions:?}"
    );
    assert!(actions
        .iter()
        .any(|a| matches!(a, ExternalAction::BossBar { .. })));
    assert_eq!(h.state()["pending"], 0);

    assert_eq!(unsafe { (h.plugin.disable)(h.handle) }, NATIVE_OK);
    assert_eq!(h.state()["enabled"], false);
    assert_eq!(h.state()["players"], 0);
    assert_eq!(h.state()["pending"], 0);
    assert!(h
        .dispatch(vec![ExternalEvent::Command {
            player: player(),
            command: "lobby".to_string(),
        }])
        .is_empty());
    assert_eq!(unsafe { (h.plugin.unload)(h.handle) }, NATIVE_OK);
    unsafe { (h.plugin.destroy)(h.handle) };
    drop(h.host);
}

#[test]
fn config_read_event_rejects_foreign_plugin_id_and_bad_name() {
    let h = Harness::new(TEST_CONFIG);
    let json = qexed_kernel::config_host::toml_to_json("enable = false").expect("core TOML→JSON");
    let foreign_id = "other.plugin";
    let code = unsafe {
        (h.plugin.on_config_read)(
            h.handle,
            foreign_id.as_ptr(),
            foreign_id.len(),
            CONFIG_NAME.as_ptr(),
            CONFIG_NAME.len(),
            json.as_ptr(),
            json.len(),
            std::ptr::null(),
            0,
        )
    };
    assert_eq!(code, -1, "foreign plugin_id must be rejected");
    let bad_name = "../evil";
    let code = unsafe {
        (h.plugin.on_config_read)(
            h.handle,
            PLUGIN_ID.as_ptr(),
            PLUGIN_ID.len(),
            bad_name.as_ptr(),
            bad_name.len(),
            json.as_ptr(),
            json.len(),
            std::ptr::null(),
            0,
        )
    };
    assert_eq!(code, -1, "path traversal name must be rejected");
    assert_eq!(h.state()["config_loaded"], true);
    assert_eq!(h.state()["enabled"], true);
    h.shutdown();
}
