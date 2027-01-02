//! Velocity / BungeeCord 兼容插件消息（协议 779 `minecraft:custom_payload`）。
//!
//! 协议依据：
//! - Minecraft Wiki `Plugin message` / `minecraft:custom_payload`：1.13+ 通道使用
//!   命名空间 ID（长度上限 256 字符），客户端入站载荷上限 32767 字节、服务端出站
//!   上限 1 MiB；`minecraft:register` / `minecraft:unregister` 以 NUL 分隔通道名；
//!   `minecraft:brand` 载荷为 VarInt 长度前缀的 UTF-8 品牌串。
//! - Velocity 3.x `BungeeCordMessageResponder` / BungeeCord `PluginMessage`：
//!   `bungeecord:main` 子通道使用 Java `DataOutput.writeUTF`（2 字节大端长度 +
//!   Modified UTF-8），支持 `IP`、`Forward`、`Connect`、`GetServers`、`ServerName`。
//!
//! 与既有 Velocity modern forwarding 的边界：`velocity:player_info` 的 HMAC-SHA256
//! 验签与玩家档案解析只在登录期由 `qexed_login::velocity` 通过
//! `minecraft:custom_query` / `custom_query_answer` 完成；Play 阶段本模块不重复验签、
//! 不改动玩家身份，仅把该通道纳入白名单并安全忽略，宿主可通过
//! [`PlayWorld::set_player_forwarded_address`] 把登录期解析出的真实地址注入本层，
//! 供 `bungeecord:main` 的 `IP` 子通道返回。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use super::super::*;
use crate::hooks::{
    CustomPayloadContext, CustomPayloadHook, CustomPayloadOutcome, decode_brand_payload,
    encode_brand_payload,
};

/// 779 Play Serverbound `minecraft:custom_payload`，即 Velocity/BungeeCord 插件消息帧。
pub const SERVERBOUND_PLUGIN_MESSAGE: i32 = SERVERBOUND_CUSTOM_PAYLOAD;
/// 779 Play Clientbound `minecraft:custom_payload`（插件消息出站帧名）。
pub const PACKET_PLUGIN_MESSAGE: &str = PACKET_CUSTOM_PAYLOAD;

const _: () = assert!(SERVERBOUND_PLUGIN_MESSAGE == SERVERBOUND_CUSTOM_PAYLOAD);

/// Velocity modern forwarding 登录期查询通道（本层不重复处理）。
pub const VELOCITY_PLAYER_INFO_CHANNEL: &str = "velocity:player_info";
/// 1.13+ BungeeCord/Velocity 插件消息主通道。
pub const BUNGEECORD_CHANNEL: &str = BUNGEECORD_CHANNEL_MODERN;
/// 1.12.2 及更早的 BungeeCord 通道名（779 仅作白名单兼容项）。
pub const BUNGEECORD_LEGACY_CHANNEL: &str = "BungeeCord";
/// 客户端品牌通道（从 crate 根 [`crate::hooks::MINECRAFT_BRAND_CHANNEL`] 统一导出）。
pub use crate::hooks::MINECRAFT_BRAND_CHANNEL;
/// 通道注册 / 注销通道（NUL 分隔通道名）。
pub const MINECRAFT_REGISTER_CHANNEL: &str = "minecraft:register";
pub const MINECRAFT_UNREGISTER_CHANNEL: &str = "minecraft:unregister";

/// 通道名最大字符数（对齐原版 `ServerboundCustomPayloadPacket`）。
pub const MAX_CHANNEL_NAME_LEN: usize = 256;
/// 入站插件消息最大载荷（对齐原版 `ServerboundCustomPayloadPacket` 32767）。
pub const MAX_INBOUND_PAYLOAD_LEN: usize = 32767;
/// 出站插件消息最大载荷（对齐原版 `ClientboundCustomPayloadPacket` 1 MiB）。
pub const MAX_OUTBOUND_PAYLOAD_LEN: usize = 1024 * 1024;
/// `Forward` 子通道原始消息最大长度（Java `writeShort` 上界）。
pub const MAX_FORWARD_MESSAGE_LEN: usize = i16::MAX as usize;
/// 每玩家动态注册通道上限（对齐原版 1024）。
pub const MAX_REGISTERED_CHANNELS: usize = 1024;
/// 记录的最大客户端品牌字符数。
pub const MAX_BRAND_CHARS: usize = 256;
/// 每玩家保留的入站事件记录上限。
const MAX_INBOUND_LOG: usize = 64;
/// 默认真实地址（`IP` 子通道在宿主未注入转发地址时的安全回退）。
const DEFAULT_REMOTE_HOST: &str = "127.0.0.1";
const DEFAULT_REMOTE_PORT: u16 = 25565;
/// `ConnectPolicy::Unsupported` 响应中的状态标记。
pub const CONNECT_UNSUPPORTED_STATUS: &str = "UNSUPPORTED";

/// 客户端 `Connect` 子通道的处理策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectPolicy {
    /// 以 `bungeecord:main` `Connect` 帧明确回显/转发给上游 Velocity/BungeeCord 代理
    /// （与 `/server <name>` 一致）；PlayWorld 自身不执行跨服跳转。
    #[default]
    ForwardToProxy,
    /// 明确返回未支持状态帧，不产生跨服跳转。
    Unsupported,
}

