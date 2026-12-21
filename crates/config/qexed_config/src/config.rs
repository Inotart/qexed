//! `Config` trait：定义配置文件的位置、名称、机密字段规则，
//! 并提供 create / load / save 三个模板方法。

#[cfg(feature = "secrets")]
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

#[cfg(feature = "global-root")]
use crate::config_path::config_path;
use crate::{config_path::config_file_at, error::ConfigError};

#[cfg(feature = "secrets")]
/// 机密文件路径：与主文件同模块目录，位于 `<ROOT>/<PATH>/.secrets/<NAME>.toml`。
fn secret_file_at(base: &std::path::Path, path: &str, name: &str) -> Result<PathBuf, ConfigError> {
    let rel = format!("{path}/.secrets");
    config_file_at(base, &rel, name)
}

fn root(
    root: Option<&'static str>,
) -> Result<std::borrow::Cow<'static, std::path::Path>, ConfigError> {
    match root {
        Some(fixed) => Ok(std::borrow::Cow::Borrowed(std::path::Path::new(fixed))),
        #[cfg(feature = "global-root")]
        None => Ok(std::borrow::Cow::Borrowed(config_path()?.as_path())),
        #[cfg(not(feature = "global-root"))]
        None => Err(ConfigError::NotInitialized),
    }
}

fn create_file(
    path: &std::path::Path,
    config: &toml_edit::DocumentMut,
) -> Result<(), qexed_toml::TomlError> {
    #[cfg(not(feature = "secrets"))]
    return qexed_toml::create_file(path, config);
    #[cfg(feature = "secrets")]
    return qexed_toml::create_file(path, config, false);
}

#[cfg(feature = "secrets")]
fn create_file_secret(
    path: &std::path::Path,
    config: &toml_edit::DocumentMut,
) -> Result<(), qexed_toml::TomlError> {
    return qexed_toml::create_file(path, config, true);
}

fn load_file(path: &std::path::Path) -> Result<toml_edit::DocumentMut, qexed_toml::TomlError> {
    #[cfg(not(feature = "secrets"))]
    return qexed_toml::load_file(path);
    #[cfg(feature = "secrets")]
    return qexed_toml::load_file(path, false);
}

#[cfg(feature = "secrets")]
fn load_file_secret(
    path: &std::path::Path,
) -> Result<toml_edit::DocumentMut, qexed_toml::TomlError> {
    return qexed_toml::load_file(path, true);
}

fn save_file(
    path: &std::path::Path,
    config: &toml_edit::DocumentMut,
) -> Result<(), qexed_toml::TomlError> {
    #[cfg(not(feature = "secrets"))]
    return qexed_toml::save_file(path, config);
    #[cfg(feature = "secrets")]
    return qexed_toml::save_file(path, config, false);
}

#[cfg(feature = "secrets")]
fn save_file_secret(
    path: &std::path::Path,
    config: &toml_edit::DocumentMut,
) -> Result<(), qexed_toml::TomlError> {
    return qexed_toml::save_file(path, config, true);
}

/// 原子写入：先写同目录临时文件，再 rename 覆盖目标。
/// `write` 由调用方决定是 create 还是 save、是否 secret。
fn atomic_write(
    path: &std::path::Path,
    doc: &toml_edit::DocumentMut,
    write: impl Fn(&std::path::Path, &toml_edit::DocumentMut) -> Result<(), qexed_toml::TomlError>,
) -> Result<(), ConfigError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(ConfigError::from)?;
        }
    }

    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config".into());
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{name}.{}.{seq}.tmp", std::process::id()));

    if let Err(e) = write(&tmp, doc) {
        let _ = std::fs::remove_file(&tmp);
        return Err(ConfigError::from(e));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(ConfigError::from(e));
    }
    Ok(())
}

pub trait Config: Serialize + for<'de> Deserialize<'de> + Default + Sized {
    /// 自定义配置根目录；`None`(默认)时使用 `init_config_path` 设置的全局根目录。
    const ROOT: Option<&'static str> = None;

    /// 文件所在目录路径(相对配置文件夹)
    const PATH: &'static str;
    /// 文件名(相对文件所在目录路径)（不用写.toml,会自动补全的)
    const NAME: &'static str;

