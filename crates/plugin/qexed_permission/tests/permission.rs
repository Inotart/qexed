//! `qexed_permission` 集成测试：原版 OP level、精细权限、顶替、配置热更新、可选数据库与降级。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use qexed_kernel::{
    EventBus, EventPriority, PluginConfigRead, PluginConfigSave, PluginRuntime, ServiceRegistry,
};
use qexed_permission::{
    CONFIG_NAME, DatabasePermissionBridge, DatabasePermissionOp, DatabasePermissionRequest,
    DatabasePermissionResponse, DatabaseServiceDescriptor, DefaultPermissionHook,
    FilePermissionStore, HybridPermissionStore, MemoryPermissionStore, OpEntry, PermissionConfig,
    PermissionDecision, PermissionHook, PermissionMode, PermissionReason, PermissionRegistry,
    PermissionRequest, PermissionStore, QexedPermissionPlugin, UserPermissionRecord,
    database_service_detected, default_command_levels, detect_database_bridge, node_matches,
    publish_config_save, subscribe_config_read, validate_inheritance_cycles,
};
use qexed_plugin::{PluginManager, StaticLoader};

fn parse_config(json: &str) -> PermissionConfig {
    PermissionConfig::from_core_json(json).expect("valid normalized JSON config")
}

fn make_hook(config: PermissionConfig, store: Arc<dyn PermissionStore>) -> DefaultPermissionHook {
    DefaultPermissionHook::new(Arc::new(std::sync::RwLock::new(config)), store)
}

fn check(hook: &dyn PermissionHook, player: &str, command: &str) -> PermissionDecision {
    hook.check(&PermissionRequest::command(player, command))
}

fn empty_store() -> Arc<dyn PermissionStore> {
    Arc::new(MemoryPermissionStore::new())
}

#[derive(Debug, Clone)]
struct AllAllowHook;

impl PermissionHook for AllAllowHook {
    fn check(&self, _request: &PermissionRequest) -> PermissionDecision {
        PermissionDecision {
            allowed: true,
            mode: PermissionMode::FineGrained,
            required_level: 0,
            op_level: 4,
            node: "*".to_string(),
            reason: PermissionReason::ExplicitAllow,
            message: String::new(),
        }
    }

    fn mode(&self) -> PermissionMode {
        PermissionMode::FineGrained
    }
}

#[derive(Debug, Clone)]
struct PriorityHook(u8);

impl PermissionHook for PriorityHook {
    fn check(&self, _request: &PermissionRequest) -> PermissionDecision {
        let mut decision = check(&AllAllowHook, "console", "list");
        decision.node = format!("priority-{}", self.0);
        decision
    }
}

#[derive(Default)]
struct MockDatabase {
    /// JSON 请求日志（用于断言持久化载荷）。
    requests: Mutex<Vec<DatabasePermissionRequest>>,
    /// 按 `op|player` 键保存的 JSON 响应。
    responses: Mutex<BTreeMap<String, String>>,
    fail: Mutex<bool>,
}

impl MockDatabase {
    fn respond_load(&self, player: &str, record: Option<UserPermissionRecord>) {
        let response = DatabasePermissionResponse::success(record);
        self.responses
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(
                format!("load_user|{}", player.to_ascii_lowercase()),
                response.to_json(),
            );
    }

    fn set_fail(&self, fail: bool) {
        *self.fail.lock().unwrap_or_else(|err| err.into_inner()) = fail;
    }

    fn requests(&self) -> Vec<DatabasePermissionRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }
}

impl DatabasePermissionBridge for MockDatabase {
    fn execute_json(&self, request_json: &str) -> Result<String, String> {
        let request =
            DatabasePermissionRequest::from_json(request_json).map_err(|err| err.to_string())?;
        self.requests
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .push(request.clone());
        if *self.fail.lock().unwrap_or_else(|err| err.into_inner()) {
            return Err("simulated database outage".to_string());
        }
        let key = match request.op {
            DatabasePermissionOp::LoadUser => format!("load_user|{}", request.player),
            DatabasePermissionOp::SaveUser => {
                let record = if request.groups.is_empty()
                    && request.allow.is_empty()
                    && request.deny.is_empty()
                {
                    None
                } else {
                    Some(UserPermissionRecord {
                        player: request.player.clone(),
                        groups: request.groups.clone(),
                        allow: request.allow.clone(),
                        deny: request.deny.clone(),
                    })
                };
                self.respond_load(&request.player, record);
                return Ok(DatabasePermissionResponse::success(None).to_json());
            }
        };
        self.responses
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .get(&key)
            .cloned()
            .ok_or_else(|| "row not found".to_string())
    }
}