/// 可配置的插件消息通道白名单与子通道响应参数。
#[derive(Debug, Clone)]
pub struct PluginMessageConfig {
    /// 允许本模块处理的通道白名单；移除内置通道即可禁用对应处理。
    pub channels: BTreeSet<String>,
    /// 是否拒绝不在白名单中/未注册的通道（默认 `false`，保持既有外部桥接零行为变更）。
    pub strict_unknown_channels: bool,
    /// `ServerName` 与 `Forward` 目标匹配使用的本服名称。
    pub server_name: String,
    /// `GetServers` 响应返回的服务器列表。
    pub servers: Vec<String>,
    /// 收到 `minecraft:brand` 时是否回显服务器品牌（默认关闭，避免与 Configuration 阶段重复）。
    pub echo_brand: bool,
    /// `echo_brand` 开启时回显的品牌字符串。
    pub server_brand: String,
    /// `Connect` 子通道策略。
    pub connect_policy: ConnectPolicy,
    /// 入站载荷上限（默认 [`MAX_INBOUND_PAYLOAD_LEN`]）。
    pub max_inbound_payload_len: usize,
}

impl Default for PluginMessageConfig {
    fn default() -> Self {
        Self {
            channels: BTreeSet::from([
                VELOCITY_PLAYER_INFO_CHANNEL.to_string(),
                BUNGEECORD_CHANNEL.to_string(),
                BUNGEECORD_LEGACY_CHANNEL.to_string(),
                MINECRAFT_BRAND_CHANNEL.to_string(),
                MINECRAFT_REGISTER_CHANNEL.to_string(),
                MINECRAFT_UNREGISTER_CHANNEL.to_string(),
            ]),
            strict_unknown_channels: false,
            server_name: "qexed".to_string(),
            servers: vec!["qexed".to_string()],
            echo_brand: false,
            server_brand: "qexed".to_string(),
            connect_policy: ConnectPolicy::ForwardToProxy,
            max_inbound_payload_len: MAX_INBOUND_PAYLOAD_LEN,
        }
    }
}

/// 供断言/观测保留的入站插件消息记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginMessageRecord {
    pub channel: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
struct PlayerPluginState {
    /// 登录期 Velocity/Floodgate 转发的真实地址；`None` 时返回回退地址。
    remote_address: Option<(String, u16)>,
    /// 客户端通过 `minecraft:brand` 上报的品牌。
    client_brand: Option<String>,
    /// 通过 `minecraft:register` 动态注册的通道。
    registered_channels: HashSet<String>,
    /// 最近入站插件消息（有界，便于宿主与测试断言）。
    inbound_log: Vec<PluginMessageRecord>,
}

fn plugin_configs() -> &'static Mutex<HashMap<usize, PluginMessageConfig>> {
    static CONFIGS: OnceLock<Mutex<HashMap<usize, PluginMessageConfig>>> = OnceLock::new();
    CONFIGS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn plugin_states() -> &'static Mutex<HashMap<(usize, Uuid), PlayerPluginState>> {
    static STATES: OnceLock<Mutex<HashMap<(usize, Uuid), PlayerPluginState>>> = OnceLock::new();
    STATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_configs() -> std::sync::MutexGuard<'static, HashMap<usize, PluginMessageConfig>> {
    plugin_configs().lock().unwrap_or_else(|e| e.into_inner())
}

fn lock_states() -> std::sync::MutexGuard<'static, HashMap<(usize, Uuid), PlayerPluginState>> {
    plugin_states().lock().unwrap_or_else(|e| e.into_inner())
}

/// 单条按通道注册的自定义载荷 hook；`seq` 保证同优先级按注册先后确定性排序。
#[derive(Clone)]
struct CustomPayloadHookEntry {
    plugin_id: String,
    priority: i32,
    seq: u64,
    /// 默认/兜底 hook：仅当该通道没有任何非默认 hook 时才参与派发。
    is_default: bool,
    hook: CustomPayloadHook,
}

type CustomPayloadHookMap = HashMap<usize, BTreeMap<String, Vec<CustomPayloadHookEntry>>>;

fn custom_payload_hook_registry() -> &'static Mutex<CustomPayloadHookMap> {
    static HOOKS: OnceLock<Mutex<CustomPayloadHookMap>> = OnceLock::new();
    HOOKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_hook_seq() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

fn lock_custom_payload_hooks() -> std::sync::MutexGuard<'static, CustomPayloadHookMap> {
    custom_payload_hook_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// 按「高优先级优先、同优先级后注册优先、默认兜底最后」排序并收集本次要调用的 hook。
///
/// 只要通道存在任何非默认 hook，默认兜底 hook 即被整体抑制（顶替语义，不叠加回显）。
fn ordered_hooks_for(
    guard: &CustomPayloadHookMap,
    addr: usize,
    channel: &str,
) -> Vec<CustomPayloadHookEntry> {
    let Some(list) = guard.get(&addr).and_then(|map| map.get(channel)) else {
        return Vec::new();
    };
    let sort = |entries: &mut Vec<CustomPayloadHookEntry>| {
        entries.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| b.seq.cmp(&a.seq))
        });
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

