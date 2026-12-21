//! 集成测试：验证 `Config` trait 与 `split_secrets` / `merge_secrets` 的联动。
//!
//! 注意：`config_path` 使用进程级 `OnceLock`，一个测试二进制只能初始化一次。
//! 因此这里用一个全局 `setup()` 初始化根目录，各测试通过不同的 `Config::PATH`
//! 落到不同子目录，互不干扰。


use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use qexed_config::{Config, config_path, init_config_path};

const PLACEHOLDER: &str = "<stored in .secrets>";

static INIT: OnceLock<PathBuf> = OnceLock::new();

/// 在系统临时目录下建一个唯一目录，避免污染工作目录或测试间冲突。
fn unique_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "qexed_config_test_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test dir");
    dir
}

/// 进程内第一次调用时初始化一个唯一的临时配置根目录。
fn setup() -> &'static PathBuf {
    INIT.get_or_init(|| {
        let dir = unique_temp_dir("global");
        init_config_path(dir.clone()).expect("init config path");
        dir
    })
}

/// 复刻 `config_file` 的路径推导逻辑（它不对外，这里是测试私有副本）。
fn main_file(path: &str, name: &str) -> PathBuf {
    config_path()
        .unwrap()
        .join(path)
        .join(format!("{name}.toml"))
}

/// secrets 文件路径：与主文件同模块目录，位于 `<PATH>/.secrets/<NAME>.toml`。
fn secret_file(path: &str, name: &str) -> PathBuf {
    config_path()
        .unwrap()
        .join(path)
        .join(".secrets")
        .join(format!("{name}.toml"))
}

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}

// ---------------------------------------------------------------------------
// 基本往返
// ---------------------------------------------------------------------------
#[cfg(feature = "secrets")]
#[test]
fn roundtrip_basic_secret() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        token: String,
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "roundtrip_basic_secret";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let cfg = Cfg {
        token: "sk-abc".into(),
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    let main = read(&main_file(Cfg::PATH, Cfg::NAME)).expect("main file exists");
    let secret = read(&secret_file(Cfg::PATH, Cfg::NAME)).expect("secret file exists");

    assert!(main.contains(PLACEHOLDER), "main = {main}");
    assert!(!main.contains("sk-abc"), "main = {main}");
    assert!(main.contains("alice"), "main = {main}");

    assert!(secret.contains("sk-abc"), "secret = {secret}");
    assert!(!secret.contains("alice"), "secret = {secret}");

    let loaded = Cfg::load_file(false).unwrap();
    assert_eq!(loaded, cfg);
}
#[cfg(feature = "secrets")]
#[test]
fn roundtrip_nested_secret() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Auth {
        username: String,
        password: String,
    }
    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        auth: Auth,
    }
    impl Config for Cfg {
        const PATH: &'static str = "roundtrip_nested_secret";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["auth.password"];
    }

    let cfg = Cfg {
        auth: Auth {
            username: "alice".into(),
            password: "hunter2".into(),
        },
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    let main = read(&main_file(Cfg::PATH, Cfg::NAME)).unwrap();
    assert!(main.contains("alice"));
    assert!(main.contains(PLACEHOLDER));
    assert!(!main.contains("hunter2"));

    let secret = read(&secret_file(Cfg::PATH, Cfg::NAME)).unwrap();
    assert!(secret.contains("hunter2"));
    assert!(!secret.contains("alice"));

    assert_eq!(Cfg::load_file(false).unwrap(), cfg);
}
#[cfg(feature = "secrets")]
#[test]
fn roundtrip_array_wildcard_secret() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Server {
        host: String,
        api_key: String,
    }
    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        servers: Vec<Server>,
    }
    impl Config for Cfg {
        const PATH: &'static str = "roundtrip_array_wildcard_secret";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["servers.*.api_key"];
    }

    let cfg = Cfg {
        servers: vec![
            Server {
                host: "a.example.com".into(),
                api_key: "key-a".into(),
            },
            Server {
                host: "b.example.com".into(),
                api_key: "key-b".into(),
            },
        ],
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    let main = read(&main_file(Cfg::PATH, Cfg::NAME)).unwrap();
    assert!(main.contains("a.example.com"));
    assert!(main.contains("b.example.com"));
    assert!(!main.contains("key-a"), "main = {main}");
    assert!(!main.contains("key-b"), "main = {main}");

    let secret = read(&secret_file(Cfg::PATH, Cfg::NAME)).unwrap();
    assert!(secret.contains("key-a"));
    assert!(secret.contains("key-b"));
    assert!(!secret.contains("a.example.com"));

    assert_eq!(Cfg::load_file(false).unwrap(), cfg);
}