#[test]
fn vanilla_wiki_levels_are_cumulative_and_level_one_has_no_commands() {
    let levels = default_command_levels();
    assert!(
        qexed_permission::VANILLA_COMMAND_LEVELS
            .iter()
            .all(|(_, level)| *level != 1)
    );
    assert!(qexed_permission::bypasses_spawn_protection(1));
    assert!(!qexed_permission::bypasses_spawn_protection(0));
    assert!(qexed_permission::can_use_command_blocks(2));
    assert!(!qexed_permission::can_use_command_blocks(1));

    // Wiki: Commands -> Available in Java Edition
    for (cmd, expected) in [
        ("help", 0),
        ("list", 0),
        ("me", 0),
        ("msg", 0),
        ("trigger", 0),
        ("gamemode", 2),
        ("tp", 2),
        ("teleport", 2),
        ("give", 2),
        ("time", 2),
        ("clear", 2),
        ("xp", 2),
        ("experience", 2),
        ("reload", 2),
        ("say", 2),
        ("op", 3),
        ("deop", 3),
        ("ban", 3),
        ("kick", 3),
        ("whitelist", 3),
        ("stop", 4),
        ("save-all", 4),
        ("perf", 4),
        ("jfr", 4),
        // qexed 扩展覆盖层
        ("plugins", 0),
        ("spawn", 0),
        ("tps", 0),
        ("version", 0),
        ("seed", 0),
        ("dimension", 3),
    ] {
        assert_eq!(levels.get(cmd), Some(&expected), "command={cmd}");
    }
}

#[test]
fn vanilla_mode_non_op_only_runs_level_zero_commands() {
    let hook = make_hook(PermissionConfig::default(), empty_store());
    assert_eq!(hook.mode(), PermissionMode::Vanilla);

    for allowed in [
        "help", "list", "plugins", "spawn", "tps", "version", "seed", "me",
    ] {
        let d = check(&hook, "Steve", allowed);
        assert!(d.allowed, "non-op should run `{allowed}`: {d:?}");
        assert_eq!(d.reason, PermissionReason::VanillaLevel);
        assert_eq!(d.required_level, 0);
        assert!(d.message.is_empty());
    }

    for denied in [
        "gamemode creative",
        "tp Alex 1 2 3",
        "give Steve stone",
        "op Alex",
        "stop",
        "unknown_cmd",
    ] {
        let d = check(&hook, "Steve", denied);
        assert!(!d.allowed, "non-op must not run `{denied}`");
        assert_eq!(d.reason, PermissionReason::VanillaLevel);
        assert!(d.message.contains(denied), "message={}", d.message);
        assert!(d.required_level >= 2);
    }
}

#[test]
fn vanilla_mode_op_levels_zero_through_four_gate_commands() {
    let store = Arc::new(MemoryPermissionStore::with_ops([
        OpEntry {
            uuid: "u0".into(),
            name: "OpZero".into(),
            level: 0,
            bypasses_player_limit: false,
        },
        OpEntry {
            uuid: "u1".into(),
            name: "OpOne".into(),
            level: 1,
            bypasses_player_limit: false,
        },
        OpEntry {
            uuid: "u2".into(),
            name: "OpTwo".into(),
            level: 2,
            bypasses_player_limit: false,
        },
        OpEntry {
            uuid: "u3".into(),
            name: "OpThree".into(),
            level: 3,
            bypasses_player_limit: true,
        },
        OpEntry {
            uuid: "u4".into(),
            name: "OpFour".into(),
            level: 4,
            bypasses_player_limit: true,
        },
    ]));
    let hook = make_hook(PermissionConfig::default(), store.clone());

    // level 0 OP 仅 level 0 命令；level 1 同样无额外命令（仅绕过出生点保护）
    for player in ["OpZero", "opzero", "OpOne"] {
        assert!(check(&hook, player, "help").allowed);
        assert!(!check(&hook, player, "gamemode creative").allowed);
        assert!(!check(&hook, player, "op Alex").allowed);
    }
    // level 2
    for cmd in [
        "gamemode creative",
        "tp Steve 0 0 0",
        "give Steve stone",
        "time set day",
        "clear",
        "xp add 5",
        "reload",
    ] {
        assert!(
            check(&hook, "OpTwo", cmd).allowed,
            "level 2 should run `{cmd}`"
        );
    }
    assert!(!check(&hook, "OpTwo", "dimension list").allowed);
    assert!(!check(&hook, "OpTwo", "op Alex").allowed);
    assert!(!check(&hook, "OpTwo", "stop").allowed);
    // level 3
    for cmd in [
        "op Alex",
        "deop Alex",
        "ban Steve",
        "kick Steve",
        "whitelist add Alex",
        "dimension list",
    ] {
        assert!(
            check(&hook, "OpThree", cmd).allowed,
            "level 3 should run `{cmd}`"
        );
    }
    assert!(!check(&hook, "OpThree", "stop").allowed);
    assert!(store.op_entry("opthree").unwrap().bypasses_player_limit);
    // level 4
    for cmd in ["stop", "save-all", "perf start", "jfr start"] {
        assert!(
            check(&hook, "OpFour", cmd).allowed,
            "level 4 should run `{cmd}`"
        );
    }
}

