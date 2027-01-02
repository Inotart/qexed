//! `qexed_time` 集成验收：原版语义、779 帧、Tab 候选、顶替/恢复与插件生命周期。

use std::sync::{Arc, Mutex, RwLock};

use qexed_kernel::{KernelShared, PluginConfigRead, PluginHost, PluginId, PluginRuntime};
use qexed_sdk_core::CoreSdk;
use qexed_time::clock::{PRESET_DAY, PRESET_MIDNIGHT, PRESET_NOON, TimePreset, TimeQuery, WorldClock};
use qexed_time::codec::{PACKET_SET_TIME, SetTimePacket, WorldClockState};
use qexed_time::command::{self, TimeAction, USAGE};
use qexed_time::config::{CONFIG_NAME, TimeConfig};
use qexed_time::hook::{DefaultTimeHook, TimeHook, TimeService};
use qexed_time::{PLUGIN_ID, QexedTimePlugin};

fn test_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_time_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}

fn enable_plugin(
    tag: &str,
    plugin: QexedTimePlugin,
) -> (PluginHost, Arc<CoreSdk>, Arc<KernelShared>) {
    let mut host = PluginHost::new(test_root(tag));
    let core = Arc::new(CoreSdk::new());
    let shared = host.shared();
    shared.services().provide(core.clone()).unwrap();
    host.add_plugin(QexedTimePlugin::manifest(), Box::new(plugin))
        .unwrap();
    host.enable(&PluginId::new(PLUGIN_ID)).unwrap();
    (host, core, shared)
}

#[test]
fn manifest_declares_static_id_and_time_service() {
    let manifest = QexedTimePlugin::manifest();
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(manifest.version, "0.1.0");
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert_eq!(manifest.provides.services, vec!["qexed:time"]);
}

#[test]
fn time_presets_and_add_set_query_follow_vanilla_semantics() {
    let mut clock = WorldClock::new(2 * 24_000 + 6_000);
    assert_eq!(clock.day(), 2);
    assert_eq!(clock.day_time(), PRESET_NOON);
    assert_eq!(clock.query(TimeQuery::Day), 2);
    assert_eq!(clock.query(TimeQuery::DayTime), 6_000);
    assert_eq!(clock.query(TimeQuery::Game), 54_000);

    assert_eq!(command::handle(&mut clock, &["set", "day"]), "Set the time to 1000");
    assert_eq!(clock.game_time(), 2 * 24_000 + PRESET_DAY);
    assert_eq!(clock.day(), 2);
    assert_eq!(command::handle(&mut clock, &["set", "midnight"]), "Set the time to 18000");
    assert_eq!(clock.game_time(), 2 * 24_000 + PRESET_MIDNIGHT);
    assert_eq!(command::handle(&mut clock, &["add", "100"]), "Added 100 to the time");
    assert_eq!(command::handle(&mut clock, &["query"]), "The time is 18100");
    assert_eq!(command::handle(&mut clock, &["query", "day"]), "The time is 2");
    assert_eq!(command::handle(&mut clock, &["set", "-1"]), "Set the time to 23999");
    assert_eq!(command::handle(&mut clock, &["bogus"]), USAGE);
}

#[test]
fn cross_day_add_set_and_negative_delta() {
    let mut clock = WorldClock::new(23_950);
    assert_eq!(clock.add(100), 24_050);
    assert_eq!((clock.day(), clock.day_time()), (1, 50));
    assert_eq!(clock.set(TimePreset::Noon), PRESET_NOON);
    assert_eq!(clock.game_time(), 24_000 + PRESET_NOON);
    assert_eq!(clock.add(-6_001), 23_999);
    assert_eq!((clock.day(), clock.day_time()), (0, 23_999));
    assert_eq!(clock.add(-100_000), 0);
    assert_eq!(clock.query(TimeQuery::Day), 0);
}

