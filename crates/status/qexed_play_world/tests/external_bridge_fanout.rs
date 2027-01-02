//! `qexed_play_world::external_bridge` opt-in 多消费者扇出语义验证。
//!
//! 使用内存 `RemoteService` 记录调用顺序，固定以下语义：
//! - 单 sink 默认模式一次 `dispatch_batch` = 一次 `call_remote`（原行为不变）；
//! - 扇出模式按事件顺序 → sink 顺序派发并合并 `ActionBatch`；
//! - `Command`/`Chat` 上非空 `ActionBatch` 与 `FANOUT_REJECT_PREFIX` 显式哨兵
//!   短路后续 sink；普通事件合并全部 sink 动作；
//! - 无效服务名只告警一次且不破坏已绑定 sinks；`uninstall`/`clear` 清理全部。

use std::sync::{Arc, Mutex};

use qexed_kernel::PluginId;
use qexed_play_world::external_bridge::{
    self, FANOUT_REJECT_PREFIX, ExternalAction, ExternalEvent, ExternalPlayer,
};
use qexed_plugin_api::{ActionBatch, DISPATCH_METHOD, EventBatch};
use qexed_sdk_core::{CoreSdk, RemoteService};

static TEST_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone)]
struct RecordingService {
    calls: Arc<Mutex<Vec<ExternalEvent>>>,
    respond: Arc<dyn Fn(&ExternalEvent) -> Vec<ExternalAction> + Send + Sync>,
}

impl RecordingService {
    fn new(
        respond: impl Fn(&ExternalEvent) -> Vec<ExternalAction> + Send + Sync + 'static,
    ) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            respond: Arc::new(respond),
        }
    }

    fn calls(&self) -> Vec<ExternalEvent> {
        self.calls.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl RemoteService for RecordingService {
    fn call(&self, method: &str, payload: &[u8]) -> Result<Vec<u8>, String> {
        if method != DISPATCH_METHOD {
            return Err(format!("unexpected method `{method}`"));
        }
        let batch = EventBatch::from_json(payload)?;
        let mut actions = Vec::new();
        for event in &batch.events {
            self.calls
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(event.clone());
            actions.extend((self.respond)(event));
        }
        Ok(ActionBatch { actions }.to_json())
    }
}

fn register(core: &CoreSdk, name: &str, service: RecordingService) {
    core.register_remote_service(&PluginId::new("test.fanout.owner"), name, Arc::new(service))
        .unwrap_or_else(|err| panic!("register `{name}`: {err}"));
}

fn player(name: &str) -> ExternalPlayer {
    ExternalPlayer {
        uuid: format!("00000000-0000-0000-0000-{name}"),
        username: name.to_string(),
        entity_id: 1,
        dimension: "minecraft:overworld".to_string(),
        language: "zh_cn".to_string(),
        game_mode: 0,
        x: 0.0,
        y: 64.0,
        z: 0.0,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
    }
}

fn command(cmd: &str) -> ExternalEvent {
    ExternalEvent::Command {
        player: player("Alice"),
        command: cmd.to_string(),
    }
}

fn chat(msg: &str) -> ExternalEvent {
    ExternalEvent::Chat {
        player: player("Alice"),
        message: msg.to_string(),
    }
}

fn join() -> ExternalEvent {
    ExternalEvent::PlayerJoin {
        player: player("Alice"),
    }
}

#[test]
fn single_sink_default_keeps_one_call_per_batch_and_overwrite() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    external_bridge::clear();

    let core = CoreSdk::new();
    let first = RecordingService::new(|_| vec![ExternalAction::SystemMessage("first".into())]);
    let second = RecordingService::new(|_| vec![ExternalAction::SystemMessage("second".into())]);
    register(&core, "svc.first", first.clone());
    register(&core, "svc.second", second.clone());

    assert!(external_bridge::install(core.clone(), Some("svc.first")));
    assert!(!external_bridge::is_fanout());
    assert_eq!(
        external_bridge::bound_services(),
        vec!["svc.first".to_string()]
    );
    // 未知服务不得覆盖既有 sink。
    assert!(!external_bridge::install(core.clone(), Some("svc.missing")));
    assert_eq!(
        external_bridge::dispatch_batch(vec![command("/server"), command("/lobby")]),
        vec![
            ExternalAction::SystemMessage("first".into()),
            ExternalAction::SystemMessage("first".into()),
        ]
    );
    assert_eq!(first.calls().len(), 2, "single sink receives whole batch");
    assert!(second.calls().is_empty());

    assert!(external_bridge::install(core.clone(), Some("svc.second")));
    assert_eq!(
        external_bridge::dispatch(command("/server")),
        vec![ExternalAction::SystemMessage("second".into())]
    );

    external_bridge::clear();
    assert!(!external_bridge::has_sink());
    assert!(external_bridge::dispatch(command("/server")).is_empty());
}

