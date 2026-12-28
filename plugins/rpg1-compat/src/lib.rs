//! rpg1 首批 5 个自研插件的 qexed 进程插件等价实现。
//!
//! 单进程内共享 `Runtime` 与 `dispatch(EventBatch) -> ActionBatch`：
//! - `entity_level`：等级读写、override、命令、`qexed:entity_meta`
//! - `entity_model`：`@cet_<短名>@<文本>` 编码/解码、中文名表、`EntityUpsert`
//! - `hudinfo`：双开关 + `qexed_hudinfo` MessagePack+zlib 推送
//! - `level_stats`：等级→属性/伤害缩放公式、虚拟饥饿池、弓箭补偿
//! - `nameplate`：`qexed_nameplate`、自动改名与 BossBar 同步

pub mod config;
pub mod entity_level;
pub mod entity_model;
pub mod hudinfo;
pub mod kv;
pub mod level_stats;
pub mod nameplate;
pub mod pyrpc;
pub mod runtime;
pub mod yaml;

pub use config::Config;
pub use runtime::{Runtime, dispatch, dispatch_bytes};
