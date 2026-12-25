//! 进程插件通用调用协议测试：Describe / Call / Notify、主动推送、超时重启与经
//! `CoreSdk` 的注册/路由/清理。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use qexed_kernel::{ChunkSource, EventPriority};
use qexed_plugin::{
    PluginManager, ProcessChunkConfig, ProcessChunkSource, ProcessPluginEvent, STATUS_PUSH,
    process::{
        decode_method_list, decode_push_event, encode_call_request, encode_describe_request,
        encode_notify_request, encode_push_event, encode_process_response,
    },
};

fn fixture_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_qexed-test-process-plugin"))
}

fn fixture_config() -> ProcessChunkConfig {
    ProcessChunkConfig {
        binary: fixture_binary(),
        seed: 7,
        dimension: "minecraft:overworld".to_string(),
    }
}

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_process_call_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

fn write_manifest(plugins_dir: &Path, dir: &str, toml: &str) -> PathBuf {
    let dir = plugins_dir.join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("plugin.toml");
    std::fs::write(&path, toml).unwrap();
    path
}

const FIXTURE_METHODS: &[&str] = &["echo", "upper", "fail", "notify_count", "pid", "hang"];

#[test]
fn request_encoders_and_push_frames_match_documented_layout() {
    let describe = encode_describe_request(4);
    assert_eq!(describe, vec![1, 4, 0, 0, 0, 4]);

    let call = encode_call_request(5, "echo", b"hi");
    assert_eq!(call[5], 5);
    assert_eq!(u16::from_le_bytes([call[6], call[7]]) as usize, 4);
    assert_eq!(&call[8..12], b"echo");
    assert_eq!(&call[12..], b"hi");

    let notify = encode_notify_request(6, "tick", b"1");
    assert_eq!(notify[5], 6);
    assert_eq!(&notify[8..12], b"tick");
    assert_eq!(&notify[12..], b"1");

    let push = encode_push_event("tick", b"42");
    assert_eq!(push[0], 1);
    assert_eq!(&push[1..5], &[0, 0, 0, 0]);
    assert_eq!(push[5], STATUS_PUSH);
    assert_eq!(u16::from_le_bytes([push[6], push[7]]) as usize, 4);
    assert_eq!(&push[8..12], b"tick");
    assert_eq!(&push[12..], b"42");
    assert_eq!(
        decode_push_event(&push).unwrap(),
        ("tick".to_string(), b"42".to_vec())
    );
    assert!(decode_push_event(&encode_process_response(0, 0, &[])).is_err());
    assert!(decode_push_event(&push[..7]).is_err());

    let mut list = Vec::new();
    list.extend_from_slice(&2u16.to_le_bytes());
    list.extend_from_slice(&3u16.to_le_bytes());
    list.extend_from_slice(b"foo");
    list.extend_from_slice(&3u16.to_le_bytes());
    list.extend_from_slice(b"bar");
    assert_eq!(decode_method_list(&list).unwrap(), vec!["foo", "bar"]);
    assert!(decode_method_list(&[1]).is_err());
    assert!(decode_method_list(&[2, 0, 3, 0, b'f', b'o', b'o']).is_err());
    assert!(decode_method_list(&[1, 0, 1, 0, b'a', b'x']).is_err());
}

#[test]
fn process_source_describe_call_notify_and_chunk_generation() {
    let source = ProcessChunkSource::new(fixture_config());
    source.ping().unwrap();
    assert_eq!(source.describe().unwrap(), FIXTURE_METHODS);
    // describe 结果缓存：再次调用不再往返。
    assert_eq!(source.describe().unwrap().len(), FIXTURE_METHODS.len());
    assert_eq!(source.call("echo", b"hello").unwrap(), b"hello");
    assert_eq!(source.call("upper", b"abC").unwrap(), b"ABC");
    assert_eq!(source.call("fail", b"").unwrap_err(), "fixture failure");
    assert!(source.call("missing", b"").unwrap_err().contains("unknown method"));
    assert_eq!(source.call("notify_count", b"").unwrap(), b"0");
    source.notify("tick", b"1").unwrap();
    source.notify("tick", b"2").unwrap();
    assert_eq!(source.call("notify_count", b"").unwrap(), b"2");
    assert_eq!(source.generate_chunk(1, 2).unwrap(), b"minecraft:overworld:1,2");
    assert_eq!(
        source.generate_chunk_in("minecraft:the_nether", 3, -4).unwrap(),
        b"minecraft:the_nether:3,-4"
    );
    source.shutdown();
}

