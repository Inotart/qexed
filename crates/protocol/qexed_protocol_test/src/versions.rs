//! 版本解析与协议族分类：所有判定以 `qexed_packet_id_table` 为唯一数据源。
//!
//! 本工具覆盖数据表中的全部协议（`4..=779`，共 54 个）。按登录/配置线格式分为三族：
//! - [`ProtocolFamily::LegacyDirectPlay`]：`4..=763`，无 Configuration、无 `login_acknowledged`；
//! - [`ProtocolFamily::LegacyConfiguration`]：`764..=777`，旧 RSA 登录 + Configuration（764/765 为
//!   单帧匿名 NBT `registry_data`，766..=777 有 `select_known_packs`）；
//! - [`ProtocolFamily::Modern26_4`]：`778..=779`，X25519/HKDF + 分方向 AES 的 26.4 新登录流程。

use qexed_packet_id_table::{Direction, Stage, all_protocols, game_version_of_protocol, protocol_id_of_packet, versions_of_protocol};

pub const MIN_PROTOCOL: i32 = 4;
pub const MAX_PROTOCOL: i32 = 779;
pub const PROTOCOL_COUNT: usize = 54;

/// 协议族（决定登录加密、压缩、配置与进 Play 的路径）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolFamily {
    /// 4..=763：无 Configuration 阶段，登录完成后直接进 Play。
    LegacyDirectPlay,
    /// 764..=777：旧 RSA 登录 + Configuration（经转译链投影）。
    LegacyConfiguration,
    /// 778..=779：26.4 X25519/HKDF 登录 + 779 基准 Configuration。
    Modern26_4,
}

impl ProtocolFamily {
    /// 按协议号判定所属协议族。
    pub fn of(protocol: i32) -> Self {
        match protocol {
            778..=779 => Self::Modern26_4,
            764..=777 => Self::LegacyConfiguration,
            4..=763 => Self::LegacyDirectPlay,
            other => panic!("unsupported protocol {other}"),
        }
    }

    /// 是否有 Configuration 阶段。
    pub fn has_configuration(self) -> bool {
        !matches!(self, Self::LegacyDirectPlay)
    }
}

/// 返回数据表覆盖的全部协议号（升序，共 54 个）。
pub fn all_supported_protocols() -> Vec<i32> {
    all_protocols().iter().map(|&p| p as i32).collect()
}

/// 解析 CLI 的版本参数：既接受协议号（`779`），也接受游戏版本字符串
///（`26.4.1` / `1.21.4` / `v1_21_4` / `1.7.2`）。
pub fn resolve_protocol(input: &str) -> Option<i32> {
    let raw = input.trim();
    if let Ok(protocol) = raw.parse::<i32>() {
        return (MIN_PROTOCOL..=MAX_PROTOCOL).contains(&protocol).then_some(protocol);
    }
    let normalized = normalize_version(raw)?;
    for protocol in all_supported_protocols() {
        if versions_of_protocol(protocol as u32)
            .iter()
            .any(|v| normalize_version(v).as_deref() == Some(normalized.as_str()))
        {
            return Some(protocol);
        }
    }
    None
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

/// 协议号对应的可读版本标签，如 `779 (26.4.1)`。
pub fn protocol_label(protocol: i32) -> String {
    match game_version_of_protocol(protocol as u32) {
        Some(version) => format!("{protocol} ({version})"),
        None => protocol.to_string(),
    }
}

/// 该协议是否存在 `minecraft:login_compression` 客户端入站包（47..=777）。
pub fn has_login_compression_packet(protocol: i32) -> bool {
    protocol_id_of_packet(
        protocol as u32,
        Stage::Login,
        Direction::Clientbound,
        "minecraft:login_compression",
    )
    .is_some()
}

/// 该协议 Configuration 阶段是否存在 `minecraft:select_known_packs`（766..=779）。
pub fn has_known_packs(protocol: i32) -> bool {
    protocol_id_of_packet(
        protocol as u32,
        Stage::Configuration,
        Direction::Clientbound,
        "minecraft:select_known_packs",
    )
    .is_some()
}

/// 该协议 `registry_data` 是否为单帧匿名 NBT compound（764/765）。
pub fn is_nbt_registry_data(protocol: i32) -> bool {
    matches!(protocol, 764 | 765)
}

/// 该协议登录成功后是否需要发送 `login_acknowledged`（764..=779）。
pub fn needs_login_acknowledged(protocol: i32) -> bool {
    protocol >= 764
}

/// 该协议 Play 客户端入站 `minecraft:keep_alive` 的 ID 编码类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepAliveEncoding {
    /// 1.7.x：`i32` 大端。
    Int32,
    /// 1.8..1.12.1：`VarInt`。
    VarInt,
    /// 1.12.2+：`i64` 大端。
    Int64,
}

pub fn play_keep_alive_encoding(protocol: i32) -> KeepAliveEncoding {
    match protocol {
        4 | 5 => KeepAliveEncoding::Int32,
        47..=338 => KeepAliveEncoding::VarInt,
        340..=779 => KeepAliveEncoding::Int64,
        _ => KeepAliveEncoding::Int64,
    }
}

/// 协议在 Play 阶段期望收到的初始服务端帧数量（针对 qexed_door 的最小可玩序列）。
///
/// `None` 表示不强制数量（对任意第三方服务端探测时仍逐帧校验 ID 与首包语义）。
pub fn expected_play_initial_frames(protocol: i32) -> Option<usize> {
    match protocol {
        340 => Some(13),
        4..=763 => Some(2),
        764..=779 => Some(1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_all_54_table_protocols() {
        let protocols = all_supported_protocols();
        assert_eq!(protocols.len(), PROTOCOL_COUNT);
        assert_eq!(protocols.first(), Some(&MIN_PROTOCOL));
        assert_eq!(protocols.last(), Some(&MAX_PROTOCOL));
        assert_eq!(ProtocolFamily::of(4), ProtocolFamily::LegacyDirectPlay);
        assert_eq!(ProtocolFamily::of(763), ProtocolFamily::LegacyDirectPlay);
        assert_eq!(ProtocolFamily::of(764), ProtocolFamily::LegacyConfiguration);
        assert_eq!(ProtocolFamily::of(777), ProtocolFamily::LegacyConfiguration);
        assert_eq!(ProtocolFamily::of(778), ProtocolFamily::Modern26_4);
        assert_eq!(ProtocolFamily::of(779), ProtocolFamily::Modern26_4);
    }

    #[test]
    fn resolves_protocol_numbers_and_game_versions() {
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
    }

    #[test]
    fn layout_predicates_match_table() {
        assert!(!has_login_compression_packet(4));
        assert!(!has_login_compression_packet(5));
        assert!(has_login_compression_packet(47));
        assert!(has_login_compression_packet(777));
        assert!(!has_login_compression_packet(778));
        assert!(!has_known_packs(764));
        assert!(!has_known_packs(765));
        assert!(has_known_packs(766));
        assert!(has_known_packs(779));
        assert!(is_nbt_registry_data(764) && is_nbt_registry_data(765));
        assert!(!is_nbt_registry_data(766));
        assert_eq!(play_keep_alive_encoding(4), KeepAliveEncoding::Int32);
        assert_eq!(play_keep_alive_encoding(47), KeepAliveEncoding::VarInt);
        assert_eq!(play_keep_alive_encoding(340), KeepAliveEncoding::Int64);
    }
}
