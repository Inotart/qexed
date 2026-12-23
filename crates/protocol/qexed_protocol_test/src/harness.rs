//! 本地服务器 harness 与全版本套件驱动。
//!
//! 用于在没有外部服务器的情况下，用真实客户端对内置 `qexed_door` 执行
//! 全协议（4..=779）端到端自测；同时提供 [`MockVerifier`] 以覆盖在线 RSA /
//! X25519 认证分支。

use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qexed_auth::{AuthConfig, AuthError, Authenticator, SessionVerifier, offline_profile};
use qexed_door::{Door, DoorError};
use qexed_packet::net_types::GameProfile;
use qexed_status::ServerSettings;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::client::{ClientOptions, RealClient};
use crate::{ClientReport, ProbeError, ProbeMode, all_supported_protocols};

/// 启动本地 `qexed_door`（监听 `127.0.0.1:0`）。
pub async fn spawn_local_server(
    settings: ServerSettings,
    auth: Arc<Authenticator>,
) -> Result<RunningServer, ProbeError> {
    let door = Door::bind("127.0.0.1:0", settings.clone(), auth)
        .await
        .map_err(|e| ProbeError::InvalidArgument(format!("bind local door: {e}")))?;
    let addr = door
        .local_addr()
        .map_err(|e| ProbeError::InvalidArgument(format!("local_addr: {e}")))?;
    let (tx, rx) = watch::channel(false);
    let handle = tokio::spawn(async move { door.run(rx).await });
    Ok(RunningServer {
        addr,
        settings,
        shutdown: tx,
        handle,
    })
}

/// 运行中的本地服务器句柄。
pub struct RunningServer {
    pub addr: SocketAddr,
    settings: ServerSettings,
    shutdown: watch::Sender<bool>,
    handle: JoinHandle<Result<(), DoorError>>,
}

impl RunningServer {
    pub fn settings(&self) -> &ServerSettings {
        &self.settings
    }

    pub async fn stop(self) {
        let _ = self.shutdown.send(true);
        match tokio::time::timeout(Duration::from_secs(3), self.handle).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(err))) => panic!("door run failed: {err}"),
            Ok(Err(join)) => panic!("door task join error: {join}"),
            Err(_) => panic!("door did not shut down in time"),
        }
    }
}

/// 构造 Mojang 认证器（离线模式不发网络请求，仅生成 RSA 密钥）。
pub fn mojang_auth() -> Arc<Authenticator> {
    Arc::new(
        Authenticator::new_mojang(AuthConfig::default()).expect("mojang authenticator"),
    )
}

/// 构造使用 [`MockVerifier`] 的认证器，用于在线模式端到端测试。
pub fn mock_auth(verifier: Arc<MockVerifier>) -> Arc<Authenticator> {
    Arc::new(Authenticator::new_with_verifier(verifier).expect("mock authenticator"))
}

/// 接受或拒绝所有会话校验的 Mock 校验器（记录调用次数与参数）。
pub struct MockVerifier {
    accept: bool,
    calls: AtomicUsize,
    seen: Mutex<Vec<(String, String, Option<IpAddr>)>>,
}

impl MockVerifier {
    pub fn accept() -> Self {
        Self {
            accept: true,
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }

    pub fn reject() -> Self {
        Self {
            accept: false,
            calls: AtomicUsize::new(0),
            seen: Mutex::new(Vec::new()),
        }
    }

    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    pub fn seen(&self) -> Vec<(String, String, Option<IpAddr>)> {
        self.seen.lock().unwrap().clone()
    }
}

impl SessionVerifier for MockVerifier {
    fn verify<'a>(
        &'a self,
        username: &'a str,
        server_hash: &'a str,
        remote_ip: Option<IpAddr>,
    ) -> Pin<Box<dyn Future<Output = Result<GameProfile, AuthError>> + Send + 'a>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.seen.lock().unwrap().push((
                username.to_string(),
                server_hash.to_string(),
                remote_ip,
            ));
            if self.accept {
                Ok(offline_profile(username))
            } else {
                Err(AuthError::SessionNotConfirmed(username.to_string()))
            }
        })
    }
}

/// 全版本套件配置。
#[derive(Clone)]
pub struct SuiteOptions {
    pub addr: SocketAddr,
    /// 待测协议列表；空表示数据表全部协议。
    pub protocols: Vec<i32>,
    pub username: String,
    pub online: bool,
    pub mode: ProbeMode,
    pub step_timeout: Duration,
    pub play_idle_window: Duration,
    pub strict_play_sequence: bool,
    pub log: Option<Arc<dyn Fn(&str) + Send + Sync>>,
}

impl SuiteOptions {
    pub fn for_server(addr: SocketAddr) -> Self {
        Self {
            addr,
            protocols: Vec::new(),
            username: "QexedProbe".to_string(),
            online: false,
            mode: ProbeMode::Login,
            step_timeout: Duration::from_secs(10),
            play_idle_window: Duration::from_millis(150),
            strict_play_sequence: true,
            log: None,
        }
    }
}

/// 全版本套件结果。
#[derive(Debug)]
pub struct SuiteReport {
    pub total: usize,
    pub passed: usize,
    pub failed: Vec<(i32, String)>,
    pub reports: Vec<ClientReport>,
}

impl SuiteReport {
    pub fn is_success(&self) -> bool {
        self.failed.is_empty()
    }
}

/// 按协议逐个以真实客户端身份连接并汇报结果（失败不中断其余协议）。
pub async fn run_suite(options: SuiteOptions) -> SuiteReport {
    let protocols = if options.protocols.is_empty() {
        all_supported_protocols()
    } else {
        options.protocols.clone()
    };
    let mut report = SuiteReport {
        total: protocols.len(),
        passed: 0,
        failed: Vec::new(),
        reports: Vec::new(),
    };
    for protocol in protocols {
        let client_options = ClientOptions {
            username: options.username.clone(),
            online_mode: options.online,
            mode: options.mode,
            step_timeout: options.step_timeout,
            play_idle_window: options.play_idle_window,
            strict_play_sequence: options.strict_play_sequence,
            log: options.log.clone(),
            ..ClientOptions::default()
        };
        match RealClient::probe(options.addr, protocol, client_options).await {
            Ok(client_report) => {
                if client_report.is_success() {
                    report.passed += 1;
                } else {
                    if let crate::Outcome::Disconnected { stage, reason } = &client_report.outcome {
                        report
                            .failed
                            .push((protocol, format!("disconnected at {stage}: {reason}")));
                    }
                }
                if let Some(log) = &options.log {
                    log(&client_report.summary());
                }
                report.reports.push(client_report);
            }
            Err(err) => {
                let message = format!("{err}");
                report.failed.push((protocol, message.clone()));
                if let Some(log) = &options.log {
                    log(&format!("[FAIL] protocol {protocol}: {message}"));
                }
            }
        }
    }
    report
}
