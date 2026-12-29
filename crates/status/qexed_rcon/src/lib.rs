//! `qexed_rcon`：Source RCON 服务端（Paper / Minecraft `server.properties` 语义）。
//!
//! 线格式（小端）：`<len: i32><id: i32><type: i32><body: utf8><0x00><0x00>`。
//!
//! 与 `E:\浅屿闲游\test_reports\2026-11-27\tools\mc_rcon.py` 兼容：
//! - 认证成功只回一个 `type=2` 且 `id=请求 id` 的空包（失败回 `id=-1` 后断开）；
//! - 命令 `type=2` 回一个 `type=0` 响应包（同 `id`，超长响应按字符边界截断到
//!   [`MAX_BODY_BYTES`] 以内，单包返回）。
//!
//! 命令语义由调用方通过 [`RconHandler`] 提供（服务端实现 `list`/`version`/`plugins`/`tps`
//! 与插件命令钩子）。

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// 客户端认证包类型（`SERVERDATA_AUTH`）。
pub const TYPE_AUTH: i32 = 3;
/// 服务端认证响应包类型（`SERVERDATA_AUTH_RESPONSE`）。
pub const TYPE_AUTH_RESPONSE: i32 = 2;
/// 客户端命令执行包类型（`SERVERDATA_EXECCOMMAND`，与认证响应同值 2）。
pub const TYPE_EXEC: i32 = 2;
/// 服务端命令响应包类型（`SERVERDATA_RESPONSE_VALUE`）。
pub const TYPE_RESPONSE: i32 = 0;

/// 单包最大响应体字节数（保证 `len <= 4096` 且兼容只读单包的客户端）。
pub const MAX_BODY_BYTES: usize = 4000;
/// 可接受的最大入站包长（防御恶意大包）。
const MAX_INBOUND_LEN: usize = 64 * 1024;

/// RCON 错误。
#[derive(Debug, thiserror::Error)]
pub enum RconError {
    /// 底层网络 IO 错误。
    #[error("rcon io error: {0}")]
    Io(#[from] io::Error),
    /// 入站包长度非法（过短或过大）。
    #[error("invalid rcon packet length: {0}")]
    InvalidLength(usize),
}

/// 一个 RCON 包。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RconPacket {
    /// 请求 id（响应原样回显；认证失败为 `-1`）。
    pub id: i32,
    /// 包类型。
    pub kind: i32,
    /// UTF-8 包体（不含结尾两个 NUL）。
    pub body: String,
}

/// 编码一个完整 RCON 包（含长度前缀）。
pub fn encode_packet(packet: &RconPacket) -> Vec<u8> {
    let body = packet.body.as_bytes();
    let len = (4 + 4 + body.len() + 2) as i32;
    let mut out = Vec::with_capacity(len as usize + 4);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&packet.id.to_le_bytes());
    out.extend_from_slice(&packet.kind.to_le_bytes());
    out.extend_from_slice(body);
    out.push(0);
    out.push(0);
    out
}

/// 读取一个 RCON 包；对端正常关闭（EOF）返回 `Ok(None)`。
pub async fn read_packet<R>(reader: &mut R) -> Result<Option<RconPacket>, RconError>
where
    R: AsyncRead + Unpin,
{
    let mut len_buf = [0_u8; 4];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(RconError::Io(err)),
    }
    let len = i32::from_le_bytes(len_buf);
    if len < 10 {
        return Err(RconError::InvalidLength(len as usize));
    }
    let len = len as usize;
    if len > MAX_INBOUND_LEN {
        return Err(RconError::InvalidLength(len));
    }
    let mut body = vec![0_u8; len];
    reader.read_exact(&mut body).await?;
    let id = i32::from_le_bytes(body[0..4].try_into().unwrap());
    let kind = i32::from_le_bytes(body[4..8].try_into().unwrap());
    let payload = &body[8..len - 2];
    let text = String::from_utf8_lossy(payload).into_owned();
    Ok(Some(RconPacket {
        id,
        kind,
        body: text,
    }))
}

