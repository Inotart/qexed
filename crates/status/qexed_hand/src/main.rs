//! qexed_hand 可运行入口：监听 TCP，按全版本流程处理 status / login，
//! 764..=779 完成 Configuration 后进入 Play；340 与 G1..G13 共 37 个协议无 Configuration，
//! 注册 `Stage::Play` 的 `ProtocolStep340` / `ProtocolStepLegacyPlay` 转译链后进 779 基准 Play
//! （4..=779 全 54 协议无配置阶段踢出）。
//!
//! 环境变量：
//! - `QEXED_BIND`（默认 `0.0.0.0:25565`）
//! - `QEXED_MOTD`（默认 `A Qexed Server`）
//! - `QEXED_ONLINE_MODE`（默认 `false`；`true`/`1` 启用正版校验）
//! - `QEXED_COMPRESSION_THRESHOLD`（默认 `256`；负数关闭压缩）
//! - `QEXED_KICK_MESSAGE`（默认 `This server is not accepting players yet.`；仅用于防御性兜底断开文案）
//! - `QEXED_MIN_PROTOCOL`（默认 `779`）
//! - `QEXED_MAX_PROTOCOL`（默认 `779`）

use std::error::Error;
use std::sync::Arc;

use qexed_auth::{AuthConfig, Authenticator};
use qexed_hand::Hand;
use qexed_status::ServerSettings;
use tokio::sync::watch;

fn env_string(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

fn env_i32(name: &str, default: i32) -> Result<i32, Box<dyn Error>> {
    match std::env::var(name) {
        Ok(raw) => raw
            .trim()
            .parse::<i32>()
            .map_err(|err| format!("invalid {name} `{raw}`: {err}").into()),
        Err(_) => Ok(default),
    }
}

fn env_bool(name: &str, default: bool) -> Result<bool, Box<dyn Error>> {
    match std::env::var(name) {
        Ok(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" | "" => Ok(false),
            other => Err(format!("invalid {name} `{other}` (expected true/false)").into()),
        },
        Err(_) => Ok(default),
    }
}

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    qexed_log::init().await?;
    let defaults = ServerSettings::default();
    let bind = env_string("QEXED_BIND", "0.0.0.0:25565");
    let motd = env_string("QEXED_MOTD", &defaults.motd);
    let online_mode = env_bool("QEXED_ONLINE_MODE", false)?;
    let compression_threshold =
        env_i32("QEXED_COMPRESSION_THRESHOLD", defaults.compression_threshold)?;
    let kick_message = env_string("QEXED_KICK_MESSAGE", &defaults.kick_message);
    // 当前默认仅 779；多协议由外部裸字节插件/代理承担。
    let min_protocol = env_i32("QEXED_MIN_PROTOCOL", 779)?;
    let max_protocol = env_i32("QEXED_MAX_PROTOCOL", 779)?;

    let settings = ServerSettings {
        motd,
        online_mode,
        compression_threshold,
        supported_protocols: min_protocol..=max_protocol,
        kick_message,
        ..defaults
    };

    // Mojang 认证器：即使 online_mode=false 也构造（只生成 RSA 密钥，不发网络请求）。
    let authenticator = Arc::new(Authenticator::new_mojang(AuthConfig::default())?);
    let hand = Hand::bind(&bind, settings, authenticator).await?;
    let local_addr = hand.local_addr()?;
    log::info!("qexed_hand listening on {local_addr}");

    // 发送端保持存活：服务一直运行直到进程被终止。
    let (_shutdown_tx, shutdown_rx) = watch::channel(false);
    hand.run(shutdown_rx).await?;
    Ok(())
}
