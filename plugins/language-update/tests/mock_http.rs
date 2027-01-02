//! 本地 mock HTTP server 集成测试：验证异步拉取、缓存、三级回退、核心保存与无网降级。
//! 全程仅连接 `127.0.0.1` 临时端口，不访问外网。

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use qexed_kernel::config_host::PluginConfigHost;
use qexed_kernel::{EventPriority, PluginConfigRead, PluginConfigSave, PluginHost, PluginState};
use qexed_language::{LanguageService, LocalLanguageService, QexedLanguagePlugin};
use qexed_language_update::{
    MemoryStore, QexedLanguageUpdatePlugin, TranslationStore, UpdateConfig, UpdateController,
    UpdateError, saved_config_name,
};

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    path: String,
}

#[derive(Debug, Clone)]
struct MockResponse {
    status: u16,
    body: String,
    delay: Duration,
}

impl MockResponse {
    fn ok(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    fn status(status: u16) -> Self {
        Self {
            status,
            body: String::new(),
            delay: Duration::ZERO,
        }
    }
}

struct MockServer {
    base_url: String,
    records: Arc<Mutex<Vec<RecordedRequest>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MockServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(&RecordedRequest) -> MockResponse + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local mock server");
        listener.set_nonblocking(true).expect("set nonblocking");
        let addr = listener.local_addr().expect("local addr");
        let records = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let handler = Arc::new(handler);
        let (rec, stp) = (Arc::clone(&records), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("qexed-language-update-mock".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("tokio runtime for mock server");
                runtime.block_on(async move {
                    let listener =
                        tokio::net::TcpListener::from_std(listener).expect("tokio listener");
                    while !stp.load(Ordering::Acquire) {
                        let accepted =
                            tokio::time::timeout(Duration::from_millis(50), listener.accept()).await;
                        let Ok(Ok((mut stream, _))) = accepted else {
                            continue;
                        };
                        let (rec, handler, stp) =
                            (Arc::clone(&rec), Arc::clone(&handler), Arc::clone(&stp));
                        tokio::spawn(async move {
                            let Some(request) = read_request(&mut stream).await else {
                                return;
                            };
                            let response = handler(&request);
                            if !response.delay.is_zero() {
                                tokio::time::sleep(response.delay).await;
                            }
                            if stp.load(Ordering::Acquire) {
                                return;
                            }
                            rec.lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .push(request);
                            let _ = write_response(&mut stream, response).await;
                        });
                    }
                });
            })
            .expect("spawn mock server thread");
        Self {
            base_url: format!("http://127.0.0.1:{}", addr.port()),
            records,
            stop,
            thread: Some(thread),
        }
    }

    fn records(&self) -> Vec<RecordedRequest> {
        self.records.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn read_request(
    stream: &mut tokio::net::TcpStream,
) -> Option<RecordedRequest> {
    use tokio::io::AsyncReadExt;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut chunk))
            .await
            .ok()?
            .ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > 64 * 1024 {
            return None;
        }
    }
    let mut lines = BufReader::new(&buf[..]).lines();
    let first = lines.next()?.ok()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    Some(RecordedRequest { method, path })
}

async fn write_response(
    stream: &mut tokio::net::TcpStream,
    response: MockResponse,
) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let reason = match response.status {
        200 => "OK",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        response.status,
        reason,
        response.body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(response.body.as_bytes()).await?;
    stream.flush().await
}

fn manual_config(server_url: &str, commit: &str) -> UpdateConfig {
    UpdateConfig {
        enable: true,
        server_url: Some(server_url.to_string()),
        commit: commit.to_string(),
        interval_secs: 0, // 仅手动 update_now，避免后台轮询干扰断言
        timeout_secs: 2,
        ..UpdateConfig::default()
    }
}

