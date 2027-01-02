//! 26.4.1（协议 779）聊天 hook、签名上下文与链派发。
//!
//! 依据 `joined-26.4.1.jar`：
//! - `ServerboundChatPacket.STREAM_CODEC` 的线格式为
//!   `message: StringUtf8(256)` + `timeStamp: ByteBufCodecs.INSTANT`（`i64` epoch millis）
//!   + `salt: i64` + `Optional<MessageSignature>`（`bool` + 256 字节）
//!   + `LastSeenMessages.Update`（VarInt `offset` + 20 bit `FixedBitSet`（3 字节）
//!     + `i8` `checksum`）。
//! - `SignedMessageBody` 签名的输入是 `content` + `timeStamp`（秒）+ `salt` + `lastSeen`，
//!   而 26.4.1 的 `ServerboundChatPacket` **并不在链上传输 `previous_messages` 摘要列表**，
//!   只传输 `LastSeenMessages.Update`；因此 [`SignedChatInfo`] 仅包含实际已解码字段，
//!   不臆造未实现的 `previous_messages` 向量。
//! - 服务端 `ServerGamePacketListenerImpl#handleChat` 会用 `LastSeenMessagesValidator`
//!   与本地 `RemoteChatSession` 公钥校验 `MessageSignature`，然后经 `filterTextPacket`
//!   / `ChatDecorator` / `broadcastChatMessage` 发送 `ClientboundPlayerChatPacket`。
//!   本项目当前只发送 `ClientboundSystemChatPacket`（`<name> text`），**不实现** Mojang
//!   RSA 签名验签、聊天会话密钥交换与 `ClientboundPlayerChatPacket`；详见
//!   `crates/plugin/qexed_chat/README.md`。
//!
//! Hook 顶替语义与 `qexed_brand` 一致：同一 `PlayWorld` 上只要注册了任何常规
//! （非默认）chat hook，全部默认兜底 hook 即被抑制；常规 hook 按
//! （优先级降序、同优先级后注册优先）依次调用，默认兜底注销后自动恢复。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::codec::{read_i64_be, read_varint};
use crate::world::ReplyFrames;

/// 26.4.1 `ByteBufCodecs.stringUtf8(256)` 的聊天消息上限（字符数，与既有实现一致）。
pub const DEFAULT_MAX_CHAT_LENGTH: usize = 256;
/// 默认聊天行格式模板。
pub const DEFAULT_CHAT_FORMAT: &str = "<{name}> {message}";
/// `MessageSignature.BYTES`（256 字节 RSA 签名）。
pub const MESSAGE_SIGNATURE_BYTES: usize = 256;
/// `LastSeenMessages.Update` 的 `fixedBitSet(20)` 位数与字节数。
pub const LAST_SEEN_ACK_BITS: u32 = 20;
pub const LAST_SEEN_ACK_BYTES: usize = 3;

/// `LastSeenMessages.Update` 中已解码的确认窗口摘要。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LastSeenUpdate {
    /// `offset`：客户端已处理消息窗口的起始偏移。
    pub offset: i32,
    /// `acknowledged`：20 bit `FixedBitSet` 的低 20 位（`0 = IGNORE_CHECKSUM` 与之独立）。
    pub acknowledged_bits: u32,
    /// `checksum`：`0` 表示 `IGNORE_CHECKSUM`（跳过校验和比对）。
    pub checksum: i8,
}

impl LastSeenUpdate {
    /// 已确认的先前消息数量（仅基于 20 bit 位集，不代表服务端已校验签名）。
    #[must_use]
    pub fn acknowledged_count(&self) -> u32 {
        (self.acknowledged_bits & ((1_u32 << LAST_SEEN_ACK_BITS) - 1)).count_ones()
    }

    /// 第 `index` 条先前消息是否在该更新中被确认。
    #[must_use]
    pub fn is_acknowledged(&self, index: u32) -> bool {
        index < LAST_SEEN_ACK_BITS && (self.acknowledged_bits & (1_u32 << index)) != 0
    }

    /// `checksum == 0` 对应 `LastSeenMessages.Update.IGNORE_CHECKSUM`。
    #[must_use]
    pub const fn ignores_checksum(&self) -> bool {
        self.checksum == 0
    }
}

