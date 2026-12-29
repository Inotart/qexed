//! ROOT 覆写测试：未启用 `global-root` 时，宏生成的类型可通过
//! `ROOT = "..."` 指定根目录，无根方法不再返回 `NotInitialized`。

use qexed_config::Config;

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[qexed_config::app_config(ROOT = "./custom_root", PATH = "/", NAME = "rooted")]
struct Rooted {
    name: String,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[qexed_config::app_config(ROOT = "./mixed_root", "/", "mixed")]
struct Mixed {
    name: String,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
#[qexed_config::app_config(PATH = "/", NAME = "named_only", ROOT = "./named_root")]
struct NamedOnly {
    name: String,
}

#[test]
fn root_override_is_emitted() {
    assert_eq!(Rooted::ROOT, Some("./custom_root"));
    assert_eq!(Rooted::PATH, "/");
    assert_eq!(Rooted::NAME, "rooted");
    // root() 优先使用 ROOT 覆写，不依赖进程级全局根目录
    assert_eq!(
        Rooted::root().unwrap().as_ref(),
        std::path::Path::new("./custom_root")
    );
}

#[test]
fn mixed_and_named_forms_emit_root() {
    assert_eq!(Mixed::ROOT, Some("./mixed_root"));
    assert_eq!(Mixed::PATH, "/");
    assert_eq!(Mixed::NAME, "mixed");

    assert_eq!(NamedOnly::ROOT, Some("./named_root"));
    assert_eq!(NamedOnly::PATH, "/");
    assert_eq!(NamedOnly::NAME, "named_only");
}

#[test]
fn root_override_roundtrip_without_global_init() {
    static CWD_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = CWD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let original = std::env::current_dir().unwrap();
    let temp = std::env::temp_dir().join(format!(
        "qexed_config_root_override_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();
    std::env::set_current_dir(&temp).unwrap();

    const ROOT: &str = "macros_root_test_tmp";
    let _ = std::fs::remove_dir_all(ROOT);

    #[derive(Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
    #[qexed_config::app_config(ROOT = "macros_root_test_tmp", PATH = "sub", NAME = "roundtrip")]
    struct RoundTrip {
        name: String,
    }

    let cfg = RoundTrip {
        name: "ok".into(),
    };
    RoundTrip::save_file(&cfg).unwrap();
    assert!(std::path::Path::new(ROOT).join("sub").join("roundtrip.toml").exists());
    assert_eq!(RoundTrip::load_file(false).unwrap(), cfg);

    let _ = std::fs::remove_dir_all(ROOT);
    std::env::set_current_dir(original).unwrap();
    let _ = std::fs::remove_dir_all(&temp);
}
