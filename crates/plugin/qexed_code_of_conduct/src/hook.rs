//! 可顶替的准则判定钩子（默认兜底，第三方注册短路顶替，卸载自动恢复）。
//!
//! - 默认 [`DefaultCodeOfConductHook`] 返回 `None`，交由 [`crate::runtime::CodeOfConductRuntime`]
//!   的内置判定（配置开关 + 内容选择 + 版本比对 + 状态机）；
//! - 第三方插件通过 [`CodeOfConductHooks::register`] 用自身 [`PluginId`] 注册钩子，
//!   `decide` / `on_response` 返回 `Some(outcome)` 即短路顶替内置判定；
//! - 卸载时调用 [`CodeOfConductHooks::remove_plugin`]，或保存 [`HookLease`] 让其 `Drop`
//!   自动移除，默认判定随即恢复。

use std::sync::{Arc, RwLock};

use qexed_kernel::PluginId;
use uuid::Uuid;

use crate::conduct::ContentVersion;

/// 玩家对准则的响应：`Acknowledge` 来自 779 `minecraft:accept_code_of_conduct`，
/// `Disconnect` 来自客户端主动断开（或 Configuration 阶段未完成确认即试图进入 Play）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerResponse {
    /// 点击 `Acknowledge` 并发送 `ServerboundAcceptCodeOfConductPacket`。
    Acknowledge,
    /// 点击 `Disconnect` 或关闭连接。
    Disconnect,
}

/// 传给钩子的判定请求上下文。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeOfConductRequest<'a> {
    /// 玩家 UUID。
    pub player: Uuid,
    /// 客户端语言（已归一化，缺失为 `en_us`）。
    pub locale: &'a str,
    /// `enable-code-of-conduct` 与有效内容是否均已就绪。
    pub enabled: bool,
    /// 该玩家已接受的版本；`None` 表示首次加入。
    pub accepted_version: Option<ContentVersion>,
}

/// 钩子给出的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookOutcome {
    /// 放行 Configuration → Play，不显示准则。
    Allow,
    /// 发送 `ClientboundCodeOfConductPacket` 正文并等待 `Acknowledge`。
    Show(String),
    /// 拒绝连接（未接受或 `Disconnect`）。
    Deny,
}

/// 准则钩子契约；返回 `None` 表示不接管，继续默认链路。
pub trait CodeOfConductHook: Send + Sync {
    /// 在决定是否显示准则时调用。
    fn decide(&self, _req: &CodeOfConductRequest<'_>) -> Option<HookOutcome> {
        None
    }

    /// 在收到 `Acknowledge` / `Disconnect` 时调用。
    fn on_response(&self, _player: Uuid, _response: PlayerResponse) -> Option<HookOutcome> {
        None
    }
}

/// 默认兜底钩子：始终不接管。
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultCodeOfConductHook;

impl CodeOfConductHook for DefaultCodeOfConductHook {
    fn decide(&self, _req: &CodeOfConductRequest<'_>) -> Option<HookOutcome> {
        None
    }

    fn on_response(&self, _player: Uuid, _response: PlayerResponse) -> Option<HookOutcome> {
        None
    }
}

/// 闭包适配钩子。
pub struct FnCodeOfConductHook<F>(pub F);

impl<F> CodeOfConductHook for FnCodeOfConductHook<F>
where
    F: Fn(&CodeOfConductRequest<'_>) -> Option<HookOutcome> + Send + Sync,
{
    fn decide(&self, req: &CodeOfConductRequest<'_>) -> Option<HookOutcome> {
        (self.0)(req)
    }
}

#[derive(Clone)]
struct Registration {
    plugin: PluginId,
    priority: i32,
    seq: u64,
    hook: Arc<dyn CodeOfConductHook>,
}

struct HooksInner {
    default_owner: Option<PluginId>,
    default_hook: Arc<dyn CodeOfConductHook>,
    overrides: Vec<Registration>,
    next_seq: u64,
}

/// 多插件准则钩子聚合表（`Clone` 共享内部状态）。
#[derive(Clone)]
pub struct CodeOfConductHooks {
    inner: Arc<RwLock<HooksInner>>,
}

impl Default for CodeOfConductHooks {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for CodeOfConductHooks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.inner.read().unwrap_or_else(|err| err.into_inner());
        f.debug_struct("CodeOfConductHooks")
            .field("default_owner", &inner.default_owner)
            .field("overrides", &inner.overrides.len())
            .finish()
    }
}

