//! 可选 AI 翻译扩展点契约测试（无硬依赖；默认与 Wiki 回退语义完全一致）。

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use qexed_code_of_conduct::{
    CodeOfConductRuntime, ConductAction, ConductCoreConfig, ContentSource,
    MemoryCodeOfConductProvider, PlayerResponse, TranslationError, TranslationProvider,
};
use uuid::Uuid;

struct StubTranslationProvider {
    calls: Arc<AtomicUsize>,
    response: Result<Option<String>, TranslationError>,
}

impl TranslationProvider for StubTranslationProvider {
    fn translate(
        &self,
        authoritative_text: &str,
        lang: &str,
        authoritative_lang: &str,
    ) -> Result<Option<String>, TranslationError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(authoritative_lang, "en_us");
        assert_eq!(lang, "zh_cn");
        match &self.response {
            Ok(Some(template)) => Ok(Some(template.replace("{src}", authoritative_text))),
            other => other.clone(),
        }
    }
}

fn runtime(ai_enabled: bool) -> CodeOfConductRuntime {
    let provider = Arc::new(MemoryCodeOfConductProvider::from_entries([(
        "en_us", "Be kind",
    )]));
    let runtime = CodeOfConductRuntime::with_memory_store(provider);
    runtime.apply_core_config(ConductCoreConfig {
        enable_code_of_conduct: true,
        enable_ai_translation: ai_enabled,
        ..ConductCoreConfig::default()
    });
    runtime
}

#[test]
fn without_provider_behavior_matches_wiki_en_us_fallback() {
    let runtime = runtime(true);
    assert!(!runtime.translation_state().has_provider());
    let player = Uuid::from_u128(200);
    runtime.set_player_locale(player, "zh_cn");
    let action = runtime.start_configuration(player);
    let packet = action.packet().expect("en_us fallback must be shown");
    assert_eq!(packet.code_of_conduct, "Be kind");
    assert_eq!(
        runtime.selected_content("zh_cn").expect("content").source,
        ContentSource::DefaultFallback
    );
    assert_eq!(
        runtime.handle_response(player, PlayerResponse::Acknowledge),
        ConductAction::AllowPlay
    );
}

#[test]
fn disabled_ai_translation_never_calls_provider() {
    let runtime = runtime(false);
    let calls = Arc::new(AtomicUsize::new(0));
    runtime.set_translation_provider(Some(Arc::new(StubTranslationProvider {
        calls: calls.clone(),
        response: Ok(Some("中文：{src}".into())),
    })));
    let selected = runtime.selected_content("zh_cn").expect("content");
    assert_eq!(selected.source, ContentSource::DefaultFallback);
    assert_eq!(selected.text, "Be kind");
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[test]
fn provider_result_is_displayed_versioned_and_persisted_via_callback() {
    let runtime = runtime(true);
    let calls = Arc::new(AtomicUsize::new(0));
    runtime.set_translation_provider(Some(Arc::new(StubTranslationProvider {
        calls: calls.clone(),
        response: Ok(Some("中文：{src}".into())),
    })));
    let saved = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
    let saved_clone = saved.clone();
    runtime.set_save_translation_callback(Some(Arc::new(move |lang, text| {
        saved_clone.lock().unwrap_or_else(|e| e.into_inner()).push((lang.into(), text.into()));
    })));

    let player = Uuid::from_u128(201);
    runtime.set_player_locale(player, "zh_cn");
    assert_eq!(
        runtime.start_configuration(player).packet().unwrap().code_of_conduct,
        "中文：Be kind"
    );
    assert_eq!(runtime.selected_content("zh_cn").unwrap().source, ContentSource::Translation);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(saved.lock().unwrap().as_slice(), &[("zh_cn".into(), "中文：Be kind".into())]);
    assert_eq!(
        runtime.handle_response(player, PlayerResponse::Acknowledge),
        ConductAction::AllowPlay
    );

    // 缓存命中不再请求 provider；权威文本变更后缓存失效并重新翻译。
    let p2 = Uuid::from_u128(202);
    runtime.set_player_locale(p2, "zh_cn");
    assert_eq!(
        runtime.start_configuration(p2).packet().unwrap().code_of_conduct,
        "中文：Be kind"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let provider = Arc::new(MemoryCodeOfConductProvider::from_entries([("en_us", "Be nicer")]));
    runtime.set_translation_provider(None);
    let runtime2 = CodeOfConductRuntime::new(provider.clone(), runtime.accepted_store());
    runtime2.apply_core_config(ConductCoreConfig {
        enable_code_of_conduct: true,
        enable_ai_translation: true,
        ..ConductCoreConfig::default()
    });
    runtime2.set_translation_provider(Some(Arc::new(StubTranslationProvider {
        calls: calls.clone(),
        response: Ok(Some("中文：{src}".into())),
    })));
    runtime2.set_player_locale(p2, "zh_cn");
    assert_eq!(
        runtime2.start_configuration(p2).packet().unwrap().code_of_conduct,
        "中文：Be nicer"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn provider_none_or_error_falls_back_immediately_and_async_push_works() {
    for response in [Ok(None), Err(TranslationError::Unavailable("qexed.openai.api"))] {
        let runtime = runtime(true);
        let calls = Arc::new(AtomicUsize::new(0));
        runtime.set_translation_provider(Some(Arc::new(StubTranslationProvider {
            calls: calls.clone(),
            response,
        })));
        let selected = runtime.selected_content("zh_cn").expect("immediate fallback");
        assert_eq!(selected.lang, "en_us");
        assert_eq!(selected.text, "Be kind");
        assert_eq!(selected.source, ContentSource::DefaultFallback);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // 外部异步任务完成后回填译文（真实接线由主会话交 qexed.openai.api 完成）。
        assert!(runtime.publish_translation("zh_cn", "§a中文准则", "Be kind"));
        let selected = runtime.selected_content("zh_cn").expect("cached translation");
        assert_eq!(selected.text, "中文准则");
        assert_eq!(selected.source, ContentSource::Translation);
    }
}