/// 写入一个 RCON 包并 flush。
pub async fn write_packet<W>(writer: &mut W, packet: &RconPacket) -> Result<(), RconError>
where
    W: AsyncWrite + Unpin,
{
    writer.write_all(&encode_packet(packet)).await?;
    writer.flush().await?;
    Ok(())
}

/// RCON 命令处理器（同步、粗粒度、冷路径）。
pub trait RconHandler: Send + Sync + 'static {
    /// 处理一条已去除首尾空白与前导 `/` 的命令，返回响应文本。
    fn handle(&self, command: &str) -> String;
}

impl<F> RconHandler for F
where
    F: Fn(&str) -> String + Send + Sync + 'static,
{
    fn handle(&self, command: &str) -> String {
        self(command)
    }
}

/// RCON 监听配置（对应 `server.properties` 的 `enable-rcon` / `server-ip` / `rcon.port` / `rcon.password`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RconConfig {
    /// `enable-rcon`。
    pub enabled: bool,
    /// 绑定地址（`server-ip`；空字符串表示 `0.0.0.0`）。
    pub host: String,
    /// `rcon.port`。
    pub port: u16,
    /// `rcon.password`。
    pub password: String,
}

impl Default for RconConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: 25575,
            password: String::new(),
        }
    }
}

impl RconConfig {
    /// 规范化后的 `host:port` 绑定地址。
    pub fn bind_addr(&self) -> String {
        let host = self.host.trim();
        let host = if host.is_empty() { "0.0.0.0" } else { host };
        if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]:{}", self.port)
        } else {
            format!("{host}:{}", self.port)
        }
    }

    /// 是否配置为可启动（启用、端口非 0、密码非空）。
    pub fn is_usable(&self) -> bool {
        self.enabled && self.port > 0 && !self.password.is_empty()
    }
}

/// 已绑定的 RCON 服务端。
pub struct RconServer {
    listener: TcpListener,
    addr: SocketAddr,
    password: String,
    handler: Arc<dyn RconHandler>,
}

impl RconServer {
    /// 按配置绑定监听端口（不检查 [`RconConfig::is_usable`]，由调用方决定是否调用）。
    pub async fn bind(config: &RconConfig, handler: Arc<dyn RconHandler>) -> io::Result<Self> {
        let listener = TcpListener::bind(config.bind_addr()).await?;
        let addr = listener.local_addr()?;
        Ok(Self {
            listener,
            addr,
            password: config.password.clone(),
            handler,
        })
    }

