//! 微型测试世界的「测试集插件」集合。
//!
//! `MicroWorld` 不是一份写死的测试夹具，而是由一组可组合的测试集插件装配而成：
//! 默认启用全部插件，测试可用 [`MicroPluginSet::without`] 按 ID **不启用**（opt-out）
//! 其中若干项，例如关闭空白区块注入改走区块引擎，或关闭自动 tick 自行驱动。
//!
//! 这里的「插件」是微世界装配扩展点（无网络、无磁盘插件发现），与 `qexed_kernel`
//! 的运行时插件管理保持同构语义：默认全启用、按 ID 选择禁用、禁用只影响本微世界实例。

use std::collections::HashSet;

/// 测试集插件稳定 ID（供选择器使用）。
pub const TEST_PLUGIN_IDS: &[&str] = &[
    VoidChunksPlugin::ID,
    MainPlayerPlugin::ID,
    ChunkStreamingPlugin::ID,
    WorldTickPlugin::ID,
];

/// 测试集插件枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MicroTestPlugin {
    /// 注入纯空气 void 区块 NBT，替换默认区块创建（关闭后走 `CoreSdk` 默认区块引擎）。
    VoidChunks,
    /// 生成默认微世界玩家 `MicroPlayer`（`place` / `set_selected_slot_item` 等便捷 API 依赖它）。
    MainPlayer,
    /// 区块预填充与卸载帧（`forget_level_chunk` / `sent` 同步），用于卸载前后世界断言。
    ChunkStreaming,
    /// `MicroWorld::tick()` 驱动全部在线玩家的世界 tick（红石/流体/随机刻/邻域更新）。
    WorldTick,
}

impl MicroTestPlugin {
    pub fn id(self) -> &'static str {
        match self {
            Self::VoidChunks => VoidChunksPlugin::ID,
            Self::MainPlayer => MainPlayerPlugin::ID,
            Self::ChunkStreaming => ChunkStreamingPlugin::ID,
            Self::WorldTick => WorldTickPlugin::ID,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        TEST_PLUGIN_IDS
            .iter()
            .find(|&&known| known == id)
            .map(|&known| match known {
                VoidChunksPlugin::ID => Self::VoidChunks,
                MainPlayerPlugin::ID => Self::MainPlayer,
                ChunkStreamingPlugin::ID => Self::ChunkStreaming,
                WorldTickPlugin::ID => Self::WorldTick,
                _ => unreachable!("TEST_PLUGIN_IDS must match MicroTestPlugin"),
            })
    }

    pub const ALL: [Self; 4] = [
        Self::VoidChunks,
        Self::MainPlayer,
        Self::ChunkStreaming,
        Self::WorldTick,
    ];
}

/// 微世界插件集选择器：默认启用全部测试集插件，仅按 ID 排除不启用的项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicroPluginSet {
    disabled: HashSet<MicroTestPlugin>,
}

impl Default for MicroPluginSet {
    fn default() -> Self {
        Self::all()
    }
}

impl MicroPluginSet {
    /// 拓扑加载顺序（D2）：区块源 → 区块流送 → 主玩家 → 世界 tick。
    /// 插件装配必须按此顺序，不依赖代码书写顺序。
    pub const LOAD_ORDER: [MicroTestPlugin; 4] = [
        MicroTestPlugin::VoidChunks,
        MicroTestPlugin::ChunkStreaming,
        MicroTestPlugin::MainPlayer,
        MicroTestPlugin::WorldTick,
    ];

