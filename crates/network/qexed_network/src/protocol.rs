//! 协议版本状态与协商规则。
//!
//! 网络层维护一个可在读写两侧共享的 [`ProtocolVersion`]：
//! - 默认使用服务端支持的版本（[`DEFAULT_PROTOCOL_VERSION`]，即 `26.4.1` 对应的 `779`）。
//! - 值为 `-1` 时表示代理模式（[`PROXY_PROTOCOL_VERSION`]）：客户端在 handshake 中声明的
//!   协议版本会成为后续通信使用的版本。上层读取 handshake 后调用
//!   [`ProtocolVersion::accept_client`] 完成解析，读写两侧共享同一 handle，立即生效。
//! - 服务端固定版本时，若客户端声明的版本不匹配，[`ProtocolVersion::accept_client`] 返回
//!   [`ProtocolVersionError::Incompatible`]，由上层业务决定是否踢出客户端；网络层不主动发包。

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

/// 默认服务端游戏版本。
pub const DEFAULT_GAME_VERSION: &str = "26.4.1";

/// 默认服务端协议版本号（`26.4.1` 对应 `779`）。
pub const DEFAULT_PROTOCOL_VERSION: i32 = 779;

/// 代理模式协议版本号：后续通信版本取客户端在 handshake 中声明的值。
pub const PROXY_PROTOCOL_VERSION: i32 = -1;

/// 协议版本错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolVersionError {
    #[error("invalid protocol version: {0}")]
    Invalid(i32),
    #[error("proxy protocol version (-1) is unresolved: client handshake has not been processed")]
    UnresolvedProxy,
    #[error("client protocol version {client} is incompatible with server protocol version {server}")]
    Incompatible { server: i32, client: i32 },
}

/// 可在多处共享的协议版本 handle。
///
/// 内部使用 `Arc<AtomicI32>`，clone 出的 handle 指向同一份状态；
/// 将同一个 handle 交给 [`crate::PacketSink`] 与 [`crate::PacketStream`] 后，
/// 任意一侧或上层调用 `accept_client` 更新版本，另一侧立即可见。
#[derive(Debug, Clone)]
pub struct ProtocolVersion {
    protocol: Arc<AtomicI32>,
}

impl ProtocolVersion {
    /// 使用指定协议版本创建（支持正数或 `-1` 代理模式）。
    ///
    /// 非法值（如 `0`、`-2`）不会在此处报错，而是在 [`Self::effective_protocol`]
    /// 或 [`Self::accept_client`] 使用时以 [`ProtocolVersionError::Invalid`] 暴露。
    pub fn new(protocol: i32) -> Self {
        Self {
            protocol: Arc::new(AtomicI32::new(protocol)),
        }
    }

    /// 服务端默认版本（[`DEFAULT_PROTOCOL_VERSION`]）。
    pub fn server_default() -> Self {
        Self::new(DEFAULT_PROTOCOL_VERSION)
    }

    /// 代理模式（[`PROXY_PROTOCOL_VERSION`]）。
    pub fn proxy() -> Self {
        Self::new(PROXY_PROTOCOL_VERSION)
    }

    /// 当前协议版本原始值。
    pub fn get(&self) -> i32 {
        self.protocol.load(Ordering::SeqCst)
    }

    /// 显式设置协议版本（供上层使用）。
    pub fn set(&self, protocol: i32) {
        self.protocol.store(protocol, Ordering::SeqCst);
    }

    /// 是否处于代理模式（值为 `-1`）。
    pub fn is_proxy(&self) -> bool {
        self.get() == PROXY_PROTOCOL_VERSION
    }

    /// 取当前可用于查询包 ID 的有效协议号。
    ///
    /// - 正数：返回 `Ok(protocol as u32)`；
    /// - `-1`：返回 [`ProtocolVersionError::UnresolvedProxy`]（尚未处理客户端 handshake）；
    /// - 其他值：返回 [`ProtocolVersionError::Invalid`]。
    pub fn effective_protocol(&self) -> Result<u32, ProtocolVersionError> {
        let protocol = self.get();
        if protocol > 0 {
            Ok(protocol as u32)
        } else if protocol == PROXY_PROTOCOL_VERSION {
            Err(ProtocolVersionError::UnresolvedProxy)
        } else {
            Err(ProtocolVersionError::Invalid(protocol))
        }
    }

    /// 接受客户端在 handshake 中声明的协议版本。
    ///
    /// - `client <= 0`：返回 [`ProtocolVersionError::Invalid`]；
    /// - 当前为代理模式（`-1`）：原子地将共享状态设为 `client`，返回 `Ok(client)`，
    ///   此后读写两侧均按客户端声明的版本查询包 ID；
    /// - 当前值与 `client` 相同：返回 `Ok(client)`；
    /// - 否则返回 [`ProtocolVersionError::Incompatible`]，且不改变当前状态，
    ///   由上层业务决定是否踢出客户端（网络层不主动发包）。
    pub fn accept_client(&self, client_protocol: i32) -> Result<i32, ProtocolVersionError> {
        if client_protocol <= 0 {
            return Err(ProtocolVersionError::Invalid(client_protocol));
        }

        let mut current = self.protocol.load(Ordering::SeqCst);
        loop {
            if current == PROXY_PROTOCOL_VERSION {
                match self.protocol.compare_exchange(
                    PROXY_PROTOCOL_VERSION,
                    client_protocol,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                ) {
                    Ok(_) => return Ok(client_protocol),
                    Err(actual) => {
                        current = actual;
                        continue;
                    }
                }
            }

            if current == client_protocol {
                return Ok(client_protocol);
            }

            if current > 0 {
                return Err(ProtocolVersionError::Incompatible {
                    server: current,
                    client: client_protocol,
                });
            }

            return Err(ProtocolVersionError::Invalid(current));
        }
    }
}

impl Default for ProtocolVersion {
    fn default() -> Self {
        Self::server_default()
    }
}