/// 解析 Java `DataInput.readUTF`（2 字节大端长度 + Modified UTF-8）。
///
/// 非法长度或非法 UTF-8 返回 `None`；代理对/内嵌 NUL 以 lossy 方式解码，绝不 panic。
pub fn read_java_utf(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let len_bytes: [u8; 2] = bytes.get(*pos..*pos + 2)?.try_into().ok()?;
    let len = u16::from_be_bytes(len_bytes) as usize;
    *pos += 2;
    let raw = bytes.get(*pos..*pos + len)?;
    *pos += len;
    let mut units = Vec::with_capacity(len);
    let mut i = 0;
    while i < raw.len() {
        let b = raw[i];
        if b < 0x80 {
            units.push(u16::from(b));
            i += 1;
        } else if b & 0xe0 == 0xc0 {
            let b2 = *raw.get(i + 1)?;
            if b2 & 0xc0 != 0x80 {
                return None;
            }
            units.push((((b & 0x1f) as u16) << 6) | ((b2 & 0x3f) as u16));
            i += 2;
        } else if b & 0xf0 == 0xe0 {
            let b2 = *raw.get(i + 1)?;
            let b3 = *raw.get(i + 2)?;
            if b2 & 0xc0 != 0x80 || b3 & 0xc0 != 0x80 {
                return None;
            }
            units.push(
                (((b & 0x0f) as u16) << 12)
                    | (((b2 & 0x3f) as u16) << 6)
                    | ((b3 & 0x3f) as u16),
            );
            i += 3;
        } else {
            return None;
        }
    }
    Some(String::from_utf16_lossy(&units))
}

/// 写 Java `DataOutput.writeUTF` 字符串（复用 `codec::write_java_utf`）。
pub fn write_java_utf(out: &mut Vec<u8>, text: &str) {
    crate::codec::write_java_utf(out, text);
}

/// `bungeecord:main` `IP` 响应：`writeUTF("IP") + writeUTF(host) + writeInt(port)`。
pub fn ip_response_payload(host: &str, port: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + host.len());
    write_java_utf(&mut out, "IP");
    write_java_utf(&mut out, host);
    out.extend_from_slice(&i32::from(port).to_be_bytes());
    out
}

/// `bungeecord:main` `ServerName` 响应：`writeUTF("ServerName") + writeUTF(name)`。
pub fn server_name_response_payload(server_name: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + server_name.len());
    write_java_utf(&mut out, "ServerName");
    write_java_utf(&mut out, server_name);
    out
}

/// `bungeecord:main` `GetServers` 响应：`writeUTF("GetServers") + writeUTF(server)*`。
pub fn get_servers_response_payload(servers: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    write_java_utf(&mut out, "GetServers");
    for server in servers {
        write_java_utf(&mut out, server);
    }
    out
}

/// `bungeecord:main` `Forward` 代理转发帧：
/// `writeUTF("Forward") + writeUTF(target) + writeUTF(channel) + writeShort(len) + message`。
fn forward_response_payload(target: &str, channel: &str, message: &[u8]) -> Option<Vec<u8>> {
    if message.len() > MAX_FORWARD_MESSAGE_LEN || !is_valid_channel(channel) {
        return None;
    }
    let mut out = Vec::with_capacity(32 + message.len());
    write_java_utf(&mut out, "Forward");
    write_java_utf(&mut out, target);
    write_java_utf(&mut out, channel);
    out.extend_from_slice(&(message.len() as u16).to_be_bytes());
    out.extend_from_slice(message);
    Some(out)
}

/// `ConnectPolicy::Unsupported` 下的 Qexed 显式未支持响应：
/// `writeUTF("Connect") + writeUTF("UNSUPPORTED") + writeUTF(target)`。
pub fn connect_unsupported_payload(target: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_java_utf(&mut out, "Connect");
    write_java_utf(&mut out, CONNECT_UNSUPPORTED_STATUS);
    write_java_utf(&mut out, target);
    out
}

fn is_valid_channel(channel: &str) -> bool {
    !channel.is_empty()
        && channel.chars().count() <= MAX_CHANNEL_NAME_LEN
        && !channel.chars().any(|c| c.is_control())
}

/// 解析入站 `custom_payload` 的 `(channel, data)`，拒绝超长/非法通道名。
fn parse_channel(payload: &[u8]) -> Option<(String, &[u8])> {
    let mut pos = 0;
    let len = read_varint(payload, &mut pos)?;
    if len <= 0 || len as usize > MAX_CHANNEL_NAME_LEN {
        return None;
    }
    let end = pos.checked_add(len as usize)?;
    let raw = payload.get(pos..end)?;
    let channel = std::str::from_utf8(raw).ok()?.to_string();
    if !is_valid_channel(&channel) {
        return None;
    }
    Some((channel, &payload[end..]))
}

/// 解析 `minecraft:brand` 的 VarInt 长度前缀 UTF-8 品牌串。
fn parse_brand(data: &[u8]) -> Option<String> {
    decode_brand_payload(data).filter(|brand| brand.chars().count() <= MAX_BRAND_CHARS)
}

/// 解析 `"host:port"` / `"[ipv6]:port"` / 纯 host（默认端口 25565）。
fn parse_forwarded_address(address: &str) -> Option<(String, u16)> {
    let address = address.trim();
    if address.is_empty() || address.len() > 256 {
        return None;
    }
    let (host, port) = if let Some(rest) = address.strip_prefix('[') {
        let (ipv6, tail) = rest.split_once(']')?;
        let port = if let Some(port) = tail.strip_prefix(':') {
            port.parse::<u16>().ok()?
        } else {
            DEFAULT_REMOTE_PORT
        };
        (ipv6, port)
    } else if let Some((host, port)) = address.rsplit_once(':') {
        if host.contains(':') {
            (address, DEFAULT_REMOTE_PORT)
        } else {
            (host, port.parse::<u16>().ok()?)
        }
    } else {
        (address, DEFAULT_REMOTE_PORT)
    };
    if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    Some((host.to_string(), port))
}

