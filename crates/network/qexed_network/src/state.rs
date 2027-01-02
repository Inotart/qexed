//! 单条连接的共享状态：协议版本、压缩、加密、最大包长。
//!
//! 改造前协议版本、压缩阈值、加密状态、最大包长分别保存在读写两侧各自的对象里，
//! 一侧修改另一侧不可见（例如压缩/加密状态不同步）。[`ConnectionState`] 把这些
//! 每连接状态统一为一份 `Arc` 共享状态：读侧（[`crate::PacketStream`]）与写侧
//! （[`crate::PacketSink`] / [`crate::PacketSend`]）持有同一个 `ConnectionState`
//! 克隆句柄，任意一侧修改配置，另一侧立即看到并使用。

use std::fmt;
use std::sync::atomic::{AtomicI32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};

use aes::Aes128;
use bytes::BytesMut;
use cfb8::{Decryptor, Encryptor, cipher::Array, cipher::KeyIvInit};
use qexed_packet_id_table::Stage;

use crate::error::TcpConnectError;
use crate::hook::PacketHook;
use crate::protocol::{ProtocolVersion, ProtocolVersionError};
use crate::raw_packet_hook::{RawHookOutcome, RawPacketHook, normalize_stages};
use crate::translator::PacketTranslator;

/// 默认最大包长（8 MiB），与改造前读写两侧的默认值一致。
pub const MAX_PACKET_SIZE: usize = 8 * 1024 * 1024;

/// `AtomicI32` 中表示「压缩关闭」的哨兵值；合法阈值始终 `>= 0`。
const COMPRESSION_DISABLED: i32 = -1;

/// AES-128-CFB8 的密钥/IV 长度（旧实现使用 shared_secret 同时作为 key 与 IV）。
const ENCRYPTION_KEY_LENGTH: usize = 16;

/// 构造写侧 AES-128-CFB8 cipher（无 padding，密钥流可跨调用连续推进）。
fn new_encrypter(key: &[u8], iv: &[u8]) -> Encryptor<Aes128> {
    let key: Array<u8, cfb8::cipher::consts::U16> =
        Array::try_from(key).expect("key length validated");
    let iv: Array<u8, cfb8::cipher::consts::U16> =
        Array::try_from(iv).expect("iv length validated");
    Encryptor::<Aes128>::new(&key, &iv)
}

/// 构造读侧 AES-128-CFB8 cipher（无 padding，密钥流可跨调用连续推进）。
fn new_decrypter(key: &[u8], iv: &[u8]) -> Decryptor<Aes128> {
    let key: Array<u8, cfb8::cipher::consts::U16> =
        Array::try_from(key).expect("key length validated");
    let iv: Array<u8, cfb8::cipher::consts::U16> =
        Array::try_from(iv).expect("iv length validated");
    Decryptor::<Aes128>::new(&key, &iv)
}

#[derive(Default)]
struct EncryptionState {
    /// 写侧 cipher（`Mode::Encrypt`）。
    encrypter: Option<Encryptor<Aes128>>,
    /// 读侧 cipher（`Mode::Decrypt`）。
    decrypter: Option<Decryptor<Aes128>>,
}

struct RawHookEntry {
    plugin_id: String,
    hook: Arc<dyn RawPacketHook>,
    /// 注册/配置期声明的阶段集合（已排序去重）；空集合表示任何阶段都不触发。
    stages: Vec<Stage>,
    enabled: bool,
}

struct Inner {
    /// 协议版本共享句柄。允许通过 [`ConnectionState::set_protocol_version`] 替换句柄，
    /// 因此放在 `RwLock` 中；所有共享同一 state 的读写侧每次都读取最新句柄。
    protocol_version: RwLock<ProtocolVersion>,
    /// 当前协议阶段（默认 `Stage::Handshake`），仅用于宿主侧 hook 路由，
    /// 绝不作为每包参数传给插件。
    stage: AtomicU8,
    /// 压缩阈值：`>= 0` 为启用（`Some(threshold)`），`-1` 为关闭（`None`）。
    compression_threshold: AtomicI32,
    /// 最大包长（字节）。
    max_packet_size: AtomicUsize,
    /// 加解密状态。只在同步方法内短暂加锁，绝不在 `.await` 期间持有。
    encryption: Mutex<EncryptionState>,
    /// 可选的包转译插件：由上层在 Configuration 入口安装、进入 Play 时保持、退出时清除。
    /// 只同步短持有 `RwLock` 取出 `Arc`，绝不跨 `.await`。
    translator: RwLock<Option<Arc<dyn PacketTranslator>>>,
    /// 可选的连接级包钩子：面向权威语义帧（translator 之前出站 / 之后入站）。
    /// 默认 `None`，零行为变化。
    hook: RwLock<Option<Arc<dyn PacketHook>>>,
    /// 按注册顺序排列的原始字节 hook 链；默认空，零行为变化。
    /// 每次帧分发先按当前 `stage` 与 `enabled` 过滤出快照，再在锁外依次调用。
    raw_hooks: RwLock<Vec<RawHookEntry>>,
}