// ---------------------------------------------------------------------------
// 文件创建 / 清理
// ---------------------------------------------------------------------------
#[cfg(feature = "secrets")]
#[test]
fn load_and_create_default_creates_files() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        #[serde(default)]
        token: String,
        #[serde(default)]
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "load_and_create_default_creates_files";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let main_path = main_file(Cfg::PATH, Cfg::NAME);
    assert!(!main_path.exists(), "should be clean before test");

    let cfg = Cfg::load_and_create_default(false).unwrap();
    assert_eq!(cfg, Cfg::default());
    assert!(main_path.exists(), "main file should have been created");
}

#[cfg(feature = "secrets")]
#[test]
fn no_secret_fields_no_secret_file() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "no_secret_fields_no_secret_file";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &[];
    }

    let cfg = Cfg {
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    assert!(
        !secret_file(Cfg::PATH, Cfg::NAME).exists(),
        "no secret file expected when SECRETS is empty"
    );

    let main = read(&main_file(Cfg::PATH, Cfg::NAME)).unwrap();
    assert!(main.contains("alice"));
    assert!(!main.contains(PLACEHOLDER));
}

// ---------------------------------------------------------------------------
// 未知字段 / 规则变更
// ---------------------------------------------------------------------------

#[cfg(feature = "secrets")]
#[test]
fn save_preserves_unknown_fields_in_main_file() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        token: String,
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "save_preserves_unknown_fields_in_main_file";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let cfg = Cfg {
        token: "sk-abc".into(),
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    let main_path = main_file(Cfg::PATH, Cfg::NAME);
    let mut main = read(&main_path).unwrap();
    main.push_str("\nunknown_field = \"keep-me\"\n");
    std::fs::write(&main_path, &main).unwrap();

    Cfg::save_file(&cfg).unwrap();

    let after = read(&main_path).unwrap();
    assert!(
        after.contains("unknown_field") && after.contains("keep-me"),
        "unknown field lost after save:\n{after}"
    );
}

#[cfg(feature = "secrets")]
#[test]
fn previously_secret_field_stays_secret_after_rule_change() {
    setup();

    // 阶段一：token 在 SECRETS 中
    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct CfgA {
        token: String,
        name: String,
    }
    impl Config for CfgA {
        const PATH: &'static str = "previously_secret_field_stays_secret_after_rule_change";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let a = CfgA {
        token: "sk-abc".into(),
        name: "alice".into(),
    };
    CfgA::create_file(Some(&a)).unwrap();
    assert!(main_file(CfgA::PATH, CfgA::NAME).exists());
    assert!(secret_file(CfgA::PATH, CfgA::NAME).exists());

    // 阶段二：SECRETS 不再声明 token，但旧 secrets 里存在 token →
    // "一旦机密，永远是机密"，仍被抽出。
    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct CfgB {
        token: String,
        name: String,
    }
    impl Config for CfgB {
        const PATH: &'static str = "previously_secret_field_stays_secret_after_rule_change";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &[];
    }

    let b = CfgB {
        token: "sk-abc".into(),
        name: "alice".into(),
    };
    CfgB::save_file(&b).unwrap();

    let main = read(&main_file(CfgB::PATH, CfgB::NAME)).unwrap();
    let secret = read(&secret_file(CfgB::PATH, CfgB::NAME)).unwrap();
    assert!(
        main.contains(PLACEHOLDER),
        "token should still be a placeholder: {main}"
    );
    assert!(
        secret.contains("sk-abc"),
        "token should still be in secrets: {secret}"
    );
}

// ---------------------------------------------------------------------------
// 加载边界
// ---------------------------------------------------------------------------

#[cfg(feature = "secrets")]
#[test]
fn load_with_placeholder_but_missing_secret_file_does_not_panic() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        token: String,
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "load_with_placeholder_but_missing_secret_file_does_not_panic";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let cfg = Cfg {
        token: "sk-abc".into(),
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    std::fs::remove_file(secret_file(Cfg::PATH, Cfg::NAME)).unwrap();

    // 主文件里还是占位符，secrets 文件没了 → 不应 panic，
    // 反序列化得到的就是占位符字符串本身。
    let loaded = Cfg::load_file(false).unwrap();
    assert_eq!(loaded.name, "alice");
    assert_eq!(loaded.token, PLACEHOLDER);
}

#[cfg(feature = "secrets")]
#[test]
fn load_overrides_placeholder_with_secret_value() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        token: String,
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "load_overrides_placeholder_with_secret_value";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let cfg = Cfg {
        token: "sk-abc".into(),
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    // 主文件落盘的是占位符
    assert!(
        read(&main_file(Cfg::PATH, Cfg::NAME))
            .unwrap()
            .contains(PLACEHOLDER)
    );

    // 加载后被 secrets 覆盖为真值
    assert_eq!(Cfg::load_file(false).unwrap().token, "sk-abc");
}

