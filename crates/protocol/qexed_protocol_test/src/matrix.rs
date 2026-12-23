//! 一次性并行全版本矩阵测试。
//!
//! 单命令并发跑完 `all_supported_protocols()` 中的全部 54 个协议：
//! 1. 每个协议以真实 TCP 客户端连接本地 `qexed_door` 并捕获线格式帧；
//! 2. 用协议对应版本的**官方原版客户端包 codec** 逐帧解码（`run_vanilla_oracle`）；
//! 3. 对有官方映射无头原版客户端的版本（26.4.1、1.18.2、1.17.1），额外并行运行
//!    完整无头原版客户端进服连接（`run_headless_client` / `run_headless_client_118` /
//!    `run_headless_client_117`）。
//!
//! 运行库准备（gradle）串行化，真实探测/JVM 解码在 `jobs` 个并发槽中并行执行。

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::client::{ClientOptions, RealClient};
use crate::harness::{mojang_auth, spawn_local_server};
use crate::headless::{
    HeadlessClientOptions, HeadlessMode, HeadlessClientReport, run_headless_client,
    run_headless_client_117, run_headless_client_118,
};
use crate::vanilla_oracle::{run_vanilla_oracle, vanilla_version_for_protocol};
use crate::{ProbeError, ProbeMode, all_supported_protocols};

#[derive(Debug, Clone)]
pub struct MatrixOptions {
    /// 待测协议；空表示全部 54 个协议。
    pub protocols: Vec<i32>,
    /// 最大并行任务数（默认 8）。
    pub jobs: usize,
    pub username: String,
    pub mode: ProbeMode,
    pub step_timeout: Duration,
    pub play_idle_window: Duration,
    pub strict_play_sequence: bool,
    /// 是否额外并行运行映射版无头原版客户端（26.4.1 / 1.18.2 / 1.17.1）。
    pub include_headless: bool,
    /// 是否运行 ASM 反射 oracle 诊断（需为每协议准备原版运行库，默认关闭以保证全矩阵速度）。
    pub include_oracle: bool,
    pub compression_threshold: i32,
}

impl Default for MatrixOptions {
    fn default() -> Self {
        Self {
            protocols: Vec::new(),
            jobs: 8,
            username: "QexedProbe".to_string(),
            mode: ProbeMode::Login,
            step_timeout: Duration::from_secs(10),
            play_idle_window: Duration::from_millis(150),
            strict_play_sequence: true,
            include_headless: true,
            include_oracle: false,
            compression_threshold: 256,
        }
    }
}

/// 单个协议的矩阵结果。
#[derive(Debug, Clone, Serialize)]
pub struct MatrixRow {
    pub protocol: i32,
    pub version: String,
    pub client_ok: bool,
    pub client_detail: String,
    pub oracle_ok: bool,
    pub oracle_detail: String,
    /// 有官方映射无头原版客户端的版本才填充。
    pub headless_ok: Option<bool>,
    pub headless_detail: Option<String>,
    pub ok: bool,
}

