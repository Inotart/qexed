//! 受支持协议目录与动态主 MC 版本（primary protocol）句柄。
//!
//! 全部判定以 `qexed_packet_id_table`（`qexed_protocol` build.rs 的同源数据）为唯一数据源：
//! - [`supported_protocols`]：数据表覆盖的全部协议号（升序，54 个，`4..=779`）；
//! - [`is_supported_protocol`]：协议号是否受支持；
//! - [`resolve_protocol`]：解析协议号或游戏版本名（`26.4.1` / `1.21.4` / `v1_21_4` 等）；
//! - [`ServerVersion`]：服务端主版本（默认为 779 / 26.4.1）的可变共享句柄，
//!   任何写入都经 [`is_supported_protocol`] 校验，非法值返回 [`VersionError`]。
//!
//! `ServerVersion` 只保存主版本号与是否被显式覆盖；插件归属与回滚由 Core SDK 管理。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use qexed_packet_id_table::{
    all_protocols, contains_protocol, game_version_of_protocol as table_game_version,
    versions_of_protocol as table_versions,
};

/// 最低受支持协议号（1.7.2）。
pub const MIN_PROTOCOL: i32 = 4;
/// 最高受支持协议号（26.4.1）。
pub const MAX_PROTOCOL: i32 = 779;
/// 受支持协议数量。
pub const PROTOCOL_COUNT: usize = 54;
/// 默认主版本协议号（26.4.1 = 779）。
pub const DEFAULT_PRIMARY_PROTOCOL: i32 = 779;

/// 主版本设置错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VersionError {
    /// 协议号不在 `qexed_protocol` 受支持目录中。
    #[error("unsupported protocol version {0}: must be one of qexed_protocol's {PROTOCOL_COUNT} supported protocols")]
    UnsupportedProtocol(i32),
    /// 版本名无法解析为受支持协议。
    #[error("unknown minecraft version `{0}`: not supported by qexed_protocol")]
    UnknownVersion(String),
}

/// 返回数据表覆盖的全部协议号（升序，共 54 个）。
pub fn supported_protocols() -> &'static [u32] {
    all_protocols()
}

/// 返回允许作为主版本的协议号列表（升序，`i32`，与 [`supported_protocols`] 一致）。
pub fn allowed_primary_protocols() -> Vec<i32> {
    all_protocols().iter().map(|&p| p as i32).collect()
}

/// 协议号是否为 `qexed_protocol` 支持的版本。
pub fn is_supported_protocol(protocol: i32) -> bool {
    protocol > 0 && contains_protocol(protocol as u32)
}

/// 协议号对应的游戏版本区间标签，如 `"26.4.1"`；未知协议返回 `None`。
pub fn game_version_of_protocol(protocol: i32) -> Option<&'static str> {
    if protocol <= 0 {
        return None;
    }
    table_game_version(protocol as u32)
}

/// 协议号对应的具体版本名列表（可能为空）。
pub fn versions_of_protocol(protocol: i32) -> &'static [&'static str] {
    if protocol <= 0 {
        return &[];
    }
    table_versions(protocol as u32)
}

fn normalize_version(input: &str) -> Option<String> {
    let s = input.trim().trim_start_matches('v').replace('_', ".");
    let parts: Vec<&str> = s.split('.').collect();
    match parts.as_slice() {
        [major, minor] => Some(format!("{major}.{minor}.0")),
        [major, minor, patch] => Some(format!("{major}.{minor}.{patch}")),
        _ => None,
    }
}

/// 解析协议号或游戏版本名为受支持协议号。
///
/// - 纯数字：必须是 `qexed_protocol` 支持的协议号（如 `779`、`769`），否则 `None`；
/// - 版本名：`26.4.1`、`26.4`、`v26_4_1`、`1.21.4`、`1.7.2` 等，按数据表版本列表匹配；
/// - 其他或不受支持的版本返回 `None`。
pub fn resolve_protocol(input: &str) -> Option<i32> {
    let raw = input.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(protocol) = raw.parse::<i32>() {
        return is_supported_protocol(protocol).then_some(protocol);
    }
    let normalized = normalize_version(raw)?;
    for &protocol in all_protocols() {
        if table_versions(protocol)
            .iter()
            .any(|v| normalize_version(v).as_deref() == Some(normalized.as_str()))
        {
            return Some(protocol as i32);
        }
    }
    None
}

struct ServerVersionState {
    primary: AtomicI32,
    explicit: AtomicBool,
}

/// 服务端主 MC 版本（协议号）共享句柄。
///
/// `Clone` 共享同一份状态；默认构造为 779（26.4.1）且 `explicit = false`
/// （未显式覆盖）。任何写入都校验目标协议在 `qexed_protocol` 支持范围内，
/// 校验失败不改变当前值。
#[derive(Clone)]
pub struct ServerVersion {
    state: Arc<ServerVersionState>,
}

impl std::fmt::Debug for ServerVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerVersion")
            .field("primary", &self.primary())
            .field("explicit", &self.is_explicit())
            .finish()
    }
}

impl Default for ServerVersion {
    fn default() -> Self {
        Self::default_server()
    }
}

impl ServerVersion {
    /// 默认主版本（779 / 26.4.1，未显式覆盖）。
    pub fn default_server() -> Self {
        Self {
            state: Arc::new(ServerVersionState {
                primary: AtomicI32::new(DEFAULT_PRIMARY_PROTOCOL),
                explicit: AtomicBool::new(false),
            }),
        }
    }

