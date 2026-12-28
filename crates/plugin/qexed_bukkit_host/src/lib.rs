//! T3 宿主侧 Bukkit/Paper JVM 子进程桥插件（opt-in，MIT）。
//!
//! 本 crate 只通过 `stdin`/`stdout` 帧协议 v1 与独立的 JVM 桥进程通信：
//! - **不加载任何 Java/JVM/JNI/wasmtime 库到宿主进程**，`cargo tree -p qexed_server`
//!   保持零 jni/wasmtime/GPL 依赖；
//! - 实现 [`qexed_kernel::Plugin`]，在 `on_register` 按需启动子进程并注册为
//!   [`qexed_sdk_core::RemoteService`]（服务名 [`SERVICE_NAME`]）；
//! - 提供 `call("dispatch", EventBatch JSON) -> ActionBatch JSON`、`describe`、
//!   `notify("reload")`；超时/崩溃检测与自动重启，不拖垮宿主；
//! - `on_unload` 发送 Shutdown 并回收子进程。
//!
//! `qexed_server` 仅在检测到 `<QEXED_ROOT>/plugins/bukkit-bridge/` 存在或
//! `QEXED_BUKKIT_BRIDGE_ENABLED=1` 时注册该内建插件（默认零行为变化）。

pub mod config;
pub mod plugin;
pub mod process;
pub mod protocol;

pub use config::{
    ENV_BRIDGE_BIN, ENV_BRIDGE_ENABLED, ENV_JAVA, ENV_PLUGINS_DIR, PLUGIN_ID, SERVICE_NAME,
    manifest, resolve_launch, should_register,
};
pub use plugin::{BukkitBridgePlugin, BukkitBridgeService, BukkitBridgePushEvent};
pub use process::{DEFAULT_TIMEOUT_MS, DEFAULT_TIMEOUT_MS_ENV, JvmBridgeConfig, JvmBridgeProcess};
