use std::{fs, io};
use toml_edit::DocumentMut;

use crate::TomlError;

/// 机密文件在 Unix 下的权限：仅属主可读写（0600）。
#[cfg(unix)]
const SECRET_FILE_MODE: u32 = 0o600;

/// 收紧机密文件权限。
///
/// - `secret == false`：普通配置文件，不改动权限。
/// - `secret == true`：
///   - Unix：创建时即以 0600 落盘，避免先创建后 chmod 的短暂暴露窗口；
///   - Windows：借助系统自带 `icacls` 关闭继承并只授权当前用户（best-effort）。
///
/// 该函数在「写入后」以及「读取旧版机密文件时」都会调用，
/// 因此旧版遗留的宽松权限也会被修正。
fn restrict_secret_permissions(path: &std::path::Path, secret: bool) -> Result<(), TomlError> {
    if !secret {
        return Ok(());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // 对已存在的旧版文件同样生效（OpenOptions::mode 只影响新建文件）。
        fs::set_permissions(path, fs::Permissions::from_mode(SECRET_FILE_MODE))?;
    }

    #[cfg(windows)]
    {
        // Windows 的 ACL 无法用标准库直接设置，这里借助系统自带 icacls 尽力收紧。
        // 失败时静默忽略，避免权限工具缺失导致配置读写整体不可用。
        let user = std::env::var("USERNAME").unwrap_or_default();
        if !user.is_empty() {
            let _ = std::process::Command::new("icacls")
                .arg(path)
                .arg("/inheritance:r")
                .arg("/grant:r")
                .arg(format!("{user}:(F)"))
                .output();
        }
    }

    Ok(())
}

/// 写入配置内容。`secret == true` 时以受限权限创建（Unix）。
fn write_content(path: &std::path::Path, content: &str, secret: bool) -> Result<(), TomlError> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;

        if secret {
            let mut opts = fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true).mode(SECRET_FILE_MODE);
            let mut file = opts.open(path)?;
            file.write_all(content.as_bytes())?;
        } else {
            fs::write(path, content)?;
        }
    }
    #[cfg(not(unix))]
    {
        // 非 Unix 平台无法用 mode 创建即限权，权限收紧交给 restrict_secret_permissions。
        let _ = secret;
        fs::write(path, content)?;
    }
    Ok(())
}

// 新建文件
pub fn create_file(
    path: &std::path::Path,
    config: &DocumentMut,
    secret: bool,
) -> Result<(), TomlError> {
    if has_file(path)? {
        return Err(TomlError::AlreadyExists);
    }
    // AutoDoc 的配置注释 v6版本不在此实现，bug又多又费时。
    // 没注释让他们自己去官网对比文档
    // 现版本不内嵌注释了
    write_content(path, &config.to_string(), secret)?;
    restrict_secret_permissions(path, secret)?;
    Ok(())
}

// 读取文件
pub fn load_file(path: &std::path::Path, secret: bool) -> Result<DocumentMut, TomlError> {
    if !has_file(path)? {
        return Err(TomlError::NotFound);
    }
    // 旧版机密文件权限可能过宽，读取时一并修正。
    restrict_secret_permissions(path, secret)?;
    Ok(fs::read_to_string(path)?.parse::<DocumentMut>()?)
}

/// 保存文件
pub fn save_file(
    path: &std::path::Path,
    config: &DocumentMut,
    secret: bool,
) -> Result<(), TomlError> {
    if !has_file(path)? {
        // 不存在和新建没区别，我偷个懒咋地
        return create_file(path, config, secret);
    } else {
        write_content(path, &config.to_string(), secret)?;
        // fs::write 会保留旧文件权限，这里显式收紧到机密权限。
        restrict_secret_permissions(path, secret)?;
        Ok(())
    }
}

/// 是否存在
pub fn has_file(path: &std::path::Path) -> Result<bool, TomlError> {
    if path.as_os_str().is_empty() {
        return Ok(false);
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(meta) if meta.is_dir() => Err(TomlError::InvalidInput(format!(
            "路径是文件夹，不是文件: {}",
            path.display()
        ))),
        Ok(_) => Err(TomlError::InvalidInput(format!(
            "路径存在但不是普通文件: {}",
            path.display()
        ))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
