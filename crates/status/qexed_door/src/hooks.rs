//! 连接入口层插件钩子。
//!
//! 默认 [`NoopConnectionHooks`] 零行为变化。插件可在连接生命周期上挂载：
//! - 连接打开/握手/关闭观测（[`ConnectionHooks::on_connection_open`]、
//!   [`ConnectionHooks::on_handshake`]、[`ConnectionHooks::on_connection_close`]）；
//! - 连接级协议包钩子（[`ConnectionHooks::packet_hook`]，安装到 [`ConnectionState`]）；
//! - 各阶段专用钩子（Status / Login / Configuration / Play）。
//!
//! [`ConnectionState`]: qexed_network::ConnectionState

use std::net::SocketAddr;
use std::sync::Arc;

use qexed_configuration::ConfigurationHooks;
use qexed_login::LoginHooks;
use qexed_network::PacketHook;
use qexed_play::PlayHooks;
use qexed_status::StatusHooks;

/// 连接入口层钩子；默认实现全部为空操作 / `None`。
pub trait ConnectionHooks: Send + Sync {
    /// 连接建立、开始读取握手前调用。
    fn on_connection_open(&self, _peer: SocketAddr) {}

    /// 解析 `minecraft:intention` 后调用。
    fn on_handshake(&self, _peer: SocketAddr, _protocol: i32, _next_state: i32) {}

    /// 连接处理结束（成功或失败）后调用一次。
    fn on_connection_close(&self, _peer: SocketAddr) {}

    /// 连接级协议包钩子；`Some` 时安装到本连接的 [`ConnectionState`]。
    ///
    /// [`ConnectionState`]: qexed_network::ConnectionState
    fn packet_hook(&self) -> Option<Arc<dyn PacketHook>> {
        None
    }

    /// Status 阶段钩子。
    fn status_hooks(&self) -> Option<&dyn StatusHooks> {
        None
    }

    /// Login 阶段钩子。
    fn login_hooks(&self) -> Option<&dyn LoginHooks> {
        None
    }

    /// Configuration 阶段钩子。
    fn configuration_hooks(&self) -> Option<&dyn ConfigurationHooks> {
        None
    }

    /// Play 阶段钩子。
    fn play_hooks(&self) -> Option<&dyn PlayHooks> {
        None
    }
}

/// 空操作钩子（[`crate::Door::bind`] 与 [`crate::handle_connection`] 默认使用）。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopConnectionHooks;

impl ConnectionHooks for NoopConnectionHooks {}