#[test]
fn advance_time_gamerule_and_tick_rate_are_configurable() {
    let mut clock = WorldClock::new(100).with_tick_rate(2.0);
    assert_eq!(clock.tick(), 101);
    assert_eq!(clock.advance(19), 120);
    clock.set_advance_time(false);
    assert_eq!(clock.tick(), 120);
    assert_eq!(clock.advance(50), 120);
    assert_eq!(clock.set(TimePreset::Day), PRESET_DAY);
    assert_eq!(clock.add(5), PRESET_DAY + 5);
    assert_eq!(
        clock.world_clock_state(),
        WorldClockState::overworld(PRESET_DAY + 5, 0.0, 0.0)
    );
    clock.set_advance_time(true);
    assert_eq!(clock.world_clock_state().rate, 2.0);
    assert_eq!(clock.set_tick_rate(-1.0), 1.0);
}

#[test]
fn set_time_packet_matches_779_golden_bytes_and_roundtrips() {
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    let from_clock = WorldClock::new(1000).set_time_packet();
    assert_eq!(hex(&from_clock.encode()), "00000000000003e80100e807000000003f800000");
    assert_eq!(SetTimePacket::decode(&from_clock.encode()), Some(from_clock));

    let golden = SetTimePacket::overworld(1000, 1000, 0.25, 1.0);
    assert_eq!(hex(&golden.encode()), "00000000000003e80100e8073e8000003f800000");
    assert_eq!(SetTimePacket::decode(&golden.encode()), Some(golden));

    let no_clock = SetTimePacket::without_clock(6000);
    assert_eq!(hex(&no_clock.encode()), "000000000000177000");
    assert_eq!(SetTimePacket::decode(&no_clock.encode()), Some(no_clock));

    let multi = SetTimePacket {
        game_time: 12_000,
        world_clock: Some(WorldClockState::overworld(12_000, 0.0, 1.0)),
        additional_clocks: vec![WorldClockState {
            clock_id: 1,
            total_ticks: 5_000,
            partial_tick: 0.5,
            rate: 0.0,
        }],
    };
    assert_eq!(SetTimePacket::decode(&multi.encode()), Some(multi));
    assert_eq!(PACKET_SET_TIME, "minecraft:set_time");
    assert_eq!(SetTimePacket::decode(&[0x00, 0x01]), None);
}

#[test]
fn tab_candidates_and_registered_command_suggestions() {
    let players = vec!["Alice".to_string()];
    assert_eq!(command::arg_candidates(&["time"], "", &players), vec!["set", "add", "query"]);
    assert_eq!(
        command::arg_candidates(&["time", "set"], "", &players),
        vec!["day", "noon", "night", "midnight"]
    );
    assert_eq!(
        command::arg_candidates(&["time", "query"], "d", &players),
        vec!["day", "daytime"]
    );
    assert!(command::arg_candidates(&["time", "add"], "", &players).is_empty());

    let (_host, core, _shared) = enable_plugin("suggestions", QexedTimePlugin::new());
    assert!(core
        .server_commands()
        .iter()
        .any(|info| info.name == "time" && info.plugin.as_str() == PLUGIN_ID));
    assert_eq!(
        core.server_command_suggestions(&["time"], "s", &[]),
        vec!["set"]
    );
    assert_eq!(
        core.server_command_suggestions(&["time", "set"], "m", &[]),
        vec!["midnight"]
    );
}

#[test]
fn core_sdk_dispatches_time_command_and_packet() {
    let (host, core, _shared) = enable_plugin("dispatch", QexedTimePlugin::new());
    let service: TimeService = (*host.shared().services().require::<TimeService>().unwrap()).clone();
    assert_eq!(
        core.invoke_server_command("time", &["set", "noon"]).as_deref(),
        Some("Set the time to 6000")
    );
    assert_eq!(
        core.invoke_server_command("time", &["add", "1000"]).as_deref(),
        Some("Added 1000 to the time")
    );
    assert_eq!(
        core.invoke_server_command("time", &["query"]).as_deref(),
        Some("The time is 7000")
    );
    assert_eq!(
        core.invoke_server_command("time", &["query", "game"]).as_deref(),
        Some("The time is 7000")
    );
    assert_eq!(service.query(TimeQuery::DayTime), 7000);
    assert_eq!(service.packet().game_time, 7000);
    assert_eq!(
        service.packet().world_clock,
        Some(WorldClockState::overworld(7000, 0.0, 1.0))
    );
}