    /// 显式依赖表（D1）：当前测试集插件互不强制依赖；
    /// 新增插件依赖时在此登记，选择器在构造期即校验组合合法性。
    pub fn requires(plugin: MicroTestPlugin) -> &'static [MicroTestPlugin] {
        match plugin {
            MicroTestPlugin::VoidChunks
            | MicroTestPlugin::MainPlayer
            | MicroTestPlugin::ChunkStreaming
            | MicroTestPlugin::WorldTick => &[],
        }
    }

    /// 校验启用组合是否合法；不合法返回缺失的依赖而非运行中途 panic。
    pub fn validate(&self) -> Result<(), String> {
        let mut missing = Vec::new();
        for plugin in self.enabled_plugins() {
            for dep in Self::requires(plugin) {
                if !self.is_enabled(*dep) {
                    missing.push(format!("{} requires {}", plugin.id(), dep.id()));
                }
            }
        }
        if missing.is_empty() {
            Ok(())
        } else {
            Err(missing.join("; "))
        }
    }

    /// 启用全部测试集插件。
    pub fn all() -> Self {
        Self {
            disabled: HashSet::new(),
        }
    }

    /// 全部不启用（仅保留裸 `PlayWorld`）。
    pub fn none() -> Self {
        Self {
            disabled: MicroTestPlugin::ALL.into_iter().collect(),
        }
    }

    /// 启用全部插件，但**不启用**给定 ID 的插件（opt-out 选择器）。
    ///
    /// 未知的 ID 会 panic 并列出合法 ID，避免拼错后静默生效。
    pub fn without<I, S>(ids: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut set = Self::all();
        for id in ids {
            let raw = id.as_ref();
            let plugin = MicroTestPlugin::from_id(raw).unwrap_or_else(|| {
                panic!(
                    "unknown micro test plugin `{raw}`; expected one of {:?}",
                    TEST_PLUGIN_IDS
                )
            });
            set.disabled.insert(plugin);
        }
        set
    }

    /// 指定插件是否启用。
    pub fn is_enabled(&self, plugin: MicroTestPlugin) -> bool {
        !self.disabled.contains(&plugin)
    }

    /// 已启用的插件列表（按固定顺序）。
    pub fn enabled_plugins(&self) -> Vec<MicroTestPlugin> {
        MicroTestPlugin::ALL
            .into_iter()
            .filter(|p| self.is_enabled(*p))
            .collect()
    }

    /// 明确不启用的插件列表（按固定顺序）。
    pub fn disabled_plugins(&self) -> Vec<MicroTestPlugin> {
        MicroTestPlugin::ALL
            .into_iter()
            .filter(|p| !self.is_enabled(*p))
            .collect()
    }
}

/// 微世界装配插件接口：每个插件对应一段真实的 `PlayWorld` 扩展行为。
pub trait MicroWorldPlugin {
    const ID: &'static str;
}

/// 空白区块注入插件：通过 `PlayWorld::set_chunk_source` 替换默认区块创建。
pub struct VoidChunksPlugin;
impl MicroWorldPlugin for VoidChunksPlugin {
    const ID: &'static str = "qexed.test.void_chunks";
}

/// 默认主玩家插件：生成 `MicroPlayer` 供便捷放置/造包 API 使用。
pub struct MainPlayerPlugin;
impl MicroWorldPlugin for MainPlayerPlugin {
    const ID: &'static str = "qexed.test.main_player";
}

/// 区块流送插件：预填充视距范围区块，并在卸载时同步 `sent` 与 `forget_level_chunk` 帧。
pub struct ChunkStreamingPlugin;
impl MicroWorldPlugin for ChunkStreamingPlugin {
    const ID: &'static str = "qexed.test.chunk_streaming";
}

/// 世界 tick 插件：由 `MicroWorld::tick()` 驱动全部在线玩家。
pub struct WorldTickPlugin;
impl MicroWorldPlugin for WorldTickPlugin {
    const ID: &'static str = "qexed.test.world_tick";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_enables_all_test_plugins_and_without_is_opt_out() {
        let set = MicroPluginSet::default();
        assert_eq!(set.enabled_plugins().len(), TEST_PLUGIN_IDS.len());
        assert!(set.disabled_plugins().is_empty());

        let set = MicroPluginSet::without(["qexed.test.void_chunks"]);
        assert!(!set.is_enabled(MicroTestPlugin::VoidChunks));
        for p in MicroTestPlugin::ALL.into_iter().skip(1) {
            assert!(set.is_enabled(p), "{} must stay enabled", p.id());
        }
        assert_eq!(set.disabled_plugins(), vec![MicroTestPlugin::VoidChunks]);
    }

    #[test]
    fn none_disables_every_plugin() {
        let set = MicroPluginSet::none();
        assert!(set.enabled_plugins().is_empty());
        assert_eq!(set.disabled_plugins().len(), TEST_PLUGIN_IDS.len());
    }

    #[test]
    #[should_panic(expected = "unknown micro test plugin")]
    fn unknown_plugin_id_panics_with_help() {
        let _ = MicroPluginSet::without(["qexed.test.does_not_exist"]);
    }
}
