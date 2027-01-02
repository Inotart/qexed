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

const PERMISSIONS_NAME: &str = "permissions";
const CHAT_NAME: &str = "chat";
const PLUGIN_ID: &str = "qexed.lobby.acl.native";

const TEST_PERMISSIONS: &str = r#"
enable = true
default_group = "default"
allow_by_default = false
denied_message = "DENIED %command% [%player_group%] %player_uuid% %player_dimension% %acl_tag%"
config_poll_interval_ms = 1000
op = ["00000000-0000-0000-0000-000000000004", "group:operator"]

[placeholders]
extra_tokens = { acl_tag = "ACL" }

[groups.default]
permissions = ["help", "list", "lobby", "server", "group.guest"]
denied = ["gamemode", "give", "tp", "clear", "op", "deop", "stop"]
inherits = []

[groups.guest]
permissions = ["chat.*"]

[groups.vip]
permissions = ["lobby.*", "server.*", "group.default"]
denied = ["lobby.refresh"]
inherits = ["default"]

[groups.admin]
permissions = ["*"]
denied = ["stop"]
inherits = []

[groups.operator]
permissions = ["help"]

[users."00000000-0000-0000-0000-000000000002"]
group = "vip"

[users."00000000-0000-0000-0000-000000000003"]
group = "admin"
"#;

const TEST_CHAT: &str = r#"
enable = true
format = "[%chat_tag%] <%player_name%|%player_group%> %message%"
join = "JOIN %player_name% (%server_tag%, online %online_players%)"
leave = "LEAVE %player_name% (%server_tag%)"
join_enable = true
leave_enable = true
max_message_length = 32

[rate_limit]
enable = true
max_messages = 3
window_ms = 1000