/// 单条连接的共享状态。
///
/// 内部是 `Arc<Inner>`，clone 出的句柄指向同一份连接状态。将同一个 state 交给
/// [`crate::PacketSink`] / [`crate::PacketSend`] 与 [`crate::PacketStream`] 后，
/// 任意一侧修改配置，另一侧立即看到并使用；阶段间移交只需传递 state
/// （或带 state 的连接对象），无需两侧分别 set。
///
/// 默认值：协议版本为服务端默认（`779`），压缩关闭，加密关闭，
/// 最大包长 [`MAX_PACKET_SIZE`]（8 MiB）。
///
/// `ConnectionState` 满足 `Send + Sync + Clone`，可在多任务/多线程间安全共享。
#[derive(Clone)]
pub struct ConnectionState {
    inner: Arc<Inner>,
}

// `ConnectionState` 需要 Send + Sync；`Inner` 中的 `ProtocolVersion`、原子变量、
// `Mutex<EncryptionState>`（`Encryptor`/`Decryptor` 为 Send + Sync）以及
// `RwLock<Option<Arc<dyn PacketTranslator>>>`（trait 要求 Send + Sync）均满足。
const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ConnectionState>();
};

impl ConnectionState {
    /// 使用指定协议版本创建新的独立连接状态。
    ///
    /// - 正数：固定协议版本；
    /// - `-1`：代理模式（[`crate::PROXY_PROTOCOL_VERSION`]），后续通信版本取客户端
    ///   handshake 中声明的值；
    /// - 其他非正值：不会在此处报错，而是在 `effective_protocol` /
    ///   `accept_client_protocol` 使用时以 [`ProtocolVersionError::Invalid`] 暴露
    ///   （与 [`ProtocolVersion::new`] 一致）。
    ///
    /// 压缩、加密默认关闭，最大包长为 [`MAX_PACKET_SIZE`]。
    pub fn new(protocol_version: i32) -> Self {
        Self::from_protocol_version(ProtocolVersion::new(protocol_version))
    }

    /// 复用已有的 [`ProtocolVersion`] 共享句柄创建连接状态。
    ///
    /// 外部持有该 handle 的代码与共享此 state 的读写两侧看到同一份协议版本。
    pub fn from_protocol_version(version: ProtocolVersion) -> Self {
        Self {
            inner: Arc::new(Inner {
                protocol_version: RwLock::new(version),
                stage: AtomicU8::new(Stage::Handshake as u8),
                compression_threshold: AtomicI32::new(COMPRESSION_DISABLED),
                max_packet_size: AtomicUsize::new(MAX_PACKET_SIZE),
                encryption: Mutex::new(EncryptionState::default()),
                translator: RwLock::new(None),
                hook: RwLock::new(None),
                raw_hooks: RwLock::new(Vec::new()),
            }),
        }
    }

    /// 服务端默认状态：协议版本 `779`（`26.4.1`），压缩/加密关闭，
    /// 最大包长 [`MAX_PACKET_SIZE`]。
    pub fn server_default() -> Self {
        Self::from_protocol_version(ProtocolVersion::server_default())
    }

    /// 代理模式状态：协议版本 `-1`，等待客户端 handshake 解析。
    pub fn proxy() -> Self {
        Self::from_protocol_version(ProtocolVersion::proxy())
    }

    // ---------------- protocol version ----------------

    /// 返回与当前 state 共享同一句柄的协议版本 handle。
    ///
    /// 通过该 handle 调用 [`ProtocolVersion::accept_client`] / [`ProtocolVersion::set`]
    /// 会直接更新 state 中生效的协议版本。
    pub fn protocol_version(&self) -> ProtocolVersion {
        let guard = self
            .inner
            .protocol_version
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        (*guard).clone()
    }