#[tokio::test]
async fn update_now_fetches_caches_and_injects_language_service() {
    let server = MockServer::start(|req| {
        if req.path == "/api/v1/qexed/abc123/zh-CN.json" {
            MockResponse::ok(r#"{"custom.greeting":"你好，世界"}"#)
        } else {
            MockResponse::status(404)
        }
    });
    let store = Arc::new(MemoryStore::new());
    let language = Arc::new(LocalLanguageService::new());
    let plugin = QexedLanguageUpdatePlugin::with_language_service(
        store.clone(),
        language.clone() as Arc<dyn LanguageService>,
    );
    plugin.apply_config(manual_config(&server.base_url, "abc123"));

    assert_eq!(plugin.update_now("zh-CN").await.unwrap(), 1);
    assert_eq!(store.load("zh-CN").as_deref(), Some(r#"{"custom.greeting":"你好，世界"}"#));
    assert_eq!(language.t("custom.greeting", "zh-CN"), "你好，世界");

    // 第二次命中缓存，不再发起 HTTP 请求。
    assert_eq!(plugin.update_now("zh-CN").await.unwrap(), 1);
    assert_eq!(server.records().len(), 1);
    assert_eq!(server.records()[0].method, "GET");
    assert_eq!(server.records()[0].path, "/api/v1/qexed/abc123/zh-CN.json");

    // 缺少 commit 时安全返回 Disabled，不伪造更新。
    let mut no_commit = manual_config(&server.base_url, "");
    no_commit.enable = true;
    plugin.apply_config(no_commit);
    assert!(matches!(plugin.update_now("en_us").await, Err(UpdateError::Remote(_))));
    assert_eq!(server.records().len(), 1);
}

#[tokio::test]
async fn plugin_fetch_falls_back_through_three_levels() {
    let server = MockServer::start(|req| match req.path.as_str() {
        "/p/api/v1/acme/mypkg/c1/zh-CN.json" => MockResponse::ok(r#"{"src":"plugin"}"#),
        "/a/api/v1/acme/mypkg/c1/zh-CN.json" => MockResponse::ok(r#"{"src":"author"}"#),
        "/d/api/v1/acme/mypkg/c1/zh-CN.json" => MockResponse::ok(r#"{"src":"default"}"#),
        _ => MockResponse::status(404),
    });
    let store = Arc::new(MemoryStore::new());
    let plugin = QexedLanguageUpdatePlugin::with_store(store.clone());
    let mut config = manual_config(&format!("{}/d", server.base_url), "c1");
    config.plugin_author_server_url
        .insert("acme".into(), format!("{}/a", server.base_url));
    config.plugin_server_url.insert(
        "mypkg".into(),
        HashMap::from([("zh-CN".into(), format!("{}/p", server.base_url))]),
    );
    plugin.apply_config(config);

    assert_eq!(
        plugin.update_plugin_now("acme", "mypkg", "c1", "zh-CN").await.unwrap(),
        1
    );
    assert_eq!(store.load("zh-CN").as_deref(), Some(r#"{"src":"plugin"}"#));
    assert_eq!(server.records().len(), 1);
    assert_eq!(server.records()[0].path, "/p/api/v1/acme/mypkg/c1/zh-CN.json");

    // 插件专属服务器缺少该语言 → 回退作者服务器 → 再回退默认服务器。
    store.remove("zh-CN");
    let mut author_only = manual_config(&format!("{}/d", server.base_url), "c1");
    author_only.plugin_author_server_url
        .insert("acme".into(), format!("{}/a", server.base_url));
    author_only.plugin_server_url.insert(
        "mypkg".into(),
        HashMap::from([("en_us".into(), format!("{}/p", server.base_url))]),
    );
    plugin.apply_config(author_only);
    assert_eq!(
        plugin.update_plugin_now("acme", "mypkg", "c1", "zh-CN").await.unwrap(),
        1
    );
    assert_eq!(store.load("zh-CN").as_deref(), Some(r#"{"src":"author"}"#));

    store.remove("zh-CN");
    plugin.apply_config(manual_config(&format!("{}/d", server.base_url), "c1"));
    assert_eq!(
        plugin.update_plugin_now("acme", "mypkg", "c1", "zh-CN").await.unwrap(),
        1
    );
    assert_eq!(store.load("zh-CN").as_deref(), Some(r#"{"src":"default"}"#));
}

#[tokio::test]
async fn http_error_unreachable_and_timeout_degrade_safely() {
    let server = MockServer::start(|req| match req.path.as_str() {
        "/slow/api/v1/qexed/abc123/en_us.json" => MockResponse {
            status: 200,
            body: r#"{"k":"late"}"#.into(),
            delay: Duration::from_millis(2000),
        },
        _ => MockResponse::status(500),
    });
    let mut config = manual_config(&server.base_url, "abc123");
    config.timeout_secs = 1;

    let store = Arc::new(MemoryStore::new());
    let language = Arc::new(LocalLanguageService::new());
    let plugin = QexedLanguageUpdatePlugin::with_language_service(
        store.clone(),
        language.clone() as Arc<dyn LanguageService>,
    );

    // 500 错误：不写入缓存，不伪造更新。
    plugin.apply_config(config.clone());
    assert!(matches!(plugin.update_now("en_us").await, Err(UpdateError::Remote(_))));
    assert!(store.is_empty());
    assert_eq!(language.t("k", "en_us"), "k");

    // 超时（慢响应路径）：安全返回 Err，不写入缓存。
    let mut slow_config = config.clone();
    slow_config.server_url = Some(format!("{}/slow", server.base_url));
    slow_config.timeout_secs = 1;
    plugin.apply_config(slow_config);
    let timeout_err = plugin.update_now("en_us").await.unwrap_err();
    assert!(
        timeout_err.to_string().contains("timeout"),
        "unexpected error: {timeout_err}"
    );
    assert!(store.is_empty());

    // 无网络（本地未监听端口）：安全返回 Err，不阻塞。
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_port = probe.local_addr().unwrap().port();
    drop(probe);
    let mut dead_config = manual_config(&format!("http://127.0.0.1:{dead_port}"), "abc123");
    dead_config.timeout_secs = 1;
    plugin.apply_config(dead_config);
    assert!(plugin.update_now("zh-CN").await.is_err());
    assert!(store.is_empty());
    assert!(language.available_locales() == vec!["en_us", "zh-CN"]);
}

#[test]
fn background_poll_starts_only_when_enabled_and_stops_on_disable() {
    let server = MockServer::start(|req| {
        if req.path == "/api/v1/qexed/c9/zh-CN.json" {
            MockResponse::ok(r#"{"bg":"ok"}"#)
        } else {
            MockResponse::status(404)
        }
    });
    let store = Arc::new(MemoryStore::new());
    let plugin = QexedLanguageUpdatePlugin::with_store(store.clone());

    // 默认禁用：不产生任何网络请求。
    assert!(server.records().is_empty());

    let mut config = manual_config(&server.base_url, "c9");
    config.locales = vec!["zh-CN".into()];
    config.interval_secs = 1;
    plugin.apply_config(config);

    let start = std::time::Instant::now();
    while store.load("zh-CN").is_none() && start.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(store.load("zh-CN").as_deref(), Some(r#"{"bg":"ok"}"#));
    assert!(!server.records().is_empty());

    plugin.apply_config(UpdateConfig::default());
    let count_before = server.records().len();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(server.records().len(), count_before);
}

#[test]
fn core_plugin_host_wires_config_events_save_and_cleanup() {
    let server = MockServer::start(|req| {
        if req.path == "/api/v1/qexed/c9/zh-CN.json" {
            MockResponse::ok(r#"{"custom.from_server":"来自服务器"}"#)
        } else {
            MockResponse::status(404)
        }
    });

    let root = std::env::temp_dir().join(format!(
        "qexed_lang_update_host_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut host = PluginHost::new(&root);
    let shared = host.shared();
    let config_host = Arc::new(PluginConfigHost::new(&root, (*shared.events()).clone()));
    shared.services().provide::<PluginConfigHost>(config_host.clone()).unwrap();
    config_host.attach();

    let saves = Arc::new(Mutex::new(Vec::<PluginConfigSave>::new()));
    let saves_for_handler = Arc::clone(&saves);
    shared.events().subscribe::<PluginConfigSave, _>(
        EventPriority::Normal,
        move |event| saves_for_handler.lock().unwrap_or_else(|e| e.into_inner()).push(event.clone()),
    );

    let language_service = Arc::new(LocalLanguageService::new());
    let lang_id = host
        .add_plugin(
            QexedLanguagePlugin::manifest(),
            Box::new(QexedLanguagePlugin::with_service(language_service.clone())),
        )
        .unwrap();
    let update_id = host
        .add_plugin(
            QexedLanguageUpdatePlugin::manifest(),
            Box::new(QexedLanguageUpdatePlugin::new()),
        )
        .unwrap();
    host.enable(&lang_id).unwrap();
    host.enable(&update_id).unwrap();
    assert_eq!(host.plugin_state(&update_id), Some(PluginState::Enabled));

    let controller = shared.services().require::<UpdateController>().unwrap();
    assert!(!controller.config().enable);

    // 核心推送配置 JSON，启用更新并指向本地 mock server。
    let config_json = format!(
        r#"{{"enable":true,"commit":"c9","server_url":"{}","interval_secs":0,"timeout_secs":2}}"#,
        server.base_url
    );
    let mut event = PluginConfigRead {
        plugin_id: QexedLanguageUpdatePlugin::ID.to_string(),
        name: "language_update".to_string(),
        content: Some(config_json),
        error: None,
    };
    shared.events().publish_to_plugin(QexedLanguageUpdatePlugin::ID, &mut event);
    assert!(controller.config().enable);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let count = runtime.block_on(controller.update_now("zh-CN")).unwrap();
    assert_eq!(count, 1);

    // 翻译 JSON 已交给核心 PluginConfigSave（插件未直接写文件）。
    let saved = saves.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].plugin_id, QexedLanguageUpdatePlugin::ID);
    assert_eq!(saved[0].name, saved_config_name("zh-CN"));
    assert_eq!(saved[0].content, r#"{"custom.from_server":"来自服务器"}"#);
    drop(saved);

    // 同时热更新了 qexed.language 的内存表。
    assert_eq!(
        language_service.t("custom.from_server", "zh-CN"),
        "来自服务器"
    );

    host.disable(&update_id).unwrap();
    assert!(shared.services().require::<UpdateController>().is_err());
    assert!(!controller.config().enable);
    let _ = std::fs::remove_dir_all(&root);
}