#[test]
fn hook_priority_override_and_automatic_fallback_restore() {
    let service = TimeService::default();
    service.register_default(PluginId::new(PLUGIN_ID), Arc::new(DefaultTimeHook::new(service.clone())));
    assert!(!service.is_overridden());
    assert_eq!(service.active_provider(), Some(PluginId::new(PLUGIN_ID)));
    assert_eq!(service.execute(TimeAction::Query(TimeQuery::DayTime)), "The time is 0");

    struct FrozenHook;
    impl TimeHook for FrozenHook {
        fn snapshot(&self) -> qexed_time::clock::TimeSnapshot {
            qexed_time::clock::TimeSnapshot {
                game_time: 42_000,
                day_time: 18_000,
                day: 1,
                tick_rate: 1.0,
                advance_time: false,
            }
        }
        fn execute(&self, action: TimeAction) -> String {
            match action {
                TimeAction::Query(_) => "The time is 18000".to_string(),
                _ => "Frozen by third-party".to_string(),
            }
        }
    }

    let third = PluginId::new("third.party");
    service.register_with_priority(third.clone(), 10, Arc::new(FrozenHook));
    assert!(service.is_overridden());
    assert_eq!(service.active_provider(), Some(third.clone()));
    assert_eq!(service.execute(TimeAction::Query(TimeQuery::DayTime)), "The time is 18000");
    assert_eq!(service.snapshot().day, 1);
    // 内核级兜底依然可用时，第三方顶替不会破坏默认 hook 的底层时钟。
    service.remove_plugin(&third);
    assert!(!service.is_overridden());
    assert_eq!(service.active_provider(), Some(PluginId::new(PLUGIN_ID)));
    assert_eq!(service.execute(TimeAction::Query(TimeQuery::DayTime)), "The time is 0");
}

#[test]
fn time_change_listeners_receive_before_and_after_only_on_change() {
    let service = TimeService::default();
    service.register_default(PluginId::new(PLUGIN_ID), Arc::new(DefaultTimeHook::new(service.clone())));
    let events = Arc::new(Mutex::new(Vec::<(i64, i64)>::new()));
    let recorder = events.clone();
    let sub = service.subscribe_fn(move |before, after| {
        recorder.lock().unwrap().push((before.game_time, after.game_time));
    });
    assert_eq!(service.listener_count(), 1);
    assert_eq!(service.execute(TimeAction::Query(TimeQuery::DayTime)), "The time is 0");
    assert!(events.lock().unwrap().is_empty());
    service.add(6000);
    service.set(TimePreset::Day);
    assert_eq!(*events.lock().unwrap(), vec![(0, 6000), (6000, 1000)]);
    assert!(service.unsubscribe(sub));
    service.add(1);
    assert_eq!(events.lock().unwrap().len(), 2);
}

#[test]
fn default_semantics_without_any_core_config_event() {
    let (host, core, shared) = enable_plugin("no_config", QexedTimePlugin::new());
    let service: TimeService = (*shared.services().require::<TimeService>().unwrap()).clone();
    let snap = service.snapshot();
    assert_eq!((snap.game_time, snap.day_time, snap.day), (0, 0, 0));
    assert_eq!(snap.tick_rate, 1.0);
    assert!(snap.advance_time);
    assert_eq!(service.tick(), 1);
    assert_eq!(core.invoke_server_command("time", &["query"]).as_deref(), Some("The time is 1"));
    // 没有 PluginConfigHost 时 request_config_read 安全返回 false，不阻塞启用。
    assert!(shared
        .services()
        .require::<qexed_kernel::PluginConfigHost>()
        .is_err());
    drop(host);
}

