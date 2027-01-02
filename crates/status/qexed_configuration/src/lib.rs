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

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, OnceLock, RwLock};

use qexed_nbt::Tag;
use qexed_network::error::TcpConnectError;
use qexed_network::{Direction, PacketSink, Stage};
use tokio::io::AsyncWrite;

pub use flow::{
    handle_configuration, handle_configuration_with_client_locales,
    handle_configuration_with_hooks, parse_client_information_locale,
};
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

// ─────────────────────────── 客户端语言（locale）───────────────────────────

/// 客户端未发送 `minecraft:client_information`、locale 为空或非法时的兜底语言。
///
/// 对齐 MC Wiki Server Code of Conduct：「Code of Conduct 以客户端语言显示，
/// 缺失时回退 `en_us`」。
pub const DEFAULT_CLIENT_LOCALE: &str = "en_us";

/// 客户端语言表身份键：按玩家 UUID 或连接对端地址记录/查询。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClientLocaleKey {
    /// 玩家 UUID（规范字符串形式，由 `Display` 生成）。
    Uuid(String),
    /// 连接对端地址；可通过 [`ClientLocaleRegistry::bind_peer`] 关联到 UUID 条目。
    Peer(SocketAddr),
}

impl ClientLocaleKey {
    /// 以玩家 UUID 构造键（无需直接依赖 `uuid` crate，接受任意 `Display`）。
    pub fn uuid(uuid: impl std::fmt::Display) -> Self {
        Self::Uuid(uuid.to_string())
    }
}

impl From<SocketAddr> for ClientLocaleKey {
    fn from(peer: SocketAddr) -> Self {
        Self::Peer(peer)
    }
}

/// 客户端语言变更订阅回调：参数为身份键与归一化后的 locale。
pub type ClientLocaleSubscriber = Arc<dyn Fn(&ClientLocaleKey, &str) + Send + Sync>;

#[derive(Default)]
struct ClientLocaleInner {
    entries: BTreeMap<ClientLocaleKey, String>,
    peer_aliases: BTreeMap<SocketAddr, ClientLocaleKey>,
    subscribers: BTreeMap<u64, ClientLocaleSubscriber>,
    next_subscriber: u64,
}

/// 按连接/玩家身份保存客户端语言的共享表（`Clone` 共享内部表，与在线玩家表风格一致）。
///
/// - [`Self::client_locale`] 在未记录时返回 [`DEFAULT_CLIENT_LOCALE`]；
/// - [`Self::record`] 对空/非法 locale 安全回退到 `en_us`，并通知订阅者；
/// - [`Self::bind_peer`] 让连接对端地址与玩家 UUID 共用同一条语言记录。
#[derive(Clone)]
pub struct ClientLocaleRegistry {
    inner: Arc<RwLock<ClientLocaleInner>>,
}

impl Default for ClientLocaleRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ClientLocaleRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.inner.read().unwrap_or_else(|err| err.into_inner());
        f.debug_struct("ClientLocaleRegistry")
            .field("entries", &inner.entries)
            .field("peer_aliases", &inner.peer_aliases.len())
            .field("subscribers", &inner.subscribers.len())
            .finish()
    }
}

