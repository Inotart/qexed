//! 真实加载 `cargo build` 产出的 cdylib，验证 T1 Native ABI v1、异步请求/轮询契约
//! 与扩展后端 C ABI v1。全程仅使用内存中的宿主回调，不接触真实数据库或网络。

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use libloading::Library;
use qexed_database::{
    BACKEND_ABI_VERSION, BACKEND_OP_BEGIN, BACKEND_OP_CLOSE, BACKEND_OP_COMMIT,
    BACKEND_OP_CONNECT, BACKEND_OP_DESCRIBE, BACKEND_OP_EXECUTE, BACKEND_OP_HEALTH,
    BACKEND_OP_QUERY, BACKEND_OP_ROLLBACK, DatabaseBackendV1,
};
use qexed_native_abi::{
    NATIVE_ABI_VERSION, NATIVE_ERR, NATIVE_OK, NativeAbiVersionFn, NativeCallFn, NativeCreateFn,
    NativeDescribeFn, NativeDestroyFn, NativeHostApi, NativeLifecycleFn,
    call_output_two_phase, describe_strings, str_from_raw, write_output,
};
use serde_json::{Value, json};

const PLUGIN_ID: &str = "qexed.database";
const CONFIG_NAME: &str = "database";
const SECRET_PASSWORD: &str = "s3cr3t-pass";
const SECRET_API_KEY: &str = "sk-topsecret";

static LAST_LOGS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

fn shared_logs() -> &'static Mutex<Vec<String>> {
    LAST_LOGS.get_or_init(|| Mutex::new(Vec::new()))
}

unsafe extern "C" fn host_log(_level: u8, ptr: *const u8, len: usize) {
    if let Some(text) = unsafe { str_from_raw(ptr, len) } {
        shared_logs()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(text.to_string());
    }
}

fn assert_no_secrets(text: &str) {
    assert!(!text.contains(SECRET_PASSWORD), "password leaked: {text}");
    assert!(!text.contains(SECRET_API_KEY), "api_key leaked: {text}");
}

fn library_path() -> PathBuf {
    let file = format!(
        "{}qexed_database{}",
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
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/debug"));
    for dir in dirs {
        let candidate = dir.join(&file);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("compiled cdylib not found: {file}");
}

type OnConfigReadFn = unsafe extern "C" fn(
    *mut c_void,
    *const u8,
    usize,
    *const u8,
    usize,
    *const u8,
    usize,
    *const u8,
    usize,
) -> i32;

type RegisterBackendFn = unsafe extern "C" fn(*const DatabaseBackendV1) -> i32;
type UnregisterBackendFn = unsafe extern "C" fn(*const u8, usize) -> i32;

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
    call: NativeCallFn,
    on_config_read: OnConfigReadFn,
    register_backend: RegisterBackendFn,
    unregister_backend: UnregisterBackendFn,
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
                call: sym(&library, "qexed_native_call"),
                on_config_read: sym(&library, "qexed_native_on_config_read"),
                register_backend: sym(&library, "qexed_database_register_backend_v1"),
                unregister_backend: sym(&library, "qexed_database_unregister_backend"),
                _library: library,
            }
        }
    }
}

struct Harness {
    plugin: Loaded,
    handle: *mut c_void,
}