fn is_local_target(config: &PluginMessageConfig, target: &str) -> bool {
    target.is_empty()
        || target.eq_ignore_ascii_case("ALL")
        || target.eq_ignore_ascii_case("ONLINE")
        || config.server_name == target
        || config.servers.iter().any(|server| server == target)
}

impl PlayWorld {
    /// 779 Play Serverbound `minecraft:custom_payload` 的插件消息通道别名。
    pub const PLUGIN_CHANNEL_VELOCITY_PLAYER_INFO: &'static str = VELOCITY_PLAYER_INFO_CHANNEL;
    pub const PLUGIN_CHANNEL_BUNGEECORD: &'static str = BUNGEECORD_CHANNEL;
    pub const PLUGIN_CHANNEL_BRAND: &'static str = MINECRAFT_BRAND_CHANNEL;
    pub const PLUGIN_CHANNEL_REGISTER: &'static str = MINECRAFT_REGISTER_CHANNEL;
    pub const PLUGIN_CHANNEL_UNREGISTER: &'static str = MINECRAFT_UNREGISTER_CHANNEL;
    /// `Connect` 子通道策略常量（配合 [`PlayWorld::plugin_message_config`] 使用）。
    pub const PLUGIN_CONNECT_FORWARD_TO_PROXY: ConnectPolicy = ConnectPolicy::ForwardToProxy;
    pub const PLUGIN_CONNECT_UNSUPPORTED: ConnectPolicy = ConnectPolicy::Unsupported;

    fn config_with_default(&self) -> PluginMessageConfig {
        lock_configs()
            .get(&self.world_addr())
            .cloned()
            .unwrap_or_default()
    }

    /// 读取本世界的插件消息配置（未显式设置时返回默认白名单）。
    pub fn plugin_message_config(&self) -> PluginMessageConfig {
        self.config_with_default()
    }

    /// 设置本世界的插件消息通道白名单与子通道响应参数。
    pub fn set_plugin_message_config(&self, config: PluginMessageConfig) {
        lock_configs().insert(self.world_addr(), config);
    }

    /// 向白名单追加一个通道；不合法通道名返回 `false`。
    pub fn register_plugin_message_channel(&self, channel: &str) -> bool {
        if !is_valid_channel(channel) {
            return false;
        }
        let mut configs = lock_configs();
        configs
            .entry(self.world_addr())
            .or_default()
            .channels
            .insert(channel.to_string());
        true
    }

    /// 从白名单移除一个通道。
    pub fn unregister_plugin_message_channel(&self, channel: &str) {
        let mut configs = lock_configs();
        if let Some(config) = configs.get_mut(&self.world_addr()) {
            config.channels.remove(channel);
        }
    }

    /// 记录玩家真实远端地址（`bungeecord:main` `IP` 响应来源）。
    pub fn set_player_remote_address(&self, uuid: &Uuid, host: &str, port: u16) {
        if host.is_empty() || host.len() > 256 {
            return;
        }
        lock_states()
            .entry((self.world_addr(), *uuid))
            .or_default()
            .remote_address = Some((host.to_string(), port));
    }

    /// 注入 `qexed_login::velocity::ForwardedPlayer.address`（如 `"203.0.113.7:54321"`）；
    /// 解析成功返回 `true`。登录期验签已由 `qexed_login` 完成，本层不重复处理。
    pub fn set_player_forwarded_address(&self, uuid: &Uuid, address: &str) -> bool {
        let Some((host, port)) = parse_forwarded_address(address) else {
            return false;
        };
        self.set_player_remote_address(uuid, &host, port);
        true
    }

    /// 读取玩家真实地址；未注入时返回 `("127.0.0.1", 25565)`。
    pub fn player_remote_address(&self, uuid: &Uuid) -> (String, u16) {
        lock_states()
            .get(&(self.world_addr(), *uuid))
            .and_then(|state| state.remote_address.clone())
            .unwrap_or_else(|| (DEFAULT_REMOTE_HOST.to_string(), DEFAULT_REMOTE_PORT))
    }

    /// 读取客户端上报的 `minecraft:brand` 品牌。
    pub fn player_brand(&self, uuid: &Uuid) -> Option<String> {
        lock_states()
            .get(&(self.world_addr(), *uuid))
            .and_then(|state| state.client_brand.clone())
    }

    /// 读取最近入站插件消息记录（有界）。
    pub fn plugin_message_inbound_log(&self, uuid: &Uuid) -> Vec<PluginMessageRecord> {
        lock_states()
            .get(&(self.world_addr(), *uuid))
            .map(|state| state.inbound_log.clone())
            .unwrap_or_default()
    }

    /// 清空单个玩家的插件消息状态。
    pub fn clear_plugin_message_state_for(&self, uuid: &Uuid) {
        lock_states().remove(&(self.world_addr(), *uuid));
    }

    /// 清空本世界的插件消息配置与玩家状态（测试/宿主重置用）。
    pub fn reset_plugin_message_state(&self) {
        let addr = self.world_addr();
        lock_configs().remove(&addr);
        lock_states().retain(|(world_addr, _), _| *world_addr != addr);
    }

    /// 构造一条出站插件消息帧（直接返回给调用方发送）。
    pub fn send_plugin_message(&self, channel: &str, data: &[u8]) -> ReplyFrames {
        let mut out = ReplyFrames::new();
        self.push_plugin_message(&mut out, channel, data);
        out
    }