#[test]
fn fanout_merges_non_command_actions_and_short_circuits_denied_commands() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    external_bridge::clear();

    let core = CoreSdk::new();
    let acl = RecordingService::new(|event| match event {
        ExternalEvent::Command { command, .. } if command == "/gamemode creative" => {
            vec![ExternalAction::SystemMessage("ACL denied".into())]
        }
        ExternalEvent::Chat { .. } => vec![ExternalAction::SystemMessage("<Alice> hi".into())],
        ExternalEvent::PlayerJoin { .. } => {
            vec![ExternalAction::SystemMessage("ACL join".into())]
        }
        _ => Vec::new(),
    });
    let lobby = RecordingService::new(|event| match event {
        ExternalEvent::Command { command, .. } => {
            vec![ExternalAction::SystemMessage(format!("lobby: {command}"))]
        }
        ExternalEvent::PlayerJoin { .. } => {
            vec![ExternalAction::SystemMessage("lobby join".into())]
        }
        _ => Vec::new(),
    });
    register(&core, "svc.acl", acl.clone());
    register(&core, "svc.lobby", lobby.clone());

    assert!(external_bridge::install_fanout_bridge(
        &core,
        &["svc.acl", "svc.missing", "svc.lobby", "svc.acl"]
    ));
    assert!(external_bridge::is_fanout());
    assert_eq!(
        external_bridge::bound_services(),
        vec!["svc.acl".to_string(), "svc.lobby".to_string()]
    );

    let actions = external_bridge::dispatch_batch(vec![
        command("/gamemode creative"),
        command("/server"),
        chat("hi"),
        join(),
    ]);
    assert_eq!(
        actions,
        vec![
            ExternalAction::SystemMessage("ACL denied".into()),
            ExternalAction::SystemMessage("lobby: /server".into()),
            ExternalAction::SystemMessage("<Alice> hi".into()),
            ExternalAction::SystemMessage("ACL join".into()),
            ExternalAction::SystemMessage("lobby join".into()),
        ]
    );
    // 被 ACL 拒绝的命令不会派发到 lobby；其余事件按序扇出。
    assert_eq!(
        acl.calls(),
        vec![
            command("/gamemode creative"),
            command("/server"),
            chat("hi"),
            join(),
        ]
    );
    assert_eq!(lobby.calls(), vec![command("/server"), join()]);

    external_bridge::uninstall();
    assert!(!external_bridge::has_sink());
    assert!(!external_bridge::is_fanout());
}

#[test]
fn explicit_reject_marker_short_circuits_any_event_and_strips_prefix() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    external_bridge::clear();

    let core = CoreSdk::new();
    let guard = RecordingService::new(|_| {
        vec![
            ExternalAction::SystemMessage(format!("{FANOUT_REJECT_PREFIX}guard stopped")),
            ExternalAction::SetActionBar { text: "denied".into() },
        ]
    });
    let downstream = RecordingService::new(|_| {
        vec![ExternalAction::SystemMessage("downstream".into())]
    });
    register(&core, "svc.guard", guard.clone());
    register(&core, "svc.downstream", downstream.clone());

    assert!(external_bridge::install_fanout_bridge(
        &core,
        &["svc.guard", "svc.downstream"]
    ));
    assert_eq!(
        external_bridge::dispatch(join()),
        vec![
            ExternalAction::SystemMessage("guard stopped".into()),
            ExternalAction::SetActionBar { text: "denied".into() },
        ]
    );
    assert_eq!(guard.calls(), vec![join()]);
    assert!(downstream.calls().is_empty());

    external_bridge::clear();
}

#[test]
fn add_sink_upgrades_single_and_invalid_names_never_break_bindings() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    external_bridge::clear();

    let core = CoreSdk::new();
    let a = RecordingService::new(|_| vec![ExternalAction::SystemMessage("A".into())]);
    let b = RecordingService::new(|_| vec![ExternalAction::SystemMessage("B".into())]);
    register(&core, "svc.a", a);
    register(&core, "svc.b", b);

    assert!(external_bridge::install(core.clone(), Some("svc.a")));
    assert!(!external_bridge::add_sink(&core, "svc.missing"));
    assert_eq!(external_bridge::bound_services(), vec!["svc.a".to_string()]);
    assert!(external_bridge::add_sink(&core, "svc.b"));
    assert!(external_bridge::is_fanout());
    assert_eq!(
        external_bridge::bound_services(),
        vec!["svc.a".to_string(), "svc.b".to_string()]
    );
    // 重复添加不改变顺序；全无效列表不会破坏已绑定 sinks。
    assert!(external_bridge::add_sink(&core, "svc.a"));
    assert!(!external_bridge::install_fanout_bridge(&core, &["svc.missing"]));
    assert_eq!(
        external_bridge::bound_services(),
        vec!["svc.a".to_string(), "svc.b".to_string()]
    );
    assert_eq!(
        external_bridge::dispatch(join()),
        vec![
            ExternalAction::SystemMessage("A".into()),
            ExternalAction::SystemMessage("B".into()),
        ]
    );

    external_bridge::uninstall();
    assert!(!external_bridge::has_sink());
    assert!(external_bridge::bound_services().is_empty());
}