// ---------------------------------------------------------------------------
// 根目录覆写（ROOT）与显式根目录（*_at）
// ---------------------------------------------------------------------------

#[cfg(feature = "secrets")]
#[test]
fn root_const_override_writes_to_own_directory() {
    setup();

    // ROOT 是 const，无法在运行期拼唯一目录名；这里用 Cargo 为集成测试
    // 提供的编译期目标临时目录（target/tmp），再配合固定子目录名并在测试前后清理。
    const ROOT_SUBDIR: &str = "root_override_dir";

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        name: String,
    }
    impl Config for Cfg {
        const ROOT: Option<&'static str> = Some(env!("CARGO_TARGET_TMPDIR"));
        const PATH: &'static str = "root_override_dir/sub";
        const NAME: &'static str = "config";
    }

    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(ROOT_SUBDIR);
    let _ = std::fs::remove_dir_all(&base);

    let cfg = Cfg {
        name: "own-root".into(),
    };
    Cfg::save_file(&cfg).unwrap();

    // 落在 ROOT 覆写的目录，而不是全局根目录
    let in_override = base.join("sub").join("config.toml");
    assert!(in_override.exists());
    let global = config_path()
        .unwrap()
        .join("root_override_dir/sub")
        .join("config.toml");
    assert!(!global.exists());

    // 从覆写目录加载回来
    assert_eq!(Cfg::load_file(false).unwrap().name, "own-root");

    std::fs::remove_dir_all(&base).unwrap();
}

#[cfg(feature = "secrets")]
#[test]
fn explicit_root_at_apis_do_not_need_init() {
    // 该测试故意不调用 setup()：*_at API 不依赖 init_config_path。
    // 但 OnceLock 是进程级的，其他测试可能已初始化；这里用独立临时目录验证语义即可。
    let tmp = unique_temp_dir("at");

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct CfgAt {
        name: String,
    }
    impl Config for CfgAt {
        const PATH: &'static str = "deep/dir";
        const NAME: &'static str = "config";
    }

    let cfg = CfgAt {
        name: "at-api".into(),
    };
    CfgAt::save_file_at(&tmp, &cfg).unwrap();

    let expected = tmp.join("deep/dir").join("config.toml");
    assert!(expected.exists());
    assert_eq!(CfgAt::load_file_at(&tmp, false).unwrap().name, "at-api");

    // load_and_create_default_at 在文件缺失时自动创建
    std::fs::remove_dir_all(&tmp).unwrap();
    let loaded = CfgAt::load_and_create_default_at(&tmp, false).unwrap();
    assert_eq!(loaded, CfgAt::default());
    assert!(tmp.join("deep/dir").join("config.toml").exists());

    std::fs::remove_dir_all(&tmp).unwrap();
}

// ---------------------------------------------------------------------------
// 新版行为：create 拒绝已存在文件 + 不动 secret；孤儿 secret 保留；原子写
// ---------------------------------------------------------------------------