    /// 定向发送插件消息：`target == actor` 时直接返回该帧，否则入目标玩家广播队列。
    pub fn send_plugin_message_to(
        &self,
        actor: &Uuid,
        target: &Uuid,
        channel: &str,
        data: &[u8],
    ) -> ReplyFrames {
        let frames = self.send_plugin_message(channel, data);
        if frames.is_empty() {
            return frames;
        }
        let mut out = ReplyFrames::new();
        self.deliver_to_player(actor, target, &frames, &mut out);
        out
    }

    fn push_plugin_message(&self, out: &mut ReplyFrames, channel: &str, data: &[u8]) {
        if !is_valid_channel(channel) || data.len() > MAX_OUTBOUND_PAYLOAD_LEN {
            return;
        }
        out.push((PACKET_PLUGIN_MESSAGE, custom_payload_payload(channel, data)));
    }

    /// 构造 `bungeecord:main` `Forward` 代理转发帧（出站入口，供宿主/上游使用）。
    pub fn forward_plugin_message(
        &self,
        target: &str,
        channel: &str,
        message: &[u8],
    ) -> ReplyFrames {
        let Some(payload) = forward_response_payload(target, channel, message) else {
            return Vec::new();
        };
        self.send_plugin_message(BUNGEECORD_CHANNEL, &payload)
    }

    /// 提取帧列表中的全部插件消息 `(channel, data)`。
    pub fn plugin_message_frames(frames: &ReplyFrames) -> Vec<(String, Vec<u8>)> {
        frames
            .iter()
            .filter(|(name, _)| *name == PACKET_PLUGIN_MESSAGE)
            .filter_map(|(_, payload)| {
                parse_custom_payload(payload).map(|(channel, data)| (channel, data.to_vec()))
            })
            .collect()
    }

    /// 断言帧列表中存在指定的插件消息帧。
    pub fn assert_plugin_message_frame(frames: &ReplyFrames, channel: &str, data: &[u8]) {
        assert!(
            Self::plugin_message_frames(frames)
                .iter()
                .any(|(c, d)| c == channel && d.as_slice() == data),
            "missing plugin message frame: channel={channel:?}, data_len={}, frames={}",
            data.len(),
            frames.len()
        );
    }

    /// 断言帧列表中不存在指定通道的插件消息帧。
    pub fn assert_plugin_message_absent(frames: &ReplyFrames, channel: &str) {
        assert!(
            !Self::plugin_message_frames(frames)
                .iter()
                .any(|(c, _)| c == channel),
            "unexpected plugin message frame on channel={channel:?}"
        );
    }

    /// 注册常规（非默认）自定义载荷 hook；同 `(channel, plugin_id)` 重复注册即替换旧 hook，
    /// 并抑制该通道的默认兜底 hook（第三方顶替语义）。
    pub fn register_custom_payload_hook(
        &self,
        channel: &str,
        plugin_id: &str,
        hook: CustomPayloadHook,
    ) -> bool {
        self.register_custom_payload_hook_inner(channel, plugin_id, 0, false, hook)
    }

    /// 注册带优先级的常规自定义载荷 hook（数值越大越先调用，同优先级后注册优先）。
    pub fn register_custom_payload_hook_with_priority(
        &self,
        channel: &str,
        plugin_id: &str,
        priority: i32,
        hook: CustomPayloadHook,
    ) -> bool {
        self.register_custom_payload_hook_inner(channel, plugin_id, priority, false, hook)
    }

    /// 注册默认/兜底自定义载荷 hook：仅当该通道无任何常规 hook 时参与派发。
    /// 供内建 `qexed_brand` 使用，第三方插件注册后自动顶替、注销后自动恢复。
    pub fn register_default_custom_payload_hook(
        &self,
        channel: &str,
        plugin_id: &str,
        hook: CustomPayloadHook,
    ) -> bool {
        self.register_custom_payload_hook_inner(channel, plugin_id, 0, true, hook)
    }

    fn register_custom_payload_hook_inner(
        &self,
        channel: &str,
        plugin_id: &str,
        priority: i32,
        is_default: bool,
        hook: CustomPayloadHook,
    ) -> bool {
        if !is_valid_channel(channel) || plugin_id.is_empty() {
            return false;
        }
        let mut guard = lock_custom_payload_hooks();
        let list = guard
            .entry(self.world_addr())
            .or_default()
            .entry(channel.to_string())
            .or_default();
        if let Some(existing) = list.iter_mut().find(|e| e.plugin_id == plugin_id) {
            existing.priority = priority;
            existing.is_default = is_default;
            existing.seq = next_hook_seq();
            existing.hook = hook;
        } else {
            list.push(CustomPayloadHookEntry {
                plugin_id: plugin_id.to_string(),
                priority,
                seq: next_hook_seq(),
                is_default,
                hook,
            });
        }
        true
    }

    /// 注销指定插件在全部通道上的自定义载荷 hook（禁用/卸载回滚），返回移除条数。
    pub fn unregister_custom_payload_hook(&self, plugin_id: &str) -> usize {
        let mut guard = lock_custom_payload_hooks();
        let Some(map) = guard.get_mut(&self.world_addr()) else {
            return 0;
        };
        let mut removed = 0;
        map.retain(|_, list| {
            let before = list.len();
            list.retain(|entry| entry.plugin_id != plugin_id);
            removed += before - list.len();
            !list.is_empty()
        });
        if map.is_empty() {
            guard.remove(&self.world_addr());
        }
        removed
    }

