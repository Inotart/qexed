//! `hudinfo`：`pos_visible` + `gameplay_visible/text` 双开关与 `qexed_hudinfo` 推送。
//!
//! 协议差异说明：Java `pyrpc` 出站为 `gzip(MessagePack(["ModEventS2C", [mod, system, event, payload], nil]))`
//! 走 `floodgate:netease`；本实现默认以 zlib 压缩 MessagePack（可配置 gzip 对齐），
//! 且 payload 为与 Java Map 字段同名的 JSON 等价对象，并可选额外下发 `qexed_hudinfo` 纯 JSON 通道。
//! 不依赖网易客户端 ModSDK，无法验证客户端左下角 UI 的实际渲染。

use std::collections::{BTreeMap, BTreeSet};

use qexed_plugin_api::{ExternalAction, ExternalEvent, ExternalPlayer};
use serde_json::{Value, json};

use crate::config::Config;
use crate::pyrpc::{PYRPC_CHANNEL, decode_mod_event, send_event};
use crate::runtime::{Runtime, parse_command};

pub const HUD_EVENT: &str = "qexed_hudinfo";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HudState {
    pub pos_visible: bool,
    pub gameplay_visible: bool,
    pub gameplay: String,
}

#[derive(Debug, Clone, Default)]
pub struct HudInfoState {
    pub states: BTreeMap<String, HudState>,
    pub joined_at: BTreeMap<String, u64>,
    pub dead: BTreeSet<String>,
    pub last_refresh_tick: Option<u64>,
}

impl HudInfoState {
    #[must_use]
    pub fn state(&self, uuid: &str) -> HudState {
        self.states.get(uuid).cloned().unwrap_or_default()
    }

    pub fn set_position_visible(&mut self, uuid: &str, visible: bool) -> HudState {
        let s = self.states.entry(uuid.to_string()).or_default();
        s.pos_visible = visible;
        s.clone()
    }

    pub fn set_gameplay(&mut self, uuid: &str, text: &str) -> HudState {
        let s = self.states.entry(uuid.to_string()).or_default();
        s.gameplay = text.to_string();
        s.gameplay_visible = !s.gameplay.is_empty();
        s.clone()
    }

    pub fn set_gameplay_visible(&mut self, uuid: &str, visible: bool) -> HudState {
        let s = self.states.entry(uuid.to_string()).or_default();
        s.gameplay_visible = visible;
        s.clone()
    }

    pub fn reset(&mut self, uuid: &str) -> HudState {
        let s = self.states.entry(uuid.to_string()).or_default();
        *s = HudState::default();
        s.clone()
    }

    pub fn apply_state(&mut self, uuid: &str, pos: bool, gp_visible: bool, gameplay: &str) -> HudState {
        let s = self.states.entry(uuid.to_string()).or_default();
        s.pos_visible = pos;
        s.gameplay = gameplay.to_string();
        s.gameplay_visible = gp_visible && !s.gameplay.is_empty();
        s.clone()
    }

    /// 对齐 Java `applyConfig(p)`：读取配置一次性应用（空文案强制隐藏玩法文本）。
    #[must_use]
    pub fn apply_state_for(&self, config: &Config) -> HudState {
        let cfg = &config.hudinfo;
        HudState {
            pos_visible: cfg.position_visible,
            gameplay_visible: cfg.gameplay_visible && !cfg.gameplay_text.is_empty(),
            gameplay: cfg.gameplay_text.clone(),
        }
    }

    pub fn clear(&mut self, uuid: &str) {
        self.states.remove(uuid);
        self.joined_at.remove(uuid);
        self.dead.remove(uuid);
    }

    pub fn reload(&mut self) {
        self.last_refresh_tick = None;
    }
}

pub fn payload(state: &HudState, reset: bool) -> Value {
    let mut map = json!({
        "event": HUD_EVENT,
        "pos_visible": state.pos_visible,
        "gameplay_visible": state.gameplay_visible,
        "gameplay": state.gameplay,
    });
    if reset {
        map["reset"] = Value::Bool(true);
    }
    map
}

/// 按指定状态构造并下发一条 `qexed_hudinfo` 动作组。
pub fn push_state(config: &Config, uuid: &str, data: &Value, actions: &mut Vec<ExternalAction>) {
    send_event(config, HUD_EVENT, data, Some(uuid), HUD_EVENT, actions);
}