#[test]
fn op_entry_clamping_and_ops_json_compatibility() {
    let entry: OpEntry = serde_json::from_str(
        r#"{"uuid":"00000000-0000-0000-0000-000000000001","name":"Steve","bypassesPlayerLimit":true}"#,
    )
    .expect("ops.json compatible");
    assert_eq!(entry.level, 4);
    assert!(entry.bypasses_player_limit);

    let store = MemoryPermissionStore::new();
    assert!(store.set_op("Bad Name", Some(4)).is_err());
    assert!(store.set_op("", Some(4)).is_err());
    assert!(store.set_op("TooLongPlayerName123", Some(4)).is_err());
    store.set_op("Steve", Some(99)).expect("valid name");
    assert_eq!(store.op_entry("steve").unwrap().level, 4);
    assert_eq!(store.op_entries().len(), 1);
    store.set_op("STEVE", None).expect("valid name");
    assert!(store.op_entry("Steve").is_none());
}

#[test]
fn fine_grained_group_inheritance_and_cycle_detection() {
    let config = parse_config(
        r#"{
            "default_group": "default",
            "groups": {
                "default": {"permissions": ["help", "list", "group.guest"]},
                "guest": {"permissions": ["spawn", "tps"]},
                "moderator": {"inherits": ["default"], "permissions": ["gamemode.*"]},
                "vip": {"inherits": ["moderator"], "permissions": ["give"]},
                "alpha": {"inherits": ["beta"], "permissions": ["help"]},
                "beta": {"inherits": ["alpha"], "permissions": ["list"]}
            },
            "users": {"Steve": {"group": "vip"}, "Cyclic": {"group": "alpha"}}
        }"#,
    );
    assert!(config.is_fine_grained());
    let hook = make_hook(config.clone(), empty_store());
    assert_eq!(hook.mode(), PermissionMode::FineGrained);

    assert!(check(&hook, "Steve", "help").allowed);
    assert!(check(&hook, "Steve", "spawn").allowed);
    assert!(check(&hook, "Steve", "gamemode creative").allowed);
    assert!(check(&hook, "Steve", "give Steve diamond").allowed);
    assert!(!check(&hook, "Steve", "stop").allowed);
    assert!(!check(&hook, "Alex", "gamemode creative").allowed);

    let cycles = validate_inheritance_cycles(&config);
    assert_eq!(cycles, vec![vec!["alpha".to_string(), "beta".to_string()]]);

    let resolved = qexed_permission::resolve_player(&config, empty_store().as_ref(), "Cyclic");
    assert!(resolved.cycle_detected);
    assert!(resolved.allow.contains("help"));
    assert!(resolved.allow.contains("list"));
    assert!(check(&hook, "Cyclic", "help").allowed);
    assert!(!check(&hook, "Cyclic", "stop").allowed);
}

#[test]
fn explicit_deny_priority_over_wildcard_allow() {
    let config = parse_config(
        r#"{
            "groups": {
                "admin": {"permissions": ["*"], "denied": ["stop", "op.*", "deop"]}
            },
            "users": {
                "Steve": {"group": "admin", "denied": ["gamemode.spectator"]},
                "Alex": {"group": "admin", "permissions": ["gamemode.spectator"]}
            }
        }"#,
    );
    let hook = make_hook(config, empty_store());

    // 继承链的 denied 优先于 *
    let stop = check(&hook, "Steve", "stop");
    assert!(!stop.allowed);
    assert_eq!(stop.reason, PermissionReason::ExplicitDeny);
    assert!(!check(&hook, "Steve", "op Alex").allowed);
    assert!(!check(&hook, "Steve", "deop Alex").allowed);
    assert!(check(&hook, "Steve", "gamemode creative").allowed);
    // 玩家 deny 覆盖组 allow
    assert!(!check(&hook, "Steve", "gamemode spectator").allowed);
    // 玩家 allow 不能覆盖显式 deny
    assert!(!check(&hook, "Alex", "stop").allowed);
    assert!(check(&hook, "Alex", "gamemode spectator").allowed);

    // op_bypasses_deny + level 4 OP 可绕过拒绝
    let with_bypass = parse_config(
        r#"{"op_bypasses_deny": true, "groups": {"admin": {"permissions": ["*"], "denied": ["stop"]}}}"#,
    );
    let store = Arc::new(MemoryPermissionStore::with_ops([OpEntry::new("Root", 4)]));
    let bypass_hook = make_hook(with_bypass, store);
    assert_eq!(
        check(&bypass_hook, "Root", "stop").reason,
        PermissionReason::OpBypass
    );
    assert!(check(&bypass_hook, "Root", "stop").allowed);
    assert!(!check(&bypass_hook, "Other", "stop").allowed);
}

