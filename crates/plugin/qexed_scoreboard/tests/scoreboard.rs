//! `qexed_scoreboard` 集成测试：模型约束、排序、渲染、刷新、顶替/恢复、779 字节级编解码与非法降级。

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use qexed_kernel::{Plugin, PluginContext, PluginId, PluginHost, PluginManifest, PluginRuntime};
use qexed_scoreboard::*;

fn manifest_for(id: &str) -> PluginManifest {
    PluginManifest::parse_toml(&format!(
        "id = \"{id}\"\nversion = \"0.1.0\"\napi = \"0.1\"\nruntime = \"static\"\n"
    ))
    .expect("valid manifest")
}

fn temp_root(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_scoreboard_{tag}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}

/// 消费核心 `PluginConfigRead.content` 规范化 JSON（无文件 I/O、无 TOML 解析）。
fn load_config_from_core_json(json: &str) -> ScoreboardConfig {
    ScoreboardConfig::from_core_json(json).expect("canonical core JSON")
}

struct ThirdPartyHookPlugin {
    label: String,
    priority: i32,
}

impl Plugin for ThirdPartyHookPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), qexed_kernel::KernelError> {
        let label = self.label.clone();
        let hook = Arc::new(ThirdPartyHook { label });
        if self.priority == 0 {
            ScoreboardHookRegistry::install(ctx, hook)?;
        } else {
            let registry = match ctx.require::<ScoreboardHookRegistry>() {
                Ok(existing) => (*existing).clone(),
                Err(_) => {
                    let created = Arc::new(ScoreboardHookRegistry::default());
                    ctx.provide(created.clone())?;
                    (*created).clone()
                }
            };
            let id = ctx.id().clone();
            registry.register_with_priority(id.clone(), self.priority, hook);
            ctx.on_cleanup(move || {
                registry.unregister(&id);
            });
        }
        Ok(())
    }
}

struct ThirdPartyHook {
    label: String,
}

impl ScoreboardHook for ThirdPartyHook {
    fn provider_name(&self) -> &str {
        &self.label
    }

    fn refresh_secs(&self) -> u64 {
        2
    }

    fn sidebar(&self, _ctx: &PlaceholderContext<'_>) -> Option<SetSidebar> {
        Some(SetSidebar::new(
            "custom_obj",
            &self.label,
            vec![format!("by {}", self.label)],
        ))
    }
}

#[test]
fn objective_and_team_model_constraints() {
    assert!(is_valid_name("qexed_lobby"));
    assert!(is_valid_name("a0-+. _".replace(' ', "").as_str()));
    assert!(!is_valid_name(""));
    assert!(!is_valid_name("has space"));
    assert!(!is_valid_name("中文名"));
    assert!(!is_valid_name(&"a".repeat(MAX_OBJECTIVE_NAME_LEN + 1)));
    assert_eq!(
        sanitize_objective_name(&format!("bad name {}", "x".repeat(30))),
        "badname".to_string() + &"x".repeat(9)
    );
    assert_eq!(sanitize_objective_name("!!!"), DEFAULT_OBJECTIVE_NAME);
    assert!(is_valid_criteria("minecraft.killed_by:minecraft.zombie"));
    assert!(!is_valid_criteria("bad criteria"));

    assert!(Objective::validated("bad name", "dummy", "x", RenderType::Integer).is_none());
    assert!(Objective::validated("valid", "bad criteria", "x", RenderType::Integer).is_none());
    let objective = Objective::validated("valid", "dummy", "§aTitle\n", RenderType::Hearts)
        .expect("valid objective");
    assert_eq!(objective.display_name, "Title ");
    assert_eq!(objective.render_type.id(), 1);

    // 队伍仅模型与校验范围：不产生队伍网络帧。
    let mut team = Team::new("red_team", TeamColor::Red);
    assert_eq!(team.color.id(), 12);
    assert!(team.add_member("Steve"));
    assert!(!team.add_member("Steve"));
    assert!(team.add_member("#hidden"));
    assert_eq!(team.members, vec!["Steve", "_#hidden"]);
    assert_eq!(DisplaySlot::from_serialized_name("sidebar.team.red"), Some(DisplaySlot::TeamColor(TeamColor::Red)));
    assert_eq!(DisplaySlot::TeamColor(TeamColor::Red).id(), 15);
    assert_eq!(SET_DISPLAY_SLOT, DisplaySlot::Sidebar);
    assert_eq!(SET_DISPLAY_SLOT.id(), 1);

    let mut state = ScoreboardState::new();
    let obj = state.add_objective(&objective);
    assert_eq!(state.objective_count(), 1);
    state.set_display(SET_DISPLAY_SLOT, &obj.name);
    assert_eq!(state.display_objective(SET_DISPLAY_SLOT), Some("valid"));
    assert!(state.set_score("valid", ScoreEntry::from_line("Steve", 7)));
    assert!(!state.set_score("missing", ScoreEntry::from_line("Steve", 7)));
    state.add_team(&team);
    assert_eq!(state.team_count(), 1);
    assert_eq!(state.score_count(), 1);
    assert!(state.remove_objective("valid"));
    assert_eq!(state.display_objective(SET_DISPLAY_SLOT), None);
    assert_eq!(state.score_count(), 0);
    assert_eq!(state.team_count(), 1); // 队伍独立存在，与 objective 删除无关
}

