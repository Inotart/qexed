//! qexed_configuration：Configuration 阶段「进入即踢出」最小实现。
//!
//! 支持协议 764..=779：
//! - 764（1.20.2）：`minecraft:disconnect` 的 `reason: String`（JSON 文本组件）；
//! - 765..=779：`minecraft:disconnect` 的 `reason: anonymousNbt`（`Tag::Compound{"text": reason}`）。
//!
//! 不发送 brand / feature_flags / registry_data / known_packs 等前置包——Configuration 状态下
//! clientbound `minecraft:disconnect` 可随时发送。

use std::collections::HashMap;
use std::sync::Arc;

use qexed_nbt::Tag;
use qexed_network::error::TcpConnectError;
use qexed_network::{Direction, PacketSink, Stage};
use tokio::io::AsyncWrite;

/// Configuration 阶段错误。
#[derive(Debug, thiserror::Error)]
pub enum ConfigurationError {
    #[error("network error: {0}")]
    Network(#[from] TcpConnectError),
    #[error("unsupported protocol version: {0}")]
    UnsupportedProtocol(i32),
}

/// 构造匿名 NBT 文本组件 `{"text": text}`（无根名字的 Compound）。
pub fn text_component(text: &str) -> Tag {
    let mut map = HashMap::new();
    map.insert("text".to_string(), Tag::String(Arc::from(text)));
    Tag::Compound(Arc::new(map))
}

/// 在 Configuration 阶段发送 `minecraft:disconnect` 并 flush（踢出玩家）。
///
/// - `protocol == 764`：reason 为 JSON 字符串 `{"text": reason}`；
/// - `protocol 765..=779`：reason 为匿名 NBT `Tag::Compound{"text": reason}`；
/// - 其它协议返回 [`ConfigurationError::UnsupportedProtocol`]。
///
/// 包 ID 由 `sink` 的当前共享协议状态通过查表决定（不硬编码）。
pub async fn kick_player<W: AsyncWrite + Unpin>(
    sink: &mut PacketSink<W>,
    protocol: i32,
    reason: &str,
) -> Result<(), ConfigurationError> {
    use qexed_protocol::packets::disconnect::{
        Disconnect1_20_2ConfigurationClientbound, Disconnect1_20_3ConfigurationClientbound,
    };

    match protocol {
        764 => {
            let json = serde_json::json!({ "text": reason }).to_string();
            sink.send_by_name(
                "minecraft:disconnect",
                Stage::Configuration,
                Direction::Clientbound,
                Disconnect1_20_2ConfigurationClientbound { reason: json },
            )
            .await?;
        }
        765..=779 => {
            sink.send_by_name(
                "minecraft:disconnect",
                Stage::Configuration,
                Direction::Clientbound,
                Disconnect1_20_3ConfigurationClientbound {
                    reason: text_component(reason),
                },
            )
            .await?;
        }
        other => return Err(ConfigurationError::UnsupportedProtocol(other)),
    }

    sink.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_component_is_compound_with_text_string() {
        let tag = text_component("bye");
        let Tag::Compound(map) = tag else {
            panic!("expected compound");
        };
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("text"), Some(&Tag::String(Arc::from("bye"))));
    }
}