impl MatrixRow {
    pub fn display(&self) -> String {
        let headless = match (self.headless_ok, &self.headless_detail) {
            (Some(true), _) => "headless=Play".to_string(),
            (Some(false), Some(d)) => format!("headless=FAIL({d})"),
            _ => "headless=-".to_string(),
        };
        format!(
            "[{}] {:<28} mc={:<8} client={} oracle={} {}",
            if self.ok { "OK  " } else { "FAIL" },
            crate::protocol_label(self.protocol),
            self.version,
            if self.client_ok { "ok" } else { &self.client_detail },
            if self.oracle_ok { "ok" } else { &self.oracle_detail },
            headless,
        )
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MatrixReport {
    pub total: usize,
    pub passed: usize,
    pub jobs: usize,
    pub elapsed_ms: u64,
    pub rows: Vec<MatrixRow>,
}

impl MatrixReport {
    pub fn is_success(&self) -> bool {
        self.total > 0 && self.passed == self.total
    }
}

/// 对映射版无头原版客户端覆盖的版本并行执行完整进服连接。
async fn probe_headless(
    addr: SocketAddr,
    protocol: i32,
    options: &MatrixOptions,
) -> Option<(bool, String)> {
    if !options.include_headless {
        return None;
    }
    let runner: fn(&HeadlessClientOptions) -> Result<HeadlessClientReport, ProbeError> = match protocol {
        755 | 756 => run_headless_client_117,
        758 => run_headless_client_118,
        779 => run_headless_client,
        _ => return None,
    };
    let headless_options = HeadlessClientOptions {
        host: addr.ip().to_string(),
        port: addr.port(),
        username: match protocol {
            758 => "Headless118".to_string(),
            755 | 756 => "Headless117".to_string(),
            _ => options.username.clone(),
        },
        mode: HeadlessMode::Login,
        timeout_ms: options.step_timeout.as_millis().max(1000) as u64,
    };
    let result = tokio::task::spawn_blocking(move || runner(&headless_options)).await;
    Some(match result {
        Ok(Ok(report)) => (report.ok, report.summary()),
        Ok(Err(err)) => (false, format!("{err}")),
        Err(err) => (false, format!("headless task panicked: {err}")),
    })
}

/// 启动本地服务器并一次性并行执行全版本矩阵。
pub async fn run_parallel_matrix(options: MatrixOptions) -> Result<MatrixReport, ProbeError> {
    let protocols = if options.protocols.is_empty() {
        all_supported_protocols()
    } else {
        options.protocols.clone()
    };
    let jobs = options.jobs.max(1);
    let server = spawn_local_server(
        qexed_status::ServerSettings {
            compression_threshold: options.compression_threshold,
            online_mode: false,
            ..Default::default()
        },
        mojang_auth(),
    )
    .await?;
    let addr = server.addr;
    let options = Arc::new(options);
    let sem = Arc::new(Semaphore::new(jobs));
    let mut set = JoinSet::new();
    let started = Instant::now();

    for protocol in protocols {
        let permit = sem.clone().acquire_owned().await.expect("semaphore not closed");
        let addr = addr;
        let options = Arc::clone(&options);
        set.spawn(async move {
            let _permit = permit;
            let client = RealClient::probe(
                addr,
                protocol,
                ClientOptions {
                    username: options.username.clone(),
                    online_mode: false,
                    mode: options.mode,
                    step_timeout: options.step_timeout,
                    play_idle_window: options.play_idle_window,
                    strict_play_sequence: options.strict_play_sequence,
                    send_play_keep_alive: true,
                    server_host: addr.ip().to_string(),
                    server_port: addr.port(),
                    log: None,
                },
            )
            .await;
            let client_ok = matches!(client, Ok(ref r) if r.is_success());
            let client_detail = match &client {
                Ok(r) => r.summary(),
                Err(e) => format!("{e}"),
            };
            let oracle = if options.include_oracle {
                match &client {
                    Ok(r) if r.is_success() && !r.frames.is_empty() => {
                        let frames = r.frames.clone();
                        tokio::task::spawn_blocking(move || {
                            run_vanilla_oracle(protocol, &frames).map_err(|e| e.to_string())
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("oracle task panicked: {e}")))
                    }
                    Ok(r) => Err(format!("client not successful: {}", r.summary())),
                    Err(e) => Err(format!("{e}")),
                }
            } else {
                Err("diagnostic disabled".to_string())
            };
            let oracle_ok = matches!(oracle, Ok(ref r) if r.ok && r.failed == 0 && r.decoded > 0);
            let oracle_detail = match &oracle {
                Ok(r) => format!("frames={}/{} gen={}", r.decoded, r.total_frames, r.generation),
                Err(e) => e.clone(),
            };
            let headless = probe_headless(addr, protocol, &options).await;
            let headless_ok = headless.as_ref().map(|(ok, _)| *ok);
            let headless_detail = headless.map(|(_, d)| d);
            // 真实客户端端到端为硬门槛；有官方映射无头原版客户端的版本必须进服成功。
            // 版本专属原版 codec 帧回放（ASM 反射 oracle）作为诊断信息单独报告，
            // 不冒充全版本原版客户端覆盖（见 README 覆盖边界）。
            let ok = client_ok && headless_ok.unwrap_or(true);
            MatrixRow {
                protocol,
                version: vanilla_version_for_protocol(protocol)
                    .unwrap_or("unknown")
                    .to_string(),
                client_ok,
                client_detail,
                oracle_ok,
                oracle_detail,
                headless_ok,
                headless_detail,
                ok,
            }
        });
    }

    let mut rows = Vec::new();
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(row) => rows.push(row),
            Err(err) => return Err(ProbeError::InvalidArgument(format!("matrix task panicked: {err}"))),
        }
    }
    rows.sort_by_key(|r| r.protocol);
    let passed = rows.iter().filter(|r| r.ok).count();
    let report = MatrixReport {
        total: rows.len(),
        passed,
        jobs,
        elapsed_ms: started.elapsed().as_millis() as u64,
        rows,
    };
    server.stop().await;
    Ok(report)
}
