//! qexed_configuration：Configuration 阶段流程。
//!
//! - 764..=777：[`handle_configuration`] 经 `qexed_translate` 转译链完成权威注册表与 tags
//!   投影并等待客户端 `finish_configuration` 后移交 Play（764/765 无 `select_known_packs`，
//!   `registry_data` 为单帧匿名 NBT compound；766..=777 与 779 同线格式）；
//! - 778/779：服务端按 779 基准构造帧，由 `qexed_translate` 配置阶段钩子按 778 表转换，
//!   779 直通；
//! - [`kick_player`] / [`kick_player_baseline`]：764（1.20.2）`minecraft:disconnect` 的
//!   `reason: String`（JSON 文本组件），765..=779 为 `reason: anonymousNbt`
//!   （`Tag::Compound{"text": reason}`）。

mod flow;
pub mod hooks;

use std::collections::HashMap;
use std::sync::Arc;

use qexed_nbt::Tag;
use qexed_network::error::TcpConnectError;
use qexed_network::{Direction, PacketSink, Stage};
use tokio::io::AsyncWrite;

pub use flow::{handle_configuration, handle_configuration_with_hooks};
pub use hooks::{ConfigurationHooks, NoopConfigurationHooks};

/// Configuration 阶段错误。
#[derive(Debug, thiserror::Error)]
pub enum ConfigurationError {
    #[error("network error: {0}")]
    Network(#[from] TcpConnectError),
    #[error(transparent)]
    ProtocolVersion(#[from] qexed_network::ProtocolVersionError),
    #[error("unsupported protocol version: {0}")]
    UnsupportedProtocol(i32),
    #[error("timed out waiting for {0}")]
    Timeout(&'static str),
    #[error("connection closed while waiting for {0}")]
    Closed(&'static str),
    #[error("invalid configuration data: {0}")]
    InvalidData(String),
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

/// 在 Configuration 失败路径发送 `minecraft:disconnect`（779 权威帧 ID）。
///
/// 包 ID 直接按 779 查表后经 [`PacketSink::send_raw`] 发出，由 `qexed_translate`
/// 出站钩子按客户端协议转译一次；避免先按客户端协议查 ID 再被转译器当成 779 帧二次翻译。
/// 764 reason 为 JSON 字符串，765..=779 为匿名 NBT（由 `sink.effective_protocol()` 判定）。
/// 766..=777 的踢出路径由本函数按 779 权威帧发出，经转译器换 ID 后送达客户端。
pub async fn kick_player_baseline<W: AsyncWrite + Unpin>(
    sink: &mut PacketSink<W>,
    reason: &str,
) -> Result<(), ConfigurationError> {
    use qexed_protocol::packets::disconnect::{
        Disconnect1_20_2ConfigurationClientbound, Disconnect1_20_3ConfigurationClientbound,
    };

    let protocol = sink.effective_protocol()? as i32;
    let mut payload = bytes::BytesMut::new();
    let mut writer = qexed_packet::PacketWriter::new(&mut payload);
    if protocol == 764 {
        writer.serialize(&Disconnect1_20_2ConfigurationClientbound {
            reason: serde_json::json!({ "text": reason }).to_string(),
        })
    } else {
        writer.serialize(&Disconnect1_20_3ConfigurationClientbound {
            reason: text_component(reason),
        })
    }
    .map_err(|err| ConfigurationError::InvalidData(format!("encode disconnect: {err}")))?;
    sink.send_raw(flow::frame_of("minecraft:disconnect", &payload)?)
        .await?;
    sink.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI32, Ordering};

    use bytes::BytesMut;
    use qexed_network::{ConnectionState, PacketTranslator};
    use qexed_packet_id_table::protocol_id_of_packet;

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

    /// 记录入站帧 ID 并把 779 disconnect ID 映射为 77，用于验证「779 权威帧只转译一次」。
    struct OneShotTranslator {
        from_id: i32,
        to_id: i32,
        seen: AtomicI32,
    }

    impl PacketTranslator for OneShotTranslator {
        fn translate_outbound(
            &self,
            frame: BytesMut,
        ) -> Result<Option<BytesMut>, Box<dyn std::error::Error + Send + Sync>> {
            let (id, header_len) = qexed_network::split_packet_id(&frame)?;
            self.seen.store(id, Ordering::SeqCst);
            if id == self.from_id {
                let mut out = BytesMut::new();
                qexed_network::write_varint(self.to_id, &mut out);
                out.extend_from_slice(&frame[header_len..]);
                Ok(Some(out))
            } else {
                Ok(Some(frame))
            }
        }

        fn translate_inbound(
            &self,
            frame: BytesMut,
        ) -> Result<Option<BytesMut>, Box<dyn std::error::Error + Send + Sync>> {
            Ok(Some(frame))
        }
    }

    #[tokio::test]
    async fn baseline_disconnect_uses_779_id_before_single_translation() {
        let baseline_id = protocol_id_of_packet(
            779,
            Stage::Configuration,
            Direction::Clientbound,
            "minecraft:disconnect",
        )
        .unwrap();
        let client_778_id = protocol_id_of_packet(
            778,
            Stage::Configuration,
            Direction::Clientbound,
            "minecraft:disconnect",
        )
        .unwrap();
        let translator = Arc::new(OneShotTranslator {
            from_id: baseline_id,
            to_id: 77,
            seen: AtomicI32::new(-1),
        });
        let state = ConnectionState::new(778);
        state.disable_compression();
        state.set_translator(Some(translator.clone()));
        let mut sink = PacketSink::with_connection_state(Vec::new(), state);

        kick_player_baseline(&mut sink, "configuration failed")
            .await
            .unwrap();

        // 传给转译器的必须是 779 权威 ID（当前 778/779 包 ID 表恰巧一致：
        // client_778_id == baseline_id，故本断言验证单转译与权威帧语义，
        // 而 778 实机端到端断言见 qexed_door/tests/flow.rs）。
        assert_eq!(client_778_id, baseline_id);
        assert_eq!(translator.seen.load(Ordering::SeqCst), baseline_id);
        let encoded = BytesMut::from(sink.into_inner().as_slice());
        let (len, len_header) = qexed_network::split_packet_id(&encoded).unwrap();
        assert_eq!(len as usize, encoded.len() - len_header, "frame length prefix");
        let frame = BytesMut::from(&encoded[len_header..]);
        let (wire_id, header_len) = qexed_network::split_packet_id(&frame).unwrap();
        assert_eq!(wire_id, 77, "translated exactly once");
        let mut payload = &frame[header_len..];
        let mut reader = qexed_packet::PacketReader::new(&mut payload);
        let pkt: qexed_protocol::packets::disconnect::Disconnect1_20_3ConfigurationClientbound =
            reader.deserialize().unwrap();
        assert_eq!(pkt.reason, text_component("configuration failed"));
    }
}