    /// 替换 state 中的协议版本 handle（例如上层把已有的共享 handle 注入连接）。
    ///
    /// 共享同一 state 的读写两侧之后都会使用新 handle；此前已 clone 出去的旧
    /// handle 不再影响 state。若只想修改版本号而保持当前 handle 不变，请使用
    /// [`Self::protocol_version`]`().set(..)`。
    pub fn set_protocol_version(&self, version: ProtocolVersion) {
        let mut guard = self
            .inner
            .protocol_version
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = version;
    }

    /// 直接设置当前共享 handle 的协议版本值（所有持有者立即可见）。
    pub fn set_protocol(&self, protocol: i32) {
        self.protocol_version().set(protocol);
    }

    /// 接受客户端在 handshake 中声明的协议版本（见 [`ProtocolVersion::accept_client`]）。
    ///
    /// 若当前为代理模式（`-1`），共享状态会被更新为 `client`，读写两侧立即生效。
    pub fn accept_client_protocol(&self, client: i32) -> Result<i32, ProtocolVersionError> {
        self.protocol_version().accept_client(client)
    }

    /// 当前有效协议号；代理模式未解析时返回错误。
    pub fn effective_protocol(&self) -> Result<u32, ProtocolVersionError> {
        self.protocol_version().effective_protocol()
    }

    // ---------------- connection stage (host-side hook routing only) ----------------

    /// 当前协议阶段，默认 [`Stage::Handshake`]。
    ///
    /// 该阶段只用于宿主侧的原始字节 hook 路由，不参与协议号计算，
    /// 也**不会**传给任何 hook 回调。
    pub fn stage(&self) -> Stage {
        stage_from_u8(self.inner.stage.load(Ordering::SeqCst))
    }

    /// 切换当前协议阶段（例如 Configuration → Play）。
    ///
    /// 切换后**下一帧**的 hook 路由立即按新阶段生效；已分发中的帧快照不受影响。
    pub fn set_stage(&self, stage: Stage) {
        self.inner.stage.store(stage as u8, Ordering::SeqCst);
    }

    // ---------------- compression ----------------

    /// 当前压缩阈值；`None` 表示压缩关闭。
    pub fn compression_threshold(&self) -> Option<i32> {
        let threshold = self.inner.compression_threshold.load(Ordering::SeqCst);
        (threshold >= 0).then_some(threshold)
    }

    /// 设置压缩阈值并开启压缩；`threshold < 0` 等价于关闭压缩。
    pub fn set_compression_threshold(&self, threshold: i32) {
        let stored = if threshold >= 0 {
            threshold
        } else {
            COMPRESSION_DISABLED
        };
        self.inner
            .compression_threshold
            .store(stored, Ordering::SeqCst);
    }

    /// 开启/关闭压缩。开启时阈值为 `0`（与旧实现 `enabled.then_some(0)` 一致）。
    pub fn set_compression(&self, enabled: bool) {
        if enabled {
            self.set_compression_threshold(0);
        } else {
            self.disable_compression();
        }
    }

    /// 关闭压缩（阈值置为 `None`）。
    pub fn disable_compression(&self) {
        self.inner
            .compression_threshold
            .store(COMPRESSION_DISABLED, Ordering::SeqCst);
    }

    /// 当前是否开启压缩。
    pub fn is_compression_enabled(&self) -> bool {
        self.inner.compression_threshold.load(Ordering::SeqCst) >= 0
    }

    // ---------------- max packet size ----------------

    /// 当前最大包长（字节）。
    pub fn max_packet_size(&self) -> usize {
        self.inner.max_packet_size.load(Ordering::SeqCst)
    }

    /// 设置最大包长（读写两侧统一生效）。
    pub fn set_max_packet_size(&self, max_packet_size: usize) {
        self.inner
            .max_packet_size
            .store(max_packet_size, Ordering::SeqCst);
    }

    // ---------------- optional packet translator ----------------

    /// 返回当前注册的包转译插件（未注册时为 `None`）。
    pub fn translator(&self) -> Option<Arc<dyn PacketTranslator>> {
        let guard = self
            .inner
            .translator
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.clone()
    }

    /// 安装或替换包转译插件（`None` 等价于 [`Self::clear_translator`]）。
    ///
    /// 共享同一 `ConnectionState` 的读写两侧立即可见；锁仅在此同步调用内短暂持有。
    pub fn set_translator(&self, translator: Option<Arc<dyn PacketTranslator>>) {
        let mut guard = self
            .inner
            .translator
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = translator;
    }

