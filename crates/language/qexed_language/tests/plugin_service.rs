//! `qexed.language` 内置插件契约与无网络依赖门禁测试。

use std::sync::Arc;

use qexed_doc::DocSchema;
use qexed_kernel::{PluginConfigRead, PluginHost, PluginRuntime, PluginState};
use qexed_language::{
    ClientLocaleLookup, LanguageService, LocalLanguageService, QexedLanguagePlugin,
    available_locales, current_locale, set_locale, t,
};

fn test_schema() -> DocSchema {
    DocSchema {
        name: "LanguageConfig".into(),
        key: "qexed.crates.language.config.LanguageConfig".into(),
        secrets: vec![],
        secret_placeholder: String::new(),
        values: Default::default(),
        fields: vec![],
        document: None,
    }
}

#[test]
fn plugin_registers_typed_language_service_and_rolls_back_on_disable() {
    let mut host = PluginHost::new(std::env::temp_dir());
    let id = host
        .add_plugin(
            QexedLanguagePlugin::manifest(),
            Box::new(QexedLanguagePlugin::with_service(Arc::new(
                LocalLanguageService::new(),
            ))),
        )
        .expect("add qexed.language");
    host.enable(&id).expect("enable qexed.language");
    assert_eq!(host.plugin_state(&id), Some(PluginState::Enabled));

    let shared = host.shared();
    let service = shared
        .services()
        .require::<dyn LanguageService>()
        .expect("LanguageService must be provided");
    assert!(shared.services().require::<LocalLanguageService>().is_ok());

    assert_eq!(
        service.t("qexed.server.started", "zh_cn"),
        "Qexed 服务器已启动，监听 %{addr}"
    );
    assert_eq!(
        service.t("qexed.server.started", "en_us"),
        "Qexed server started, listening on %{addr}"
    );
    assert_eq!(service.t("qexed.unknown.key", "zh-CN"), "qexed.unknown.key");
    assert_eq!(service.current_locale(), "zh-CN");
    assert_eq!(service.available_locales(), vec!["en_us", "zh-CN"]);

    service.set_locale("en_us");
    assert_eq!(service.current_locale(), "en_us");
    let mut schema = test_schema();
    service.translate_schema(&mut schema, "zh-CN");
    assert_eq!(schema.document.as_deref(), Some("语言"));
    service.translate_schema(&mut schema, "en_us");
    assert_eq!(schema.document.as_deref(), Some("Language"));

    let injected = service
        .set_translations("ja_jp", r#"{"custom.hello":"こんにちは"}"#)
        .expect("inject translation table");
    assert_eq!(injected, 1);
    assert_eq!(service.t("custom.hello", "ja_jp"), "こんにちは");

    host.disable(&id).expect("disable qexed.language");
    assert!(shared.services().require::<dyn LanguageService>().is_err());
    assert!(shared.services().require::<LocalLanguageService>().is_err());

    // 重新启用后服务重新注册，运行期注入表已随 on_cleanup 回滚。
    host.enable(&id).expect("re-enable qexed.language");
    let service = shared
        .services()
        .require::<dyn LanguageService>()
        .expect("LanguageService re-provided");
    assert_eq!(service.current_locale(), "zh-CN");
    assert_eq!(service.available_locales(), vec!["en_us", "zh-CN"]);
    assert_eq!(service.t("custom.hello", "ja_jp"), "custom.hello");
}

#[test]
fn client_locale_bridge_selects_translation_and_defaults_to_en_us() {
    let mut host = PluginHost::new(std::env::temp_dir());
    let service = Arc::new(LocalLanguageService::new());
    let id = host
        .add_plugin(
            QexedLanguagePlugin::manifest(),
            Box::new(QexedLanguagePlugin::with_service(service.clone())),
        )
        .expect("add plugin");
    host.enable(&id).expect("enable plugin");

    let zh_player = "11111111-1111-1111-1111-111111111111";
    let en_player = "22222222-2222-2222-2222-222222222222";
    struct CoreLocalesStub {
        zh: String,
        en: String,
    }
    impl ClientLocaleLookup for CoreLocalesStub {
        fn client_locale_opt(&self, client: &str) -> Option<String> {
            if client == self.zh {
                Some("zh_cn".into())
            } else if client == self.en {
                Some("en_us".into())
            } else {
                None
            }
        }
    }
    service.attach_client_locales(Arc::new(CoreLocalesStub {
        zh: zh_player.to_string(),
        en: en_player.to_string(),
    }) as Arc<dyn ClientLocaleLookup>);

    let via_registry = host
        .shared()
        .services()
        .require::<dyn LanguageService>()
        .expect("LanguageService");
    assert_eq!(
        via_registry.t_for_client("qexed.server.started", zh_player),
        "Qexed 服务器已启动，监听 %{addr}"
    );
    assert_eq!(
        via_registry.t_for_client("qexed.server.started", en_player),
        "Qexed server started, listening on %{addr}"
    );
    // 未记录客户端语言 → en_us。
    assert_eq!(
        via_registry.t_for_client("qexed.server.started", "unknown-player"),
        "Qexed server started, listening on %{addr}"
    );

    let mut schema = test_schema();
    via_registry.translate_schema_for_client(&mut schema, zh_player);
    assert_eq!(schema.document.as_deref(), Some("语言"));
    via_registry.translate_schema_for_client(&mut schema, en_player);
    assert_eq!(schema.document.as_deref(), Some("Language"));
}

#[test]
fn config_read_event_updates_default_locale() {
    let mut host = PluginHost::new(std::env::temp_dir());
    let service = Arc::new(LocalLanguageService::new());
    let id = host
        .add_plugin(
            QexedLanguagePlugin::manifest(),
            Box::new(QexedLanguagePlugin::with_service(service.clone())),
        )
        .expect("add plugin");
    host.enable(&id).expect("enable plugin");

    let mut event = PluginConfigRead {
        plugin_id: QexedLanguagePlugin::ID.to_string(),
        name: "language".to_string(),
        content: Some(r#"{"enable":true,"language":"en_us"}"#.to_string()),
        error: None,
    };
    assert_eq!(host.shared().events().publish_to_plugin(QexedLanguagePlugin::ID, &mut event), 1);
    assert_eq!(service.current_locale(), "en_us");
}

#[test]
fn global_api_stays_available_for_existing_callers() {
    let previous = current_locale();
    set_locale("en_us");
    assert_eq!(t("qexed.server.stopping"), "Qexed server is shutting down");
    assert_eq!(available_locales(), vec!["en_us", "zh-CN"]);
    set_locale(&previous);
    assert_eq!(t("qexed.server.stopping"), "Qexed 服务器正在关闭");
}

#[test]
fn builtin_plugin_has_no_network_dependencies() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo_toml = std::fs::read_to_string(dir.join("Cargo.toml")).expect("Cargo.toml");
    for forbidden in ["reqwest", "tokio", "toml_edit", "qexed_toml", "\ntoml "] {
        assert!(
            !cargo_toml.contains(forbidden),
            "qexed_language Cargo.toml must not depend on `{forbidden}`"
        );
    }
    for source in ["src/lib.rs", "src/service.rs", "src/config.rs", "src/plugin.rs", "src/error.rs"] {
        let code = std::fs::read_to_string(dir.join(source)).expect(source);
        assert!(!code.contains("reqwest"), "{source} must not use reqwest");
        assert!(!code.contains("tokio"), "{source} must not use tokio");
        assert!(!code.contains("http://") && !code.contains("https://"), "{source} must not hardcode remote urls");
        assert!(!code.contains("println!") && !code.contains("eprintln!"), "{source} must not use println macros");
    }
    let manifest = QexedLanguagePlugin::manifest();
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert!(!manifest.capabilities.net);
}