#[test]
fn wildcard_nodes_star_and_prefix() {
    assert!(node_matches("*", "anything.at.all"));
    assert!(node_matches("gamemode.*", "gamemode"));
    assert!(node_matches("gamemode.*", "gamemode.creative"));
    assert!(node_matches("gamemode.*", "gamemode.creative.fly"));
    assert!(!node_matches("gamemode.*", "gamemodex"));
    assert!(!node_matches("gamemode.creative", "gamemode.survival"));

    let config = parse_config(
        r#"{
            "groups": {
                "builder": {"permissions": ["gamemode.*", "worldedit.region"]}
            },
            "users": {"Steve": {"group": "builder"}}
        }"#,
    );
    let hook = make_hook(config, empty_store());
    assert!(check(&hook, "Steve", "gamemode creative").allowed);
    assert!(check(&hook, "Steve", "gamemode").allowed);
    assert!(!check(&hook, "Steve", "worldedit.region.set").allowed);
    assert_eq!(
        check(&hook, "Alex", "help").reason,
        PermissionReason::DenyByDefault
    );
}

#[test]
fn player_specific_override_and_default_group() {
    let config = parse_config(
        r#"{
            "default_group": "guest",
            "groups": {
                "guest": {"permissions": ["help", "list"]},
                "vip": {"permissions": ["group.guest", "tp"]},
                "builder": {"permissions": ["setblock"]}
            },
            "users": {
                "Steve": {"group": "vip", "permissions": ["time"], "denied": ["tp"]},
                "00000000-0000-0000-0000-000000000009": {"group": "builder"}
            }
        }"#,
    );
    let store = Arc::new(MemoryPermissionStore::new());
    store
        .save_user(UserPermissionRecord {
            player: "Alex".into(),
            groups: vec!["builder".into()],
            allow: vec!["give".into()],
            deny: Vec::new(),
        })
        .expect("save dynamic record");
    let hook = make_hook(config, store);

    assert!(check(&hook, "Nobody", "help").allowed);
    assert!(!check(&hook, "Nobody", "tp Steve 0 0 0").allowed);
    assert!(check(&hook, "Steve", "time set day").allowed);
    assert!(!check(&hook, "Steve", "tp Steve 0 0 0").allowed);
    assert!(
        check(
            &hook,
            "00000000-0000-0000-0000-000000000009",
            "setblock 0 0 0 stone"
        )
        .allowed
    );
    assert!(check(&hook, "Alex", "setblock 0 0 0 stone").allowed);
    assert!(check(&hook, "Alex", "give Alex stone").allowed);
    assert!(!check(&hook, "Alex", "tp Steve 0 0 0").allowed);
}

#[test]
fn configurable_command_levels_and_command_nodes() {
    let vanilla_override = parse_config(
        r#"{"command_levels": {"version": 3, "seed": 4, "unknown.op": 99, "help": 0}}"#,
    );
    assert_eq!(vanilla_override.required_op_level("version"), 3);
    assert_eq!(vanilla_override.required_op_level("seed"), 4);
    assert_eq!(vanilla_override.required_op_level("unknown.op"), 4);
    assert_eq!(vanilla_override.required_op_level("stop"), 4);
    assert_eq!(vanilla_override.required_op_level("brand_new"), 2);

    let store = Arc::new(MemoryPermissionStore::with_ops([OpEntry::new("Admin", 2)]));
    let hook = make_hook(vanilla_override, store);
    assert!(!check(&hook, "Admin", "version").allowed);
    assert!(!check(&hook, "Admin", "seed").allowed);
    assert!(check(&hook, "Admin", "gamemode creative").allowed);

    let fine = parse_config(
        r#"{
            "command_nodes": {"lobby": "lobby.use", "lobby.status": "lobby.status"},
            "groups": {"member": {"permissions": ["lobby.use", "lobby.status"]}},
            "users": {"Steve": {"group": "member"}}
        }"#,
    );
    let fine_hook = make_hook(fine, empty_store());
    assert!(check(&fine_hook, "Steve", "lobby").allowed);
    assert!(check(&fine_hook, "Steve", "lobby status").allowed);
    assert!(!check(&fine_hook, "Steve", "lobby refresh").allowed);
}

