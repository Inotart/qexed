//! 每插件数据/配置目录约定。

use std::path::{Path, PathBuf};

/// 插件目录布局：`<root>/plugins/<id>/{data,config}`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginPaths {
    root: PathBuf,
    plugin_id: String,
}

impl PluginPaths {
    /// 创建路径描述（不触碰文件系统）。
    pub fn new(root: impl Into<PathBuf>, plugin_id: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            plugin_id: plugin_id.into(),
        }
    }

    /// 插件根目录。
    pub fn plugin_dir(&self) -> PathBuf {
        self.root.join("plugins").join(&self.plugin_id)
    }

    /// 插件数据目录。
    pub fn data_dir(&self) -> PathBuf {
        self.plugin_dir().join("data")
    }

    /// 插件配置目录。
    pub fn config_dir(&self) -> PathBuf {
        self.plugin_dir().join("config")
    }

    /// 确保目录存在并返回 `(data_dir, config_dir)`。
    pub fn ensure(&self) -> std::io::Result<(PathBuf, PathBuf)> {
        let data = self.data_dir();
        let config = self.config_dir();
        std::fs::create_dir_all(&data)?;
        std::fs::create_dir_all(&config)?;
        Ok((data, config))
    }

    /// 服务器根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 插件 id。
    pub fn plugin_id(&self) -> &str {
        &self.plugin_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_follow_convention_and_ensure_creates_dirs() {
        let base = std::env::temp_dir().join(format!(
            "qexed_kernel_paths_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let paths = PluginPaths::new(&base, "acme.zombies");
        assert_eq!(paths.data_dir(), base.join("plugins").join("acme.zombies").join("data"));
        assert_eq!(paths.config_dir(), base.join("plugins").join("acme.zombies").join("config"));
        let (data, config) = paths.ensure().unwrap();
        assert!(data.is_dir());
        assert!(config.is_dir());
        let _ = std::fs::remove_dir_all(&base);
    }
}