#[test]
fn core_config_read_hot_updates_runtime_and_invalid_json_is_ignored() {
    let (host, core, shared) = enable_plugin("config", QexedTimePlugin::new());
    let service: TimeService = (*shared.services().require::<TimeService>().unwrap()).clone();
    let plugin = host.plugin_state(&PluginId::new(PLUGIN_ID));
    assert_eq!(plugin, Some(qexed_kernel::PluginState::Enabled));

    let mut event = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some(r#"{"game_time":48000,"tick_rate":2.5,"advance_time":false}"#.to_string()),
        error: None,
    };
    assert_eq!(shared.events().publish_to_plugin(PLUGIN_ID, &mut event), 1);
    let snap = service.snapshot();
    assert_eq!(snap.tick_rate, 2.5);
    assert!(!snap.advance_time);
    // 热更新不重置运行中的世界时间。
    assert_eq!(snap.game_time, 0);
    assert_eq!(service.packet().world_clock.unwrap().rate, 0.0);
    assert_eq!(core.invoke_server_command("time", &["set", "noon"]).as_deref(), Some("Set the time to 6000"));

    let mut bad = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some("{bad json".to_string()),
        error: None,
    };
    shared.events().publish_to_plugin(PLUGIN_ID, &mut bad);
    assert_eq!(service.snapshot().tick_rate, 2.5);

    let mut removed = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: None,
        error: None,
    };
    shared.events().publish_to_plugin(PLUGIN_ID, &mut removed);
    assert_eq!(service.snapshot().tick_rate, 1.0);
    assert!(service.snapshot().advance_time);
}

#[test]
fn explicit_initial_config_initializes_clock() {
    let config = TimeConfig::from_core_json(r#"{"game_time":49000,"tick_rate":1.5,"advance_time":false}"#).unwrap();
    let (host, core, shared) = enable_plugin("initial", QexedTimePlugin::with_config(config));
    let service: TimeService = (*shared.services().require::<TimeService>().unwrap()).clone();
    assert_eq!(service.snapshot().game_time, 49_000);
    assert_eq!(service.snapshot().day, 2);
    assert_eq!(service.snapshot().day_time, 1_000);
    assert_eq!(service.snapshot().tick_rate, 1.5);
    assert_eq!(core.invoke_server_command("time", &["query", "day"]).as_deref(), Some("The time is 2"));
    drop(host);
}

#[test]
fn plugin_lifecycle_registers_service_command_and_rolls_back_on_cleanup() {
    let (mut host, core, shared) = enable_plugin("lifecycle", QexedTimePlugin::new());
    let id = PluginId::new(PLUGIN_ID);
    let service: TimeService = (*shared.services().require::<TimeService>().unwrap()).clone();
    assert_eq!(service.hook_count(), 1);
    assert_eq!(service.active_provider(), Some(id.clone()));
    assert_eq!(
        core.invoke_server_command("time", &["set", "midnight"]).as_deref(),
        Some("Set the time to 18000")
    );

    // 第三方顶替后禁用内置插件：内置默认 hook 与命令回滚，第三方 hook 仍可独立工作。
    let third = PluginId::new("third.party");
    service.register(third.clone(), Arc::new(ThirdPartyHook));
    assert_eq!(service.active_provider(), Some(third.clone()));

    host.disable(&id).unwrap();
    assert_eq!(core.invoke_server_command("time", &["query"]), None);
    assert_eq!(service.hook_count(), 1);
    assert_eq!(service.active_provider(), Some(third.clone()));
    assert_eq!(service.execute(TimeAction::Query(TimeQuery::DayTime)), "The time is 12345");

    host.enable(&id).unwrap();
    assert!(core.invoke_server_command("time", &["query"]).is_some());
    assert_eq!(service.hook_count(), 2);
}

struct ThirdPartyHook;

impl TimeHook for ThirdPartyHook {
    fn snapshot(&self) -> qexed_time::clock::TimeSnapshot {
        qexed_time::clock::TimeSnapshot {
            game_time: 12_345,
            day_time: 12_345,
            day: 0,
            tick_rate: 1.0,
            advance_time: true,
        }
    }

    fn execute(&self, action: TimeAction) -> String {
        match action {
            TimeAction::Query(_) => "The time is 12345".to_string(),
            _ => "Third-party time".to_string(),
        }
    }
}

#[test]
fn with_service_uses_host_shared_clock() {
    let shared_clock = Arc::new(RwLock::new(WorldClock::new(36_000)));
    let service = TimeService::new(shared_clock.clone());
    let (host, core, _shared) =
        enable_plugin("shared_clock", QexedTimePlugin::new().with_service(service));
    assert_eq!(
        core.invoke_server_command("time", &["query", "day"]).as_deref(),
        Some("The time is 1")
    );
    assert_eq!(shared_clock.read().unwrap().day_time(), 12_000);
    drop(host);
}