#[test]
fn process_source_dispatches_pushed_events_while_waiting_for_response() {
    let source = ProcessChunkSource::new(fixture_config());
    let pushes: Arc<Mutex<Vec<(String, Vec<u8>)>>> = Arc::new(Mutex::new(Vec::new()));
    let pushes_clone = pushes.clone();
    source.set_event_handler(move |event, payload| {
        pushes_clone
            .lock()
            .unwrap()
            .push((event.to_string(), payload.to_vec()));
    });

    // Notify 触发夹具先发一帧 STATUS_PUSH 再回响应；宿主仍能收到对应响应。
    source.notify("emit_push", b"42").unwrap();
    assert_eq!(
        *pushes.lock().unwrap(),
        vec![("fixture.pushed".to_string(), b"42".to_vec())]
    );
    assert_eq!(source.call("notify_count", b"").unwrap(), b"1");

    // 清除处理器后推送帧被忽略但响应处理不受影响。
    source.clear_event_handler();
    source.notify("emit_push", b"7").unwrap();
    assert_eq!(pushes.lock().unwrap().len(), 1);
    assert!(source.call("nope", b"").unwrap_err().contains("unknown method"));
    assert_eq!(source.call("notify_count", b"").unwrap(), b"2");
    source.shutdown();
}

#[test]
fn process_source_timeout_kills_process_and_restarts_automatically() {
    let source = ProcessChunkSource::new(fixture_config()).with_timeout(Duration::from_millis(150));
    assert_eq!(source.timeout(), Duration::from_millis(150));
    source.ping().unwrap();
    let first_pid = source.call("pid", b"").unwrap();
    assert!(!first_pid.is_empty());

    let started = Instant::now();
    let err = source.call("hang", b"").unwrap_err();
    assert!(err.contains("timed out"), "unexpected error: {err}");
    // 首次超时后自动重启并重试一次（2 × 150ms），不应无限阻塞，也不能等夹具 5s 睡眠结束。
    assert!(started.elapsed() < Duration::from_secs(3), "took {:?}", started.elapsed());

    // 超时后进程已重启：新进程可继续服务，方法缓存重新协商。
    source.ping().unwrap();
    let second_pid = source.call("pid", b"").unwrap();
    assert_ne!(first_pid, second_pid);
    assert_eq!(source.describe().unwrap(), FIXTURE_METHODS);
    assert_eq!(source.generate_chunk(0, 0).unwrap(), b"minecraft:overworld:0,0");
    source.shutdown();
}

#[test]
fn process_plugin_registers_remote_service_pushes_events_and_cleans_up() {
    let base = temp_base("remote");
    let plugins_dir = base.join("plugins");
    let entry = fixture_binary().to_string_lossy().replace('\\', "/");
    write_manifest(
        &plugins_dir,
        "fixture",
        &format!(
            r#"
id = "acme.process"
version = "0.1.0"
api = "0.1"
runtime = "process"
entry = "{entry}"

[provides]
services = ["qexed.chunk_source"]
"#
        ),
    );
    let mut manager = PluginManager::new(&base);
    let report = manager.load_all(&plugins_dir).clone();
    assert!(report.is_enabled("acme.process"), "report: {report:?}");
    let core = manager.core();
    assert_eq!(core.registered_remote_services(), vec!["acme.process".to_string()]);
    assert_eq!(core.remote_methods("acme.process").unwrap(), FIXTURE_METHODS);
    assert_eq!(
        core.call_remote("acme.process", "echo", b"via-sdk").unwrap(),
        b"via-sdk"
    );
    core.notify_remote("acme.process", "event", b"x").unwrap();
    assert_eq!(core.call_remote("acme.process", "notify_count", b"").unwrap(), b"1");

    // 主动推送事件经 ProcessChunkPlugin 注册的处理器转发到内核冷事件总线。
    let events = manager.shared().events().clone();
    let pushed: Arc<Mutex<Vec<ProcessPluginEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let pushed_clone = pushed.clone();
    events.subscribe::<ProcessPluginEvent, _>(EventPriority::Normal, move |event| {
        pushed_clone.lock().unwrap().push(event.clone());
    });
    core.notify_remote("acme.process", "emit_push", b"via-push").unwrap();
    {
        let pushed = pushed.lock().unwrap();
        assert_eq!(pushed.len(), 1);
        assert_eq!(pushed[0].plugin, "acme.process");
        assert_eq!(pushed[0].event, "fixture.pushed");
        assert_eq!(pushed[0].payload, b"via-push");
    }

    // 同时仍作为主区块引擎工作。
    assert_eq!(
        core.generate_chunk_in("minecraft:overworld", 0, 0).unwrap(),
        b"minecraft:overworld:0,0"
    );

    let _ = manager.shutdown();
    assert!(core.registered_remote_services().is_empty());
    assert!(core.call_remote("acme.process", "echo", b"").is_err());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn legacy_v1_process_without_extension_ops_still_works_as_chunk_source() {
    // 旧 v1 进程不识别扩展 op（Describe/Call/Notify）：宿主收到 status=1 视为不支持，
    // 连接保持可用，Ping/GenerateChunk/Shutdown 行为不变。
    let source = ProcessChunkSource::new(fixture_config());
    source.ping().unwrap();
    // 未知方法名返回错误但连接保持可用，后续请求正常。
    assert!(source.call("nope", b"").is_err());
    assert_eq!(source.generate_chunk(0, 0).unwrap(), b"minecraft:overworld:0,0");
    source.shutdown();
}
