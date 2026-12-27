//! `qexed_bench_plugins`：Core SDK 三个基准插件 + `qexed_bench` 基准工具。
//!
//! 对应设计文档 §17.4 优先级 2 的「3 个基准插件」：
//! - [`ZombiePlugin`]：10k 僵尸批量 AI（行为槽 Tick/Spawn/Damage/TargetSelect + 错峰/命令缓冲/ABI）；
//! - [`FurnacePlugin`]：100k 活跃熔炉 + 1M 空闲熔炉（活跃位图 + `BlockEntityBatch`）；
//! - [`RedstonePlugin`]：自定义注册表条目 + 去重中间件 + 可替换引擎（差分/回退）。
//!
//! 所有插件均通过 `ctx.require::<CoreSdk>()` 取得 Core SDK，并在 `ctx.on_cleanup`
//! 中调用 `CoreSdk::remove_plugin`，失败/禁用/卸载时自动回滚。

pub mod furnace;
pub mod playworld_bench;
pub mod redstone;
pub mod zombie;

use qexed_kernel::{KernelError, PluginManifest};
use qexed_plugin::StaticLoader;

pub use furnace::{FurnacePlugin, build_furnaces, run_furnace_ticks};
pub use redstone::{CUSTOM_BLOCK_KEY, DedupMiddleware, OptimizedSignalEngine, RedstonePlugin, build_region};
pub use zombie::{ZOMBIE_TYPE_RAW_ID, ZombieBehavior, ZombiePlugin, build_zombies, run_zombie_ticks};

/// 僵尸基准插件清单。
pub fn zombie_manifest() -> PluginManifest {
    PluginManifest::parse_toml(include_str!("../manifests/zombie.toml"))
        .expect("embedded zombie manifest is valid")
}

/// 熔炉基准插件清单。
pub fn furnace_manifest() -> PluginManifest {
    PluginManifest::parse_toml(include_str!("../manifests/furnace.toml"))
        .expect("embedded furnace manifest is valid")
}

/// 红石优化基准插件清单。
pub fn redstone_manifest() -> PluginManifest {
    PluginManifest::parse_toml(include_str!("../manifests/redstone.toml"))
        .expect("embedded redstone manifest is valid")
}

/// 构造已注册全部 3 个基准插件的 `StaticLoader`。
pub fn register_builtins(loader: &StaticLoader) -> Result<(), KernelError> {
    loader.register_builtin(zombie_manifest(), || Box::new(ZombiePlugin::new()))?;
    loader.register_builtin(furnace_manifest(), || Box::new(FurnacePlugin::new()))?;
    loader.register_builtin(redstone_manifest(), || Box::new(RedstonePlugin::new()))?;
    Ok(())
}
