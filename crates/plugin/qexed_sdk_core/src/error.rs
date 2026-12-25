//! Core SDK 错误类型。

use qexed_kernel::{KernelError, RegistryError};

/// Core SDK 操作错误。
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    /// 插件能力清单不允许写入该注册表键。
    #[error("registry write denied for key `{0}`")]
    RegistryWriteDenied(String),
    /// 行为槽注册非法（空目标/非法参数等）。
    #[error("invalid behavior registration: {0}")]
    InvalidBehavior(String),
    /// 批量 ABI 编解码错误。
    #[error("batch abi error: {0}")]
    Abi(String),
    /// 内核注册表错误。
    #[error(transparent)]
    Registry(#[from] RegistryError),
    /// 内核错误（如服务缺失）。
    #[error(transparent)]
    Kernel(#[from] KernelError),
    /// 自定义世界注册非法（空维度、重复维度或非同步区块模式）。
    #[error("invalid world registration: {0}")]
    InvalidWorld(String),
    /// 远程服务注册非法（空名称或重复名称）。
    #[error("invalid remote service registration: {0}")]
    InvalidRemoteService(String),
    /// 主 MC 版本不在 `qexed_protocol` 支持范围内。
    #[error("unsupported protocol version {0}: only qexed_protocol-supported versions are allowed")]
    UnsupportedProtocol(i32),
    /// 版本名无法解析为 `qexed_protocol` 支持的版本。
    #[error("unknown minecraft version `{0}`: only qexed_protocol-supported versions are allowed")]
    UnknownMinecraftVersion(String),
    /// 服务端命令名非法（空或包含不允许字符）。
    #[error("invalid server command name `{0}`")]
    InvalidServerCommand(String),
    /// 服务端命令名已被其他插件注册。
    #[error("server command `{0}` is already registered")]
    CommandAlreadyRegistered(String),
}

impl From<qexed_protocol::VersionError> for CoreError {
    fn from(err: qexed_protocol::VersionError) -> Self {
        match err {
            qexed_protocol::VersionError::UnsupportedProtocol(protocol) => {
                Self::UnsupportedProtocol(protocol)
            }
            qexed_protocol::VersionError::UnknownVersion(version) => {
                Self::UnknownMinecraftVersion(version)
            }
        }
    }
}

impl From<CoreError> for KernelError {
    fn from(err: CoreError) -> Self {
        KernelError::Plugin(err.to_string())
    }
}