/// `ServerboundChatPacket` 中除了 `message` 外实际解码到的签名相关输入。
///
/// 不含 `previous_messages` 摘要列表：26.4.1 的 serverbound 聊天包不传输该列表，
/// 仅以 [`LastSeenUpdate`] 引用客户端侧已见消息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedChatInfo {
    /// `timeStamp`：`Instant.toEpochMilli()`（大端 `i64`）。
    pub timestamp_millis: i64,
    /// `salt`：`SignedMessageBody.salt`（大端 `i64`）。
    pub salt: i64,
    /// `Optional<MessageSignature>`：存在时为 256 字节 RSA 签名。
    pub signature: Option<[u8; MESSAGE_SIGNATURE_BYTES]>,
    /// `lastSeenMessages`：`LastSeenMessages.Update`。
    pub last_seen: LastSeenUpdate,
}

impl SignedChatInfo {
    /// 是否携带 256 字节签名字段（仅结构判断，不做密码学验签）。
    #[must_use]
    pub const fn is_signed(&self) -> bool {
        self.signature.is_some()
    }
}

/// hook 对 Mojang 签名处理路径的决策。
///
/// 注意：当前实现只做**结构层**签名策略（签名字段是否存在、是否向下游剥离），
/// 不进行 Mojang RSA/Profile 公钥验签，也不发送 `ClientboundPlayerChatPacket`。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignPolicy {
    /// 要求 `ServerboundChatPacket` 携带 256 字节签名与可解析的 `LastSeenMessages.Update`；
    /// 缺失则丢弃聊天（结构门禁，非 RSA 验签）。
    RequireValid,
    /// 允许有签名或无签名的聊天（默认，与现有系统聊天路径一致）。
    #[default]
    AllowUnsigned,
    /// 允许聊天，但在后续 hook / 下游派发前剥离签名信息（`signed = None`）。
    StripSignature,
    /// 丢弃聊天，不派发 `ExternalEvent::Chat` 也不广播。
    Reject,
}

/// 聊天 hook 的上下文（虚拟玩家身份，无 TCP 依赖）。
#[derive(Clone)]
pub struct ChatContext<'a> {
    pub uuid: &'a Uuid,
    /// 显示名（与既有 `<name> text` 广播中的 `name` 一致，空会话回退 `"Player"`）。
    pub name: &'a str,
    pub message: &'a str,
    pub signed: Option<SignedChatInfo>,
    pub dimension: &'a str,
    /// 世界句柄（供 hook 读取维度/广播系统聊天帧）。
    pub world: &'a crate::PlayWorld,
}

/// 聊天 hook 的处理结论。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ChatOutcome {
    /// 不接管：继续调用后续 hook，最终落入核心 `ExternalEvent::Chat` + 默认广播。
    #[default]
    Continue,
    /// 接管并短路：不派发 `ExternalEvent::Chat`，不产生默认广播或出站帧。
    Handled,
    /// 改写聊天正文后继续 hook 链；默认广播使用改写后的文本。
    Modify(String),
    /// 设置签名策略后继续 hook 链；策略在下一 hook 与最终派发前生效。
    SignDecision(SignPolicy),
    /// 接管并短路，直接返回一组出站帧（可跨通道，不再叠加默认 `<name> text`）。
    ReplyFrames(ReplyFrames),
}

/// 聊天 hook 回调（`Send + Sync`，按确定性顺序调用）。
pub type ChatHook = Arc<dyn Fn(&ChatContext<'_>) -> ChatOutcome + Send + Sync>;

/// hook 链的执行结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatDispatch {
    /// 本世界未注册任何 chat hook：完全沿用核心既有默认路径。
    NoHooks,
    /// hook 链未接管：交由核心既有 `ExternalEvent::Chat` + 默认广播（使用最终文本）。
    Continue {
        message: String,
        signed: Option<SignedChatInfo>,
    },
    /// hook 已接管并给出最终出站帧（可为空，代表丢弃/拒绝）。
    Frames(ReplyFrames),
}

/// 单条按世界注册的 chat hook 条目。
#[derive(Clone)]
pub(crate) struct ChatHookEntry {
    pub(crate) plugin_id: String,
    pub(crate) priority: i32,
    pub(crate) seq: u64,
    pub(crate) is_default: bool,
    pub(crate) hook: ChatHook,
}

type ChatHookMap = HashMap<usize, Vec<ChatHookEntry>>;

fn chat_hooks() -> &'static Mutex<ChatHookMap> {
    static HOOKS: OnceLock<Mutex<ChatHookMap>> = OnceLock::new();
    HOOKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_chat_hooks() -> std::sync::MutexGuard<'static, ChatHookMap> {
    chat_hooks().lock().unwrap_or_else(|err| err.into_inner())
}