#[cfg(feature = "secrets")]
#[test]
fn create_rejects_existing_and_preserves_secret() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        token: String,
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "create_rejects_existing_and_preserves_secret";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let cfg = Cfg {
        token: "sk-keep".into(),
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();
    let secret_before = read(&secret_file(Cfg::PATH, Cfg::NAME)).unwrap();

    // 新版 create 对已存在主文件返回 Io(AlreadyExists)，
    // 且因为「先检查、后写 secret」，旧 secret 不应被新值覆盖。
    let err = Cfg::create_file(Some(&Cfg {
        token: "sk-new".into(),
        name: "bob".into(),
    }))
    .unwrap_err();
    assert!(
        matches!(
            &err,
            qexed_config::error::ConfigError::Io(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
        ),
        "unexpected error: {err:?}"
    );

    let secret_after = read(&secret_file(Cfg::PATH, Cfg::NAME)).unwrap();
    assert_eq!(secret_before, secret_after, "secret must not be modified");
    assert!(secret_after.contains("sk-keep"));
    assert!(!secret_after.contains("sk-new"));
}

#[cfg(feature = "secrets")]
#[test]
fn create_preserves_orphan_secret_as_secret() {
    setup();

    // 阶段一：token 在 SECRETS 中，落盘主文件 + secret 文件
    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct CfgA {
        token: String,
        name: String,
    }
    impl Config for CfgA {
        const PATH: &'static str = "create_preserves_orphan_secret_as_secret";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let a = CfgA {
        token: "sk-orphan".into(),
        name: "alice".into(),
    };
    CfgA::create_file(Some(&a)).unwrap();

    // 删除主文件、保留 secret 文件，制造「孤儿 secret」
    std::fs::remove_file(main_file(CfgA::PATH, CfgA::NAME)).unwrap();
    assert!(secret_file(CfgA::PATH, CfgA::NAME).exists());

    // 阶段二：SECRETS 不再声明 token，但旧 secret 文件里仍有 token。
    // 新版 create 读取旧 secret 扩展规则 → token 仍被抽出，明文不泄漏到主文件。
    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct CfgB {
        token: String,
        name: String,
    }
    impl Config for CfgB {
        const PATH: &'static str = "create_preserves_orphan_secret_as_secret";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &[];
    }

    let b = CfgB {
        token: "sk-orphan".into(),
        name: "alice".into(),
    };
    CfgB::create_file(Some(&b)).unwrap();

    let main = read(&main_file(CfgB::PATH, CfgB::NAME)).unwrap();
    assert!(main.contains(PLACEHOLDER), "main should keep placeholder: {main}");
    assert!(!main.contains("sk-orphan"), "secret leaked into main: {main}");
    assert!(
        read(&secret_file(CfgB::PATH, CfgB::NAME))
            .unwrap()
            .contains("sk-orphan")
    );
    assert_eq!(CfgB::load_file(false).unwrap(), b);
}

#[cfg(feature = "secrets")]
#[test]
fn atomic_write_leaves_no_temp_files() {
    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        token: String,
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "atomic_write_leaves_no_temp_files";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let cfg = Cfg {
        token: "sk-tmp".into(),
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();
    Cfg::save_file(&cfg).unwrap();

    for dir in [
        config_path().unwrap().join(Cfg::PATH),
        config_path().unwrap().join(Cfg::PATH).join(".secrets"),
    ] {
        let temps: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.ends_with(".tmp"))
            })
            .collect();
        assert!(temps.is_empty(), "temp files left behind: {temps:?}");
    }
}

// ---------------------------------------------------------------------------
// 机密文件权限限制
// ---------------------------------------------------------------------------

#[cfg(all(unix, feature = "secrets"))]
#[test]
fn secret_file_created_with_restricted_permissions() {
    use std::os::unix::fs::PermissionsExt;

    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        token: String,
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "secret_file_created_with_restricted_permissions";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let cfg = Cfg {
        token: "sk-perm".into(),
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    let mode = std::fs::metadata(secret_file(Cfg::PATH, Cfg::NAME))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "secret file mode = {mode:o}");
}

#[cfg(all(unix, feature = "secrets"))]
#[test]
fn legacy_secret_file_permissions_are_tightened() {
    use std::os::unix::fs::PermissionsExt;

    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        token: String,
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "legacy_secret_file_permissions_are_tightened";
        const NAME: &'static str = "config";
        const SECRETS: &'static [&'static str] = &["token"];
    }

    let cfg = Cfg {
        token: "sk-legacy".into(),
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    // 模拟旧版文件：权限过宽（0644）
    let sp = secret_file(Cfg::PATH, Cfg::NAME);
    std::fs::set_permissions(&sp, std::fs::Permissions::from_mode(0o644)).unwrap();
    let before = std::fs::metadata(&sp).unwrap().permissions().mode() & 0o777;
    assert_eq!(before, 0o644);

    // 读取时修正权限
    assert_eq!(Cfg::load_file(false).unwrap().token, "sk-legacy");
    let after_load = std::fs::metadata(&sp).unwrap().permissions().mode() & 0o777;
    assert_eq!(after_load, 0o600, "mode after load = {after_load:o}");

    // 保存时也应收紧（先放宽，再 save）
    std::fs::set_permissions(&sp, std::fs::Permissions::from_mode(0o644)).unwrap();
    Cfg::save_file(&cfg).unwrap();
    let after_save = std::fs::metadata(&sp).unwrap().permissions().mode() & 0o777;
    assert_eq!(after_save, 0o600, "mode after save = {after_save:o}");
}

#[cfg(unix)]
#[test]
fn normal_file_permissions_untouched() {
    use std::os::unix::fs::PermissionsExt;

    setup();

    #[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Cfg {
        name: String,
    }
    impl Config for Cfg {
        const PATH: &'static str = "normal_file_permissions_untouched";
        const NAME: &'static str = "config";
    }

    let cfg = Cfg {
        name: "alice".into(),
    };
    Cfg::create_file(Some(&cfg)).unwrap();

    let mode = std::fs::metadata(main_file(Cfg::PATH, Cfg::NAME))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    // 普通文件走默认 umask，不应被强制改成 0600
    assert_ne!(mode, 0o600, "normal file mode = {mode:o}");
}