    /// 以指定协议号创建主版本（校验受支持；`explicit = false`）。
    pub fn new(primary: i32) -> Result<Self, VersionError> {
        if !is_supported_protocol(primary) {
            return Err(VersionError::UnsupportedProtocol(primary));
        }
        Ok(Self {
            state: Arc::new(ServerVersionState {
                primary: AtomicI32::new(primary),
                explicit: AtomicBool::new(false),
            }),
        })
    }

    /// 当前主版本协议号。
    pub fn primary(&self) -> i32 {
        self.state.primary.load(Ordering::SeqCst)
    }

    /// 当前主版本游戏版本名（如 `26.4.1`）。
    pub fn primary_game_version(&self) -> Option<&'static str> {
        game_version_of_protocol(self.primary())
    }

    /// 是否被显式设置（插件覆盖）过。
    pub fn is_explicit(&self) -> bool {
        self.state.explicit.load(Ordering::SeqCst)
    }

    /// 设置主版本协议号；必须为 `qexed_protocol` 支持的版本。
    pub fn set_primary(&self, protocol: i32) -> Result<i32, VersionError> {
        if !is_supported_protocol(protocol) {
            return Err(VersionError::UnsupportedProtocol(protocol));
        }
        self.state.primary.store(protocol, Ordering::SeqCst);
        self.state.explicit.store(true, Ordering::SeqCst);
        Ok(protocol)
    }

    /// 以游戏版本名设置主版本（如 `"1.21.4"` / `"26.4.1"` / `"v1_21_4"`）。
    pub fn set_primary_version(&self, version: &str) -> Result<i32, VersionError> {
        let protocol = resolve_protocol(version)
            .ok_or_else(|| VersionError::UnknownVersion(version.to_string()))?;
        self.set_primary(protocol)
    }

    /// 恢复默认（779 / 26.4.1，未显式覆盖）；插件卸载/回滚使用。
    pub fn clear(&self) {
        self.state
            .primary
            .store(DEFAULT_PRIMARY_PROTOCOL, Ordering::SeqCst);
        self.state.explicit.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_covers_all_54_protocols() {
        let protocols = allowed_primary_protocols();
        assert_eq!(protocols.len(), PROTOCOL_COUNT);
        assert_eq!(protocols.first(), Some(&MIN_PROTOCOL));
        assert_eq!(protocols.last(), Some(&MAX_PROTOCOL));
        assert!(is_supported_protocol(4));
        assert!(is_supported_protocol(340));
        assert!(is_supported_protocol(779));
        assert!(!is_supported_protocol(3));
        assert!(!is_supported_protocol(780));
        assert!(!is_supported_protocol(0));
        assert!(!is_supported_protocol(-1));
        assert!(!is_supported_protocol(99999));
        assert_eq!(game_version_of_protocol(779), Some("26.4.1"));
        assert_eq!(game_version_of_protocol(3), None);
    }

    #[test]
    fn resolve_protocol_matches_protocol_test_tool() {
        assert_eq!(resolve_protocol("779"), Some(779));
        assert_eq!(resolve_protocol("4"), Some(4));
        assert_eq!(resolve_protocol("3"), None);
        assert_eq!(resolve_protocol("780"), None);
        assert_eq!(resolve_protocol("26.4.1"), Some(779));
        assert_eq!(resolve_protocol("26.4"), Some(778));
        assert_eq!(resolve_protocol("v26_4_1"), Some(779));
        assert_eq!(resolve_protocol("1.21.4"), Some(769));
        assert_eq!(resolve_protocol("1.7.2"), Some(4));
        assert_eq!(resolve_protocol("9.9.9"), None);
        assert_eq!(resolve_protocol(""), None);
    }

    #[test]
    fn server_version_defaults_to_26_4_1_and_validates_updates() {
        let version = ServerVersion::default_server();
        assert_eq!(version.primary(), 779);
        assert_eq!(version.primary_game_version(), Some("26.4.1"));
        assert!(!version.is_explicit());

        // 合法协议号。
        assert_eq!(version.set_primary(769).unwrap(), 769);
        assert_eq!(version.primary(), 769);
        assert!(version.is_explicit());
        assert_eq!(version.primary_game_version(), Some("1.21.4"));

        // 非法协议号：保持原值不变。
        assert_eq!(
            version.set_primary(780),
            Err(VersionError::UnsupportedProtocol(780))
        );
        assert_eq!(version.primary(), 769);
        assert_eq!(
            version.set_primary(0),
            Err(VersionError::UnsupportedProtocol(0))
        );

        // 版本名。
        assert_eq!(version.set_primary_version("26.4").unwrap(), 778);
        assert_eq!(version.primary(), 778);
        assert_eq!(
            version.set_primary_version("9.9.9"),
            Err(VersionError::UnknownVersion("9.9.9".to_string()))
        );
        assert_eq!(version.primary(), 778);

        // Clone 共享同一句柄。
        let shared = version.clone();
        shared.clear();
        assert_eq!(version.primary(), 779);
        assert!(!version.is_explicit());
        assert!(!shared.is_explicit());
    }

    #[test]
    fn new_rejects_unsupported_protocol() {
        assert!(ServerVersion::new(775).is_ok());
        assert_eq!(
            ServerVersion::new(780).unwrap_err(),
            VersionError::UnsupportedProtocol(780)
        );
    }
}
