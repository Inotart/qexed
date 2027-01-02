//! `qexed_title` 集成验收：779 帧、指令、状态机、Tab 候选、API、顶替/恢复与生命周期。

use std::sync::{Arc, Mutex};

use qexed_kernel::{
    KernelError, KernelShared, Plugin, PluginConfigRead, PluginContext, PluginHost, PluginId,
    PluginManifest, PluginRuntime,
};
use qexed_sdk_core::CoreSdk;
use qexed_title::codec::{
    PACKET_CLEAR_TITLES, PACKET_ID_CLEAR_TITLES, PACKET_ID_SET_ACTION_BAR_TEXT,
    PACKET_ID_SET_SUBTITLE_TEXT, PACKET_ID_SET_TITLE_TEXT, PACKET_ID_SET_TITLES_ANIMATION,
    PACKET_SET_ACTION_BAR_TEXT, PACKET_SET_SUBTITLE_TEXT, PACKET_SET_TITLE_TEXT,
    PACKET_SET_TITLES_ANIMATION, TitleFrame, decode_frames, encode_join_frames, validate_component,
};
use qexed_title::command::{
    COMMAND_NAME, TargetResolver, TitleCommand, TitleTarget, USAGE, arg_candidates, parse_args,
    parse_ticks, response_text,
};
use qexed_title::config::{CONFIG_NAME, TitleConfig};
use qexed_title::service::{DefaultTitleHook, TitleHook, TitleRegistry, TitleService};
use qexed_title::title::{ACTIONBAR_TICKS, PlayerTitleState, TitleKind, TitleTimes};
use qexed_title::{
    PLUGIN_ID, QexedTitlePlugin, apply_title_command, encode_title_frames, register_title_hook,
    register_title_hook_with_priority, title_service,
};
use serde_json::json;

fn test_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_title_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}

