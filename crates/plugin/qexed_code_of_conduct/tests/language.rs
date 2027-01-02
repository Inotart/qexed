//! `qexed_code_of_conduct` 公共提示文案多语言接入测试（准则正文仍由 `<lang>.txt` 提供）。

use std::sync::Arc;

use qexed_code_of_conduct::conduct::{
    CONDUCT_DENIED_FALLBACK, CONDUCT_TITLE_FALLBACK, CONDUCT_VERSION_NOTICE_FALLBACK,
    ConductLanguage, ContentVersion, MemoryCodeOfConductProvider, conduct_denied,
    conduct_title, conduct_version_notice,
};
use qexed_code_of_conduct::runtime::CodeOfConductRuntime;
use qexed_kernel::PluginHost;
use qexed_language::{ClientLocaleLookup, LanguageService, LocalLanguageService, QexedLanguagePlugin};
use uuid::Uuid;

fn language_registry(zh_client: &str) -> (qexed_kernel::ServiceRegistry, Arc<LocalLanguageService>) {
    let mut host = PluginHost::new(std::env::temp_dir());
    let service = Arc::new(LocalLanguageService::new());
    let zh = zh_client.to_string();
    service.attach_client_locales(Arc::new(move |client: &str| {
        (client == zh).then(|| "zh_cn".to_string())
    }) as Arc<dyn ClientLocaleLookup>);
    let id = host
        .add_plugin(
            QexedLanguagePlugin::manifest(),
            Box::new(QexedLanguagePlugin::with_service(service.clone())),
        )
        .unwrap();
    host.enable(&id).unwrap();
    (host.shared().services().clone(), service)
}

#[test]
fn conduct_prompts_follow_client_locale_bridge_and_fallback_to_english() {
    let zh_client = "11111111-1111-1111-1111-111111111111";
    let (services, _) = language_registry(zh_client);
    let lang = ConductLanguage::new(services);

    assert_eq!(lang.t_for_client("conduct.title", zh_client, CONDUCT_TITLE_FALLBACK), "行为准则");
    assert_eq!(conduct_title(&lang, "zh_cn"), "行为准则");
    assert_eq!(
        conduct_denied(&lang, "zh_cn"),
        "你必须接受行为准则才能加入此服务器。"
    );
    assert_eq!(
        conduct_version_notice(&lang, "zh_cn", 42),
        "行为准则已更新（版本 42），请查看并接受。"
    );

    // 未记录客户端语言 / en_us → 英文原文。
    assert_eq!(conduct_title(&lang, "en_us"), "Code of Conduct");
    assert_eq!(conduct_denied(&lang, "en_us"), CONDUCT_DENIED_FALLBACK);
    assert_eq!(
        conduct_version_notice(&lang, "en_us", 42),
        "The code of conduct has been updated (version 42). Please review and accept it."
    );
    assert_eq!(
        conduct_title(&lang, "22222222-2222-2222-2222-222222222222"),
        CONDUCT_TITLE_FALLBACK
    );

    // 未知 key → 英文回退。
    assert_eq!(
        lang.t_for_client("conduct.unknown.key", zh_client, "English fallback"),
        "English fallback"
    );
    // 无 LanguageService → 英文回退（既有行为不变）。
    let none = ConductLanguage::default();
    assert_eq!(conduct_title(&none, "zh_cn"), CONDUCT_TITLE_FALLBACK);
    assert_eq!(conduct_denied(&none, "zh_cn"), CONDUCT_DENIED_FALLBACK);
    assert_eq!(
        conduct_version_notice(&none, "zh_cn", 42),
        CONDUCT_VERSION_NOTICE_FALLBACK.replace("%{version}", "42")
    );
}

#[test]
fn runtime_prompts_use_client_locale_and_do_not_alter_conduct_body_or_version() {
    let zh_client = "11111111-1111-1111-1111-111111111111";
    let (services, _) = language_registry(zh_client);
    let provider = Arc::new(MemoryCodeOfConductProvider::from_entries([
        ("en_us", "Be nice"),
        ("zh_cn", "请友善"),
    ]));
    let runtime = CodeOfConductRuntime::with_memory_store(provider);
    runtime.set_language_services(services);
    runtime.apply_core_config(qexed_code_of_conduct::config::ConductCoreConfig {
        enable_code_of_conduct: true,
        ..Default::default()
    });

    let player = Uuid::parse_str(zh_client).unwrap();
    runtime.set_player_locale(player, "zh_cn");
    assert_eq!(runtime.title(player), "行为准则");
    assert_eq!(runtime.denial_message(player), "你必须接受行为准则才能加入此服务器。");

    // 版本提示与正文版本独立，不改变 ClientboundCodeOfConductPacket 的哈希口径。
    let version = ContentVersion::of("请友善");
    assert_eq!(
        runtime.version_notice(player, version),
        format!("行为准则已更新（版本 {}），请查看并接受。", version.raw())
    );
    let action = runtime.start_configuration(player);
    assert!(action.packet().is_some());
    assert_eq!(action.packet().unwrap().code_of_conduct, "请友善");
    assert_eq!(ContentVersion::of(&action.packet().unwrap().code_of_conduct), version);

    let other = Uuid::from_u128(0x9999);
    assert_eq!(runtime.title(other), CONDUCT_TITLE_FALLBACK);
    assert_eq!(runtime.denial_message(other), CONDUCT_DENIED_FALLBACK);
}