#[test]
fn sidebar_line_count_and_length_constraints() {
    let mut lines: Vec<String> = (0..20).map(|i| format!("line {i}")).collect();
    lines.insert(0, format!("§c{}", "x".repeat(120)));
    let action = SetSidebar::new("lobby", "§6Title", lines);
    assert_eq!(action.objective, "lobby");
    assert_eq!(action.title, "Title");
    assert_eq!(action.lines.len(), MAX_SIDEBAR_LINES);
    assert_eq!(action.lines[0].chars().count(), MAX_LINE_LEN);
    assert!(action.lines[0].starts_with("xxx"));

    let ctx = PlaceholderContext::default();
    let rendered = render_sidebar_lines(&action.lines, &ctx);
    assert_eq!(rendered.len(), MAX_SIDEBAR_LINES);
    assert!(rendered.iter().all(|line| line.chars().count() <= MAX_LINE_LEN));
    assert_eq!(rendered[0], "x".repeat(MAX_LINE_LEN));
    assert_eq!(rendered[1], "line 0");

    // 富文本 JSON 组件安全降级为纯文本，丢弃样式与 clickEvent。
    let rich = r#"{"text":"§aHello ","extra":[{"text":"§lWorld","clickEvent":{"action":"open_url","value":"http://x"}}]}"#;
    assert_eq!(sanitize_rich_text(rich), "Hello World");
    assert_eq!(sanitize_rich_text("中文\n换行\t制表"), "中文 换行 制表");
}

#[test]
fn sidebar_scores_sort_descending() {
    let entries = vec![
        ScoreEntry::from_line("low", 1),
        ScoreEntry::from_line("tie_b", 5),
        ScoreEntry::from_line("high", 10),
        ScoreEntry::from_line("tie_a", 5),
    ];
    let sorted = sort_score_entries(&entries);
    assert_eq!(
        sorted.iter().map(|entry| entry.owner.as_str()).collect::<Vec<_>>(),
        vec!["high", "tie_a", "tie_b", "low"]
    );
    assert_eq!(sorted.iter().map(|entry| entry.score).collect::<Vec<_>>(), vec![10, 5, 5, 1]);

    let lines = vec!["first".to_string(), "second".to_string(), "third".to_string()];
    let mapped = lines_to_entries(&lines);
    assert_eq!(mapped.iter().map(|entry| entry.score).collect::<Vec<_>>(), vec![3, 2, 1]);
    assert_eq!(mapped[0].owner, format!("{SIDEBAR_OWNER_PREFIX}01"));
    assert_eq!(mapped[0].display.as_deref(), Some("first"));

    let mut state = ScoreboardState::new();
    let obj = state.add_objective(&Objective::new("s", "S"));
    for entry in entries {
        state.set_score(&obj.name, entry);
    }
    assert_eq!(
        state.sorted_scores("s").iter().map(|entry| entry.owner.as_str()).collect::<Vec<_>>(),
        vec!["high", "tie_a", "tie_b", "low"]
    );
}

