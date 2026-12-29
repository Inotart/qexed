//! 真实 qexed_server 进程加载独立外部事件进程插件（v4 WASM 兼容层）的端到端验证。
//!
//! 关键验收：服务端本体构建图与依赖中不含任何 v4/mongodb/wasmtime 依赖，
//! 仅通过 `runtime = "process"` 清单发现进程插件并走中性批量事件协议。

use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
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
        "qexed_process_events_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap()
}

fn install_process_plugin(root: &Path) -> bool {
    let repo = repo_root();
    let exe = repo
        .join("plugins/v4-compat/target/release")
        .join(format!("qexed_v4_compat{}", std::env::consts::EXE_SUFFIX));
    let wasm = std::env::var_os("QEXED_V4_WASM_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            repo.parent()
                .unwrap()
                .join("qexed-example-demo-plugins/target/wasm32-unknown-unknown/release")
        });
    if !exe.is_file() || !wasm.is_dir() {
        return false;
    }
    let plugin_dir = root.join("plugins").join("qexed.play.events");
    let bin_dir = plugin_dir.join("bin");
    let wasm_out = plugin_dir.join("wasm");
    std::fs::create_dir_all(&bin_dir).unwrap();
    std::fs::create_dir_all(&wasm_out).unwrap();
    std::fs::copy(
        &exe,
        bin_dir.join(format!("qexed_v4_compat{}", std::env::consts::EXE_SUFFIX)),
    )
    .unwrap();
    let mut count = 0;
    for entry in std::fs::read_dir(&wasm).unwrap().flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "wasm") {
            std::fs::copy(entry.path(), wasm_out.join(entry.file_name())).unwrap();
            count += 1;
        }
    }
    assert_eq!(count, 29, "expected 29 v4 wasm artifacts");
    std::fs::write(
        plugin_dir.join("plugin.toml"),
        r#"id = "qexed.play.events"
version = "0.1.0"
runtime = "process"
entry = "bin/qexed_v4_compat.exe"

[provides]
services = ["qexed.play.events"]
"#,
    )
    .unwrap();
    true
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

fn start_server(root: &Path, bind: u16) -> (ChildGuard, PathBuf) {
    let stdout_path = root.join("server.out.log");
    let stdout = std::fs::File::create(&stdout_path).unwrap();
    let stderr = std::fs::File::create(root.join("server.err.log")).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_qexed_server"))
        .current_dir(root)
        .env("QEXED_ROOT", root)
        .env("QEXED_CONFIG_ROOT", root)
        .env("QEXED_BIND", format!("127.0.0.1:{bind}"))
        .env("QEXED_PLAY_VIEW_RADIUS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
        .expect("spawn qexed_server");
    let guard = ChildGuard(child);
    assert!(wait_for_port(bind, Duration::from_secs(30)), "server bind timeout");
    (guard, stdout_path)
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

#[test]
fn server_loads_isolated_process_event_plugin() {
    let root = temp_root("enabled");
    if !install_process_plugin(&root) {
        // 独立插件二进制未预构建时跳过本端到端用例（不阻塞本体测试）。
        return;
    }
    let bind = free_port();
    let (_guard, log_path) = start_server(&root, bind);
    let log = wait_for_log(&log_path, "external event bridge active", Duration::from_secs(40));
    assert!(
        log.contains("plugins: discovered=") && log.contains("failed=0"),
        "process plugin must load cleanly: {log}"
    );
    wait_for_log(&log_path, "Done (", Duration::from_secs(30));
}

#[test]
fn server_without_external_plugin_keeps_default_behavior() {
    let root = temp_root("disabled");
    let bind = free_port();
    let (_guard, log_path) = start_server(&root, bind);
    let log = wait_for_log(&log_path, "Done (", Duration::from_secs(40));
    assert!(!log.contains("external event bridge active"));
}