fn enable_plugin(
    tag: &str,
    plugin: QexedTitlePlugin,
) -> (PluginHost, Arc<CoreSdk>, Arc<KernelShared>) {
    let mut host = PluginHost::new(test_root(tag));
    let core = Arc::new(CoreSdk::new());
    let shared = host.shared();
    shared.services().provide(core.clone()).unwrap();
    host.add_plugin(QexedTitlePlugin::manifest(), Box::new(plugin))
        .unwrap();
    host.enable(&PluginId::new(PLUGIN_ID)).unwrap();
    (host, core, shared)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn manifest_declares_static_id_and_title_services() {
    let manifest = QexedTitlePlugin::manifest();
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(manifest.version, "0.1.0");
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert_eq!(manifest.provides.services, vec!["qexed:title_service", "qexed:title_registry"]);
    assert_eq!(
        (PACKET_ID_SET_TITLE_TEXT, PACKET_ID_SET_SUBTITLE_TEXT, PACKET_ID_SET_ACTION_BAR_TEXT),
        (117, 115, 90)
    );
    assert_eq!(
        (PACKET_ID_SET_TITLES_ANIMATION, PACKET_ID_CLEAR_TITLES),
        (118, 15)
    );
    assert_eq!(
        [
            PACKET_SET_TITLE_TEXT,
            PACKET_SET_SUBTITLE_TEXT,
            PACKET_SET_ACTION_BAR_TEXT,
            PACKET_SET_TITLES_ANIMATION,
            PACKET_CLEAR_TITLES,
        ],
        [
            "minecraft:set_title_text",
            "minecraft:set_subtitle_text",
            "minecraft:set_action_bar_text",
            "minecraft:set_titles_animation",
            "minecraft:clear_titles",
        ]
    );
}

#[test]
fn all_five_779_frame_kinds_roundtrip_with_golden_bytes() {
    let frames = vec![
        TitleFrame::SetTitlesAnimation {
            fade_in: 10,
            stay: 70,
            fade_out: 20,
        },
        TitleFrame::SetTitleText {
            component: json!({"text": "Hello", "color": "gold"}),
        },
        TitleFrame::SetSubtitleText {
            component: json!("Subtitle"),
        },
        TitleFrame::SetActionBarText {
            component: json!(["Action", "Bar"]),
        },
        TitleFrame::ClearTitles { reset_times: false },
        TitleFrame::ClearTitles { reset_times: true },
    ];
    let bytes = encode_title_frames(&frames);
    assert_eq!(decode_frames(&bytes), Some(frames.clone()));
    assert_eq!(hex(&frames[0].encode().unwrap()), "760000000a0000004600000014");
    assert_eq!(frames[1].encode().unwrap()[0], 117);
    assert_eq!(frames[2].encode().unwrap()[0], 115);
    assert_eq!(frames[3].encode().unwrap()[0], 90);
    assert_eq!(frames[4].encode(), Some(vec![15, 0]));
    assert_eq!(frames[5].encode(), Some(vec![15, 1]));
    for frame in frames {
        assert_eq!(TitleFrame::decode(&frame.encode().unwrap()), Some(frame));
    }
    assert_eq!(
        encode_join_frames((10, 70, 20), Some(&json!("T")), Some(&json!("S"))),
        encode_title_frames(&[
            TitleFrame::SetTitlesAnimation {
                fade_in: 10,
                stay: 70,
                fade_out: 20,
            },
            TitleFrame::SetTitleText {
                component: json!("T"),
            },
            TitleFrame::SetSubtitleText {
                component: json!("S"),
            },
        ])
    );
}

#[test]
fn malformed_frames_are_strictly_rejected() {
    let frame = TitleFrame::SetTitleText {
        component: json!("Hello"),
    }
    .encode()
    .unwrap();
    for cut in 0..frame.len() {
        assert_eq!(TitleFrame::decode(&frame[..cut]), None, "cut={cut}");
    }
    let mut trailing = frame.clone();
    trailing.push(0);
    assert_eq!(TitleFrame::decode(&trailing), None);
    assert_eq!(decode_frames(&trailing), None);
    assert_eq!(TitleFrame::decode(&[0x80, 0x80, 0x80, 0x80, 0x10]), None);
    assert_eq!(TitleFrame::decode(&[0x7f]), None);

    for bad in [json!(12), json!(null), json!(false), json!([]), json!({})] {
        assert!(!validate_component(&bad));
        assert_eq!(
            TitleFrame::SetTitleText {
                component: bad.clone()
            }
            .encode(),
            None
        );
    }
    assert!(validate_component(&json!({"text": "x", "extra": [{"text": "y"}]})));
    assert_eq!(
        TitleFrame::SetTitlesAnimation {
            fade_in: -1,
            stay: 70,
            fade_out: 20,
        }
        .encode(),
        None
    );
    assert_eq!(
        TitleFrame::SetTitlesAnimation {
            fade_in: i32::MAX,
            stay: 1,
            fade_out: 0,
        }
        .encode(),
        None
    );
    assert_eq!(TitleFrame::decode(&[15, 2]), None);
    assert_eq!(TitleFrame::decode(&[118, 0, 0]), None);
}

#[test]
fn six_subcommands_parse_and_return_26_4_1_vanilla_responses() {
    let (host, core, _shared) = enable_plugin("commands", QexedTitlePlugin::new());
    assert_eq!(
        core.invoke_server_command("title", &["@a", "title", r#"{"text":"Hi"}"#]).as_deref(),
        Some("Showing new title for @a")
    );
    assert_eq!(
        core.invoke_server_command("title", &["@s", "subtitle", r#""Sub""#]).as_deref(),
        Some("Showing new subtitle for @s")
    );
    assert_eq!(
        core.invoke_server_command("title", &["@p", "actionbar", r#"["AB"]"#]).as_deref(),
        Some("Showing new actionbar title for @p")
    );
    assert_eq!(
        core.invoke_server_command("title", &["@a", "times", "10", "70", "20"]).as_deref(),
        Some("Changed title display times for @a")
    );
    assert_eq!(
        core.invoke_server_command("title", &["@a", "clear"]).as_deref(),
        Some("Cleared titles for @a")
    );
    assert_eq!(
        core.invoke_server_command("title", &["@a", "reset"]).as_deref(),
        Some("Reset title options for @a")
    );
    assert_eq!(core.invoke_server_command("title", &["@a", "bogus"]).as_deref(), Some(USAGE));
    assert_eq!(
        core.invoke_server_command("title", &["@a", "title", "not-json"]).as_deref(),
        Some("Invalid title component JSON")
    );
    assert_eq!(
        core.invoke_server_command("title", &["@a", "times", "1", "2", "3", "4"]).as_deref(),
        Some(USAGE)
    );
    drop(host);
}

#[test]
fn default_and_custom_times_with_time_units() {
    let service = title_service();
    let registry = TitleRegistry::new();
    registry.register_default(PLUGIN_ID, Arc::new(DefaultTitleHook::new(service.clone())));
    assert_eq!(service.state("@a"), None);
    assert_eq!(service.config().times(), TitleTimes::VANILLA);

    assert_eq!(
        apply_title_command(&registry, &["@a", "times", "1s", "3s", "5t"], &qexed_title::command::PlaceholderTargetResolver),
        "Changed title display times for @a"
    );
    assert_eq!(
        service.state("@a").unwrap().times,
        TitleTimes::new(20, 60, 5).unwrap()
    );
    assert_eq!(parse_ticks("0.5d"), Some(12_000));
    assert_eq!(parse_ticks("-1"), None);
    assert_eq!(parse_ticks("1x"), None);
    assert_eq!(
        apply_title_command(&registry, &["@a", "times", "-1", "70", "20"], &qexed_title::command::PlaceholderTargetResolver),
        "Invalid title time (expected 0..=2147483647 ticks)"
    );
    assert_eq!(service.state("@a").unwrap().times.total_ticks(), 85);
}

#[test]
fn clear_and_reset_follow_vanilla_hud_semantics() {
    let service = title_service();
    service.set_times("@a", TitleTimes::new(2, 3, 4).unwrap());
    assert_eq!(
        service.show_title("@a", TitleKind::Title, json!("T")),
        Some(TitleFrame::SetTitleText { component: json!("T") })
    );
    assert_eq!(service.state("@a").unwrap().title_remaining, 9);

    assert_eq!(service.clear("@a"), TitleFrame::ClearTitles { reset_times: false });
    let state = service.state("@a").unwrap();
    assert_eq!((state.title, state.subtitle, state.title_remaining), (None, None, 0));
    assert_eq!(state.times, TitleTimes::new(2, 3, 4).unwrap());

    assert_eq!(service.reset("@a"), TitleFrame::ClearTitles { reset_times: true });
    assert_eq!(service.state("@a").unwrap().times, TitleTimes::VANILLA);
}

#[test]
fn per_tick_expiry_clears_title_subtitle_and_actionbar() {
    let service = title_service();
    service.set_times("@a", TitleTimes::new(2, 3, 1).unwrap());
    service.show_title("@a", TitleKind::Title, json!("T")).unwrap();
    service.show_title("@a", TitleKind::Subtitle, json!("S")).unwrap();
    service.show_title("@a", TitleKind::ActionBar, json!("AB")).unwrap();
    let state = service.state("@a").unwrap();
    assert_eq!((state.title_remaining, state.actionbar_remaining), (6, ACTIONBAR_TICKS));
    assert!(state.has_active_title());
    assert!(state.has_active_actionbar());

    for _ in 0..6 {
        assert!(service.tick().is_empty());
    }
    let state = service.state("@a").unwrap();
    assert!(!state.has_active_title());
    assert_eq!((state.title, state.subtitle), (None, None));
    assert_eq!(state.actionbar_remaining, ACTIONBAR_TICKS - 6);

    for _ in 0..(ACTIONBAR_TICKS - 6) {
        service.tick();
    }
    assert!(!service.state("@a").unwrap().has_active_actionbar());
}

#[test]
fn tab_candidates_and_registered_command_suggestions() {
    let players = vec!["Alice".to_string()];
    assert_eq!(
        arg_candidates(&["title"], "", &players),
        vec!["@a", "@p", "@r", "@s", "Alice"]
    );
    assert_eq!(arg_candidates(&["title", "@a"], "s", &players), vec!["subtitle"]);
    assert_eq!(
        arg_candidates(&["title", "@a", "times"], "7", &players),
        vec!["70t"]
    );
    assert!(arg_candidates(&["title", "@a", "reset"], "", &players).is_empty());

    let (_host, core, _shared) = enable_plugin("suggestions", QexedTitlePlugin::new());
    assert!(core
        .server_commands()
        .iter()
        .any(|info| info.name == COMMAND_NAME && info.plugin.as_str() == PLUGIN_ID));
    assert_eq!(
        core.server_command_suggestions(&["title"], "@", &[]),
        vec!["@a", "@p", "@r", "@s"]
    );
    assert_eq!(
        core.server_command_suggestions(&["title", "@a"], "c", &[]),
        vec!["clear"]
    );
}

#[test]
fn other_plugins_can_call_api_and_subscribe_to_title_frames() {
    let service = title_service();
    let registry = TitleRegistry::new();
    registry.register_default(PluginId::new(PLUGIN_ID), Arc::new(DefaultTitleHook::new(service.clone())));
    let observed = Arc::new(Mutex::new(Vec::<(String, Vec<TitleFrame>)>::new()));
    let sink = observed.clone();
    let sub = registry.subscribe_fn(move |target, frames| {
        sink.lock().unwrap().push((target.to_string(), frames.to_vec()));
    });
    assert_eq!(registry.listener_count(), 1);

    registry.show_title("Alice", TitleKind::Title, json!({"text": "Welcome"}));
    registry.set_times("Alice", TitleTimes::new(5, 10, 5).unwrap());
    let frames = registry.drain_frames();
    assert_eq!(frames.len(), 2);
    assert_eq!(frames[0].0, "Alice");
    assert_eq!(
        decode_frames(&encode_title_frames(&[frames[0].1.clone(), frames[1].1.clone()])),
        Some(vec![frames[0].1.clone(), frames[1].1.clone()])
    );
    assert_eq!(
        registry.frames_for_join("Alice"),
        vec![
            TitleFrame::SetTitlesAnimation {
                fade_in: 5,
                stay: 10,
                fade_out: 5,
            },
            TitleFrame::SetTitleText {
                component: json!({"text": "Welcome"}),
            },
        ]
    );
    assert_eq!(observed.lock().unwrap().len(), 2);
    assert!(registry.unsubscribe(sub));
    registry.clear_title("Alice");
    assert_eq!(observed.lock().unwrap().len(), 2);
    assert_eq!(
        registry.state("Alice"),
        Some(PlayerTitleState {
            title: None,
            subtitle: None,
            actionbar: None,
            title_remaining: 0,
            actionbar_remaining: 0,
            times: TitleTimes::new(5, 10, 5).unwrap(),
        })
    );
}

#[test]
fn target_resolver_expands_selectors_for_core_integration() {
    struct OnlineResolver {
        sender: String,
        players: Vec<String>,
    }
    impl TargetResolver for OnlineResolver {
        fn resolve(&self, target: &TitleTarget) -> Vec<String> {
            match target {
                TitleTarget::AllPlayers => self.players.clone(),
                TitleTarget::SelfPlayer => vec![self.sender.clone()],
                TitleTarget::NearestPlayer | TitleTarget::RandomPlayer => {
                    self.players.first().cloned().into_iter().collect()
                }
                TitleTarget::Named(name) => self
                    .players
                    .iter()
                    .find(|player| player.eq_ignore_ascii_case(name))
                    .cloned()
                    .into_iter()
                    .collect(),
            }
        }
    }
    let registry = TitleRegistry::new();
    let service = TitleService::default();
    registry.register_default(PLUGIN_ID, Arc::new(DefaultTitleHook::new(service.clone())));
    let resolver = OnlineResolver {
        sender: "Alice".to_string(),
        players: vec!["Alice".to_string(), "Bob".to_string()],
    };
    assert_eq!(
        apply_title_command(&registry, &["@a", "title", r#""Hi""#], &resolver),
        "Showing new title for 2 players"
    );
    assert_eq!(
        apply_title_command(&registry, &["@s", "actionbar", r#""AB""#], &resolver),
        "Showing new actionbar title for Alice"
    );
    assert_eq!(
        apply_title_command(&registry, &["Bob", "clear"], &resolver),
        "Cleared titles for Bob"
    );
    assert!(service.state("Alice").unwrap().title.is_some());
    assert_eq!(service.state("Bob").unwrap().title, None);
    assert_eq!(
        response_text(&TitleCommand::Clear, &[]),
        "Cleared titles for 0 players"
    );
    assert_eq!(parse_args(&[]).map(|_| ()), Err(qexed_title::command::CommandError::Usage));
}

#[test]
fn no_config_event_keeps_vanilla_defaults() {
    let (host, core, shared) = enable_plugin("no_config", QexedTitlePlugin::new());
    let service: TitleService = (*shared.services().require::<TitleService>().unwrap()).clone();
    let registry: TitleRegistry = (*shared.services().require::<TitleRegistry>().unwrap()).clone();
    assert_eq!(service.config(), TitleConfig::default());
    assert_eq!(service.state("@a").map(|s| s.times), None);
    assert_eq!(registry.active_provider(), Some(PluginId::new(PLUGIN_ID)));
    assert_eq!(
        core.invoke_server_command("title", &["@a", "times", "10", "70", "20"]).as_deref(),
        Some("Changed title display times for @a")
    );
    assert!(shared
        .services()
        .require::<qexed_kernel::PluginConfigHost>()
        .is_err());
    drop(host);
}

#[test]
fn core_config_read_hot_updates_times_and_toggles_command() {
    let (host, core, shared) = enable_plugin("config", QexedTitlePlugin::new());
    let service: TitleService = (*shared.services().require::<TitleService>().unwrap()).clone();
    let mut event = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some(
            r#"{"default_fade_in":2,"default_stay":3,"default_fade_out":4,"enable_title_command":false}"#
                .to_string(),
        ),
        error: None,
    };
    assert_eq!(shared.events().publish_to_plugin(PLUGIN_ID, &mut event), 1);
    assert_eq!(service.config().times(), TitleTimes::new(2, 3, 4).unwrap());
    assert_eq!(core.invoke_server_command("title", &["@a", "clear"]), None);

    let mut bad = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some("{bad json".to_string()),
        error: None,
    };
    shared.events().publish_to_plugin(PLUGIN_ID, &mut bad);
    assert_eq!(service.config().times(), TitleTimes::new(2, 3, 4).unwrap());

    let mut enabled = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some(r#"{"enable_title_command":true}"#.to_string()),
        error: None,
    };
    shared.events().publish_to_plugin(PLUGIN_ID, &mut enabled);
    assert_eq!(service.config().times(), TitleTimes::VANILLA);
    assert_eq!(
        core.invoke_server_command("title", &["@a", "clear"]).as_deref(),
        Some("Cleared titles for @a")
    );
    drop(host);
}

#[test]
fn third_party_priority_override_and_cleanup_restores_default() {
    let (mut host, core, shared) = enable_plugin("override", QexedTitlePlugin::new());
    let registry: TitleRegistry = (*shared.services().require::<TitleRegistry>().unwrap()).clone();
    let service: TitleService = (*shared.services().require::<TitleService>().unwrap()).clone();
    registry.register_default(PluginId::new(PLUGIN_ID), Arc::new(DefaultTitleHook::new(service.clone())));

    let third = PluginId::new("third.party.title");
    let manifest = PluginManifest::parse_toml(
        r#"
id = "third.party.title"
version = "0.1.0"
api = "0.1"
runtime = "static"
entry = "third::Plugin"
"#,
    )
    .unwrap();
    host.add_plugin(manifest, Box::new(OverridePlugin { priority: 10 }))
        .unwrap();
    host.enable(&third).unwrap();

    assert!(registry.is_overridden());
    assert!(registry.has_third_party_override());
    assert_eq!(registry.active_provider(), Some(third.clone()));
    assert_eq!(
        core.invoke_server_command("title", &["@a", "title", r#""Hi""#]).as_deref(),
        Some("Third-party title")
    );
    assert_eq!(service.state("@a"), None);

    host.disable(&third).unwrap();
    assert!(!registry.has_third_party_override());
    assert_eq!(registry.active_provider(), Some(PluginId::new(PLUGIN_ID)));
    assert_eq!(
        core.invoke_server_command("title", &["@a", "title", r#""Hi""#]).as_deref(),
        Some("Showing new title for @a")
    );
    assert_eq!(
        service.state("@a").unwrap().title,
        Some(json!("Hi"))
    );
}

#[test]
fn plugin_lifecycle_registers_and_rolls_back_on_cleanup() {
    let (mut host, core, shared) = enable_plugin("lifecycle", QexedTitlePlugin::new());
    let id = PluginId::new(PLUGIN_ID);
    let registry: TitleRegistry = (*shared.services().require::<TitleRegistry>().unwrap()).clone();
    assert_eq!(registry.active_provider(), Some(id.clone()));
    assert_eq!(registry.override_count(), 0);
    assert_eq!(
        core.invoke_server_command("title", &["@a", "clear"]).as_deref(),
        Some("Cleared titles for @a")
    );
    assert_eq!(registry.pending_frame_count(), 1);

    host.disable(&id).unwrap();
    assert_eq!(core.invoke_server_command("title", &["@a", "clear"]), None);
    assert_eq!(registry.active_provider(), None);
    assert_eq!(registry.pending_frame_count(), 0);

    host.enable(&id).unwrap();
    assert_eq!(registry.active_provider(), Some(id));
    assert_eq!(
        core.invoke_server_command("title", &["@a", "reset"]).as_deref(),
        Some("Reset title options for @a")
    );
}

#[test]
fn explicit_config_and_with_service_injection() {
    let service = TitleService::default();
    service.set_times("Alice", TitleTimes::new(1, 2, 3).unwrap());
    let config = TitleConfig::from_core_json(r#"{"default_fade_in":4,"default_stay":5,"default_fade_out":6}"#).unwrap();
    let (host, core, shared) = enable_plugin(
        "injection",
        QexedTitlePlugin::with_config(config).with_service(service.clone()),
    );
    let loaded: TitleService = (*shared.services().require::<TitleService>().unwrap()).clone();
    assert_eq!(loaded.config().times(), TitleTimes::new(4, 5, 6).unwrap());
    assert_eq!(loaded.state("Alice").unwrap().times, TitleTimes::new(4, 5, 6).unwrap());
    assert_eq!(
        core.invoke_server_command("title", &["Alice", "title", r#""Hi""#]).as_deref(),
        Some("Showing new title for Alice")
    );
    assert_eq!(loaded.state("Alice").unwrap().title_remaining, 15);
    drop(host);
}

#[test]
fn helper_registration_functions_auto_cleanup_on_disable() {
    let (mut host, _core, shared) = enable_plugin("helpers", QexedTitlePlugin::new());
    let registry: TitleRegistry = (*shared.services().require::<TitleRegistry>().unwrap()).clone();
    let third = PluginId::new("helper.title");
    let manifest = PluginManifest::parse_toml(
        r#"
id = "helper.title"
version = "0.1.0"
api = "0.1"
runtime = "static"
entry = "helper::Plugin"
"#,
    )
    .unwrap();
    host.add_plugin(manifest, Box::new(HelperPlugin))
        .unwrap();
    host.enable(&third).unwrap();
    assert_eq!(registry.active_provider(), Some(third.clone()));
    assert_eq!(
        registry.show_title("Bob", TitleKind::Title, json!("X")),
        vec![TitleFrame::ClearTitles { reset_times: false }]
    );

    host.disable(&third).unwrap();
    assert_eq!(registry.active_provider(), Some(PluginId::new(PLUGIN_ID)));
    assert_eq!(
        registry.show_title("Bob", TitleKind::Title, json!("X")),
        vec![TitleFrame::SetTitleText { component: json!("X") }]
    );
}

struct OverridePlugin {
    priority: i32,
}

impl Plugin for OverridePlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        register_title_hook_with_priority(ctx, self.priority, Arc::new(AlwaysThirdParty))
    }
}

struct AlwaysThirdParty;

impl TitleHook for AlwaysThirdParty {
    fn show_title(&self, _target: &str, _kind: TitleKind, _component: serde_json::Value) -> Vec<TitleFrame> {
        vec![TitleFrame::ClearTitles { reset_times: false }]
    }

    fn set_times(&self, _target: &str, _times: TitleTimes) -> Vec<TitleFrame> {
        Vec::new()
    }

    fn clear(&self, _target: &str) -> Vec<TitleFrame> {
        Vec::new()
    }

    fn reset(&self, _target: &str) -> Vec<TitleFrame> {
        Vec::new()
    }

    fn tick(&self) -> Vec<(String, TitleFrame)> {
        Vec::new()
    }

    fn frames_for_join(&self, _target: &str) -> Vec<TitleFrame> {
        Vec::new()
    }

    fn state(&self, _target: &str) -> Option<PlayerTitleState> {
        None
    }

    fn command_response(&self, _target: &str, _command: &TitleCommand) -> Option<String> {
        Some("Third-party title".to_string())
    }
}

struct HelperPlugin;

impl Plugin for HelperPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        register_title_hook(ctx, Arc::new(AlwaysThirdParty))
    }
}
