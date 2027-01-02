//! v4 WASM 插件运行时兼容层：将 v4 的 wasmtime 宿主、42 类事件派发、
//! 40+ 宿主 API、经济/结构化存储/随机池/HTTP/本地化完整迁到 r1。
//!
//! `plugins` 模块直接沿用 v4 `crates/qexed/src/plugins.rs` 与 `plugins/*` 的
//! ABI，使 29 个 v4 示例插件无需重编译即可在 r1 加载。
//!
//! 示例插件及 `qexed_plugin_sdk` / `qexed_plugin_api` 位于独立仓库
//! <https://github.com/qexed/qexed-example-demo-plugins>（SDK/API 使用 MIT 许可，其余插件按该仓库默认 MITNC 1.1）。
//! 在该仓库执行 `cargo build --release --target wasm32-unknown-unknown` 后，
//! 通过环境变量 `QEXED_V4_WASM_DIR` 指向 `target/wasm32-unknown-unknown/release` 运行本 crate 的测试。

pub mod bridge;
pub mod config;
pub mod l10n;
pub mod players;
pub mod plugins;
pub mod process_frame;

pub use bridge::install;
pub use plugins::{
    Capabilities, Capability, DispatchStats, PluginManager, ReloadReport, SandboxConfig,
};