    /// 注销指定插件在单个通道上的自定义载荷 hook。
    pub fn unregister_custom_payload_hook_on(&self, channel: &str, plugin_id: &str) -> bool {
        let mut guard = lock_custom_payload_hooks();
        let Some(map) = guard.get_mut(&self.world_addr()) else {
            return false;
        };
        let Some(list) = map.get_mut(channel) else {
            return false;
        };
        let before = list.len();
        list.retain(|entry| entry.plugin_id != plugin_id);
        let removed = before != list.len();
        if list.is_empty() {
            map.remove(channel);
        }
        if map.is_empty() {
            guard.remove(&self.world_addr());
        }
        removed
    }

    /// 清空本世界全部自定义载荷 hook。
    pub fn clear_custom_payload_hooks(&self) {
        lock_custom_payload_hooks().remove(&self.world_addr());
    }

    /// 本世界当前已注册的自定义载荷 hook 总数（含默认兜底）。
    pub fn custom_payload_hook_count(&self) -> usize {
        lock_custom_payload_hooks()
            .get(&self.world_addr())
            .map_or(0, |map| map.values().map(Vec::len).sum())
    }

    /// 构造 `minecraft:brand` 出站帧（VarInt 长度前缀 UTF-8 品牌串）。
    pub fn send_brand_payload(&self, brand: &str) -> ReplyFrames {
        self.send_plugin_message(MINECRAFT_BRAND_CHANNEL, &encode_brand_payload(brand))
    }

    /// 提取帧列表中的全部自定义载荷 `(channel, data)`（`plugin_message_frames` 的语义别名）。
    pub fn custom_payload_frames(frames: &ReplyFrames) -> Vec<(String, Vec<u8>)> {
        Self::plugin_message_frames(frames)
    }

    /// 断言帧列表中存在指定的自定义载荷帧。
    pub fn assert_custom_payload_frame(frames: &ReplyFrames, channel: &str, data: &[u8]) {
        Self::assert_plugin_message_frame(frames, channel, data);
    }

    /// 断言帧列表中不存在指定通道的自定义载荷帧。
    pub fn assert_custom_payload_absent(frames: &ReplyFrames, channel: &str) {
        Self::assert_plugin_message_absent(frames, channel);
    }

    /// 按确定性顺序派发入站 `custom_payload` hook：在白名单/内置处理之前执行。
    ///
    /// 返回 `Some(frames)` 表示 hook 已接管并短路（含无出站帧的 `Handled`）；
    /// 返回 `None` 表示所有 hook 均 `Continue`，继续既有白名单/外部桥接路径。
    /// 非法通道名或未知通道安全返回 `None`，绝不 panic。
    pub(super) fn dispatch_custom_payload_hook(
        &self,
        uuid: &Uuid,
        payload: &[u8],
    ) -> Option<ReplyFrames> {
        let (channel, data) = parse_channel(payload)?;
        let entries = ordered_hooks_for(
            &lock_custom_payload_hooks(),
            self.world_addr(),
            &channel,
        );
        if entries.is_empty() {
            return None;
        }
        let ctx = CustomPayloadContext {
            uuid,
            channel: &channel,
            data,
            world: self,
        };
        for entry in entries {
            match (entry.hook)(&ctx) {
                CustomPayloadOutcome::Continue => {}
                CustomPayloadOutcome::Handled => {
                    self.push_inbound_log(uuid, &channel, data);
                    return Some(Vec::new());
                }
                CustomPayloadOutcome::Reply(reply) => {
                    self.push_inbound_log(uuid, &channel, data);
                    return Some(self.send_plugin_message(&channel, &reply));
                }
                CustomPayloadOutcome::Frames(frames) => {
                    self.push_inbound_log(uuid, &channel, data);
                    return Some(frames);
                }
            }
        }
        None
    }

    fn push_inbound_log(&self, uuid: &Uuid, channel: &str, data: &[u8]) {
        let mut states = lock_states();
        let state = states.entry((self.world_addr(), *uuid)).or_default();
        state.inbound_log.push(PluginMessageRecord {
            channel: channel.to_string(),
            data: data.to_vec(),
        });
        if state.inbound_log.len() > MAX_INBOUND_LOG {
            state.inbound_log.remove(0);
        }
    }

    /// 入站 `custom_payload` 的 Velocity/BungeeCord 处理入口。
    ///
    /// 返回 `Some(frames)` 表示通道由本模块接管（`frames` 可为空，代表安全忽略）；
    /// 返回 `None` 表示交由既有 `ExternalBridge` 插件消息路径处理。
    pub(super) fn handle_inbound_plugin_message(
        &self,
        uuid: &Uuid,
        payload: &[u8],
    ) -> Option<ReplyFrames> {
        let (channel, data) = parse_channel(payload)?;
        let config = self.config_with_default();
        if data.len() > config.max_inbound_payload_len {
            return Some(Vec::new());
        }
        let whitelisted = config.channels.contains(&channel);
        if !whitelisted && config.strict_unknown_channels {
            return Some(Vec::new());
        }

        // 记录入站通道（有界），供宿主/测试断言。
        self.push_inbound_log(uuid, &channel, data);

        if !whitelisted {
            // 未知通道：本模块安全忽略，保留既有外部桥接派发（零行为变更）。
            return None;
        }

        match channel.as_str() {
            MINECRAFT_REGISTER_CHANNEL | MINECRAFT_UNREGISTER_CHANNEL => {
                Some(self.handle_channel_registration(uuid, &channel, data))
            }
            MINECRAFT_BRAND_CHANNEL => Some(self.handle_brand(uuid, &config, data)),
            VELOCITY_PLAYER_INFO_CHANNEL => {
                // 登录期 custom_query 已由 qexed_login::velocity 验签并解析；Play 期不重复处理。
                Some(Vec::new())
            }
            BUNGEECORD_CHANNEL | BUNGEECORD_LEGACY_CHANNEL => {
                Some(self.handle_bungeecord_main(uuid, &config, data))
            }
            _ => None,
        }
    }

