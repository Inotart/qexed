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

pub use config_path::{
    config_doc_path, plugin_config_file_at, plugin_data_dir_at, plugin_root_at,
};
#[cfg(feature = "global-root")]
pub use config_path::config_path;
#[cfg(feature = "global-root")]
pub use config_path::init_config_path;
