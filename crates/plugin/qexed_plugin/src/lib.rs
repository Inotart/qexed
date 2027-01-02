//! `qexed_plugin`：插件运行时（T0 静态插件、T1 原生 cdylib、T2 内核态 WASM、钩子聚合、生命周期管理）。
//!
//! 模块：
//! - [`hooks`]：[`HookRegistry`] 聚合多个插件的阶段钩子与包钩子，并实现
//!   `qexed_hand::ConnectionHooks` 接入服务端；在连接生命周期节点发布统一冷事件；
//! - [`loader`]：[`PluginLoader`] 抽象、[`StaticLoader`]（T0 工厂注册 + 内建插件）、
//!   [`WasmLoader`]（T2 内核态 WASM 加载器）、`plugins/*/plugin.toml` 目录发现与错误收集；
//! - [`native`]：[`NativeLoader`]（`runtime = "native"` T1 原生 `cdylib` 插件，
//!   版本化 C ABI v1、不 dlclose 的库缓存、Host API 与注册/回调适配）；
//! - [`manager`]：[`PluginManager`] 串联发现 → 加载 → 依赖拓扑启用 → 钩子注册 → 退出清理。
//!
//! 使用方式（服务端入口）：
//! 1. 构造 [`PluginManager`] 并注册加载器（如 [`StaticLoader`]）；
//! 2. 调用 [`PluginManager::load_all`] / [`PluginManager::load_from_root`]；
//! 3. 将 [`PluginManager::hooks`] 包成 `Arc<dyn ConnectionHooks>` 交给 `Hand::bind_with_hooks`；
//! 4. 退出时调用 [`PluginManager::shutdown`] 逆序禁用/卸载并清理钩子。
//!
//! 插件在 `on_register` 中通过 `ctx.require::<HookRegistry>()` 取得钩子注册表，
//! 并应通过 `ctx.on_cleanup` 注册移除自身钩子的回调，确保禁用/失败时自动回滚。

pub mod hooks;
pub mod loader;
pub mod manager;
pub mod native;

pub use hooks::{HookRegistry, OnlinePlayer};
pub use qexed_login::LoginHooks;
pub use loader::{
    Discovery, LoadFailure, PluginCandidate, PluginLoader, PluginSource, StaticLoader, WasmLoader,
};
pub use manager::{LoadReport, PluginManager};
pub use native::{
    NativeChunkSource, NativeEntityBehavior, NativeLoader, NativePlugin, NativeRemoteService,
    from_native_entity, resolve_library_candidates, to_native_entity,
};