impl ClientLocaleRegistry {
    /// 创建空的语言表。
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(ClientLocaleInner::default())),
        }
    }

    /// 归一化并写入 locale；返回实际记录的语言（非法/空回退 `en_us`）。
    pub fn record(&self, key: ClientLocaleKey, raw_locale: &str) -> String {
        let locale = normalize_client_locale(raw_locale).to_string();
        let subscribers = {
            let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
            if let ClientLocaleKey::Peer(peer) = &key {
                inner.peer_aliases.remove(peer);
            }
            inner.entries.insert(key.clone(), locale.clone());
            inner.subscribers.values().cloned().collect::<Vec<_>>()
        };
        for subscriber in subscribers {
            subscriber(&key, &locale);
        }
        locale
    }

    /// 查询连接/玩家语言；未记录时返回 `en_us`。
    pub fn client_locale(&self, key: ClientLocaleKey) -> String {
        self.client_locale_opt(key)
            .unwrap_or_else(|| DEFAULT_CLIENT_LOCALE.to_string())
    }

    /// 查询是否已记录语言；未记录返回 `None`（区别于显式记录的 `en_us`）。
    pub fn client_locale_opt(&self, key: ClientLocaleKey) -> Option<String> {
        let inner = self.inner.read().unwrap_or_else(|err| err.into_inner());
        let resolved = match &key {
            ClientLocaleKey::Peer(peer) if !inner.entries.contains_key(&key) => inner
                .peer_aliases
                .get(peer)
                .cloned()
                .unwrap_or(key),
            _ => key,
        };
        inner.entries.get(&resolved).cloned()
    }

    /// 将连接对端地址关联到玩家 UUID 的语言条目。
    pub fn bind_peer(&self, peer: SocketAddr, uuid: impl std::fmt::Display) {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        inner.peer_aliases.insert(peer, ClientLocaleKey::uuid(uuid));
    }

    /// 解除对端地址关联。
    pub fn unbind_peer(&self, peer: &SocketAddr) {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        inner.peer_aliases.remove(peer);
    }

    /// 移除一条记录（及其对端别名），返回被移除的 locale。
    pub fn remove(&self, key: &ClientLocaleKey) -> Option<String> {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        if let ClientLocaleKey::Peer(peer) = key {
            inner.peer_aliases.remove(peer);
        }
        inner.entries.remove(key)
    }

    /// 清空全部语言记录与对端关联（保留订阅者）。
    pub fn clear(&self) {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        inner.entries.clear();
        inner.peer_aliases.clear();
    }

    /// 当前记录数量。
    pub fn len(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .entries
            .len()
    }

    /// 是否没有任何语言记录。
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 语言记录快照（按身份键排序）。
    pub fn snapshot(&self) -> Vec<(ClientLocaleKey, String)> {
        self.inner
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .entries
            .iter()
            .map(|(key, locale)| (key.clone(), locale.clone()))
            .collect()
    }

    /// 订阅语言记录/变更；返回可用于 [`Self::unsubscribe`] 的订阅 ID。
    pub fn subscribe(
        &self,
        callback: impl Fn(&ClientLocaleKey, &str) + Send + Sync + 'static,
    ) -> u64 {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        let id = inner.next_subscriber;
        inner.next_subscriber = inner.next_subscriber.wrapping_add(1);
        inner.subscribers.insert(id, Arc::new(callback));
        id
    }

    /// 取消订阅；返回是否确实移除了该订阅。
    pub fn unsubscribe(&self, id: u64) -> bool {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        inner.subscribers.remove(&id).is_some()
    }

    /// 当前订阅者数量。
    pub fn subscriber_count(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .subscribers
            .len()
    }
}

/// 归一化 `ServerboundClientInformationPacket.locale`。
///
/// 仅接受 2..=16 字节、以 ASCII 字母开头、由 ASCII 字母数字/`_`/`-` 组成的语言标签
/// （如 `zh_cn`、`en_us`、`pt_br`），其余空值/非 ASCII/控制字符/超长值一律回退
/// [`DEFAULT_CLIENT_LOCALE`]，避免非法值进入日志、文本组件或皮肤/资源查找。
pub fn normalize_client_locale(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    if !(2..=16).contains(&bytes.len()) || !bytes[0].is_ascii_alphabetic() {
        return DEFAULT_CLIENT_LOCALE;
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
    {
        return DEFAULT_CLIENT_LOCALE;
    }
    raw
}

static DEFAULT_CLIENT_LOCALES: OnceLock<ClientLocaleRegistry> = OnceLock::new();

/// 进程级默认客户端语言表；[`handle_configuration`] 与
/// [`handle_configuration_with_hooks`] 自动把解析到的 locale 写入此表。
///
/// 插件可直接 `qexed_configuration::client_locales().client_locale(...)` 查询，
/// 或通过 [`ClientLocaleRegistry::subscribe`] 订阅变化，无需额外接线。
pub fn client_locales() -> &'static ClientLocaleRegistry {
    DEFAULT_CLIENT_LOCALES.get_or_init(ClientLocaleRegistry::new)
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
        // 而 778 实机端到端断言见 qexed_hand/tests/flow.rs）。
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
