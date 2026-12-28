//! 宿主侧 opt-in 启动配置与清单解析。
//!
//! 只解析路径与命令行，不加载任何 JVM/JNI 库；所有外部进程通过
//! [`crate::process::JvmBridgeProcess`] 以子进程方式启动。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qexed_kernel::{KERNEL_API_VERSION, PluginManifest, PluginRuntime, Provides, Requires, Capabilities};

/// 内建宿主插件 id（与桥服务名区分）。
pub const PLUGIN_ID: &str = "qexed.bukkit_bridge_host";
/// 注册到 `CoreSdk` 的远程服务名。
pub const SERVICE_NAME: &str = "qexed.bukkit_bridge";
/// 启用开关环境变量：`=1` 时注册内建插件。
pub const ENV_BRIDGE_ENABLED: &str = "QEXED_BUKKIT_BRIDGE_ENABLED";
/// 覆盖可执行文件路径的环境变量（绝对路径或 `java -jar` 指向的 jar）。
pub const ENV_BRIDGE_BIN: &str = "QEXED_BUKKIT_BRIDGE_BIN";
/// JVM 可执行文件环境变量（同 `plugins/bukkit-bridge/src/process.rs`）。
pub const ENV_JAVA: &str = "JAVA";
/// 插件 jar 目录环境变量。
pub const ENV_PLUGINS_DIR: &str = "QEXED_BUKKIT_PLUGINS_DIR";
/// Java 桥主类。
pub const DEFAULT_MAIN_CLASS: &str = "qexed.bridge.Main";

/// 解析出的子进程启动方式。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeLaunch {
    /// 直接执行桥宿主二进制（如 `qexed_bukkit_host.exe`）。
    Executable(PathBuf),
    /// `java -cp <classpath...> <main_class>`。
    Java {
        /// JVM 可执行文件。
        java: PathBuf,
        /// 类路径条目。
        classpath: Vec<PathBuf>,
        /// 主类全限定名。
        main_class: String,
        /// 附加 JVM 参数（如 `-Xmx512m`）。
        extra_jvm_args: Vec<String>,
    },
    /// `java -jar <jar>`。
    JavaJar {
        /// JVM 可执行文件。
        java: PathBuf,
        /// 可执行 jar 路径。
        jar: PathBuf,
        /// 附加 JVM 参数。
        extra_jvm_args: Vec<String>,
    },
}

impl BridgeLaunch {
    /// 供日志展示的简短描述。
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Executable(path) => path.display().to_string(),
            Self::Java {
                java,
                classpath,
                main_class,
                ..
            } => format!(
                "{} -cp {} {main_class}",
                java.display(),
                classpath
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(";")
            ),
            Self::JavaJar { java, jar, .. } => {
                format!("{} -jar {}", java.display(), jar.display())
            }
        }
    }
}

/// 解析 JVM 可执行文件：`JAVA` → PATH 中的 `java` → Windows 本地 OpenJDK 25。
#[must_use]
pub fn resolve_java() -> PathBuf {
    if let Some(java) = std::env::var(ENV_JAVA)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        return PathBuf::from(java);
    }
    if std::process::Command::new("java")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
    {
        return PathBuf::from("java");
    }
    #[cfg(windows)]
    {
        PathBuf::from(r"C:\Users\12198\.jdks\openjdk-25.0.2\bin\java.exe")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("java")
    }
}

/// 是否应注册 `qexed_bukkit_host` 内建插件（默认零行为变化）。
///
/// 条件：`<QEXED_ROOT>/plugins/bukkit-bridge/` 目录存在，或
/// `QEXED_BUKKIT_BRIDGE_ENABLED=1`。
#[must_use]
pub fn should_register(root: &Path) -> bool {
    let enabled = std::env::var(ENV_BRIDGE_ENABLED)
        .ok()
        .is_some_and(|value| value.trim() == "1" || value.trim().eq_ignore_ascii_case("true"));
    enabled || root.join("plugins").join("bukkit-bridge").is_dir()
}

/// Bridge 目录：`<QEXED_ROOT>/plugins/bukkit-bridge`。
#[must_use]
pub fn bridge_dir(root: &Path) -> PathBuf {
    root.join("plugins").join("bukkit-bridge")
}

/// 插件 jar 目录（`QEXED_BUKKIT_PLUGINS_DIR` 优先，默认 `<bridge>/plugins`）。
#[must_use]
pub fn plugins_dir(root: &Path) -> PathBuf {
    std::env::var(ENV_PLUGINS_DIR)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| bridge_dir(root).join("plugins"))
}

/// 从 `<QEXED_ROOT>` 与环境变量解析启动方式。
///
/// 优先级：`QEXED_BUKKIT_BRIDGE_BIN` →
/// `<bridge>/target/release/qexed_bukkit_host[.exe]` →
/// `<bridge>/build/classes` + `qexed.bridge.Main` → 默认 `java -cp ...`。
#[must_use]
pub fn resolve_launch(root: &Path) -> BridgeLaunch {
    if let Some(bin) = std::env::var(ENV_BRIDGE_BIN)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        let path = PathBuf::from(bin);
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jar")) {
            return BridgeLaunch::JavaJar {
                java: resolve_java(),
                jar: path,
                extra_jvm_args: vec!["-Xmx512m".to_string()],
            };
        }
        return BridgeLaunch::Executable(path);
    }
    let bridge = bridge_dir(root);
    let default_binary = if cfg!(windows) {
        "qexed_bukkit_host.exe"
    } else {
        "qexed_bukkit_host"
    };
    let release_binary = bridge
        .join("target")
        .join("release")
        .join(default_binary);
    if release_binary.is_file() {
        return BridgeLaunch::Executable(release_binary);
    }
    let classes = bridge.join("build").join("classes");
    BridgeLaunch::Java {
        java: resolve_java(),
        classpath: vec![classes],
        main_class: DEFAULT_MAIN_CLASS.to_string(),
        extra_jvm_args: vec!["-Xmx512m".to_string()],
    }
}

/// 内建插件清单（T0 静态 Rust 宿主插件，提供 [`SERVICE_NAME`] 服务）。
#[must_use]
pub fn manifest() -> PluginManifest {
    PluginManifest {
        id: PLUGIN_ID.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        api: KERNEL_API_VERSION.to_string(),
        runtime: PluginRuntime::Static,
        entry: None,
        dependencies: BTreeMap::new(),
        provides: Provides {
            services: vec![SERVICE_NAME.to_string()],
        },
        requires: Requires::default(),
        capabilities: Capabilities::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_declares_bridge_service() {
        let manifest = manifest();
        assert_eq!(manifest.id, PLUGIN_ID);
        assert_eq!(manifest.runtime, PluginRuntime::Static);
        assert_eq!(manifest.provides.services, [SERVICE_NAME]);
        manifest.validate().expect("manifest valid");
    }

    #[test]
    fn resolve_defaults_under_bridge_dir() {
        let root = Path::new("E:/dummy-qexed-root");
        assert_eq!(bridge_dir(root), root.join("plugins/bukkit-bridge"));
        assert_eq!(plugins_dir(root), root.join("plugins/bukkit-bridge/plugins"));
        match resolve_launch(root) {
            BridgeLaunch::Java {
                classpath,
                main_class,
                ..
            } => {
                assert_eq!(classpath, [root.join("plugins/bukkit-bridge/build/classes")]);
                assert_eq!(main_class, DEFAULT_MAIN_CLASS);
            }
            other => panic!("unexpected launch: {other:?}"),
        }
    }
}