    fn handle_channel_registration(&self, uuid: &Uuid, channel: &str, data: &[u8]) -> ReplyFrames {
        let mut states = lock_states();
        let state = states.entry((self.world_addr(), *uuid)).or_default();
        for name in data.split(|&b| b == 0) {
            let Ok(name) = std::str::from_utf8(name) else {
                continue;
            };
            if !is_valid_channel(name) {
                continue;
            }
            if channel == MINECRAFT_REGISTER_CHANNEL {
                if state.registered_channels.len() < MAX_REGISTERED_CHANNELS {
                    state.registered_channels.insert(name.to_string());
                }
            } else {
                state.registered_channels.remove(name);
            }
        }
        Vec::new()
    }

    fn handle_brand(&self, uuid: &Uuid, config: &PluginMessageConfig, data: &[u8]) -> ReplyFrames {
        let Some(brand) = parse_brand(data) else {
            return Vec::new();
        };
        lock_states()
            .entry((self.world_addr(), *uuid))
            .or_default()
            .client_brand = Some(brand);
        if config.echo_brand {
            self.send_plugin_message(MINECRAFT_BRAND_CHANNEL, &encode_brand_payload(&config.server_brand))
        } else {
            Vec::new()
        }
    }

    fn handle_bungeecord_main(
        &self,
        uuid: &Uuid,
        config: &PluginMessageConfig,
        data: &[u8],
    ) -> ReplyFrames {
        let mut pos = 0;
        let Some(subchannel) = read_java_utf(data, &mut pos) else {
            return Vec::new();
        };
        match subchannel.as_str() {
            "IP" => {
                let (host, port) = self.player_remote_address(uuid);
                self.send_plugin_message(BUNGEECORD_CHANNEL, &ip_response_payload(&host, port))
            }
            "ServerName" => self.send_plugin_message(
                BUNGEECORD_CHANNEL,
                &server_name_response_payload(&config.server_name),
            ),
            "GetServers" => self.send_plugin_message(
                BUNGEECORD_CHANNEL,
                &get_servers_response_payload(&config.servers),
            ),
            "Connect" => {
                let Some(target) = read_java_utf(data, &mut pos) else {
                    return Vec::new();
                };
                if pos != data.len() || commands::validate_server_name(&target).is_err() {
                    return Vec::new();
                }
                match config.connect_policy {
                    ConnectPolicy::ForwardToProxy => self
                        .send_plugin_message(BUNGEECORD_CHANNEL, &bungeecord_connect_payload(&target)),
                    ConnectPolicy::Unsupported => self.send_plugin_message(
                        BUNGEECORD_CHANNEL,
                        &connect_unsupported_payload(&target),
                    ),
                }
            }
            "Forward" => {
                let Some(target) = read_java_utf(data, &mut pos) else {
                    return Vec::new();
                };
                let Some(channel) = read_java_utf(data, &mut pos) else {
                    return Vec::new();
                };
                let Some(len_bytes) = data.get(pos..pos + 2) else {
                    return Vec::new();
                };
                let len = u16::from_be_bytes([len_bytes[0], len_bytes[1]]) as usize;
                pos += 2;
                let Some(message) = data.get(pos..pos + len) else {
                    return Vec::new();
                };
                if len > MAX_FORWARD_MESSAGE_LEN || !is_valid_channel(&channel) {
                    return Vec::new();
                }
                if pos + len != data.len() || !is_local_target(config, &target) {
                    return Vec::new();
                }
                // 目标为本服 / ALL / ONLINE：按原始字节投递到目标通道，不做二次编码。
                self.send_plugin_message(&channel, message)
            }
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{write_string, write_varint};

    fn test_world() -> std::sync::Arc<PlayWorld> {
        let world = PlayWorld::with_view_radius(CoreSdk::default(), 0);
        world.reset_plugin_message_state();
        world
    }

    fn inbound_frame(id: i32, channel: &str, data: &[u8]) -> BytesMut {
        let mut frame = Vec::new();
        write_varint(&mut frame, id);
        write_string(&mut frame, channel);
        frame.extend_from_slice(data);
        BytesMut::from(&frame[..])
    }

    fn bungee_frame(body: &[u8]) -> BytesMut {
        inbound_frame(SERVERBOUND_PLUGIN_MESSAGE, BUNGEECORD_CHANNEL, body)
    }

    fn bungee_body(parts: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        for part in parts {
            write_java_utf(&mut out, part);
        }
        out
    }

    #[test]
    fn ip_returns_forwarded_real_address_and_port() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1001);
        world.spawn_frames_for(&uuid, "Virtual");
        world.set_player_forwarded_address(&uuid, "203.0.113.7:54321");

        let frames = world.handle_inbound_for(&uuid, &bungee_frame(&bungee_body(&["IP"])));
        PlayWorld::assert_plugin_message_frame(&frames, BUNGEECORD_CHANNEL, &ip_response_payload("203.0.113.7", 54321));
    }

