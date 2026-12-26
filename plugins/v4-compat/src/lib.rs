//! v4 WASM 插件运行时兼容层：将 v4 的 wasmtime 宿主、42 类事件派发、
//! 40+ 宿主 API、经济/结构化存储/随机池/HTTP/本地化完整迁到 r1。
//!
//! `plugins` 模块直接沿用 v4 `crates/qexed/src/plugins.rs` 与 `plugins/*` 的
//! ABI，使 `plugins/v4/target/wasm32-unknown-unknown/release/*.wasm` 29 个插件
//! 无需重编译即可在 r1 加载。

pub mod bridge;
pub mod config;
pub mod l10n;
pub mod players;
pub mod plugins;

pub use bridge::install;
pub use plugins::PluginManager;