#[test]
fn registry_default_fallback_third_party_replacement_and_restore() {
    let registry = PermissionRegistry::default();
    let config = Arc::new(std::sync::RwLock::new(PermissionConfig::default()));
    let store = Arc::new(MemoryPermissionStore::with_ops([OpEntry::new("Op", 4)]));
    let default_hook: Arc<dyn PermissionHook> = Arc::new(DefaultPermissionHook::new(config, store));
    let default_id = qexed_permission::PLUGIN_ID;
    registry.register_default(default_id, default_hook);

    assert_eq!(registry.active_provider().unwrap().as_str(), default_id);
    assert!(!registry.is_overridden());
    assert!(check(registry.active().as_ref(), "Op", "stop").allowed);
    assert!(!check(registry.active().as_ref(), "Steve", "stop").allowed);

    let third_party = qexed_kernel::PluginId::new("third.party");
    registry.register(third_party.clone(), Arc::new(AllAllowHook));
    assert!(registry.is_overridden());
    assert_eq!(registry.active_provider(), Some(third_party.clone()));
    assert!(check(registry.active().as_ref(), "Steve", "stop").allowed);

    // 优先级与后注册优先
    let other = qexed_kernel::PluginId::new("other.party");
    registry.register_with_priority(other.clone(), 10, Arc::new(PriorityHook(10)));
    registry.register_with_priority(third_party.clone(), 10, Arc::new(PriorityHook(3)));
    assert_eq!(
        check(registry.active().as_ref(), "Steve", "list").node,
        "priority-3"
    );

    // 卸载第三方后默认自动恢复
    assert!(registry.unregister(&other));
    assert_eq!(
        check(registry.active().as_ref(), "Steve", "list").node,
        "priority-3"
    );
    assert!(registry.remove_plugin(&third_party) > 0);
    assert_eq!(registry.active_provider().unwrap().as_str(), default_id);
    assert!(!registry.is_overridden());
    assert!(!check(registry.active().as_ref(), "Steve", "stop").allowed);
}

#[test]
fn denied_message_placeholders_are_rendered() {
    let config = parse_config(
        r#"{
            "default_group": "guest",
            "denied_message": "Denied {player} ({group}): {command} -> {node}; need {required_level}, have {op_level}",
            "groups": {"guest": {"permissions": ["help"]}}
        }"#,
    );
    let hook = make_hook(config, empty_store());
    let decision = check(&hook, "Steve", "gamemode creative");
    assert!(!decision.allowed);
    assert_eq!(
        decision.message,
        "Denied steve (guest): gamemode creative -> gamemode.creative; need 2, have 0"
    );
}