    #[test]
    fn ip_falls_back_to_loopback_when_no_forwarded_address() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1002);
        world.spawn_frames_for(&uuid, "Virtual");

        let frames = world.handle_inbound_for(&uuid, &bungee_frame(&bungee_body(&["IP"])));
        PlayWorld::assert_plugin_message_frame(
            &frames,
            BUNGEECORD_CHANNEL,
            &ip_response_payload("127.0.0.1", 25565),
        );
    }

    #[test]
    fn forward_delivers_raw_bytes_to_local_target() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1003);
        world.spawn_frames_for(&uuid, "Virtual");

        let mut body = bungee_body(&["Forward", "ALL", "demo:channel"]);
        body.extend_from_slice(&7_u16.to_be_bytes());
        body.extend_from_slice(b"\x00\xffhello");
        let frames = world.handle_inbound_for(&uuid, &bungee_frame(&body));
        PlayWorld::assert_plugin_message_frame(&frames, "demo:channel", b"\x00\xffhello");
    }

    #[test]
    fn connect_forward_and_unsupported_policies_never_panic() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1004);
        world.spawn_frames_for(&uuid, "Virtual");

        let frames = world.handle_inbound_for(&uuid, &bungee_frame(&bungee_body(&["Connect", "lobby"])));
        PlayWorld::assert_plugin_message_frame(&frames, BUNGEECORD_CHANNEL, &bungeecord_connect_payload("lobby"));

        world.set_plugin_message_config(PluginMessageConfig {
            connect_policy: ConnectPolicy::Unsupported,
            ..PluginMessageConfig::default()
        });
        let frames = world.handle_inbound_for(&uuid, &bungee_frame(&bungee_body(&["Connect", "lobby"])));
        PlayWorld::assert_plugin_message_frame(
            &frames,
            BUNGEECORD_CHANNEL,
            &connect_unsupported_payload("lobby"),
        );
    }

    #[test]
    fn server_name_get_servers_and_brand_echo() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1005);
        world.spawn_frames_for(&uuid, "Virtual");
        world.set_plugin_message_config(PluginMessageConfig {
            servers: vec!["qexed".to_string(), "lobby".to_string()],
            echo_brand: true,
            ..PluginMessageConfig::default()
        });

        let frames = world.handle_inbound_for(
            &uuid,
            &bungee_frame(&bungee_body(&["ServerName"])),
        );
        PlayWorld::assert_plugin_message_frame(
            &frames,
            BUNGEECORD_CHANNEL,
            &server_name_response_payload("qexed"),
        );

        let frames = world.handle_inbound_for(
            &uuid,
            &bungee_frame(&bungee_body(&["GetServers"])),
        );
        PlayWorld::assert_plugin_message_frame(
            &frames,
            BUNGEECORD_CHANNEL,
            &get_servers_response_payload(&["qexed".to_string(), "lobby".to_string()]),
        );

        let mut brand = Vec::new();
        write_string(&mut brand, "Vanilla");
        let frames = world.handle_inbound_for(
            &uuid,
            &inbound_frame(SERVERBOUND_PLUGIN_MESSAGE, MINECRAFT_BRAND_CHANNEL, &brand),
        );
        assert_eq!(world.player_brand(&uuid).as_deref(), Some("Vanilla"));
        let mut expected = Vec::new();
        write_string(&mut expected, "qexed");
        PlayWorld::assert_plugin_message_frame(&frames, MINECRAFT_BRAND_CHANNEL, &expected);
    }

    #[test]
    fn velocity_player_info_is_noop_in_play_phase() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1006);
        world.spawn_frames_for(&uuid, "Virtual");
        let frames = world.handle_inbound_for(
            &uuid,
            &inbound_frame(SERVERBOUND_PLUGIN_MESSAGE, VELOCITY_PLAYER_INFO_CHANNEL, &[1]),
        );
        assert!(frames.is_empty());
    }

    #[test]
    fn malformed_and_unknown_frames_are_ignored_without_panic() {
        let world = test_world();
        let uuid = Uuid::from_u128(0x1007);
        world.spawn_frames_for(&uuid, "Virtual");

        // 超长通道名、空 payload、截断 Java UTF、截断 Forward、未知通道。
        let long_channel = "x".repeat(MAX_CHANNEL_NAME_LEN + 10);
        let mut cases = vec![
            inbound_frame(SERVERBOUND_PLUGIN_MESSAGE, &long_channel, b"data"),
            inbound_frame(SERVERBOUND_PLUGIN_MESSAGE, BUNGEECORD_CHANNEL, b""),
            bungee_frame(&[0x00, 0x02, b'I']),
        ];
        let mut short_forward = bungee_body(&["Forward", "qexed", "demo:channel"]);
        short_forward.push(0x00);
        short_forward.push(0x10);
        short_forward.extend_from_slice(b"abc");
        cases.push(bungee_frame(&short_forward));
        cases.push(inbound_frame(
            SERVERBOUND_PLUGIN_MESSAGE,
            "unknown:channel",
            b"payload",
        ));
        for frame in cases {
            let _ = world.handle_inbound_for(&uuid, &frame);
        }
        assert_eq!(world.player_brand(&uuid), None);
    }
}