impl Harness {
    fn new(config_json: Option<&str>) -> Self {
        let plugin = Loaded::open();
        assert_eq!(unsafe { (plugin.abi_version)() }, NATIVE_ABI_VERSION);
        let info = unsafe { (plugin.describe)() };
        assert_eq!(info.abi_version, NATIVE_ABI_VERSION);
        assert_eq!(
            unsafe { describe_strings(&info) },
            Some((PLUGIN_ID, "0.1.0"))
        );
        let mut api = NativeHostApi::new(std::ptr::null_mut());
        api.log = Some(host_log);
        let handle = unsafe { (plugin.create)(&api) };
        assert!(!handle.is_null(), "create returned null");
        if let Some(json) = config_json {
            let code = unsafe { inject_config(&plugin, handle, PLUGIN_ID, CONFIG_NAME, Some(json)) };
            assert_eq!(code, NATIVE_OK);
        }
        assert_eq!(unsafe { (plugin.register)(handle) }, NATIVE_OK);
        assert_eq!(unsafe { (plugin.enable)(handle) }, NATIVE_OK);
        let harness = Self { plugin, handle };
        // 后台配置应用为异步；等待池就绪后再开始契约断言。
        for _ in 0..100 {
            let payload = serde_json::to_vec(&json!({})).unwrap();
            let bytes = harness.call_raw("db_stats", &payload);
            if let Ok(stats) = serde_json::from_slice::<Value>(&bytes)
                && stats["config_loaded"] == true
                && (stats["pool_ready"] == true || !stats["last_config_error"].is_null())
            {
                return harness;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("background pool did not become ready");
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

    fn call_json(&self, method: &str, req: Value) -> Value {
        let payload = serde_json::to_vec(&req).unwrap();
        serde_json::from_slice(&self.call_raw(method, &payload)).expect("valid JSON response")
    }

    fn poll_until(&self, request_id: &str) -> Value {
        let req = json!({ "request_id": request_id });
        for _ in 0..150 {
            let frame = self.call_json("db_poll", req.clone());
            if frame["status"] != "queued" && frame["status"] != "pending" {
                return frame;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("request `{request_id}` did not finish in time");
    }

    fn call_db(&self, op: Value) -> Value {
        let frame = self.call_json("db_call", op);
        assert_eq!(frame["status"], "queued", "{frame}");
        let id = frame["request_id"].as_str().expect("request_id");
        self.poll_until(id)
    }

    fn shutdown(self) {
        assert_eq!(unsafe { (self.plugin.disable)(self.handle) }, NATIVE_OK);
        assert_eq!(unsafe { (self.plugin.unload)(self.handle) }, NATIVE_OK);
        unsafe { (self.plugin.destroy)(self.handle) };
    }
}

unsafe fn inject_config(
    plugin: &Loaded,
    handle: *mut c_void,
    plugin_id: &str,
    name: &str,
    content: Option<&str>,
) -> i32 {
    unsafe {
        (plugin.on_config_read)(
            handle,
            plugin_id.as_ptr(),
            plugin_id.len(),
            name.as_ptr(),
            name.len(),
            content.map_or(std::ptr::null(), |s| s.as_ptr()),
            content.map_or(0, str::len),
            std::ptr::null(),
            0,
        )
    }
}

#[test]
fn native_call_request_poll_events_contract() {
    let h = Harness::new(None);
    assert_eq!(h.call_raw("ping", &[]), b"pong");

    let stats = h.call_json("db_stats", json!({}));
    assert_eq!(stats["config_loaded"], true);
    assert_eq!(stats["backend"], "memory");
    assert_eq!(stats["persistent"], false);
    assert_eq!(stats["url"], "memory://");
    assert!(h.call_json("db_backends", json!({})).is_array());

    let set_frame = h.call_json(
        "db_call",
        json!({"op":"set_json","key":"qexed.permission:alice","value":{"group":"admin"}}),
    );
    assert_eq!(set_frame["status"], "queued");
    let id = set_frame["request_id"].as_str().unwrap().to_string();
    assert!(id.starts_with("db-"));
    assert_eq!(h.poll_until(&id)["status"], "completed");
    assert_eq!(h.call_json("db_take", json!({"request_id": id}))["status"], "completed");
    assert_eq!(h.call_json("db_poll", json!({"request_id": id}))["status"], "pending");

    let get = h.call_db(json!({"op":"get_json","key":"qexed.permission:alice"}));
    assert_eq!(get["status"], "completed", "get={get}");
    assert_eq!(get["result"]["found"], true, "get={get}");
    assert_eq!(get["result"]["value"], json!({"group": "admin"}));

    let events = h.call_json("db_events", json!({}));
    let events = events.as_array().unwrap();
    assert_eq!(events.len(), 2, "two-phase call must not double-submit: {events:?}");
    assert!(events.iter().all(|e| e["status"] == "completed"));
    assert!(h.call_json("db_events", json!({})).as_array().unwrap().is_empty());

    assert_eq!(h.call_json("db_health", json!({}))["backend"], "memory");
    assert_eq!(h.call_json("db_reload", json!({}))["ok"], true);

    let bad = b"unknown-method";
    let code = unsafe {
        (h.plugin.call)(
            h.handle,
            bad.as_ptr(),
            bad.len(),
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
        )
    };
    assert_eq!(code, NATIVE_ERR);
    assert_eq!(unsafe { (h.plugin.disable)(h.handle) }, NATIVE_OK);
    let disabled = h.call_json("db_call", json!({"op":"get_json","key":"x"}));
    assert_eq!(disabled["status"], "error");
    assert_eq!(disabled["error"]["code"], "pool_closed");
    assert_eq!(unsafe { (h.plugin.enable)(h.handle) }, NATIVE_OK);
    h.shutdown();
}

// ---- 扩展后端 C ABI v1 测试桩 ----

static NEXT_CONN_ID: AtomicU64 = AtomicU64::new(1);
static FFI_A_CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn ffi_call_a(
    op_ptr: *const u8,
    op_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let op = unsafe { str_from_raw(op_ptr, op_len) }.unwrap_or("");
    let req: Value = serde_json::from_slice(unsafe {
        std::slice::from_raw_parts(req_ptr, req_len)
    })
    .unwrap_or(json!({}));
    FFI_A_CALLS.fetch_add(1, Ordering::SeqCst);
    let response = match op {
        BACKEND_OP_DESCRIBE => json!({
            "name": "ffimock_a",
            "version": "1.0.0",
            "schemes": ["ffia"],
            "persistent": true,
            "supports_transactions": true,
            "supports_parameterized_sql": true
        }),
        BACKEND_OP_CONNECT => {
            std::thread::sleep(Duration::from_millis(200));
            json!({"connection_id": NEXT_CONN_ID.fetch_add(1, Ordering::SeqCst)})
        }
        BACKEND_OP_EXECUTE | BACKEND_OP_QUERY => {
            std::thread::sleep(Duration::from_millis(200));
            let sql = req["sql"].as_str().unwrap_or("");
            if sql.contains("FAIL") {
                json!({"error": {"code": "backend_error", "message": format!("denied password={SECRET_PASSWORD}")}})
            } else if op == BACKEND_OP_QUERY {
                json!({"columns": ["ok"], "rows": [[1]]})
            } else {
                json!({"affected": 3, "last_insert_id": null})
            }
        }
        BACKEND_OP_HEALTH | BACKEND_OP_BEGIN | BACKEND_OP_COMMIT
        | BACKEND_OP_ROLLBACK | BACKEND_OP_CLOSE => json!({"ok": true}),
        _ => json!({"error": {"code": "backend_error", "message": "unknown op"}}),
    };
    let bytes = serde_json::to_vec(&response).unwrap();
    unsafe { write_output(&bytes, out_ptr, out_cap) }
}

unsafe extern "C" fn ffi_call_b(
    op_ptr: *const u8,
    op_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let op = unsafe { str_from_raw(op_ptr, op_len) }.unwrap_or("");
    let response = match op {
        BACKEND_OP_DESCRIBE => json!({
            "name": "ffimock_a",
            "version": "2.0.0",
            "schemes": ["ffia"],
            "persistent": true,
            "supports_transactions": true,
            "supports_parameterized_sql": true
        }),
        BACKEND_OP_CONNECT => json!({"connection_id": NEXT_CONN_ID.fetch_add(1, Ordering::SeqCst)}),
        BACKEND_OP_QUERY => json!({"columns": ["ok"], "rows": [[9]]}),
        BACKEND_OP_EXECUTE => json!({"affected": 9, "last_insert_id": null}),
        _ => json!({"ok": true}),
    };
    let _ = req_ptr;
    let _ = req_len;
    let bytes = serde_json::to_vec(&response).unwrap();
    unsafe { write_output(&bytes, out_ptr, out_cap) }
}

unsafe extern "C" fn ffi_call_async(
    op_ptr: *const u8,
    op_len: usize,
    req_ptr: *const u8,
    req_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
) -> i64 {
    let op = unsafe { str_from_raw(op_ptr, op_len) }.unwrap_or("");
    let req: Value = serde_json::from_slice(unsafe {
        std::slice::from_raw_parts(req_ptr, req_len)
    })
    .unwrap_or(json!({}));
    let response = match op {
        BACKEND_OP_DESCRIBE => json!({
            "name": "ffimock_async",
            "version": "1.0.0",
            "schemes": ["ffia2"],
            "persistent": true,
            "supports_transactions": true,
            "supports_parameterized_sql": true
        }),
        BACKEND_OP_CONNECT | BACKEND_OP_EXECUTE | BACKEND_OP_QUERY => {
            std::thread::sleep(Duration::from_millis(200));
            if op == BACKEND_OP_CONNECT {
                json!({"connection_id": NEXT_CONN_ID.fetch_add(1, Ordering::SeqCst)})
            } else if req["sql"].as_str().unwrap_or("").contains("FAIL") {
                json!({"error": {"code": "backend_error", "message": format!("denied password={SECRET_PASSWORD}")}})
            } else if op == BACKEND_OP_QUERY {
                json!({"columns": ["ok"], "rows": [[1]]})
            } else {
                json!({"affected": 3, "last_insert_id": null})
            }
        }
        _ => json!({"ok": true}),
    };
    let bytes = serde_json::to_vec(&response).unwrap();
    unsafe { write_output(&bytes, out_ptr, out_cap) }
}

static TABLE_A: DatabaseBackendV1 = DatabaseBackendV1 {
    abi_version: BACKEND_ABI_VERSION,
    struct_size: std::mem::size_of::<DatabaseBackendV1>() as u32,
    call: Some(ffi_call_a),
};

static TABLE_B: DatabaseBackendV1 = DatabaseBackendV1 {
    abi_version: BACKEND_ABI_VERSION,
    struct_size: std::mem::size_of::<DatabaseBackendV1>() as u32,
    call: Some(ffi_call_b),
};

static TABLE_ASYNC: DatabaseBackendV1 = DatabaseBackendV1 {
    abi_version: BACKEND_ABI_VERSION,
    struct_size: std::mem::size_of::<DatabaseBackendV1>() as u32,
    call: Some(ffi_call_async),
};

#[test]
fn native_async_non_blocking_core_config_and_redaction() {
    let loaded = Loaded::open();
    assert_eq!(unsafe { (loaded.register_backend)(&TABLE_ASYNC) }, NATIVE_OK);
    let start_logs = shared_logs().lock().unwrap_or_else(|e| e.into_inner()).len();

    let api = NativeHostApi::new(std::ptr::null_mut());
    let mut api = api;
    api.log = Some(host_log);
    let handle = unsafe { (loaded.create)(&api) };
    assert!(!handle.is_null());

    // 核心 PluginConfigRead 注入规范化 JSON（含假凭据）。
    let config = json!({
        "url": format!("ffia2://app:{SECRET_PASSWORD}@db.internal:3306/qexed?api_key={SECRET_API_KEY}"),
        "max_connections": 2,
        "min_connections": 1,
        "api_key": SECRET_API_KEY
    })
    .to_string();
    assert_eq!(
        unsafe { inject_config(&loaded, handle, PLUGIN_ID, CONFIG_NAME, Some(&config)) },
        NATIVE_OK
    );
    // 其它插件/错误事件必须被拒绝。
    assert_eq!(
        unsafe { inject_config(&loaded, handle, "other.plugin", CONFIG_NAME, Some(&config)) },
        -1
    );
    assert_eq!(unsafe { (loaded.register)(handle) }, NATIVE_OK);
    assert_eq!(unsafe { (loaded.enable)(handle) }, NATIVE_OK);

    let call_json = |method: &str, req: Value| -> Value {
        let payload = serde_json::to_vec(&req).unwrap();
        let method = method.as_bytes();
        let bytes = unsafe {
            call_output_two_phase(|out, cap| {
                (loaded.call)(
                    handle,
                    method.as_ptr(),
                    method.len(),
                    payload.as_ptr(),
                    payload.len(),
                    out,
                    cap,
                )
            })
            .expect("call succeeded")
        };
        serde_json::from_slice(&bytes).unwrap()
    };

    let submit_start = Instant::now();
    let submit = call_json(
        "db_call",
        json!({"op":"execute","sql":"UPDATE kv SET v = $1","params":[7]}),
    );
    let submit_elapsed = submit_start.elapsed();
    assert_eq!(submit["status"], "queued");
    assert!(
        submit_elapsed < Duration::from_millis(50),
        "qexed_native_call must not block on async backend: {submit_elapsed:?}"
    );
    // 后台 connect + execute 合计约 400ms，但提交端立即返回。
    let id = submit["request_id"].as_str().unwrap().to_string();
    let start = Instant::now();
    let mut frame = call_json("db_poll", json!({"request_id": id}));
    while frame["status"] == "queued" || frame["status"] == "pending" {
        std::thread::sleep(Duration::from_millis(20));
        frame = call_json("db_poll", json!({"request_id": id}));
    }
    let elapsed = start.elapsed();
    assert_eq!(frame["status"], "completed", "{frame}");
    assert_eq!(frame["result"]["affected"], 3);
    assert!(elapsed >= Duration::from_millis(150), "backend work must actually run async: {elapsed:?}");

    let frame = call_json("db_call", json!({"op":"query","sql":"SELECT FAIL","params":[]}));
    let id = frame["request_id"].as_str().unwrap().to_string();
    let mut err_frame = call_json("db_poll", json!({"request_id": id}));
    while err_frame["status"] == "queued" || err_frame["status"] == "pending" {
        std::thread::sleep(Duration::from_millis(20));
        err_frame = call_json("db_poll", json!({"request_id": id}));
    }
    assert_eq!(err_frame["status"], "error");
    assert_eq!(err_frame["error"]["code"], "backend_error");

    let stats = serde_json::to_string(&call_json("db_stats", json!({}))).unwrap();
    let events = serde_json::to_string(&call_json("db_events", json!({}))).unwrap();
    let err_text = serde_json::to_string(&err_frame).unwrap();
    assert_no_secrets(&stats);
    assert_no_secrets(&events);
    assert_no_secrets(&err_text);
    let logs = shared_logs().lock().unwrap_or_else(|e| e.into_inner());
    for text in &logs[start_logs..] {
        assert_no_secrets(text);
    }
    drop(logs);

    assert_eq!(unsafe { (loaded.disable)(handle) }, NATIVE_OK);
    assert_eq!(unsafe { (loaded.unload)(handle) }, NATIVE_OK);
    unsafe { (loaded.destroy)(handle) };
    assert_eq!(unsafe { (loaded.unregister_backend)(b"ffimock_async".as_ptr(), 13) }, NATIVE_OK);
}

#[test]
fn foreign_backend_c_abi_register_replace_unregister() {
    let start = FFI_A_CALLS.load(Ordering::SeqCst);
    let loaded = Loaded::open();
    assert_eq!(unsafe { (loaded.register_backend)(std::ptr::null()) }, -1);
    assert_eq!(unsafe { (loaded.register_backend)(&TABLE_A) }, NATIVE_OK);

    let h = Harness::new(Some(r#"{"url":"ffia://local"}"#));
    assert_eq!(h.call_db(json!({"op":"execute","sql":"UPDATE t SET v=$1","params":[1]}))["result"]["affected"], 3);

    // 同名顶替为 v2，db_reload 后生效。
    assert_eq!(unsafe { (loaded.register_backend)(&TABLE_B) }, NATIVE_OK);
    let backends = h.call_json("db_backends", json!({}));
    assert_eq!(backends.as_array().unwrap()[0]["version"], "2.0.0");
    assert_eq!(h.call_json("db_reload", json!({}))["ok"], true);
    let frame = h.call_db(json!({"op":"execute","sql":"UPDATE t SET v=$1","params":[2]}));
    assert_eq!(frame["result"]["affected"], 9);

    // 卸载后不再伪造连接，请求返回 no_backend。
    assert_eq!(unsafe { (loaded.unregister_backend)(b"ffimock_a".as_ptr(), 9) }, NATIVE_OK);
    assert_eq!(unsafe { (loaded.unregister_backend)(b"ffimock_a".as_ptr(), 9) }, -1);
    h.call_json("db_reload", json!({}));
    let err = h.call_db(json!({"op":"get_json","key":"k"}));
    assert_eq!(err["status"], "error");
    assert_eq!(err["error"]["code"], "no_backend");
    assert!(FFI_A_CALLS.load(Ordering::SeqCst) > start);
    h.shutdown();
}

#[test]
fn error_paths_and_secret_redaction() {
    let start_logs = shared_logs().lock().unwrap_or_else(|e| e.into_inner()).len();
    let config = format!(
        r#"{{"url":"ghostdb://app:{SECRET_PASSWORD}@host/db?api_key={SECRET_API_KEY}","min_connections":1}}"#
    );
    let h = Harness::new(Some(&config));

    // 无扩展后端时不伪造数据库连接。
    let err = h.call_db(json!({"op":"get_json","key":"perm:alice"}));
    assert_eq!(err["status"], "error");
    assert_eq!(err["error"]["code"], "no_backend");
    assert_no_secrets(&serde_json::to_string(&err).unwrap());

    // 非法 JSON / SQL 注入守卫立即返回 req-invalid 帧。
    let invalid = h.call_raw("db_call", b"not-json");
    let invalid: Value = serde_json::from_slice(&invalid).unwrap();
    assert_eq!(invalid["status"], "error");
    assert_eq!(invalid["error"]["code"], "invalid_request");
    let injected = h.call_json(
        "db_call",
        json!({"op":"query","sql":"SELECT 1; DROP TABLE users","params":[]}),
    );
    assert_eq!(injected["status"], "error");
    assert_eq!(injected["error"]["code"], "sql_injection_guard");

    let stats = serde_json::to_string(&h.call_json("db_stats", json!({}))).unwrap();
    assert_no_secrets(&stats);
    assert!(stats.contains("ghostdb://app:[REDACTED]@host/db?api_key=[REDACTED]"));
    let logs = shared_logs().lock().unwrap_or_else(|e| e.into_inner());
    for text in &logs[start_logs..] {
        assert_no_secrets(text);
    }
    drop(logs);
    h.shutdown();
}