fn apply_config(runtime: &mut Runtime, uuid: &str, actions: &mut Vec<ExternalAction>) {
    let state = runtime.hudinfo.apply_state_for(&runtime.config);
    runtime
        .hudinfo
        .states
        .insert(uuid.to_string(), state.clone());
    log::debug!("[hudinfo] 应用配置 -> {uuid} pos={} gameplay={} text={}", state.pos_visible, state.gameplay_visible, state.gameplay);
    push_state(&runtime.config, uuid, &payload(&state, false), actions);
}

fn push_reset(runtime: &mut Runtime, uuid: &str, actions: &mut Vec<ExternalAction>) {
    let state = runtime.hudinfo.reset(uuid);
    push_state(&runtime.config, uuid, &payload(&state, true), actions);
}

fn push_current(runtime: &Runtime, uuid: &str, actions: &mut Vec<ExternalAction>) {
    let state = runtime.hudinfo.state(uuid);
    push_state(&runtime.config, uuid, &payload(&state, false), actions);
}

pub fn handle(runtime: &mut Runtime, event: &ExternalEvent, actions: &mut Vec<ExternalAction>) {
    match event {
        ExternalEvent::Command { player, command } => {
            let (name, args) = parse_command(command);
            if !matches!(name.as_str(), "hudinfo" | "hi") {
                return;
            }
            handle_command(runtime, player, &args, actions);
        }
        ExternalEvent::PlayerJoin { player } => {
            runtime.online.insert(player.uuid.clone(), player.clone());
            runtime.hudinfo.dead.remove(&player.uuid);
            runtime.hudinfo.joined_at.insert(player.uuid.clone(), runtime.tick);
            // 进服延迟 20 tick / 60 tick 由 PlayerTick 驱动，见 handle_tick。
        }
        ExternalEvent::PlayerDeath { player, .. } => {
            runtime.hudinfo.dead.insert(player.uuid.clone());
            push_reset(runtime, &player.uuid, actions);
        }
        ExternalEvent::PlayerLeave { player } => {
            runtime.online.remove(&player.uuid);
            push_reset(runtime, &player.uuid, actions);
            runtime.hudinfo.clear(&player.uuid);
        }
        ExternalEvent::PlayerMove { player, .. } | ExternalEvent::BlockBreak { player, .. } => {
            if !runtime.hudinfo.dead.contains(&player.uuid) {
                if runtime.hudinfo.states.contains_key(&player.uuid) {
                    push_current(runtime, &player.uuid, actions);
                } else {
                    apply_config(runtime, &player.uuid, actions);
                }
            }
        }
        ExternalEvent::PlayerTick { tick, player } => {
            runtime.online.insert(player.uuid.clone(), player.clone());
            handle_tick(runtime, *tick, player, actions);
        }
        ExternalEvent::PluginMessage { player, channel, data } => {
            if channel == PYRPC_CHANNEL
                && let Ok((event, _)) = decode_mod_event(data)
                && (event == "qexed_hudinfo_req" || event == HUD_EVENT)
            {
                apply_config(runtime, &player.uuid, actions);
            }
        }
        _ => {}
    }
}

fn handle_tick(runtime: &mut Runtime, tick: u64, player: &ExternalPlayer, actions: &mut Vec<ExternalAction>) {
    if let Some(joined) = runtime.hudinfo.joined_at.get(&player.uuid).copied() {
        let elapsed = tick.saturating_sub(joined);
        if elapsed == 20 {
            push_reset(runtime, &player.uuid, actions);
            apply_config(runtime, &player.uuid, actions);
        } else if elapsed == 60 {
            apply_config(runtime, &player.uuid, actions);
        }
    }
    let period = runtime.config.hudinfo.refresh_seconds.saturating_mul(20);
    if period == 0 {
        return;
    }
    let due = runtime
        .hudinfo
        .last_refresh_tick
        .is_none_or(|last| tick >= last + period);
    if due {
        runtime.hudinfo.last_refresh_tick = Some(tick);
        let uuids: Vec<String> = runtime.online.keys().cloned().collect();
        for uuid in uuids {
            if !runtime.hudinfo.dead.contains(&uuid) {
                apply_config(runtime, &uuid, actions);
            }
        }
    }
}