#[test]
fn placeholder_rendering_native_and_custom_tokens() {
    let mut extra = BTreeMap::new();
    extra.insert("server".to_string(), "lobby-1".to_string());
    extra.insert("loop".to_string(), "%player_name%".to_string());
    let ctx = PlaceholderContext {
        player_name: Some("Steve"),
        player_uuid: Some("00000000-0000-0000-0000-000000000000"),
        player_language: Some("zh-CN"),
        player_dimension: Some("minecraft:overworld"),
        online_players: Some(12),
        max_players: Some(100),
        lobby_online_servers: Some(3),
        lobby_total_servers: Some(5),
        lobby_servers: Some("survival, prison"),
        extra_tokens: &extra,
    };
    assert_eq!(
        ctx.render("Player: %player_name% | %online_players%/%max_players% | %server%"),
        "Player: Steve | 12/100 | lobby-1"
    );
    assert_eq!(ctx.render("{online_servers}/{total_servers} {servers}"), "3/5 survival, prison");
    assert_eq!(ctx.render("%player_uuid% %player_language% %player_dimension%"),
        "00000000-0000-0000-0000-000000000000 zh-CN minecraft:overworld");
    assert_eq!(ctx.render("%unknown% %loop%"), "%unknown% %player_name%"); // 不递归展开
    assert_eq!(ctx.render("中文 %player_name% 🎮"), "中文 Steve 🎮");

    // 无玩家上下文时原生 token 保留字面量，自定义 token 仍渲染。
    let empty = PlaceholderContext::with_extra_tokens(&extra);
    assert_eq!(empty.render("%player_name% @ %server%"), "%player_name% @ lobby-1");
}

#[test]
fn refresh_period_clamps_and_due_check_is_deterministic() {
    let default = ScoreboardConfig::default();
    assert_eq!(default.refresh_secs, DEFAULT_REFRESH_SECS);
    assert_eq!(default.refresh_duration(), Duration::from_secs(5));

    for bad in [0, 3601, 999_999] {
        let config = ScoreboardConfig {
            refresh_secs: bad,
            ..default.clone()
        }
        .normalized();
        assert_eq!(config.refresh_secs, DEFAULT_REFRESH_SECS, "bad={bad}");
    }
    let custom = ScoreboardConfig {
        refresh_secs: 12,
        ..default.clone()
    }
    .normalized();
    assert_eq!(custom.refresh_duration(), Duration::from_secs(12));

    let now = Instant::now();
    let last = now - Duration::from_secs(13);
    assert!(now.duration_since(last) >= custom.refresh_duration());
    let too_recent = now - Duration::from_secs(3);
    assert!(now.duration_since(too_recent) < custom.refresh_duration());
    assert_eq!(DefaultScoreboardHook::new(custom).refresh_secs(), 12);
}