    /// 清除包转译插件（恢复默认直通行为）。
    pub fn clear_translator(&self) {
        self.set_translator(None);
    }

    // ---------------- optional packet hook ----------------

    /// 返回当前注册的连接级包钩子（未注册时为 `None`）。
    pub fn packet_hook(&self) -> Option<Arc<dyn PacketHook>> {
        let guard = self
            .inner
            .hook
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.clone()
    }

    /// 安装或替换连接级包钩子（`None` 等价于 [`Self::clear_packet_hook`]）。
    ///
    /// 共享同一 `ConnectionState` 的读写两侧立即可见；锁仅在此同步调用内短暂持有。
    pub fn set_packet_hook(&self, hook: Option<Arc<dyn PacketHook>>) {
        let mut guard = self
            .inner
            .hook
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *guard = hook;
    }

    /// 清除连接级包钩子（恢复默认直通行为）。
    pub fn clear_packet_hook(&self) {
        self.set_packet_hook(None);
    }

    // ---------------- optional raw packet hooks (byte frame, stage-routed) ----------------
    //
    // 阶段在注册/配置期声明；回调签名始终只有 `&mut Vec<u8>`，零状态参数。
    // 所有变更都在「下一帧」分发时生效（帧分发前取一次快照，锁外调用），
    // 因此运行时重载不会死锁，也不会撕裂当前帧。

    /// 注册或替换一个原始字节 hook，并声明其生效阶段集合。
    ///
    /// - `plugin_id`：插件标识，重复注册会替换同 ID 的旧 hook（保持在链中的位置）；
    /// - `stages`：生效阶段集合，传 [`Stage::ALL`] 表示全阶段；
    ///   空切片表示该 hook 不在任何阶段触发；
    /// - 回调按注册顺序依次接收**同一个**宿主独占可写 `&mut Vec<u8>`，
    ///   原地改写路径下指针与容量不变；任一 hook 返回 `Drop` 则立即停止后续 hook。
    ///
    /// 插件通过核心配置事件收到 `stages` 配置后调用本 API；阶段、方向、协议号、
    /// 包名、会话等信息不会进入每包回调参数。注册后下一帧立即生效。
    pub fn set_raw_packet_hook(
        &self,
        plugin_id: impl Into<String>,
        hook: Arc<dyn RawPacketHook>,
        stages: &[Stage],
    ) {
        let plugin_id = plugin_id.into();
        let stages = normalize_stages(stages);
        let mut guard = self
            .inner
            .raw_hooks
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = guard.iter_mut().find(|entry| entry.plugin_id == plugin_id) {
            entry.hook = hook;
            entry.stages = stages;
            entry.enabled = true;
        } else {
            guard.push(RawHookEntry {
                plugin_id,
                hook,
                stages,
                enabled: true,
            });
        }
    }

    /// 运行时调整已注册 hook 的生效阶段集合；返回是否存在该 `plugin_id`。
    ///
    /// 下一帧立即生效，无需重建连接或重新注册回调。
    pub fn set_raw_packet_hook_stages(&self, plugin_id: &str, stages: &[Stage]) -> bool {
        let stages = normalize_stages(stages);
        let mut guard = self
            .inner
            .raw_hooks
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = guard.iter_mut().find(|entry| entry.plugin_id == plugin_id) {
            entry.stages = stages;
            true
        } else {
            false
        }
    }

    /// 启用已注册 hook（不修改其阶段集合）；返回是否存在该 `plugin_id`。
    /// 下一帧立即生效。
    pub fn enable_raw_packet_hook(&self, plugin_id: &str) -> bool {
        let mut guard = self
            .inner
            .raw_hooks
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = guard.iter_mut().find(|entry| entry.plugin_id == plugin_id) {
            entry.enabled = true;
            true
        } else {
            false
        }
    }

    /// 禁用已注册 hook（保留登记项与阶段集合）；返回是否存在该 `plugin_id`。
    /// 下一帧立即停止触发，可通过 [`Self::enable_raw_packet_hook`] 恢复。
    pub fn disable_raw_packet_hook(&self, plugin_id: &str) -> bool {
        let mut guard = self
            .inner
            .raw_hooks
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(entry) = guard.iter_mut().find(|entry| entry.plugin_id == plugin_id) {
            entry.enabled = false;
            true
        } else {
            false
        }
    }