impl CodeOfConductHooks {
    /// 创建仅含默认兜底的钩子表。
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(HooksInner {
                default_owner: None,
                default_hook: Arc::new(DefaultCodeOfConductHook),
                overrides: Vec::new(),
                next_seq: 1,
            })),
        }
    }

    /// 注册默认兜底钩子（本插件使用；同一插件卸载时恢复 [`DefaultCodeOfConductHook`]）。
    pub fn register_default(&self, plugin: impl Into<PluginId>, hook: Arc<dyn CodeOfConductHook>) {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        inner.default_owner = Some(plugin.into());
        inner.default_hook = hook;
    }

    /// 注册第三方顶替钩子；同插件重复注册覆盖旧条目。优先级大者先调用，同优先级后注册者先调用。
    pub fn register(
        &self,
        plugin: impl Into<PluginId>,
        priority: i32,
        hook: Arc<dyn CodeOfConductHook>,
    ) -> HookLease {
        let plugin = plugin.into();
        {
            let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
            inner.overrides.retain(|entry| entry.plugin != plugin);
            let seq = inner.next_seq;
            inner.next_seq = inner.next_seq.wrapping_add(1);
            inner.overrides.push(Registration {
                plugin: plugin.clone(),
                priority,
                seq,
                hook,
            });
        }
        HookLease::new(self.clone(), plugin)
    }

    /// 移除某插件的全部准则钩子，恢复兜底；返回被移除的条目数。
    pub fn remove_plugin(&self, plugin: &PluginId) -> usize {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        let before = inner.overrides.len();
        inner.overrides.retain(|entry| &entry.plugin != plugin);
        let mut removed = before - inner.overrides.len();
        if inner.default_owner.as_ref() == Some(plugin) {
            inner.default_owner = None;
            inner.default_hook = Arc::new(DefaultCodeOfConductHook);
            removed += 1;
        }
        removed
    }

    /// 清空全部覆盖与默认钩子。
    pub fn clear(&self) {
        let mut inner = self.inner.write().unwrap_or_else(|err| err.into_inner());
        inner.overrides.clear();
        inner.default_owner = None;
        inner.default_hook = Arc::new(DefaultCodeOfConductHook);
    }

    /// 当前注册的覆盖钩子数量。
    #[must_use]
    pub fn override_count(&self) -> usize {
        self.inner
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .overrides
            .len()
    }

    /// 当前最高优先级覆盖钩子的归属插件（用于验证顶替/恢复）。
    #[must_use]
    pub fn active_override(&self) -> Option<PluginId> {
        let inner = self.inner.read().unwrap_or_else(|err| err.into_inner());
        Self::sorted_overrides(&inner.overrides)
            .first()
            .map(|entry| entry.plugin.clone())
    }

    fn sorted_overrides(overrides: &[Registration]) -> Vec<&Registration> {
        let mut entries: Vec<&Registration> = overrides.iter().collect();
        entries.sort_by(|a, b| b.priority.cmp(&a.priority).then(b.seq.cmp(&a.seq)));
        entries
    }

    /// 按优先级依次询问覆盖钩子，最后询问默认兜底；全部返回 `None` 时返回 `None`。
    #[must_use]
    pub fn decide(&self, req: &CodeOfConductRequest<'_>) -> Option<HookOutcome> {
        let (overrides, default_hook) = {
            let inner = self.inner.read().unwrap_or_else(|err| err.into_inner());
            (inner.overrides.clone(), inner.default_hook.clone())
        };
        for entry in Self::sorted_overrides(&overrides) {
            if let Some(outcome) = entry.hook.decide(req) {
                return Some(outcome);
            }
        }
        default_hook.decide(req)
    }

    /// 按优先级依次询问覆盖钩子的响应处理。
    #[must_use]
    pub fn on_response(&self, player: Uuid, response: PlayerResponse) -> Option<HookOutcome> {
        let (overrides, default_hook) = {
            let inner = self.inner.read().unwrap_or_else(|err| err.into_inner());
            (inner.overrides.clone(), inner.default_hook.clone())
        };
        for entry in Self::sorted_overrides(&overrides) {
            if let Some(outcome) = entry.hook.on_response(player, response) {
                return Some(outcome);
            }
        }
        default_hook.on_response(player, response)
    }
}

/// 钩子生命周期租约：持有者卸载/丢弃时自动恢复默认判定。
pub struct HookLease {
    registry: CodeOfConductHooks,
    plugin: PluginId,
}

impl HookLease {
    fn new(registry: CodeOfConductHooks, plugin: PluginId) -> Self {
        Self { registry, plugin }
    }

    /// 提前释放租约并恢复默认判定；返回是否被清理。
    pub fn release(self) -> bool {
        self.registry.remove_plugin(&self.plugin) > 0
    }
}

impl Drop for HookLease {
    fn drop(&mut self) {
        self.registry.remove_plugin(&self.plugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hook_returns_none() {
        let req = CodeOfConductRequest {
            player: Uuid::nil(),
            locale: "en_us",
            enabled: true,
            accepted_version: None,
        };
        assert_eq!(DefaultCodeOfConductHook.decide(&req), None);
        let hooks = CodeOfConductHooks::new();
        assert_eq!(hooks.decide(&req), None);
        assert_eq!(hooks.on_response(Uuid::nil(), PlayerResponse::Acknowledge), None);
    }
}
