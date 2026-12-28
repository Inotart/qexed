//! Bukkit/Paper JVM 子进程桥宿主（独立 workspace，零宿主依赖）。
//!
//! 本 crate 与宿主 `qexed` 完全隔离：不依赖 `qexed_kernel`/`qexed_plugin`/
//! `qexed_plugin_api`，也不进入宿主构建图（`cargo tree -p qexed_server` 无新增依赖）。
//!
//! 职责（T3-0/T3-1 MVP，对应 SI-1）：
//! - [`protocol`]：按 `qexed_plugin::process` 帧协议 v1 风格编解码；
//! - [`process`]：启动并管理 OpenJDK 子进程，stdin/stdout 仅传帧、stderr 走日志，
//!   带超时、崩溃检测与自动重启；
//! - [`bridge`]：与 `qexed_plugin_api::bridge` 字节级兼容的 `EventBatch`/`ActionBatch`
//!   镜像类型，`dispatch` 传入 `EventBatch` JSON 返回 `ActionBatch` JSON。
//!
//! 明确不支持：`net.minecraft.*`、`org.bukkit.craftbukkit.*`、NMS 反射与同进程 JNI。

pub mod bridge;
pub mod process;
pub mod protocol;

/// 默认桥主类（由 `plugins/bukkit-bridge/src/java` 编译得到）。
pub const DEFAULT_MAIN_CLASS: &str = "qexed.bridge.Main";

/// 从桥 classes 目录构造 classpath（Java 侧自写 `org.bukkit.*` 与桥实现）。
#[must_use]
pub fn default_classpath(bridge_classes: impl Into<std::path::PathBuf>) -> Vec<std::path::PathBuf> {
    vec![bridge_classes.into()]
}