    /// 实际监听地址（测试用 0 端口时可见分配到的端口）。
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// 运行接收循环直到任务被取消/中止；每个连接独立处理。
    pub async fn serve(self) {
        loop {
            match self.listener.accept().await {
                Ok((stream, _peer)) => {
                    let password = self.password.clone();
                    let handler = self.handler.clone();
                    tokio::spawn(async move {
                        let _ = handle_connection(stream, &password, handler).await;
                    });
                }
                Err(err) => {
                    log::error!("qexed_rcon accept error: {err}");
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }
    }
}

/// 处理单个 RCON TCP 连接（认证 → 命令循环）。
pub async fn handle_connection<S>(
    mut stream: S,
    password: &str,
    handler: Arc<dyn RconHandler>,
) -> Result<(), RconError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Some(first) = read_packet(&mut stream).await? else {
        return Ok(());
    };
    if first.kind != TYPE_AUTH {
        let _ = write_packet(
            &mut stream,
            &RconPacket {
                id: -1,
                kind: TYPE_AUTH_RESPONSE,
                body: String::new(),
            },
        )
        .await;
        return Ok(());
    }
    if !password_matches(&first.body, password) {
        // 认证失败：回 id=-1 后断开。
        write_packet(
            &mut stream,
            &RconPacket {
                id: -1,
                kind: TYPE_AUTH_RESPONSE,
                body: String::new(),
            },
        )
        .await?;
        return Ok(());
    }
    // 兼容 mc_rcon.py：单包响应（同 id、空包体）。
    write_packet(
        &mut stream,
        &RconPacket {
            id: first.id,
            kind: TYPE_AUTH_RESPONSE,
            body: String::new(),
        },
    )
    .await?;

    loop {
        let Some(packet) = read_packet(&mut stream).await? else {
            return Ok(());
        };
        match packet.kind {
            TYPE_EXEC => {
                let command = packet.body.trim();
                let command = command.strip_prefix('/').unwrap_or(command);
                let response = handler.handle(command);
                write_packet(
                    &mut stream,
                    &RconPacket {
                        id: packet.id,
                        kind: TYPE_RESPONSE,
                        body: normalize_response(&response),
                    },
                )
                .await?;
            }
            TYPE_AUTH => {
                // 会话中重新认证（少见）：同首包语义。
                if password_matches(&packet.body, password) {
                    write_packet(
                        &mut stream,
                        &RconPacket {
                            id: packet.id,
                            kind: TYPE_AUTH_RESPONSE,
                            body: String::new(),
                        },
                    )
                    .await?;
                } else {
                    write_packet(
                        &mut stream,
                        &RconPacket {
                            id: -1,
                            kind: TYPE_AUTH_RESPONSE,
                            body: String::new(),
                        },
                    )
                    .await?;
                    return Ok(());
                }
            }
            other => {
                write_packet(
                    &mut stream,
                    &RconPacket {
                        id: packet.id,
                        kind: TYPE_RESPONSE,
                        body: format!("Unsupported RCON packet type: {other}"),
                    },
                )
                .await?;
            }
        }
    }
}

/// 规范化响应文本：去除 NUL、超长按字符边界截断到 [`MAX_BODY_BYTES`]。
fn normalize_response(response: &str) -> String {
    let cleaned: String = response.chars().filter(|&c| c != '\0').collect();
    if cleaned.len() <= MAX_BODY_BYTES {
        return cleaned;
    }
    let mut end = MAX_BODY_BYTES;
    while !cleaned.is_char_boundary(end) {
        end -= 1;
    }
    cleaned[..end].to_string()
}

/// 常量时间密码比较（避免简单时间侧信道）。
fn password_matches(given: &str, expected: &str) -> bool {
    let a = given.as_bytes();
    let b = expected.as_bytes();
    let mut diff = (a.len() ^ b.len()) as u8;
    let n = a.len().min(b.len());
    for i in 0..n {
        diff |= a[i] ^ b[i];
    }
    diff == 0 && a.len() == b.len()
}

/// 便捷创建 `RconServer` 并处理一个已接受的 `TcpStream`（供嵌入方使用）。
pub async fn spawn_connection(stream: TcpStream, password: String, handler: Arc<dyn RconHandler>) {
    let _ = handle_connection(stream, &password, handler).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_roundtrip_encoding() {
        let packet = RconPacket {
            id: 7,
            kind: TYPE_EXEC,
            body: "plugins".to_string(),
        };
        let encoded = encode_packet(&packet);
        assert_eq!(
            i32::from_le_bytes(encoded[0..4].try_into().unwrap()),
            4 + 4 + 7 + 2
        );
        assert_eq!(&encoded[4..8], &7_i32.to_le_bytes());
        assert_eq!(&encoded[8..12], &TYPE_EXEC.to_le_bytes());
        assert_eq!(&encoded[12..19], b"plugins");
        assert_eq!(&encoded[19..21], &[0, 0]);
    }

    #[test]
    fn bind_addr_normalizes_empty_and_ipv6_hosts() {
        let config = RconConfig {
            enabled: true,
            host: String::new(),
            port: 25575,
            password: "secret".to_string(),
        };
        assert_eq!(config.bind_addr(), "0.0.0.0:25575");
        assert!(config.is_usable());
        let config = RconConfig {
            host: "127.0.0.1".to_string(),
            ..config
        };
        assert_eq!(config.bind_addr(), "127.0.0.1:25575");
        let config = RconConfig {
            host: "::1".to_string(),
            password: String::new(),
            ..config
        };
        assert_eq!(config.bind_addr(), "[::1]:25575");
        assert!(!config.is_usable());
    }

    #[test]
    fn response_truncation_keeps_char_boundary() {
        let long = "中".repeat(2000);
        let truncated = normalize_response(&long);
        assert!(truncated.len() <= MAX_BODY_BYTES);
        assert!(truncated.chars().all(|c| c == '中'));
        assert!(!truncated.is_empty());
    }
}
