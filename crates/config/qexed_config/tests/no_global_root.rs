//! 无 `global-root` 特征时的行为：
//! - `Config::ROOT` 覆写与 `*_at` 方法照常工作
//! - 未覆写 `ROOT` 的实现调用无根方法返回 `NotInitialized`
//! - 新版 `create_file` 拒绝已存在文件；`save_file` 经 atomic_write 落盘且无临时文件残留

use qexed_config::{Config, error::ConfigError};
use serde::{Deserialize, Serialize};

const TMP: &str = "no_global_root_tmp";

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct WithRoot {
    name: String,
}
impl Config for WithRoot {
    const ROOT: Option<&'static str> = Some("no_global_root_tmp");
    const PATH: &'static str = "sub";
    const NAME: &'static str = "config";
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct NoRoot {
    name: String,
}
impl Config for NoRoot {
    const PATH: &'static str = "sub";
    const NAME: &'static str = "config";
}

/// 收集 `atomic_write` 可能残留的临时文件（`.<name>.<pid>.<seq>.tmp`）。
fn leftover_temps(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_tmp = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".tmp"));
            if is_tmp {
                out.push(path);
            }
        }
    }
    out
}

#[test]
fn root_override_works_without_feature() {
    let _ = std::fs::remove_dir_all(TMP);
    let cfg = WithRoot { name: "x".into() };
    WithRoot::save_file(&cfg).unwrap();
    let dir = std::path::Path::new(TMP).join("sub");
    assert!(dir.join("config.toml").exists());
    assert_eq!(WithRoot::load_file(false).unwrap().name, "x");
    // 新版 save_file 经 atomic_write：rename 后不应残留临时文件
    assert!(
        leftover_temps(&dir).is_empty(),
        "temp files left behind: {:?}",
        leftover_temps(&dir)
    );
    std::fs::remove_dir_all(TMP).unwrap();
}

#[test]
fn at_apis_work_without_feature() {
    let base = std::env::temp_dir().join("qexed_cfg_nofeature_at");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = NoRoot { name: "y".into() };
    NoRoot::save_file_at(&base, &cfg).unwrap();
    assert_eq!(NoRoot::load_file_at(&base, false).unwrap().name, "y");
    assert!(leftover_temps(&base.join("sub")).is_empty());
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn missing_root_reports_not_initialized() {
    // 未覆写 ROOT 且无 global-root 特征 → 明确报错而非 panic
    let err = NoRoot::root().unwrap_err();
    assert!(matches!(err, ConfigError::NotInitialized));
    assert!(matches!(
        NoRoot::load_file(false).unwrap_err(),
        ConfigError::NotInitialized
    ));
}

#[test]
fn create_rejects_existing_file() {
    // 新版行为：create 不再静默覆盖已存在文件，而是返回 Io(AlreadyExists)
    let base = std::env::temp_dir().join(format!("qexed_cfg_create_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "sub";
        const NAME: &'static str = "config";
    }

    Cfg::create_file_at(&base, Some(&Cfg { name: "first".into() })).unwrap();
    let err = Cfg::create_file_at(&base, Some(&Cfg { name: "second".into() })).unwrap_err();
    assert!(
        matches!(&err, ConfigError::Io(e) if e.kind() == std::io::ErrorKind::AlreadyExists),
        "unexpected error: {err:?}"
    );
    // 原文件未被覆盖
    assert_eq!(Cfg::load_file_at(&base, false).unwrap().name, "first");
    assert!(leftover_temps(&base.join("sub")).is_empty());
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn load_and_create_default_keeps_existing_file() {
    // load_and_create_default 在文件已存在时只加载，
    // 不会触发 create 的 AlreadyExists（与新版 create 语义兼容）
    let base = std::env::temp_dir().join(format!("qexed_cfg_lacd_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "sub";
        const NAME: &'static str = "config";
    }

    Cfg::save_file_at(&base, &Cfg { name: "keep".into() }).unwrap();
    let loaded = Cfg::load_and_create_default_at(&base, false).unwrap();
    assert_eq!(loaded.name, "keep");
    std::fs::remove_dir_all(&base).unwrap();
}
