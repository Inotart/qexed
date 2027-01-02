//! `qexed_weather` 集成测试：状态机、779 帧、指令、配置、顶替与插件生命周期。

use std::sync::{Arc, RwLock};

use qexed_kernel::{PluginConfigRead, PluginHost, PluginId, PluginRuntime};
use qexed_sdk_core::{CoreSdk, ServerCommandRegistry};
use qexed_weather::{
    CONFIG_NAME, COMMAND_NAME, DEFAULT_CONFIG_JSON, PACKET_ID_GAME_EVENT, PLUGIN_ID,
    QexedWeatherPlugin, RAIN_DELAY_MAX, RAIN_DELAY_MIN, RAIN_DURATION_MAX, RAIN_DURATION_MIN,
    RESPONSE_CLEAR, RESPONSE_RAIN, RESPONSE_THUNDER, SERVICE_NAME, THUNDER_DURATION_MAX,
    THUNDER_DURATION_MIN, USAGE, Weather, WeatherConfig, WeatherEvent, WeatherFrame, WeatherHook,
    WeatherRegistry, WeatherRng, WeatherService, WeatherSnapshot, WeatherState, WeatherTransition,
    apply_config_event, encode_varint, parse_weather_args, response_text, weather_arg_candidates,
};

fn test_host() -> (PluginHost, Arc<CoreSdk>) {
    let host = PluginHost::new(std::env::temp_dir().join(format!(
        "qexed_weather_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )));
    let core = Arc::new(CoreSdk::new());
    host.shared().services().provide(core.clone()).unwrap();
    (host, core)
}

struct FixedHook {
    snapshot: WeatherSnapshot,
}

impl WeatherHook for FixedHook {
    fn snapshot(&self) -> WeatherSnapshot {
        self.snapshot
    }

    fn set_weather(&self, kind: Weather, ticks: Option<u64>) -> WeatherTransition {
        WeatherTransition {
            frames: vec![WeatherFrame::new(WeatherEvent::RainLevelChange(1.0))],
            state: WeatherSnapshot {
                kind,
                remaining_ticks: ticks.unwrap_or(0),
                ..self.snapshot
            },
        }
    }

    fn tick(&self) -> WeatherTransition {
        WeatherTransition {
            frames: Vec::new(),
            state: self.snapshot,
        }
    }

    fn frames_for_join(&self) -> Vec<WeatherFrame> {
        vec![WeatherFrame::new(WeatherEvent::RainLevelChange(1.0))]
    }
}

#[test]
fn manifest_and_default_config_match_static_builtin_contract() {
    let manifest = QexedWeatherPlugin::manifest();
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert_eq!(manifest.version, "0.1.0");
    assert!(manifest.provides.services.iter().any(|s| s == SERVICE_NAME));

    let config = WeatherConfig::default();
    assert_eq!(config.to_json(), DEFAULT_CONFIG_JSON);
    assert_eq!(WeatherConfig::from_json(&config.to_json()).unwrap(), config);
    assert_eq!(WeatherConfig::from_json(r#"{"thunder_chance_pct":999}"#).unwrap().thunder_chance_pct, 100);
}

#[test]
fn all_three_weather_kinds_set_and_duration_ticks_decrement() {
    let mut rng = WeatherRng::new(42);
    let mut state = WeatherState::default();

    let rain = state.set_weather(Weather::Rain, Some(3), &mut rng);
    assert_eq!(rain.state.kind, Weather::Rain);
    assert_eq!(rain.state.remaining_ticks, 3);
    assert_eq!(rain.frames[0].event, WeatherEvent::StartRaining);
    assert_eq!(state.tick(&mut rng).state.remaining_ticks, 2);
    assert_eq!(state.tick(&mut rng).state.remaining_ticks, 1);
    let expiry = state.tick(&mut rng);
    assert_eq!(expiry.state.kind, Weather::Clear);
    assert_eq!(expiry.state.rain_level, 0.0);
    assert!(expiry.frames.iter().any(|f| f.event == WeatherEvent::StopRaining));

    let thunder = state.set_weather(Weather::Thunder, Some(4), &mut rng);
    assert_eq!(thunder.state.kind, Weather::Thunder);
    assert_eq!(thunder.state.remaining_ticks, 4);
    assert_eq!(state.tick(&mut rng).state.remaining_ticks, 3);

    let clear = state.set_weather(Weather::Clear, Some(12000), &mut rng);
    assert_eq!(clear.state.kind, Weather::Clear);
    assert_eq!(clear.state.remaining_ticks, 12000);
    assert_eq!(clear.state.rain_level, 0.0);
    assert_eq!(clear.state.thunder_level, 0.0);
    assert_eq!(state.tick(&mut rng).state.remaining_ticks, 11999);
}

#[test]
fn natural_switch_boundaries_are_deterministic_with_fixed_seed() {
    let mut rng = WeatherRng::new(2641);
    for _ in 0..200 {
        let rain = rng.uniform(RAIN_DURATION_MIN, RAIN_DURATION_MAX);
        let thunder = rng.uniform(THUNDER_DURATION_MIN, THUNDER_DURATION_MAX);
        assert!((RAIN_DURATION_MIN..=RAIN_DURATION_MAX).contains(&rain));
        assert!((THUNDER_DURATION_MIN..=THUNDER_DURATION_MAX).contains(&thunder));
    }
    assert_eq!(WeatherRng::new(2641).uniform(RAIN_DELAY_MIN, RAIN_DELAY_MAX),
               WeatherRng::new(2641).uniform(RAIN_DELAY_MIN, RAIN_DELAY_MAX));

    let config = WeatherConfig {
        do_weather_cycle: true,
        natural_cycle: true,
        thunder_chance_pct: 100,
        seed: 2641,
    };
    let mut a = WeatherState::new(config.clone());
    let mut b = WeatherState::new(config.clone());
    let mut rng_a = WeatherRng::new(config.seed);
    let mut rng_b = WeatherRng::new(config.seed);
    let delay = a.remaining_ticks();
    assert!((RAIN_DELAY_MIN..=RAIN_DELAY_MAX).contains(&delay));
    assert_eq!(a.snapshot(), b.snapshot());
    for _ in 0..delay {
        assert_eq!(a.tick(&mut rng_a), b.tick(&mut rng_b));
    }
    assert_eq!(a.kind(), Weather::Thunder);
    assert!((THUNDER_DURATION_MIN..=THUNDER_DURATION_MAX).contains(&a.remaining_ticks()));
}

#[test]
fn clear_immediately_stops_rain_and_intensities_interpolate_by_0_01() {
    let mut rng = WeatherRng::new(7);
    let mut state = WeatherState::default();
    state.set_weather(Weather::Thunder, Some(500), &mut rng);
    assert_eq!(state.rain_level(), 0.0);
    assert_eq!(state.thunder_level(), 0.0);

    let mut saw_rain_step = false;
    let mut saw_thunder_step = false;
    for _ in 0..101 {
        let transition = state.tick(&mut rng);
        for frame in transition.frames {
            match frame.event {
                WeatherEvent::RainLevelChange(level) => {
                    assert!((0.0..=1.0).contains(&level));
                    saw_rain_step |= (level - 0.01).abs() < 1e-6;
                }
                WeatherEvent::ThunderLevelChange(level) => {
                    assert!((0.0..=1.0).contains(&level));
                    saw_thunder_step |= (level - 0.01).abs() < 1e-6;
                }
                _ => {}
            }
        }
    }
    assert!(saw_rain_step && saw_thunder_step);
    assert_eq!(state.rain_level(), 1.0);
    assert_eq!(state.thunder_level(), 1.0);

    let clear = state.set_weather(Weather::Clear, Some(12000), &mut rng);
    assert_eq!(clear.state.rain_level, 0.0);
    assert_eq!(clear.state.thunder_level, 0.0);
    assert_eq!(
        clear.frames,
        vec![
            WeatherFrame::new(WeatherEvent::StopRaining),
            WeatherFrame::new(WeatherEvent::RainLevelChange(0.0)),
            WeatherFrame::new(WeatherEvent::ThunderLevelChange(0.0)),
        ]
    );
}

#[test]
fn tab_candidates_and_command_arguments_match_vanilla() {
    let registry = ServerCommandRegistry::new();
    let plugin = PluginId::new(PLUGIN_ID);
    registry
        .register(&plugin, QexedWeatherPlugin::weather_command(WeatherRegistry::new()))
        .unwrap();
    assert_eq!(registry.suggestions(&[], "", &[]), vec!["weather"]);
    assert_eq!(
        registry.suggestions(&["weather"], "", &[]),
        vec!["clear", "rain", "thunder"]
    );
    assert_eq!(registry.suggestions(&["weather"], "t", &[]), vec!["thunder"]);
    assert_eq!(registry.suggestions(&["weather", "rain"], "", &[]), Vec::<String>::new());
    assert_eq!(weather_arg_candidates(&["weather", "clear"], "", &[]), Vec::<String>::new());

    assert_eq!(parse_weather_args(&["rain", "600"]).unwrap().duration_ticks, Some(12_000));
    assert_eq!(parse_weather_args(&["thunder", "3600t"]).unwrap().duration_ticks, Some(3_600));
    assert_eq!(parse_weather_args(&["hail"]), Err(USAGE.to_string()));
    assert_eq!(response_text(Weather::Clear), RESPONSE_CLEAR);
    assert_eq!(response_text(Weather::Rain), RESPONSE_RAIN);
    assert_eq!(response_text(Weather::Thunder), RESPONSE_THUNDER);
}

#[test]
fn game_event_779_frames_roundtrip_and_malformed_frames_rejected() {
    let events = [
        WeatherEvent::StartRaining,
        WeatherEvent::StopRaining,
        WeatherEvent::RainLevelChange(0.0),
        WeatherEvent::RainLevelChange(0.01),
        WeatherEvent::RainLevelChange(1.0),
        WeatherEvent::ThunderLevelChange(0.5),
        WeatherEvent::ThunderLevelChange(1.0),
    ];
    for event in events {
        let frame = WeatherFrame::new(event);
        let bytes = frame.encode();
        assert_eq!(bytes.len(), 6);
        assert_eq!(bytes[0], PACKET_ID_GAME_EVENT as u8);
        assert_eq!(bytes[1], event.event_id());
        assert_eq!(bytes[2..], event.encode_payload()[1..]);
        assert_eq!(WeatherFrame::decode(&bytes), Some(frame));
    }
    assert_eq!(encode_varint(PACKET_ID_GAME_EVENT), vec![40]);

    for bad in [
        &[][..],
        &[40][..],
        &[40, 7, 0x3F, 0x00, 0x00][..],
        &[40, 7, 0, 0, 0, 0, 0][..],
        &[40, 99, 0, 0, 0, 0][..],
        &[40, 8, 0xFF, 0xFF, 0xFF, 0xFF][..],
        &[40, 1, 0, 0, 0, 1][..],
        &[41, 7, 0, 0, 0, 0][..],
    ] {
        assert_eq!(WeatherFrame::decode(bad), None, "bad={bad:?}");
    }
}

#[test]
fn priority_replacement_and_unregister_restore_default() {
    let registry = WeatherRegistry::default();
    let service = WeatherService::default();
    registry.register_default(PLUGIN_ID, Arc::new(qexed_weather::DefaultWeatherHook::new(service.clone())));
    assert_eq!(registry.active_plugin().as_deref(), Some(PLUGIN_ID));
    assert_eq!(registry.snapshot().kind, Weather::Clear);

    service.set_weather(Weather::Rain, Some(1000));
    assert_eq!(registry.snapshot().kind, Weather::Rain);

    let low = Arc::new(FixedHook {
        snapshot: WeatherSnapshot {
            kind: Weather::Thunder,
            remaining_ticks: 99,
            rain_level: 1.0,
            thunder_level: 1.0,
        },
    });
    let high = Arc::new(FixedHook {
        snapshot: WeatherSnapshot {
            kind: Weather::Clear,
            remaining_ticks: 0,
            rain_level: 0.0,
            thunder_level: 0.0,
        },
    });
    registry.register_with_priority("low.plugin", 1, low);
    registry.register_with_priority("high.plugin", 10, high.clone());
    assert!(registry.is_overridden());
    assert_eq!(registry.active_plugin().as_deref(), Some("high.plugin"));
    assert_eq!(registry.snapshot().kind, Weather::Clear);

    assert!(registry.unregister("high.plugin"));
    assert_eq!(registry.active_plugin().as_deref(), Some("low.plugin"));
    assert_eq!(registry.snapshot().kind, Weather::Thunder);

    assert_eq!(registry.remove_plugin(PLUGIN_ID), 1);
    assert_eq!(registry.remove_plugin("low.plugin"), 1);
    assert!(!registry.is_overridden());
    let _ = high;
}

#[test]
fn plugin_without_core_config_event_uses_default_and_applies_config_read() {
    let (mut host, core) = test_host();
    let id = host
        .add_plugin(
            QexedWeatherPlugin::manifest(),
            Box::new(QexedWeatherPlugin::new()),
        )
        .unwrap();
    host.enable(&id).unwrap();

    let service = host.shared().services().get::<WeatherService>().unwrap();
    assert_eq!(service.config(), WeatherConfig::default());
    assert_eq!(
        core.invoke_server_command(COMMAND_NAME, &["rain", "600"]).as_deref(),
        Some(RESPONSE_RAIN)
    );
    assert_eq!(service.snapshot().kind, Weather::Rain);
    assert_eq!(service.snapshot().remaining_ticks, 12_000);
    assert!(!service.frames_for_join().is_empty());

    let mut read = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some(r#"{"do_weather_cycle":false,"natural_cycle":false,"thunder_chance_pct":80,"seed":99}"#.to_string()),
        error: None,
    };
    assert_eq!(host.shared().events().publish_to_plugin(PLUGIN_ID, &mut read), 1);
    assert!(!service.config().do_weather_cycle);
    assert_eq!(service.config().thunder_chance_pct, 80);
    assert_eq!(service.config().seed, 99);

    let mut foreign = PluginConfigRead {
        plugin_id: "other.plugin".to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some(r#"{"thunder_chance_pct":0}"#.to_string()),
        error: None,
    };
    assert!(!apply_config_event(&Arc::new(RwLock::new(WeatherConfig::default())), &foreign));
    host.shared().events().publish_to_plugin("other.plugin", &mut foreign);
    assert_eq!(service.config().thunder_chance_pct, 80);

    host.disable(&id).unwrap();
}

#[test]
fn plugin_lifecycle_registers_command_and_rolls_back_on_cleanup() {
    let (mut host, core) = test_host();
    let id = host
        .add_plugin(
            QexedWeatherPlugin::manifest(),
            Box::new(QexedWeatherPlugin::new()),
        )
        .unwrap();
    host.enable(&id).unwrap();

    assert_eq!(core.invoke_server_command("weather", &["clear"]).as_deref(), Some(RESPONSE_CLEAR));
    assert_eq!(core.invoke_server_command("weather", &["thunder", "300"]).as_deref(), Some(RESPONSE_THUNDER));
    assert_eq!(core.invoke_server_command("weather", &["bad"]).as_deref(), Some(USAGE));

    let registry = host.shared().services().get::<WeatherRegistry>().unwrap();
    assert_eq!(registry.snapshot().kind, Weather::Thunder);
    assert!(!registry.drain_frames().is_empty());
    assert_eq!(registry.pending_frame_count(), 0);

    host.disable(&id).unwrap();
    assert_eq!(core.invoke_server_command("weather", &["rain"]), None);
    assert_eq!(registry.active_plugin(), None);
    assert_eq!(registry.snapshot().kind, Weather::Clear);
}
