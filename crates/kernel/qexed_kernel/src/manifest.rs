//! `plugin.toml` 清单、运行时分层与能力清单。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::KernelError;

/// 当前内核插件 API 版本（语义化）。
pub const KERNEL_API_VERSION: &str = "0.1";

/// 插件运行时分层（与设计文档第 3 节一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PluginRuntime {
    /// T0：静态 Rust 内置插件。
    #[default]
    Static,
    /// T1：原生 `cdylib`（版本化 ABI）。
    Native,
    /// T2：WASM（核心模块批量 ABI / 组件模型冷接口）。
    Wasm,
    /// T3：JVM（Bukkit 桥）。
    Jvm,
    /// T4：脚本（不进热循环）。
    Script,
    /// 外部进程插件（隔离运行，宿主通过 stdin/stdout 帧协议调用）。
    Process,
}

/// 插件依赖项：插件 id + 版本约束（当前仅保存，供后续 semver 解析）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDependency {
    /// 依赖的插件 id。
    pub id: String,
    /// 版本约束（如 `^0.1`）。
    #[serde(default)]
    pub version: String,
}

/// 插件提供的服务名列表。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provides {
    /// 服务名（用于加载期拓扑/权限校验；运行期取用走类型化 [`crate::ServiceRegistry`]）。
    #[serde(default)]
    pub services: Vec<String>,
}

/// 插件需要的服务名列表。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requires {
    /// 服务名。
    #[serde(default)]
    pub services: Vec<String>,
}

/// 插件能力清单（加载期校验；T2/T3/T4 由宿主强制）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    /// 允许写入的注册表键模式（如 `acme:block/*`）。
    #[serde(rename = "registry.write", default)]
    pub registry_write: Vec<String>,
    /// 允许读取的文件路径模式。
    #[serde(rename = "fs.read", default)]
    pub fs_read: Vec<String>,
    /// 允许写入的文件路径模式。
    #[serde(rename = "fs.write", default)]
    pub fs_write: Vec<String>,
    /// 是否允许网络访问。
    #[serde(default)]
    pub net: bool,
    /// 允许读取的环境变量名模式。
    #[serde(default)]
    pub env: Vec<String>,
    /// 每 tick 预算（毫秒）。
    #[serde(default)]
    pub tick_budget_ms: Option<f32>,
    /// 每 tick 热事件预算（回调次数）。
    #[serde(default)]
    pub hot_event_budget: Option<u32>,
    /// 是否允许协议包注入/中间件。
    #[serde(default)]
    pub protocol_inject: bool,
}

impl Capabilities {
    /// 检查 `key` 是否匹配任一 glob 模式（支持精确、`prefix*`、`*suffix`、`*`）。
    pub fn allows_registry_write(&self, key: &str) -> bool {
        self.registry_write.iter().any(|pattern| pattern_matches(pattern, key))
    }

    /// 检查路径是否允许读取。
    pub fn allows_fs_read(&self, path: &str) -> bool {
        self.fs_read.iter().any(|pattern| pattern_matches(pattern, path))
    }

    /// 检查路径是否允许写入。
    pub fn allows_fs_write(&self, path: &str) -> bool {
        self.fs_write.iter().any(|pattern| pattern_matches(pattern, path))
    }
}

fn pattern_matches(pattern: &str, value: &str) -> bool {
    if pattern == "*" || pattern == value {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return value.starts_with(prefix);
    }
    if let Some(suffix) = pattern.strip_prefix('*') {
        return value.ends_with(suffix);
    }
    false
}

/// `plugin.toml` 清单。
///
/// 字段与设计文档 4.1 对齐；`dependencies` 使用 `BTreeMap<plugin_id, version_req>`
/// 以便 TOML 中直接写 `[dependencies] "qexed.vanilla" = "^0.1"`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginManifest {
    /// 插件唯一 id（如 `acme.zombies`）。
    pub id: String,
    /// 插件版本。
    pub version: String,
    /// 内核插件 API 版本（默认 [`KERNEL_API_VERSION`]）。
    #[serde(default = "default_api")]
    pub api: String,
    /// 运行时分层。
    #[serde(default)]
    pub runtime: PluginRuntime,
    /// 入口文件/符号（动态插件使用）。
    #[serde(default)]
    pub entry: Option<String>,
    /// 依赖插件 id -> 版本约束。
    #[serde(default)]
    pub dependencies: BTreeMap<String, String>,
    /// 提供的服务。
    #[serde(default)]
    pub provides: Provides,
    /// 需要的服务。
    #[serde(default)]
    pub requires: Requires,
    /// 能力清单。
    #[serde(default)]
    pub capabilities: Capabilities,
}

fn default_api() -> String {
    KERNEL_API_VERSION.to_string()
}