    /// 移除指定 `plugin_id` 的原始字节 hook；返回此前是否登记过。
    pub fn clear_raw_packet_hook(&self, plugin_id: &str) -> bool {
        let mut guard = self
            .inner
            .raw_hooks
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let before = guard.len();
        guard.retain(|entry| entry.plugin_id != plugin_id);
        guard.len() != before
    }

    /// 清除全部原始字节 hook（回滚到默认零行为变化）。
    pub fn clear_raw_packet_hooks(&self) {
        self.inner
            .raw_hooks
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// 查询指定 `plugin_id` 的 hook 实例。
    pub fn raw_packet_hook(&self, plugin_id: &str) -> Option<Arc<dyn RawPacketHook>> {
        let guard = self
            .inner
            .raw_hooks
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .iter()
            .find(|entry| entry.plugin_id == plugin_id)
            .map(|entry| entry.hook.clone())
    }

    /// 查询指定 `plugin_id` 声明的生效阶段集合（已排序去重）。
    pub fn raw_packet_hook_stages(&self, plugin_id: &str) -> Option<Vec<Stage>> {
        let guard = self
            .inner
            .raw_hooks
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .iter()
            .find(|entry| entry.plugin_id == plugin_id)
            .map(|entry| entry.stages.clone())
    }

    /// 查询指定 `plugin_id` 是否处于启用状态。
    pub fn raw_packet_hook_enabled(&self, plugin_id: &str) -> Option<bool> {
        let guard = self
            .inner
            .raw_hooks
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .iter()
            .find(|entry| entry.plugin_id == plugin_id)
            .map(|entry| entry.enabled)
    }

    /// 已登记的原始字节 hook 数量（含禁用项）。
    pub fn raw_packet_hook_count(&self) -> usize {
        self.inner
            .raw_hooks
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// 当前阶段是否存在需要调用的原始字节 hook。
    ///
    /// 默认无 hook 时仅一次空 Vec 判断，不做分配、不拷贝帧字节。
    pub fn has_active_raw_packet_hooks(&self) -> bool {
        let guard = self
            .inner
            .raw_hooks
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        if guard.is_empty() {
            return false;
        }
        let stage = self.stage();
        guard
            .iter()
            .any(|entry| entry.enabled && entry.stages.contains(&stage))
    }

    /// 按当前阶段与注册顺序执行原始字节 hook 链；返回 `Ok(false)` 表示丢帧。
    ///
    /// 所有 hook 共享同一个 `buf`：原地改写零拷贝，指针/容量不变；
    /// 扩容由 hook 自身（`Vec::reserve`）或 [`crate::CAbiRawPacketHook`] 的两段式兜底完成。
    /// 只在同步帧路径调用，锁在调用前释放。
    pub(crate) fn run_raw_packet_hooks(&self, buf: &mut Vec<u8>) -> Result<bool, TcpConnectError> {
        let hooks: Vec<Arc<dyn RawPacketHook>> = {
            let guard = self
                .inner
                .raw_hooks
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            if guard.is_empty() {
                return Ok(true);
            }
            let stage = self.stage();
            guard
                .iter()
                .filter(|entry| entry.enabled && entry.stages.contains(&stage))
                .map(|entry| entry.hook.clone())
                .collect()
        };

        for hook in hooks {
            match hook.on_raw_packet(buf) {
                RawHookOutcome::Keep | RawHookOutcome::Modified => {}
                RawHookOutcome::Drop => return Ok(false),
                RawHookOutcome::Error(err) => return Err(err.into()),
            }
        }
        Ok(true)
    }

    /// 写侧出站转译钩子入口（压缩与加密之前）；`Ok(None)` 表示跳过该帧。
    ///
    /// 顺序：`PacketHook::on_outbound`（权威语义）→ `PacketTranslator::translate_outbound`（版本转译）。
    pub(crate) fn translate_outbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, TcpConnectError> {
        let Some(frame) = self.hook_outbound(frame)? else {
            return Ok(None);
        };
        match self.translator() {
            Some(translator) => translator
                .translate_outbound(frame)
                .map_err(|err| TcpConnectError::Translation(err.to_string())),
            None => Ok(Some(frame)),
        }
    }

    /// 读侧入站转译钩子入口（解密与解压之后）；`Ok(None)` 表示跳过该帧。
    ///
    /// 顺序：`PacketTranslator::translate_inbound`（版本转译）→ `PacketHook::on_inbound`（权威语义）。
    pub(crate) fn translate_inbound(
        &self,
        frame: BytesMut,
    ) -> Result<Option<BytesMut>, TcpConnectError> {
        let frame = match self.translator() {
            Some(translator) => translator
                .translate_inbound(frame)
                .map_err(|err| TcpConnectError::Translation(err.to_string()))?,
            None => Some(frame),
        };
        let Some(frame) = frame else {
            return Ok(None);
        };
        self.hook_inbound(frame)
    }

    fn hook_outbound(&self, frame: BytesMut) -> Result<Option<BytesMut>, TcpConnectError> {
        match self.packet_hook() {
            Some(hook) => hook
                .on_outbound(frame)
                .map_err(|err| TcpConnectError::Translation(err.to_string())),
            None => Ok(Some(frame)),
        }
    }

    fn hook_inbound(&self, frame: BytesMut) -> Result<Option<BytesMut>, TcpConnectError> {
        match self.packet_hook() {
            Some(hook) => hook
                .on_inbound(frame)
                .map_err(|err| TcpConnectError::Translation(err.to_string())),
            None => Ok(Some(frame)),
        }
    }

    // ---------------- encryption ----------------

    /// 启用连接加密（AES-128-CFB8）。
    ///
    /// 读写共享同一连接：`shared_secret`（长度必须为 16 字节，旧实现同时作为
    /// key 与 IV）会同时初始化写侧 encrypter 与读侧 decrypter（两个独立的 cipher
    /// 状态，初始密钥流一致）。
    ///
    /// **幂等**：若加密已启用（无论是通过本方法还是
    /// [`Self::enable_encryption_directional`] 启用），直接返回 `Ok(())` 且不重置
    /// cipher 状态，避免「packets.enable + sink.enable」式重复调用破坏已推进的
    /// 密钥流。密钥长度校验沿用旧行为：非法长度始终返回
    /// [`TcpConnectError::InvalidEncryptionKeyLength`]，且不改变现有加密状态。
    /// 如需更换密钥，请使用 [`Self::enable_encryption_directional`]（覆盖语义）
    /// 或先调用 [`Self::disable_encryption`]。
    pub fn enable_encryption(&self, shared_secret: &[u8]) -> Result<(), TcpConnectError> {
        if shared_secret.len() != ENCRYPTION_KEY_LENGTH {
            return Err(TcpConnectError::InvalidEncryptionKeyLength {
                length: shared_secret.len(),
            });
        }

        // 已启用则保持幂等，不重建 cipher（不重置已推进的密钥流）。
        if self.lock_encryption().is_enabled() {
            return Ok(());
        }

        let encrypter = new_encrypter(shared_secret, shared_secret);
        let decrypter = new_decrypter(shared_secret, shared_secret);

        // 再次在锁内确认，保证并发重复调用时只有第一份 cipher 被安装。
        let mut guard = self.lock_encryption();
        if guard.is_enabled() {
            return Ok(());
        }
        guard.encrypter = Some(encrypter);
        guard.decrypter = Some(decrypter);
        Ok(())
    }

    /// 启用分方向加密（AES-128-CFB8，26.4+ 的 X25519/HKDF 会话密钥）。
    ///
    /// - `outbound_key` / `outbound_iv`：写侧 encrypter（本端发出的数据）的 AES-128
    ///   密钥与初始向量；
    /// - `inbound_key` / `inbound_iv`：读侧 decrypter（本端收到的数据）的 AES-128
    ///   密钥与初始向量。
    ///
    /// 四个参数都必须是 16 字节；任一长度非法返回
    /// [`TcpConnectError::InvalidEncryptionKeyLength`]（`length` 为第一个非法参数的
    /// 长度），且不改变现有加密状态。
    ///
    /// **覆盖语义**：与旧 [`Self::enable_encryption`] 的幂等语义不同，本方法每次
    /// 调用都会用新参数**重新安装**两个方向的 cipher（重置各自已推进的密钥流），
    /// 用于安装/更换新会话密钥。两个方向互相独立：只更换 outbound key/iv 不会影响
    /// 后续 inbound 解密结果，反之亦然。若此前通过 [`Self::enable_encryption`]
    /// 启用了加密，也会被本方法整体替换为分方向密钥。需要回到未加密状态请调用
    /// [`Self::disable_encryption`]。
    pub fn enable_encryption_directional(
        &self,
        outbound_key: &[u8],
        outbound_iv: &[u8],
        inbound_key: &[u8],
        inbound_iv: &[u8],
    ) -> Result<(), TcpConnectError> {
        for part in [outbound_key, outbound_iv, inbound_key, inbound_iv] {
            if part.len() != ENCRYPTION_KEY_LENGTH {
                return Err(TcpConnectError::InvalidEncryptionKeyLength {
                    length: part.len(),
                });
            }
        }

        let encrypter = new_encrypter(outbound_key, outbound_iv);
        let decrypter = new_decrypter(inbound_key, inbound_iv);

        // 两个 cipher 都在锁外构造完成后在锁内一次性替换，读侧不会观察到只更新了
        // 一半的状态；锁只在本次同步调用期间持有，不跨 await。
        let mut guard = self.lock_encryption();
        guard.encrypter = Some(encrypter);
        guard.decrypter = Some(decrypter);
        Ok(())
    }

    /// [`Self::enable_encryption`] 的兼容别名。
    ///
    /// 改造前 `PacketSink::set_encryption` / `PacketStream::set_encryption` 就是
    /// `enable_encryption` 的别名，没有独立的方向语义；统一到共享状态后同样
    /// 同时启用读、写两侧并保持幂等。
    pub fn set_encryption(&self, shared_secret: &[u8]) -> Result<(), TcpConnectError> {
        self.enable_encryption(shared_secret)
    }

    /// 关闭加密：同时清除写侧 encrypter 与读侧 decrypter。
    pub fn disable_encryption(&self) {
        let mut guard = self.lock_encryption();
        guard.encrypter = None;
        guard.decrypter = None;
    }

    /// 当前是否启用加密（读、写任一侧处于加密状态即视为启用；正常使用时两侧
    /// 总是同时启用/关闭）。
    pub fn is_encryption_enabled(&self) -> bool {
        self.lock_encryption().is_enabled()
    }

    fn lock_encryption(&self) -> MutexGuard<'_, EncryptionState> {
        self.inner
            .encryption
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// 加密待发送数据。返回 `Ok(None)` 表示加密未启用（调用方原样发送）；
    /// 返回 `Ok(Some(bytes))` 表示已使用写侧 cipher 加密。
    ///
    /// 锁只在本次同步调用期间持有，返回前释放。
    pub(crate) fn encrypt_outgoing(&self, data: &[u8]) -> Result<Option<Vec<u8>>, TcpConnectError> {
        let mut guard = self.lock_encryption();
        let Some(encrypter) = guard.encrypter.as_mut() else {
            return Ok(None);
        };

        let mut encrypted = data.to_vec();
        encrypter.encrypt(&mut encrypted);
        Ok(Some(encrypted))
    }

    /// 解密收到的数据。返回 `Ok(None)` 表示加密未启用（调用方原样使用）；
    /// 返回 `Ok(Some(bytes))` 表示已使用读侧 cipher 解密。
    ///
    /// 锁只在本次同步调用期间持有，返回前释放。
    pub(crate) fn decrypt_incoming(&self, data: &[u8]) -> Result<Option<Vec<u8>>, TcpConnectError> {
        let mut guard = self.lock_encryption();
        let Some(decrypter) = guard.decrypter.as_mut() else {
            return Ok(None);
        };

        let mut decrypted = data.to_vec();
        decrypter.decrypt(&mut decrypted);
        Ok(Some(decrypted))
    }
}

impl EncryptionState {
    fn is_enabled(&self) -> bool {
        self.encrypter.is_some() || self.decrypter.is_some()
    }
}

impl Default for ConnectionState {
    fn default() -> Self {
        Self::server_default()
    }
}

impl fmt::Debug for ConnectionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionState")
            .field("stage", &self.stage())
            .field("protocol_version", &self.protocol_version().get())
            .field("compression_threshold", &self.compression_threshold())
            .field("max_packet_size", &self.max_packet_size())
            .field("encryption_enabled", &self.is_encryption_enabled())
            .field("translator", &self.translator().is_some())
            .field("packet_hook", &self.packet_hook().is_some())
            .field("raw_packet_hooks", &self.raw_packet_hook_count())
            .finish()
    }
}

fn stage_from_u8(raw: u8) -> Stage {
    match raw {
        0 => Stage::Handshake,
        1 => Stage::Status,
        2 => Stage::Login,
        3 => Stage::Configuration,
        _ => Stage::Play,
    }
}