#[test]
fn third_party_hook_replaces_default_and_cleanup_restores_it() {
    let root = temp_root("hook");
    let mut host = PluginHost::new(&root);
    let scoreboard_id = PluginId::new(QexedScoreboardPlugin::ID);
    host.add_plugin(QexedScoreboardPlugin::manifest(), Box::new(QexedScoreboardPlugin::new()))
        .unwrap();
    host.enable(&scoreboard_id).unwrap();

    let registry = host
        .shared()
        .services()
        .require::<ScoreboardHookRegistry>()
        .expect("registry provided via PluginContext::provide");
    assert_eq!(registry.active_provider(), Some(scoreboard_id.clone()));
    assert!(!registry.is_overridden());
    assert_eq!(registry.hook_count(), 1);
    assert_eq!(registry.refresh_secs(), DEFAULT_REFRESH_SECS);
    let ctx = PlaceholderContext::default();
    assert_eq!(
        registry.sidebar_for(&ctx).expect("default sidebar").objective,
        DEFAULT_OBJECTIVE_NAME
    );

    let third_id = PluginId::new("third.party.sidebar");
    host.add_plugin(
        manifest_for("third.party.sidebar"),
        Box::new(ThirdPartyHookPlugin {
            label: "ThirdSidebar".to_string(),
            priority: 0,
        }),
    )
    .unwrap();
    host.enable(&third_id).unwrap();
    assert!(registry.is_overridden());
    assert_eq!(registry.active_provider(), Some(third_id.clone()));
    assert_eq!(registry.refresh_secs(), 2);
    assert_eq!(
        registry.sidebar_for(&ctx).expect("third party sidebar").title,
        "ThirdSidebar"
    );
    assert_eq!(registry.hook_count(), 2);

    host.disable(&third_id).unwrap();
    assert!(!registry.is_overridden());
    assert_eq!(registry.active_provider(), Some(scoreboard_id.clone()));
    assert_eq!(registry.hook_count(), 1);
    assert_eq!(registry.refresh_secs(), DEFAULT_REFRESH_SECS);

    host.disable(&scoreboard_id).unwrap();
    assert_eq!(registry.hook_count(), 0);
    assert_eq!(registry.active_provider(), None);
    assert_eq!(
        registry.sidebar_for(&ctx).expect("builtin fallback").objective,
        DEFAULT_OBJECTIVE_NAME
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn hook_priority_selects_single_highest_priority_provider() {
    let registry = ScoreboardHookRegistry::default();
    let default_id = PluginId::new(QexedScoreboardPlugin::ID);
    registry.register_default(
        default_id.clone(),
        Arc::new(DefaultScoreboardHook::default()),
    );
    let low = PluginId::new("hook.low");
    let high = PluginId::new("hook.high");
    registry.register_with_priority(
        low.clone(),
        1,
        Arc::new(ThirdPartyHook { label: "low".into() }),
    );
    registry.register_with_priority(
        high.clone(),
        10,
        Arc::new(ThirdPartyHook { label: "high".into() }),
    );
    assert_eq!(registry.active_provider(), Some(high.clone()));
    assert_eq!(registry.active().provider_name(), "high");
    assert!(registry.unregister(&high));
    assert_eq!(registry.active_provider(), Some(low.clone()));
    assert_eq!(registry.remove_plugin(&low), 1);
    assert_eq!(registry.active_provider(), Some(default_id));
}

#[test]
fn payloads_match_official_stream_codec_bytes_779() {
    let objective = Objective::new("qexed_lobby", "Qexed");
    let add = set_objective(&objective, ObjectiveMethod::Add);
    let mut expected_add = vec![0x0b];
    expected_add.extend_from_slice(b"qexed_lobby");
    expected_add.extend_from_slice(&[0x00, 0x08, 0x00, 0x05]);
    expected_add.extend_from_slice(b"Qexed");
    expected_add.extend_from_slice(&[0x00, 0x00]);
    assert_eq!(add, expected_add);
    assert_eq!(
        decode_set_objective(&add),
        Some(DecodedSetObjective {
            objective_name: "qexed_lobby".into(),
            method: 0,
            display_name: Some("Qexed".into()),
            render_type: Some(0),
            number_format_present: false,
        })
    );

    let change = set_objective(&objective, ObjectiveMethod::Change);
    assert_eq!(change[12], 0x02);
    assert_eq!(decode_set_objective(&change).unwrap().method, 2);

    let mut expected_remove = vec![0x0b];
    expected_remove.extend_from_slice(b"qexed_lobby");
    expected_remove.push(0x01);
    assert_eq!(clear_objective("qexed_lobby"), expected_remove);
    assert_eq!(
        decode_set_objective(&clear_objective("qexed_lobby")),
        Some(DecodedSetObjective {
            objective_name: "qexed_lobby".into(),
            method: 1,
            display_name: None,
            render_type: None,
            number_format_present: false,
        })
    );

    let mut expected_display = vec![0x01, 0x0b];
    expected_display.extend_from_slice(b"qexed_lobby");
    assert_eq!(set_display_objective(SET_DISPLAY_SLOT, "qexed_lobby"), expected_display);
    assert_eq!(set_display_objective(SET_DISPLAY_SLOT, ""), vec![0x01, 0x00]);
    assert_eq!(
        decode_set_display_objective(&expected_display),
        Some(DecodedSetDisplayObjective {
            slot_id: 1,
            objective_name: "qexed_lobby".into(),
        })
    );

    let with_display = set_score("qexed_lobby_line_01", "qexed_lobby", 15, Some("Hello"));
    let mut expected_score = vec![0x13];
    expected_score.extend_from_slice(b"qexed_lobby_line_01");
    expected_score.extend_from_slice(&[0x0b]);
    expected_score.extend_from_slice(b"qexed_lobby");
    expected_score.extend_from_slice(&[0x0f, 0x01, 0x08, 0x00, 0x05]);
    expected_score.extend_from_slice(b"Hello");
    expected_score.push(0x00);
    assert_eq!(with_display, expected_score);
    assert_eq!(
        decode_set_score(&with_display),
        Some(DecodedSetScore {
            owner: "qexed_lobby_line_01".into(),
            objective_name: "qexed_lobby".into(),
            score: 15,
            display: Some("Hello".into()),
            number_format_present: false,
        })
    );

    let mut expected_plain = vec![0x05];
    expected_plain.extend_from_slice(b"Steve");
    expected_plain.extend_from_slice(&[0x0b]);
    expected_plain.extend_from_slice(b"qexed_lobby");
    expected_plain.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0x0f, 0x00, 0x00]);
    assert_eq!(set_score("Steve", "qexed_lobby", -1, None), expected_plain);
    assert_eq!(decode_set_score(&expected_plain).unwrap().score, -1);

    let mut expected_reset = vec![0x05];
    expected_reset.extend_from_slice(b"Steve");
    expected_reset.extend_from_slice(&[0x01, 0x0b]);
    expected_reset.extend_from_slice(b"qexed_lobby");
    assert_eq!(reset_score("Steve", Some("qexed_lobby")), expected_reset);
    assert_eq!(
        decode_reset_score(&expected_reset),
        Some(DecodedResetScore {
            owner: "Steve".into(),
            objective_name: Some("qexed_lobby".into()),
        })
    );
    assert_eq!(reset_score("Steve", None), vec![0x05, b'S', b't', b'e', b'v', b'e', 0x00]);
    assert_eq!(
        decode_reset_score(&reset_score("Steve", None)),
        Some(DecodedResetScore {
            owner: "Steve".into(),
            objective_name: None,
        })
    );

    // 779 帧 id 前缀：109 / 101 / 113 / 81。
    assert_eq!(frame(PACKET_SET_OBJECTIVE, &expected_remove)[0], 109);
    assert_eq!(frame(PACKET_SET_DISPLAY_OBJECTIVE, &expected_display)[0], 101);
    assert_eq!(frame(PACKET_SET_SCORE, &expected_plain)[0], 113);
    assert_eq!(frame(PACKET_RESET_SCORE, &reset_score("Steve", None))[0], 81);
    assert_eq!(render_type_from_id(1), Some(RenderType::Hearts));
}