fn next_hook_seq() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn register_hook(
    addr: usize,
    plugin_id: &str,
    priority: i32,
    is_default: bool,
    hook: ChatHook,
) -> bool {
    if plugin_id.is_empty() {
        return false;
    }
    let mut guard = lock_chat_hooks();
    let list = guard.entry(addr).or_default();
    if let Some(existing) = list.iter_mut().find(|entry| entry.plugin_id == plugin_id) {
        existing.priority = priority;
        existing.seq = next_hook_seq();
        existing.is_default = is_default;
        existing.hook = hook;
    } else {
        list.push(ChatHookEntry {
            plugin_id: plugin_id.to_string(),
            priority,
            seq: next_hook_seq(),
            is_default,
            hook,
        });
    }
    true
}

pub(crate) fn unregister_hook(addr: usize, plugin_id: &str) -> usize {
    let mut guard = lock_chat_hooks();
    let Some(list) = guard.get_mut(&addr) else {
        return 0;
    };
    let before = list.len();
    list.retain(|entry| entry.plugin_id != plugin_id);
    let removed = before - list.len();
    if list.is_empty() {
        guard.remove(&addr);
    }
    removed
}

pub(crate) fn clear_hooks(addr: usize) {
    lock_chat_hooks().remove(&addr);
}

pub(crate) fn hook_count(addr: usize) -> usize {
    lock_chat_hooks().get(&addr).map_or(0, Vec::len)
}

/// 按「高优先级优先、同优先级后注册优先、默认兜底整体抑制」收集本次要调用的 hook。
pub(crate) fn ordered_hooks(addr: usize) -> Vec<ChatHookEntry> {
    let guard = lock_chat_hooks();
    let Some(list) = guard.get(&addr) else {
        return Vec::new();
    };
    let sort = |entries: &mut Vec<ChatHookEntry>| {
        entries.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| b.seq.cmp(&a.seq)));
    };
    let mut normal: Vec<_> = list.iter().filter(|e| !e.is_default).cloned().collect();
    if !normal.is_empty() {
        sort(&mut normal);
        return normal;
    }
    let mut fallback: Vec<_> = list.iter().filter(|e| e.is_default).cloned().collect();
    sort(&mut fallback);
    fallback
}