impl PluginManifest {
    /// 解析 TOML 清单并做静态校验。
    pub fn parse_toml(input: &str) -> Result<Self, KernelError> {
        let manifest: Self = toml_edit::de::from_str(input)
            .map_err(|err| KernelError::InvalidManifest(err.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// 静态校验：id 字符集、版本、API 兼容性、依赖键非空。
    pub fn validate(&self) -> Result<(), KernelError> {
        if self.id.is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err(KernelError::InvalidManifest(format!(
                "invalid plugin id `{}`",
                self.id
            )));
        }
        if self.version.trim().is_empty() {
            return Err(KernelError::InvalidManifest(format!(
                "plugin `{}` has empty version",
                self.id
            )));
        }
        if !api_compatible(&self.api) {
            return Err(KernelError::InvalidManifest(format!(
                "plugin `{}` requires api `{}`, kernel api is `{}`",
                self.id, self.api, KERNEL_API_VERSION
            )));
        }
        if self.dependencies.keys().any(|key| key.trim().is_empty()) {
            return Err(KernelError::InvalidManifest(format!(
                "plugin `{}` has empty dependency id",
                self.id
            )));
        }
        if self.runtime == PluginRuntime::Process
            && self
                .entry
                .as_deref()
                .map_or(true, |entry| entry.trim().is_empty())
        {
            return Err(KernelError::InvalidManifest(format!(
                "process plugin `{}` requires non-empty `entry` command",
                self.id
            )));
        }
        Ok(())
    }

    /// 依赖项迭代器（id, version）。
    pub fn dependencies(&self) -> impl Iterator<Item = PluginDependency> + '_ {
        self.dependencies
            .iter()
            .map(|(id, version)| PluginDependency {
                id: id.clone(),
                version: version.clone(),
            })
    }
}

/// 判断清单声明的 API 是否与当前内核兼容（当前为 `0.1` 系列）。
pub fn api_compatible(api: &str) -> bool {
    api == KERNEL_API_VERSION || api.starts_with(&format!("{KERNEL_API_VERSION}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_design_doc_manifest_and_capabilities() {
        let manifest = PluginManifest::parse_toml(
            r#"
id = "acme.zombies"
version = "1.0.0"
api = "0.1"
runtime = "wasm"
entry = "acme_zombies.wasm"

[dependencies]
"qexed.vanilla" = "^0.1"

[provides]
services = ["acme.zombies.horde"]

[requires]
services = ["qexed.world", "qexed.entities"]

[capabilities]
"registry.write" = ["acme:block/*"]
"fs.read" = ["data/**"]
net = false
tick_budget_ms = 2.0
"#,
        )
        .unwrap();
        assert_eq!(manifest.id, "acme.zombies");
        assert_eq!(manifest.runtime, PluginRuntime::Wasm);
        assert_eq!(manifest.entry.as_deref(), Some("acme_zombies.wasm"));
        assert_eq!(manifest.dependencies["qexed.vanilla"], "^0.1");
        assert!(manifest.capabilities.allows_registry_write("acme:block/stone"));
        assert!(!manifest.capabilities.allows_registry_write("minecraft:stone"));
        assert!(!manifest.capabilities.net);
        assert_eq!(manifest.capabilities.tick_budget_ms, Some(2.0));
    }

    #[test]
    fn parses_process_runtime_and_requires_entry() {
        let manifest = PluginManifest::parse_toml(
            r#"
id = "acme.worldgen"
version = "0.1.0"
api = "0.1"
runtime = "process"
entry = "bin/acme-worldgen"
"#,
        )
        .expect("process manifest");
        assert_eq!(manifest.runtime, PluginRuntime::Process);
        assert_eq!(manifest.entry.as_deref(), Some("bin/acme-worldgen"));

        let missing_entry = PluginManifest::parse_toml(
            r#"
id = "acme.worldgen"
version = "0.1.0"
api = "0.1"
runtime = "process"
"#,
        );
        assert!(missing_entry.is_err());
    }

    #[test]
    fn rejects_bad_id_and_incompatible_api() {
        let mut manifest = PluginManifest {
            id: "bad/id".into(),
            version: "1".into(),
            api: "0.1".into(),
            runtime: PluginRuntime::Static,
            entry: None,
            dependencies: BTreeMap::new(),
            provides: Provides::default(),
            requires: Requires::default(),
            capabilities: Capabilities::default(),
        };
        assert!(manifest.validate().is_err());
        manifest.id = "ok".into();
        manifest.api = "9.9".into();
        assert!(manifest.validate().is_err());
        assert!(api_compatible("0.1"));
        assert!(api_compatible("0.1.3"));
        assert!(!api_compatible("0.2"));
    }
}