#[test]
fn malformed_779_payloads_are_rejected() {
    let objective = Objective::new("s", "S");
    let valid_add = set_objective(&objective, ObjectiveMethod::Add);
    assert_eq!(decode_set_objective(&valid_add[..valid_add.len() - 1]), None); // 截断
    let mut trailing = valid_add.clone();
    trailing.push(0x00);
    assert_eq!(decode_set_objective(&trailing), None);
    let mut bad_method = vec![0x01, b's', 0x03];
    bad_method.extend_from_slice(&valid_add[3..]);
    assert_eq!(decode_set_objective(&bad_method), None);

    assert_eq!(decode_set_display_objective(&[0x13, 0x00]), None); // slot > 18
    assert_eq!(decode_set_display_objective(&[0x01, 0x02, b'a']), None); // UTF-8 越界
    assert_eq!(decode_set_display_objective(&[0x01, 0x00, 0x00]), None); // 尾随字节
    assert_eq!(decode_reset_score(&[0x01, b'a', 0x02]), None); // nullable 标志非法
    assert_eq!(decode_set_score(&[0x01, b'a', 0x01, b's', 0x00]), None); // 缺 score
    assert_eq!(read_varint(&[0x80, 0x80, 0x80, 0x80, 0x80], &mut 0), None);
}

