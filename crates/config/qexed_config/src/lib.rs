//! TOML 配置管理框架（详见 README）。
//!
//! 根目录解析的三种方式：
//! 1. `Config::ROOT` 常量覆写（推荐，任何特征下可用）
//! 2. `*_at` 方法族传任意根目录（任何特征下可用）
//! 3. 进程级全局根目录（需要 `global-root` 特征，历史设计）

mod config;
pub mod config_path;
pub mod error;

pub use config::Config;

/// 重导出 `#[app_config]` 属性宏，使下游只需依赖 `qexed_config` 一个包：
/// `#[qexed_config::app_config("/", "log")]`。宏展开只生成 `impl ::qexed_config::Config`，
/// 因此从哪个包 re-export 出来都等价。
pub use qexed_config_macros::app_config;

pub use config_path::{
    config_doc_path, plugin_config_file_at, plugin_data_dir_at, plugin_root_at,
};
#[cfg(feature = "global-root")]
pub use config_path::config_path;
#[cfg(feature = "global-root")]
pub use config_path::init_config_path;