[placeholders]
max_players = 64
extra_tokens = { chat_tag = "CHAT", server_tag = "lobby-1" }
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
    name: &str,
    toml_config: &str,
) {
    let json = qexed_kernel::config_host::toml_to_json(toml_config).expect("core TOML→JSON");
    let code = unsafe {
        (plugin.on_config_read)(
            handle,
            PLUGIN_ID.as_ptr(),
            PLUGIN_ID.len(),
            name.as_ptr(),
            name.len(),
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
        "{}qexed_lobby_acl_native{}",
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
    fn new(permissions: &str, chat: &str) -> Self {
        let plugin = Loaded::open();
        assert_eq!(unsafe { (plugin.abi_version)() }, NATIVE_ABI_VERSION);
        let info = unsafe { (plugin.describe)() };
        assert_eq!(info.abi_version, NATIVE_ABI_VERSION);
        assert_eq!(
            unsafe { describe_strings(&info) },
            Some(("qexed.lobby.acl.native", "0.1.0"))
        );
        let host = Box::new(HostCtx::new());
        let host_ptr = (&*host as *const HostCtx).cast_mut().cast::<c_void>();
        let mut api = NativeHostApi::new(host_ptr);
        api.log = Some(host_log);
        let handle = unsafe { (plugin.create)(&api) };
        assert!(!handle.is_null(), "create returned null");
        unsafe { inject_config_read(&plugin, &host, handle, PERMISSIONS_NAME, permissions) };
        unsafe { inject_config_read(&plugin, &host, handle, CHAT_NAME, chat) };
        assert_eq!(unsafe { (plugin.register)(handle) }, NATIVE_OK);
        assert_eq!(unsafe { (plugin.enable)(handle) }, NATIVE_OK);
        assert!(
            host.config_events.load(Ordering::SeqCst) >= 2,
            "register must consume both core PluginConfigRead events"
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

    fn dispatch_one(&self, event: ExternalEvent) -> Vec<ExternalAction> {
        self.dispatch(vec![event])
    }

    fn state(&self) -> serde_json::Value {
        let raw = self.call_raw("state", &[]);
        serde_json::from_slice(&raw).expect("valid state JSON")
    }

    fn permissions(&self, uuid: &str, username: &str) -> serde_json::Value {
        let req = serde_json::json!({ "uuid": uuid, "username": username });
        let raw = self.call_raw("permissions", &req.to_string().into_bytes());
        serde_json::from_slice(&raw).expect("valid permissions JSON")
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

fn player(uuid: &str, username: &str) -> ExternalPlayer {
    ExternalPlayer {
        uuid: uuid.to_string(),
        username: username.to_string(),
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

fn command(uuid: &str, username: &str, cmd: &str) -> ExternalEvent {
    ExternalEvent::Command {
        player: player(uuid, username),
        command: cmd.to_string(),
    }
}

fn chat_event(uuid: &str, username: &str, text: &str) -> ExternalEvent {
    ExternalEvent::Chat {
        player: player(uuid, username),
        message: text.to_string(),
    }
}

const U_DEFAULT: &str = "00000000-0000-0000-0000-000000000001";
const U_VIP: &str = "00000000-0000-0000-0000-000000000002";
const U_ADMIN: &str = "00000000-0000-0000-0000-000000000003";
const U_OP: &str = "00000000-0000-0000-0000-000000000004";

#[test]
fn abi_version_describe_registration_and_invalid_call() {
    let h = Harness::new(TEST_PERMISSIONS, TEST_CHAT);
    assert_eq!(h.state()["id"], "qexed.lobby.acl.native");
    assert_eq!(h.state()["enabled"], true);
    assert_eq!(h.state()["config_loaded"], true);
    assert_eq!(h.state()["default_group"], "default");
    assert_eq!(h.state()["allow_by_default"], false);
    assert_eq!(h.state()["rate_limit_max_messages"], 3);
    assert_eq!(h.state()["rate_limit_window_ms"], 1000);
    assert_eq!(h.state()["extra_tokens"], 3);
    assert_eq!(h.call_raw("ping", &[]), b"pong");
    assert!(
        shared_logs()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|(_, text)| text.contains("[lobby.acl] registered"))
    );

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
fn command_gate_blocks_privilege_escalation_supports_inheritance_and_op() {
    let h = Harness::new(TEST_PERMISSIONS, TEST_CHAT);

    // 默认组：拒绝 /gamemode /give /tp /clear 并短路宿主命令执行。
    for cmd in [
        "/gamemode creative",
        "/give @s diamond 64",
        "/tp 0 64 0",
        "/clear",
    ] {
        let actions = h.dispatch_one(command(U_DEFAULT, "Alice", cmd));
        assert_eq!(actions.len(), 1, "{cmd}: {actions:?}");
        let msg = messages(&actions).remove(0);
        assert!(msg.starts_with(&format!("DENIED {cmd} [default] {U_DEFAULT}")), "{msg}");
        assert!(msg.contains("minecraft:overworld") && msg.contains("ACL"), "{msg}");
    }
    for cmd in ["/help", "/list", "/lobby", "/server"] {
        assert!(
            h.dispatch_one(command(U_DEFAULT, "Alice", cmd)).is_empty(),
            "{cmd} should pass through"
        );
    }

    // PlayerJoin 初始化权限组；group.* 与 inherits 生效。
    let join_actions = h.dispatch_one(ExternalEvent::PlayerJoin {
        player: player(U_VIP, "Bob"),
    });
    // 先前的默认组命令事件已记录 Alice 在线快照，故在线数为 2。
    assert_eq!(
        messages(&join_actions),
        vec!["JOIN Bob (lobby-1, online 2)"]
    );
    assert_eq!(h.state()["players"], 2, "Alice (command) + Bob (join)");
    assert_eq!(h.permissions(U_VIP, "Bob")["primary_group"], "vip");
    let groups = h.permissions(U_VIP, "Bob")["groups"]
        .as_array()
        .expect("groups array")
        .clone();
    assert!(groups.iter().any(|g| g == "default"));
    assert!(groups.iter().any(|g| g == "guest"));
    assert!(groups.iter().any(|g| g == "vip"));

    assert!(h.dispatch_one(command(U_VIP, "Bob", "/lobby status")).is_empty());
    assert!(h.dispatch_one(command(U_VIP, "Bob", "/server survival")).is_empty());
    let denied_refresh = messages(&h.dispatch_one(command(U_VIP, "Bob", "/lobby refresh")));
    assert!(
        denied_refresh[0].contains("DENIED /lobby refresh [vip]"),
        "{denied_refresh:?}"
    );
    let vip_gm = messages(&h.dispatch_one(command(U_VIP, "Bob", "/gamemode creative")));
    assert!(vip_gm[0].contains("DENIED /gamemode creative [vip]"));

    // admin 的 `*` 仍受显式 denied 约束；op 列表绕过 denied。
    assert!(h.dispatch_one(command(U_ADMIN, "Carol", "/gamemode creative")).is_empty());
    assert!(
        messages(&h.dispatch_one(command(U_ADMIN, "Carol", "/stop")))[0]
            .contains("DENIED /stop [admin]")
    );
    assert_eq!(h.permissions(U_OP, "Dave")["op"], true);
    assert!(h.dispatch_one(command(U_OP, "Dave", "/stop")).is_empty());
    assert!(h.dispatch_one(command(U_OP, "Dave", "/gamemode creative")).is_empty());

    h.shutdown();
}

#[test]
fn chat_format_placeholders_rate_limit_and_join_leave_templates() {
    let h = Harness::new(TEST_PERMISSIONS, TEST_CHAT);

    let join = h.dispatch_one(ExternalEvent::PlayerJoin {
        player: player(U_DEFAULT, "Alice"),
    });
    assert_eq!(messages(&join), vec!["JOIN Alice (lobby-1, online 1)"]);

    let formatted = h.dispatch_one(chat_event(U_DEFAULT, "Alice", "  hello world  "));
    assert_eq!(
        messages(&formatted),
        vec!["[CHAT] <Alice|default> hello world"]
    );

    // 聊天正文中的占位符不被二次渲染。
    let formatted = h.dispatch_one(chat_event(U_DEFAULT, "Alice", "hi %chat_tag% {player}"));
    assert_eq!(
        messages(&formatted),
        vec!["[CHAT] <Alice|default> hi %chat_tag% {player}"]
    );

    // 第 3 条允许，第 4 条静默拒绝（空文本哨兵短路默认 <name> text 广播）。
    assert_eq!(
        messages(&h.dispatch_one(chat_event(U_DEFAULT, "Alice", "third"))),
        vec!["[CHAT] <Alice|default> third"]
    );
    assert_eq!(
        h.dispatch_one(chat_event(U_DEFAULT, "Alice", "flood")),
        vec![ExternalAction::SystemMessage(String::new())]
    );

    // tick 推进 now_ms 超过窗口后恢复发送。
    h.tick(1, 1000);
    assert_eq!(h.state()["ticks"], 1);
    assert_eq!(h.state()["now_ms"], 1000);
    assert_eq!(
        messages(&h.dispatch_one(chat_event(U_DEFAULT, "Alice", "after window"))),
        vec!["[CHAT] <Alice|default> after window"]
    );

    // 超长消息静默拒绝。
    let long = "x".repeat(33);
    assert_eq!(
        h.dispatch_one(chat_event(U_DEFAULT, "Alice", &long)),
        vec![ExternalAction::SystemMessage(String::new())]
    );

    let leave = h.dispatch_one(ExternalEvent::PlayerLeave {
        player: player(U_DEFAULT, "Alice"),
    });
    assert_eq!(messages(&leave), vec!["LEAVE Alice (lobby-1)"]);
    assert_eq!(h.state()["players"], 0);

    h.shutdown();
}

#[test]
fn disable_unload_cleanup_and_reload_hot_swap() {
    let h = Harness::new(TEST_PERMISSIONS, TEST_CHAT);
    h.dispatch_one(ExternalEvent::PlayerJoin {
        player: player(U_VIP, "Bob"),
    });
    assert_eq!(h.state()["players"], 1);
    assert_eq!(h.state()["reloads"], 1);
    h.tick(1, 50);

    assert_eq!(unsafe { (h.plugin.disable)(h.handle) }, NATIVE_OK);
    assert_eq!(h.state()["enabled"], false);
    assert_eq!(h.state()["players"], 0);
    assert!(h
        .dispatch_one(command(U_DEFAULT, "Alice", "/gamemode creative"))
        .is_empty());

    assert_eq!(unsafe { (h.plugin.enable)(h.handle) }, NATIVE_OK);
    assert!(
        messages(&h.dispatch_one(command(U_DEFAULT, "Alice", "/gamemode creative")))[0]
            .contains("DENIED /gamemode creative [default]")
    );

    // 核心推送新配置并调用 reload，验证新规则即时生效。
    unsafe {
        inject_config_read(
            &h.plugin,
            &h.host,
            h.handle,
            PERMISSIONS_NAME,
            r#"
            default_group = "default"
            allow_by_default = true
            denied_message = "BLOCKED %command%"
            [groups.default]
            denied = ["gamemode"]
            "#,
        );
    }
    assert_eq!(h.call_raw("reload", &[]), b"ok");
    assert_eq!(h.state()["reloads"], 2);
    assert_eq!(h.state()["allow_by_default"], true);
    assert_eq!(
        messages(&h.dispatch_one(command(U_DEFAULT, "Alice", "/gamemode creative"))),
        vec!["BLOCKED /gamemode creative"]
    );
    assert!(h.dispatch_one(command(U_DEFAULT, "Alice", "/some.unlisted")).is_empty());

    assert_eq!(unsafe { (h.plugin.unload)(h.handle) }, NATIVE_OK);
    assert_eq!(h.state()["enabled"], false);
    assert_eq!(h.state()["players"], 0);
    unsafe { (h.plugin.destroy)(h.handle) };
    drop(h.host);
}