#[test]
fn invalid_config_is_safely_downgraded() {
    assert!(ScoreboardConfig::from_core_json("{invalid json").is_err());
    assert!(ScoreboardConfig::from_core_json("{\"refresh_secs\":\"five\"}").is_err());
    assert_eq!(
        ScoreboardConfig::from_core_json(&serde_json::to_string(&ScoreboardConfig::default()).unwrap()).unwrap(),
        ScoreboardConfig::default()
    );

    let broken = load_config_from_core_json(
        r#"{
          "enable": true,
          "objective": "bad name with spaces and !!",
          "title": "§a§a§a",
          "lines": ["a", "b"],
          "refresh_secs": 0,
          "slot": "unknown_slot",
          "extra_tokens": {"server": "lobby-1"}
        }"#,
    );
    assert_eq!(broken.objective, "badnamewithspace"); // 过滤非法字符并截断到 16
    assert_eq!(broken.title, "");
    assert_eq!(broken.refresh_secs, DEFAULT_REFRESH_SECS);
    assert_eq!(broken.display_slot(), SET_DISPLAY_SLOT);
    assert_eq!(broken.extra_tokens.get("server").map(String::as_str), Some("lobby-1"));

    let many_lines = (0..30)
        .map(|i| format!("\"line {i}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let too_many = load_config_from_core_json(&format!("{{\"lines\": [{many_lines}]}}"));
    assert_eq!(too_many.lines.len(), MAX_SIDEBAR_LINES);
}

#[test]
fn core_config_read_and_save_events_update_default_hook() {
    use qexed_kernel::config_events::{PluginConfigRead, PluginConfigSave};
    use qexed_kernel::config_host::PluginConfigHost;

    let root = temp_root("core_config");
    let mut host = PluginHost::new(&root);
    let config_host = Arc::new(PluginConfigHost::new(&root, host.shared().events().clone()));
    config_host.attach();
    host.shared().services().provide(config_host.clone()).unwrap();

    let id = PluginId::new(QexedScoreboardPlugin::ID);
    host.add_plugin(
        QexedScoreboardPlugin::manifest(),
        Box::new(QexedScoreboardPlugin::new()),
    )
    .unwrap();
    host.enable(&id).unwrap();

    let registry = host
        .shared()
        .services()
        .require::<ScoreboardHookRegistry>()
        .unwrap();
    let ctx = PlaceholderContext::default();
    assert_eq!(registry.refresh_secs(), DEFAULT_REFRESH_SECS);

    // 核心写入配置文件并定向推送规范化 JSON；插件订阅后热更新默认 hook。
    let path = qexed_config::plugin_config_file_at(&root, PLUGIN_ID, CONFIG_NAME).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "objective = \"lobby_v2\"\ntitle = \"Lobby V2\"\nrefresh_secs = 9\nlines = [\"Hi %player_name%\"]\n",
    )
    .unwrap();
    config_host.publish_read(PLUGIN_ID, CONFIG_NAME);
    assert_eq!(registry.refresh_secs(), 9);
    let action = registry.sidebar_for(&ctx).unwrap();
    assert_eq!(action.objective, "lobby_v2");
    assert_eq!(action.title, "Lobby V2");
    assert_eq!(action.lines, vec!["Hi %player_name%"]);

    // 非法 JSON 回执不会破坏现有配置。
    let mut bad = PluginConfigRead {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some("{bad".to_string()),
        error: None,
    };
    host.shared().events().publish_to_plugin(PLUGIN_ID, &mut bad);
    assert_eq!(registry.refresh_secs(), 9);

    // 插件保存配置 → 核心转换为文件并回发 PluginConfigRead。
    let next = ScoreboardConfig {
        objective: "saved_obj".into(),
        title: "Saved".into(),
        refresh_secs: 7,
        ..ScoreboardConfig::default()
    };
    let mut save = PluginConfigSave {
        plugin_id: PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: next.to_core_json().unwrap(),
    };
    assert_eq!(host.shared().events().publish(&mut save), 1);
    assert!(path.is_file());
    assert_eq!(registry.refresh_secs(), 7);
    assert_eq!(registry.sidebar_for(&ctx).unwrap().objective, "saved_obj");

    host.disable(&id).unwrap();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn action_frames_and_clear_frames_decode_to_expected_packets() {
    let action = SetSidebar::new("lobby", "Lobby", vec!["Player: %player_name%".into(), "Online: %online_players%".into()])
        .with_slot(SET_DISPLAY_SLOT)
        .with_viewer("Steve");
    assert_eq!(action.viewer.as_deref(), Some("Steve"));
    let mut tokens = BTreeMap::new();
    tokens.insert("server".into(), "lobby-1".into());
    let ctx = PlaceholderContext {
        player_name: Some("Steve"),
        online_players: Some(9),
        extra_tokens: &tokens,
        ..PlaceholderContext::default()
    };
    let frames = action.frames(ObjectiveMethod::Add, &ctx);
    assert_eq!(frames.len(), 4);
    assert_eq!(frames[0].packet_id, PACKET_SET_OBJECTIVE);
    assert_eq!(frames[1].packet_id, PACKET_SET_DISPLAY_OBJECTIVE);
    assert_eq!(decode_set_display_objective(&frames[1].payload).unwrap().slot_id, 1);
    assert_eq!(frames[2].packet_id, PACKET_SET_SCORE);
    let first = decode_set_score(&frames[2].payload).unwrap();
    assert_eq!(first.score, 2);
    assert_eq!(first.display.as_deref(), Some("Player: Steve"));
    assert_eq!(decode_set_score(&frames[3].payload).unwrap().display.as_deref(), Some("Online: 9"));
    assert_eq!(frames[2].to_bytes()[0], 113);

    // 行文本 owner 模式 + 刷新差异 reset_score。
    let legacy = action.frames_with_line_owner(ObjectiveMethod::Change, &ctx);
    assert_eq!(legacy[2].packet_id, PACKET_SET_SCORE);
    assert_eq!(decode_set_score(&legacy[2].payload).unwrap().owner, "Player:_Steve");
    assert!(decode_set_score(&legacy[2].payload).unwrap().display.is_none());
    let stale = SetSidebar::stale_owner_reset_frames(
        &["Player: Steve".into(), "Online: 9".into()],
        &["Player: Alex".into()],
        "lobby",
    );
    assert_eq!(stale.len(), 2);
    assert_eq!(stale[0].packet_id, PACKET_RESET_SCORE);
    assert_eq!(decode_reset_score(&stale[0].payload).unwrap().owner, "Player:_Steve");

    let clear = ClearSidebar::new("lobby").frames();
    assert_eq!(clear.len(), 2);
    assert_eq!(decode_set_display_objective(&clear[0].payload).unwrap().objective_name, "");
    assert_eq!(decode_set_objective(&clear[1].payload).unwrap().method, 1);
}

#[test]
fn manifest_declares_expected_id_runtime_and_service() {
    let manifest = QexedScoreboardPlugin::manifest();
    assert_eq!(manifest.id, PLUGIN_ID);
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert_eq!(manifest.version, "0.1.0");
    assert_eq!(manifest.provides.services, vec!["qexed:scoreboard_hook"]);
    assert!(!manifest.capabilities.net);
}