    /// 机密字段(需要启用 secrets 特性)
    ///
    /// 保存时会把这些字段从主配置文件抽到 `<PATH>/.secrets/<name>.toml`，
    /// 主文件对应位置写占位符 `<stored in .secrets>`；
    /// 加载时再从 secrets 文件回填真实值。
    ///
    /// 例如：
    ///
    /// ```rust
    /// const SECRETS: &'static [&'static str] = &[
    ///     "token",                 // 顶层字段
    ///     "auth.password",         // 嵌套对象
    ///     "servers.*.api_key",     // 数组每项都处理
    /// ];
    /// ```
    const SECRETS: &'static [&'static str] = &[];

    /// 本实现的根目录：`ROOT` 覆写值，或（启用 `global-root` 特征时）
    /// `init_config_path` 设置的全局根目录。
    fn root() -> Result<std::borrow::Cow<'static, std::path::Path>, ConfigError> {
        root(Self::ROOT)
    }

    fn load_and_create_default(save: bool) -> Result<Self, ConfigError> {
        Self::load_and_create_default_at(&Self::root()?, save)
    }

    fn load_and_create_default_at(base: &std::path::Path, save: bool) -> Result<Self, ConfigError> {
        let path = config_file_at(base, Self::PATH, Self::NAME)?;
        if !qexed_toml::has_file(&path)? {
            Self::create_file_at(base, None)?;
        }
        Ok(Self::load_file_at(base, save)?)
    }

    fn create_file(config: Option<&Self>) -> Result<(), ConfigError> {
        Self::create_file_at(&Self::root()?, config)
    }

    fn create_file_at(base: &std::path::Path, config: Option<&Self>) -> Result<(), ConfigError> {
        let path = config_file_at(base, Self::PATH, Self::NAME)?;

        // rename 会覆盖目标，这里显式保持 create 的“仅新建”语义；
        // 同时避免 secret 先落盘后主文件失败导致 secret 被白改。
        if qexed_toml::has_file(&path)? {
            return Err(ConfigError::from(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "config file already exists",
            )));
        }

        let doc = match config {
            Some(c) => qexed_toml::to_document(c)?,
            None => qexed_toml::to_document(&Self::default())?,
        };

        #[cfg(feature = "secrets")]
        {
            let secret_path = secret_file_at(base, Self::PATH, Self::NAME)?;

            // 读旧 secret：保留孤儿 secret 的真实值（修问题 2）
            let old_secret = if qexed_toml::has_file(&secret_path)? {
                Some(load_file_secret(&secret_path)?)
            } else {
                None
            };
            let (main_doc, secret_doc) =
                qexed_toml::split_secrets(&doc, Self::SECRETS, old_secret.as_ref())?;

            // ① 先 secret
            if !secret_doc.as_table().is_empty() {
                atomic_write(&secret_path, &secret_doc, |p, d| create_file_secret(p, d))?;
            } else if qexed_toml::has_file(&secret_path)? {
                std::fs::remove_file(&secret_path).map_err(ConfigError::from)?;
            }

            // ② 后主文件
            atomic_write(&path, &main_doc, |p, d| create_file(p, d))?;
        }

        #[cfg(not(feature = "secrets"))]
        atomic_write(&path, &doc, |p, d| create_file(p, d))?;

        Ok(())
    }

    fn load_file(save: bool) -> Result<Self, ConfigError> {
        Self::load_file_at(&Self::root()?, save)
    }

    fn load_file_at(base: &std::path::Path, save: bool) -> Result<Self, ConfigError> {
        let path = config_file_at(base, Self::PATH, Self::NAME)?;

        let config_documentmut = load_file(&path)?;

        let config_load = qexed_toml::merge(
            &qexed_toml::to_document(&Self::default())?,
            &config_documentmut,
        )?;

        // 再把 secrets 回填进来（占位符被真实值替换）
        #[cfg(feature = "secrets")]
        let config_load = {
            let mut config_load = config_load;
            let secret_path = secret_file_at(base, Self::PATH, Self::NAME)?;
            if qexed_toml::has_file(&secret_path)? {
                let secret_documentmut = load_file_secret(&secret_path)?;
                config_load = qexed_toml::merge_secrets(&config_load, &secret_documentmut)?;
            }
            config_load
        };

        let config: Self = qexed_toml::from_document(config_load)?;
        if save {
            Self::save_file_at(base, &config)?;
        }
        Ok(config)
    }

    fn save_file(config: &Self) -> Result<(), ConfigError> {
        Self::save_file_at(&Self::root()?, config)
    }

    fn save_file_at(base: &std::path::Path, config: &Self) -> Result<(), ConfigError> {
        let path = config_file_at(base, Self::PATH, Self::NAME)?;

        let new_doc = qexed_toml::to_document(config)?;
        let merged_doc = if qexed_toml::has_file(&path)? {
            let old_doc = load_file(&path)?;
            qexed_toml::merge(&old_doc, &new_doc)?
        } else {
            new_doc
        };

        #[cfg(feature = "secrets")]
        {
            let secret_path = secret_file_at(base, Self::PATH, Self::NAME)?;
            let old_secret = if qexed_toml::has_file(&secret_path)? {
                Some(load_file_secret(&secret_path)?)
            } else {
                None
            };
            let (main_doc, secret_doc) =
                qexed_toml::split_secrets(&merged_doc, Self::SECRETS, old_secret.as_ref())?;

            // ① 先 secret
            if !secret_doc.as_table().is_empty() {
                atomic_write(&secret_path, &secret_doc, |p, d| save_file_secret(p, d))?;
            } else if qexed_toml::has_file(&secret_path)? {
                std::fs::remove_file(&secret_path).map_err(ConfigError::from)?;
            }

            // ② 后主文件
            atomic_write(&path, &main_doc, |p, d| save_file(p, d))?;
        }

        #[cfg(not(feature = "secrets"))]
        atomic_write(&path, &merged_doc, |p, d| save_file(p, d))?;

        Ok(())
    }

    fn to_toml_string(config: &Self) -> Result<String, ConfigError> {
        Ok(qexed_toml::to_document(config)?.to_string())
    }
}