/// 从 `ServerboundChatPacket` 的 message 之后解析签名相关字段；任何畸形尾部均视为无签名信息。
///
/// `idx` 为 `read_string` 之后的游标位置；尾随字节被宽容忽略（兼容省略签名的聊天帧）。
#[must_use]
pub fn decode_signed_chat_info(payload: &[u8], idx: usize) -> Option<SignedChatInfo> {
    let mut pos = idx;
    let timestamp_millis = read_i64_be(payload, &mut pos)?;
    let salt = read_i64_be(payload, &mut pos)?;
    let present = *payload.get(pos)?;
    pos += 1;
    let signature = match present {
        0 => None,
        1 => {
            let bytes: [u8; MESSAGE_SIGNATURE_BYTES] = payload
                .get(pos..pos + MESSAGE_SIGNATURE_BYTES)?
                .try_into()
                .ok()?;
            pos += MESSAGE_SIGNATURE_BYTES;
            Some(bytes)
        }
        _ => return None,
    };
    let offset = read_varint(payload, &mut pos)?;
    let bits = payload.get(pos..pos + LAST_SEEN_ACK_BYTES)?;
    let acknowledged_bits =
        u32::from_le_bytes([bits[0], bits[1], bits[2], 0]) & ((1_u32 << LAST_SEEN_ACK_BITS) - 1);
    pos += LAST_SEEN_ACK_BYTES;
    let checksum = *payload.get(pos)? as i8;
    Some(SignedChatInfo {
        timestamp_millis,
        salt,
        signature,
        last_seen: LastSeenUpdate {
            offset,
            acknowledged_bits,
            checksum,
        },
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PolicyGate {
    Continue,
    Reject,
}

fn apply_policy(policy: SignPolicy, signed: &mut Option<SignedChatInfo>) -> PolicyGate {
    match policy {
        SignPolicy::AllowUnsigned => PolicyGate::Continue,
        SignPolicy::StripSignature => {
            *signed = None;
            PolicyGate::Continue
        }
        SignPolicy::RequireValid => {
            if signed.as_ref().is_some_and(SignedChatInfo::is_signed) {
                PolicyGate::Continue
            } else {
                PolicyGate::Reject
            }
        }
        SignPolicy::Reject => PolicyGate::Reject,
    }
}

/// 按确定性顺序执行 chat hook 链，逐条应用签名策略门禁。
pub(crate) fn run_chat_hooks(
    entries: &[ChatHookEntry],
    world: &crate::PlayWorld,
    uuid: &Uuid,
    name: &str,
    message: &str,
    dimension: &str,
    signed: Option<&SignedChatInfo>,
) -> ChatDispatch {
    if entries.is_empty() {
        return ChatDispatch::NoHooks;
    }
    let mut working = message.to_string();
    let mut signed = signed.cloned();
    let mut policy = SignPolicy::default();
    for entry in entries {
        if apply_policy(policy, &mut signed) == PolicyGate::Reject {
            return ChatDispatch::Frames(Vec::new());
        }
        let ctx = ChatContext {
            uuid,
            name,
            message: &working,
            signed: signed.clone(),
            dimension,
            world,
        };
        match (entry.hook)(&ctx) {
            ChatOutcome::Continue => {}
            ChatOutcome::Handled => return ChatDispatch::Frames(Vec::new()),
            ChatOutcome::Modify(next) => working = next,
            ChatOutcome::SignDecision(next) => policy = next,
            ChatOutcome::ReplyFrames(frames) => return ChatDispatch::Frames(frames),
        }
    }
    if apply_policy(policy, &mut signed) == PolicyGate::Reject {
        return ChatDispatch::Frames(Vec::new());
    }
    ChatDispatch::Continue {
        message: working,
        signed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::write_string;

    fn signed_payload(signature: Option<[u8; MESSAGE_SIGNATURE_BYTES]>) -> Vec<u8> {
        let mut payload = Vec::new();
        write_string(&mut payload, "hello");
        payload.extend_from_slice(&123_456_i64.to_be_bytes());
        payload.extend_from_slice(&987_654_i64.to_be_bytes());
        match signature {
            Some(bytes) => {
                payload.push(1);
                payload.extend_from_slice(&bytes);
            }
            None => payload.push(0),
        }
        // VarInt offset = 3
        payload.push(3);
        // 20-bit FixedBitSet: bit0 + bit4 -> 0b0001_0001 = 0x11
        payload.extend_from_slice(&[0x11, 0x00, 0x00]);
        payload.push(42_i8 as u8);
        payload
    }

    #[test]
    fn decode_signed_chat_info_reads_only_26_4_1_fields() {
        let payload = signed_payload(Some([0xAB; MESSAGE_SIGNATURE_BYTES]));
        let mut idx = 0;
        assert_eq!(
            crate::codec::read_string(&payload, &mut idx).as_deref(),
            Some("hello")
        );
        let info = decode_signed_chat_info(&payload, idx).expect("valid signed frame");
        assert_eq!(info.timestamp_millis, 123_456);
        assert_eq!(info.salt, 987_654);
        assert_eq!(info.signature, Some([0xAB; MESSAGE_SIGNATURE_BYTES]));
        assert_eq!(info.last_seen.offset, 3);
        assert_eq!(info.last_seen.acknowledged_bits, 0x11);
        assert_eq!(info.last_seen.acknowledged_count(), 2);
        assert!(info.last_seen.is_acknowledged(0));
        assert!(info.last_seen.is_acknowledged(4));
        assert!(!info.last_seen.is_acknowledged(1));
        assert_eq!(info.last_seen.checksum, 42);
        assert!(!info.last_seen.ignores_checksum());
        assert!(info.is_signed());
    }

    #[test]
    fn decode_signed_chat_info_handles_unsigned_and_truncated_frames() {
        let payload = signed_payload(None);
        let mut idx = 0;
        let _ = crate::codec::read_string(&payload, &mut idx);
        let info = decode_signed_chat_info(&payload, idx).expect("unsigned frame");
        assert_eq!(info.signature, None);
        assert!(!info.is_signed());
        assert!(!info.last_seen.ignores_checksum());

        for cut in 0..payload.len() {
            assert_eq!(
                decode_signed_chat_info(&payload[..cut], idx),
                None,
                "cut={cut}"
            );
        }
        // 非法 Optional 标志
        let mut bad = signed_payload(None);
        bad[idx + 16] = 2;
        assert_eq!(decode_signed_chat_info(&bad, idx), None);
    }
}