#[test]
fn config_read_event_hot_update_and_save_event() {
    let events = EventBus::new();
    let shared = Arc::new(std::sync::RwLock::new(PermissionConfig::default()));
    let sub = subscribe_config_read(&events, "qexed.permission", shared.clone());
    let store = Arc::new(MemoryPermissionStore::new());
    let hook = DefaultPermissionHook::new(shared.clone(), store);

    // 初始为原版语义
    assert!(!check(&hook, "Steve", "stop").allowed);

    // 其他插件/其他配置名事件被忽略
    let mut foreign = PluginConfigRead {
        plugin_id: "other.plugin".into(),
        name: CONFIG_NAME.into(),
        content: Some(r#"{"groups":{"admin":{"permissions":["*"]}}}"#.into()),
        error: None,
    };
    events.publish_to_plugin("other.plugin", &mut foreign);
    assert_eq!(hook.mode(), PermissionMode::Vanilla);

    let mut fine = PluginConfigRead {
        plugin_id: "qexed.permission".into(),
        name: CONFIG_NAME.into(),
        content: Some(
            r#"{"groups":{"admin":{"permissions":["*"]}},"users":{"Steve":{"group":"admin"}}}"#
                .into(),
        ),
        error: None,
    };
    assert_eq!(events.publish_to_plugin("qexed.permission", &mut fine), 1);
    assert_eq!(hook.mode(), PermissionMode::FineGrained);
    assert!(check(&hook, "Steve", "stop").allowed);

    // 非法 JSON / 核心读取错误均保留先前配置
    let mut bad = PluginConfigRead {
        plugin_id: "qexed.permission".into(),
        name: CONFIG_NAME.into(),
        content: Some(r#"{"groups": 123}"#.into()),
        error: None,
    };
    events.publish_to_plugin("qexed.permission", &mut bad);
    assert!(check(&hook, "Steve", "stop").allowed);
    let mut read_err = PluginConfigRead {
        plugin_id: "qexed.permission".into(),
        name: CONFIG_NAME.into(),
        content: None,
        error: Some("disk read failed".into()),
    };
    events.publish_to_plugin("qexed.permission", &mut read_err);
    assert!(check(&hook, "Steve", "stop").allowed);

    // content = None 表示配置文件不存在，恢复原版默认
    let mut missing = PluginConfigRead {
        plugin_id: "qexed.permission".into(),
        name: CONFIG_NAME.into(),
        content: None,
        error: None,
    };
    events.publish_to_plugin("qexed.permission", &mut missing);
    assert_eq!(hook.mode(), PermissionMode::Vanilla);
    assert!(!check(&hook, "Steve", "stop").allowed);

    // 保存事件发布规范化 JSON
    let saved = Arc::new(Mutex::new(None));
    let saved_hook = saved.clone();
    let _save_sub = events.subscribe::<PluginConfigSave, _>(EventPriority::Normal, move |event| {
        *saved_hook.lock().unwrap_or_else(|err| err.into_inner()) = Some((
            event.plugin_id.clone(),
            event.name.clone(),
            event.content.clone(),
        ));
    });
    let cfg = parse_config(r#"{"command_levels":{"VERSION":9},"denied_message":"  "}"#);
    publish_config_save(&events, "qexed.permission", &cfg);
    let (id, name, json) = saved
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .take()
        .unwrap();
    assert_eq!(id, "qexed.permission");
    assert_eq!(name, CONFIG_NAME);
    assert_eq!(PermissionConfig::from_core_json(&json), Ok(cfg));

    assert!(events.unsubscribe(sub));
}

#[test]
fn optional_database_absent_uses_memory_identically() {
    let services = ServiceRegistry::new();
    assert!(!database_service_detected(&services));
    assert!(detect_database_bridge(&services).is_none());

    let config = Arc::new(std::sync::RwLock::new(parse_config(
        r#"{"groups":{"vip":{"permissions":["help","tp"]}},"users":{"Steve":{"group":"vip"}}}"#,
    )));
    let memory = Arc::new(MemoryPermissionStore::new());
    let hybrid = Arc::new(HybridPermissionStore::new(
        config.clone(),
        detect_database_bridge(&services),
    ));
    assert_eq!(hybrid.backend_name(), "memory");

    memory
        .save_user(UserPermissionRecord {
            player: "Alex".into(),
            groups: vec!["vip".into()],
            allow: Vec::new(),
            deny: Vec::new(),
        })
        .expect("memory save");
    hybrid
        .save_user(UserPermissionRecord {
            player: "Alex".into(),
            groups: vec!["vip".into()],
            allow: Vec::new(),
            deny: Vec::new(),
        })
        .expect("hybrid save");

    let hook_memory = make_hook(config.read().unwrap().clone(), memory);
    let hook_hybrid = make_hook(config.read().unwrap().clone(), hybrid);
    for (player, cmd) in [
        ("Steve", "tp Alex 0 0 0"),
        ("Steve", "stop"),
        ("Alex", "tp Steve 0 0 0"),
        ("Bob", "help"),
    ] {
        assert_eq!(
            check(&hook_memory, player, cmd),
            check(&hook_hybrid, player, cmd)
        );
    }
}

#[test]
fn optional_database_present_persists_user_records() {
    let db = Arc::new(MockDatabase::default());
    let services = ServiceRegistry::new();
    assert!(!database_service_detected(&services)); // 尚未提供描述符
    services
        .provide(Arc::new(DatabaseServiceDescriptor::database()))
        .expect("descriptor");
    services
        .provide(db.clone() as Arc<dyn DatabasePermissionBridge>)
        .expect("bridge");
    assert!(database_service_detected(&services));
    assert!(detect_database_bridge(&services).is_some());

    let config = Arc::new(std::sync::RwLock::new(parse_config(
        r#"{"groups":{"vip":{"permissions":["gamemode.*"]}}}"#,
    )));
    let hybrid = HybridPermissionStore::new(config.clone(), detect_database_bridge(&services));
    assert_eq!(hybrid.backend_name(), "qexed.database");

    hybrid
        .save_user(UserPermissionRecord {
            player: "Steve".into(),
            groups: vec!["vip".into()],
            allow: vec!["tp".into()],
            deny: vec!["gamemode.spectator".into()],
        })
        .expect("save via database");
    let requests = db.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].op, DatabasePermissionOp::SaveUser);
    assert_eq!(requests[0].player, "steve");
    assert_eq!(requests[0].table, "qexed_permissions");
    assert_eq!(requests[0].groups, vec!["vip"]);

    let loaded = hybrid
        .load_user("STEVE")
        .expect("load via database")
        .expect("record");
    assert_eq!(loaded.groups, vec!["vip"]);
    assert_eq!(loaded.allow, vec!["tp"]);
    assert_eq!(loaded.deny, vec!["gamemode.spectator"]);
    assert_eq!(db.requests()[1].op, DatabasePermissionOp::LoadUser);

    let hook = make_hook(config.read().unwrap().clone(), Arc::new(hybrid));
    assert!(check(&hook, "Steve", "gamemode creative").allowed);
    assert!(!check(&hook, "Steve", "gamemode spectator").allowed);
    assert!(!check(&hook, "Steve", "stop").allowed);

    // 显式 database.enabled = false 强制仅内存
    {
        let mut cfg = config.write().unwrap_or_else(|err| err.into_inner());
        cfg.database.enabled = Some(false);
    }
    let memory_only = HybridPermissionStore::new(config.clone(), detect_database_bridge(&services));
    assert_eq!(memory_only.backend_name(), "memory");
    assert!(
        memory_only
            .load_user("Steve")
            .expect("memory load")
            .is_none()
    );
}

#[test]
fn optional_database_failure_falls_back_to_memory_cache() {
    let db = Arc::new(MockDatabase::default());
    let config = Arc::new(std::sync::RwLock::new(parse_config(
        r#"{"groups":{"vip":{"permissions":["tp"]}}}"#,
    )));
    let bridge: Arc<dyn DatabasePermissionBridge> = db.clone();
    let hybrid = Arc::new(HybridPermissionStore::new(config.clone(), Some(bridge)));
    let base = make_hook(config.read().unwrap().clone(), hybrid.clone());

    db.set_fail(true);
    hybrid
        .save_user(UserPermissionRecord {
            player: "Steve".into(),
            groups: vec!["vip".into()],
            allow: Vec::new(),
            deny: Vec::new(),
        })
        .expect("fallback memory save");
    assert_eq!(
        hybrid
            .load_user("Steve")
            .expect("fallback memory load")
            .unwrap()
            .groups,
        vec!["vip"]
    );
    assert!(check(&base, "Steve", "tp Bob 0 0 0").allowed);

    // 响应 ok=false 或非法 JSON 同样安全降级
    db.set_fail(false);
    db.responses
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .insert(
            "load_user|steve".to_string(),
            DatabasePermissionResponse::failure("permission denied by db user".to_string())
                .to_json(),
        );
    assert_eq!(
        hybrid.load_user("Steve").expect("fallback").unwrap().groups,
        vec!["vip"]
    );
    db.responses
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .insert("load_user|steve".to_string(), "not-json".to_string());
    assert_eq!(
        hybrid.load_user("Steve").expect("fallback").unwrap().groups,
        vec!["vip"]
    );
}

#[test]
fn illegal_config_degrades_safely() {
    assert!(PermissionConfig::from_core_json("{not valid").is_err());
    assert!(PermissionConfig::from_core_json(r#"{"groups": 42}"#).is_err());

    let config = parse_config(
        r#"{
            "default_group": "   ",
            "denied_message": "",
            "command_levels": {"stop": 250, "help": 99},
            "groups": {
                "loop_a": {"inherits": ["loop_b", "missing_group"], "permissions": ["help"]},
                "loop_b": {"inherits": ["loop_a"]},
                "  ": {"permissions": ["*"]}
            },
            "users": {"Steve": {"group": "loop_a"}}
        }"#,
    );
    assert_eq!(config.default_group, "default");
    assert_eq!(
        config.denied_message,
        qexed_permission::DEFAULT_DENIED_MESSAGE
    );
    assert_eq!(config.command_levels.get("stop"), Some(&4));
    assert_eq!(config.command_levels.get("help"), Some(&4));
    assert!(!config.groups.contains_key(""));

    let hook = make_hook(config.clone(), empty_store());
    let decision = check(&hook, "Steve", "help");
    assert!(decision.allowed);
    assert!(!check(&hook, "Steve", "stop").allowed);
    assert!(
        qexed_permission::resolve_player(&config, empty_store().as_ref(), "Steve").cycle_detected
    );
    assert!(!validate_inheritance_cycles(&config).is_empty());
}

#[test]
fn console_commands_always_allowed() {
    let config = parse_config(r#"{"groups":{"guest":{"permissions":["help"]}}}"#);
    let hook = make_hook(config, empty_store());
    assert!(hook.check_console("stop"));
    assert!(hook.check_console("op Steve"));
    assert!(PermissionRegistry::default().check_console("save-all"));
}

#[test]
fn plugin_manager_registers_service_config_events_and_cleans_up() {
    let root = std::env::temp_dir().join(format!(
        "qexed_permission_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let loader = StaticLoader::new();
    loader
        .register_builtin(qexed_plugin_example::ExamplePlugin::manifest(), || {
            Box::new(qexed_plugin_example::ExamplePlugin::new())
        })
        .expect("valid example manifest");
    loader
        .register_builtin(QexedPermissionPlugin::manifest(), || {
            Box::new(QexedPermissionPlugin::new())
        })
        .expect("valid builtin manifest");
    let mut manager = PluginManager::new(&root);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&root.join("plugins")).clone();
    assert!(
        report.is_enabled(QexedPermissionPlugin::ID),
        "{:?}",
        report.failures
    );
    assert!(!report.has_errors(), "{:?}", report.failures);

    let manifest = QexedPermissionPlugin::manifest();
    assert_eq!(manifest.id, "qexed.permission");
    assert_eq!(manifest.runtime, PluginRuntime::Static);
    assert_eq!(manifest.version, "0.1.0");
    assert_eq!(manifest.provides.services, vec!["qexed:permission"]);

    let registry = manager
        .shared()
        .services()
        .require::<PermissionRegistry>()
        .unwrap();
    assert_eq!(
        registry.active_provider().unwrap().as_str(),
        QexedPermissionPlugin::ID
    );
    assert_eq!(registry.active_mode(), PermissionMode::Vanilla);
    assert!(
        !registry
            .check(&PermissionRequest::command("Steve", "stop"))
            .allowed
    );

    // 核心定向配置推送 → 热更新（无需重启插件）
    let mut read = PluginConfigRead {
        plugin_id: QexedPermissionPlugin::ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some(
            r#"{"groups":{"admin":{"permissions":["*"]}},"users":{"Steve":{"group":"admin"}}}"#
                .to_string(),
        ),
        error: None,
    };
    assert_eq!(
        manager
            .shared()
            .events()
            .publish_to_plugin(QexedPermissionPlugin::ID, &mut read),
        1
    );
    assert_eq!(registry.active_mode(), PermissionMode::FineGrained);
    assert!(
        registry
            .check(&PermissionRequest::command("Steve", "stop"))
            .allowed
    );

    manager.shutdown();
    assert_eq!(registry.hook_count(), 0);
    assert_eq!(registry.active_provider(), None);
    // 内核级原版兜底仍然有效
    assert_eq!(registry.active_mode(), PermissionMode::Vanilla);
    assert!(
        !registry
            .check(&PermissionRequest::command("Steve", "stop"))
            .allowed
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn embedded_manifest_documents_default_config_path() {
    assert!(qexed_permission::DEFAULT_CONFIG_TOML.contains("default_group = \"default\""));
    assert_eq!(
        qexed_permission::CONFIG_PATH,
        "plugins/qexed.permission/config"
    );
    assert_eq!(qexed_permission::PLUGIN_ID, "qexed.permission");
    assert_eq!(qexed_permission::SERVICE_NAME, "qexed:permission");
}

#[test]
fn file_permission_store_roundtrips_paper_ops_json_with_levels_and_uuid() {
    let dir = std::env::temp_dir().join(format!(
        "qexed_permission_ops_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let path = dir.join("ops.json");
    let store = FilePermissionStore::open(&path).unwrap();
    assert_eq!(store.backend_name(), "ops.json");
    assert!(store.op_entries().is_empty());

    let uuid = "12345678-9abc-def0-1234-56789abcdef0";
    assert!(store
        .set_op_by_identity(Some(uuid), "Steve", Some(9))
        .unwrap());
    assert!(!store
        .set_op_by_identity(Some(uuid), "Steve", Some(4))
        .unwrap());
    assert_eq!(
        store.op_entry_by_identity(uuid, "steve").unwrap().level,
        4
    );
    assert_eq!(
        store.op_entry(uuid.to_ascii_uppercase().as_str()).unwrap().name,
        "Steve"
    );
    let raw = std::fs::read_to_string(&path).unwrap();
    let entries: Vec<OpEntry> = serde_json::from_str(&raw).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].uuid, uuid);
    assert_eq!(entries[0].name, "Steve");
    assert_eq!(entries[0].level, 4);

    // 默认 level 4、缺字段兼容与损坏 JSON 回退
    std::fs::write(&path, r#"[{"name":"Alex"}]"#).unwrap();
    let reloaded = FilePermissionStore::open(&path).unwrap();
    assert_eq!(reloaded.op_entry("alex").unwrap().level, 4);
    std::fs::write(&path, b"{not json").unwrap();
    assert!(FilePermissionStore::open(&path).unwrap().op_entries().is_empty());

    // 撤销 OP 后写回空数组（Paper 兼容）
    assert!(store.set_op_by_identity(Some(uuid), "Steve", None).unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), "[]");
    assert!(store.op_entry_by_identity(uuid, "Steve").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