fn handle_command(
    runtime: &mut Runtime,
    player: &ExternalPlayer,
    args: &[String],
    actions: &mut Vec<ExternalAction>,
) {
    let Some(sub) = args.first().map(|s| s.to_ascii_lowercase()) else {
        actions.push(ExternalAction::SystemMessage(
            "§6[HudInfo] §f/hudinfo reset | pos <on|off> | gameplay <文本|off>".into(),
        ));
        return;
    };
    let uuid = player.uuid.clone();
    match sub.as_str() {
        "reload" => {
            let fresh = Config::load(&Config::qexed_root()).hudinfo;
            runtime.config.hudinfo = fresh;
            runtime.hudinfo.reload();
            apply_config(runtime, &uuid, actions);
            actions.push(ExternalAction::SystemMessage("§6[HudInfo] §f配置已重载并应用".into()));
        }
        "reset" => {
            let state = runtime.hudinfo.reset(&uuid);
            push_state(&runtime.config, &uuid, &payload(&state, false), actions);
            actions.push(ExternalAction::SystemMessage(
                "§6[HudInfo] §f已重置：位置与玩法均隐藏".into(),
            ));
        }
        "pos" => {
            let Some(arg) = args.get(1) else {
                actions.push(ExternalAction::SystemMessage("§c用法: /hudinfo pos <on|off>".into()));
                return;
            };
            let on = arg.eq_ignore_ascii_case("on") || arg == "1";
            let state = runtime.hudinfo.set_position_visible(&uuid, on);
            push_state(&runtime.config, &uuid, &payload(&state, false), actions);
            actions.push(ExternalAction::SystemMessage(format!(
                "§6[HudInfo] §f位置显示: {}",
                if on { "§a开" } else { "§7关" }
            )));
        }
        "gameplay" | "gp" => {
            let Some(first) = args.get(1) else {
                actions.push(ExternalAction::SystemMessage("§c用法: /hudinfo gameplay <文本|off>".into()));
                return;
            };
            if first.eq_ignore_ascii_case("off") {
                let state = runtime.hudinfo.set_gameplay_visible(&uuid, false);
                push_state(&runtime.config, &uuid, &payload(&state, false), actions);
                actions.push(ExternalAction::SystemMessage("§6[HudInfo] §f玩法显示: §7关".into()));
            } else {
                let text = args[1..].join(" ");
                let state = runtime.hudinfo.set_gameplay(&uuid, &text);
                push_state(&runtime.config, &uuid, &payload(&state, false), actions);
                actions.push(ExternalAction::SystemMessage(format!("§6[HudInfo] §f玩法: §e{text}")));
            }
        }
        _ => actions.push(ExternalAction::SystemMessage(
            "§6[HudInfo] §f/hudinfo reset | pos <on|off> | gameplay <文本|off>".into(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::runtime::Runtime;
    use qexed_plugin_api::ExternalPlayer;

    fn player() -> ExternalPlayer {
        ExternalPlayer {
            uuid: "00000000-0000-0000-0000-000000000001".into(),
            username: "Alice".into(),
            entity_id: 7,
            dimension: "minecraft:overworld".into(),
            language: "zh-CN".into(),
            game_mode: 0,
            x: 0.0,
            y: 64.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        }
    }

    #[test]
    fn state_machine_preserves_java_semantics() {
        let mut state = HudInfoState::default();
        let cfg = Config::default_rpg1();
        let applied = state.apply_state_for(&cfg);
        assert!(applied.pos_visible);
        assert!(applied.gameplay_visible);
        assert_eq!(applied.gameplay, "§a[阶段1] §f悬浮乐岛");
        let hidden = state.apply_state("u", true, true, "");
        assert!(!hidden.gameplay_visible);
        let s = state.set_gameplay("u", "新玩法");
        assert!(s.gameplay_visible);
        let s = state.set_gameplay_visible("u", false);
        assert!(!s.gameplay_visible);
        assert_eq!(s.gameplay, "新玩法");
        let s = state.reset("u");
        assert_eq!(s, HudState::default());
    }

    #[test]
    fn payload_and_reset_flag() {
        let state = HudState {
            pos_visible: true,
            gameplay_visible: true,
            gameplay: "测试".into(),
        };
        assert_eq!(
            payload(&state, false),
            json!({"event":"qexed_hudinfo","pos_visible":true,"gameplay_visible":true,"gameplay":"测试"})
        );
        assert_eq!(payload(&HudState::default(), true)["reset"], Value::Bool(true));
    }

    #[test]
    fn commands_emit_push_actions() {
        let mut runtime = Runtime::default();
        let mut actions = Vec::new();
        handle(
            &mut runtime,
            &ExternalEvent::Command {
                player: player(),
                command: "/hudinfo pos off".into(),
            },
            &mut actions,
        );
        assert_eq!(actions.len(), 3); // pyrpc + plain + SystemMessage
        assert!(actions.iter().any(|a| matches!(a, ExternalAction::SystemMessage(s) if s.contains("位置显示"))));
    }
}
