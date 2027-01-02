//! `EventBatch -> ActionBatch` 路由（权限门 + 聊天格式/限流），全部复用现有 ABI。
//!
//! `Command` 拒绝时仅返回一条 `SystemMessage` 即短路宿主命令执行，防止普通玩家
//! 通过 `/gamemode`、`/give`、`/tp`、`/clear` 提权；允许时返回空动作交给宿主执行。
//! `Chat` 返回格式化 `SystemMessage` 短路默认 `<name> text` 广播（仅事件玩家可见，
//! 全服广播需 E11）；限流/超长返回空文本 `SystemMessage` 哨兵静默拒绝。

use qexed_plugin_api::{ActionBatch, EventBatch, ExternalAction, ExternalEvent, ExternalPlayer};

use crate::chat;
use crate::state::AclState;

/// 处理一个事件批次，返回该批次对应的动作批次。
#[must_use]
pub fn dispatch_batch(state: &mut AclState, batch: EventBatch) -> ActionBatch {
    if !state.enabled {
        return ActionBatch::default();
    }
    let mut actions = Vec::new();
    for event in batch.events {
        match event {
            ExternalEvent::PlayerJoin { player } => {
                state.initialize_join(&player);
                let ctx = state.context(Some(&player), None, None);
                if let Some(message) = chat::join_template(&state.chat_config, &ctx) {
                    actions.push(message);
                }
            }
            ExternalEvent::PlayerLeave { player } => {
                // 宿主 pw/world/session.rs:517 当前丢弃 Leave 动作；模板仍按 ABI 输出，待 E11 消费。
                let ctx = state.context(Some(&player), None, None);
                if let Some(message) = chat::leave_template(&state.chat_config, &ctx) {
                    actions.push(message);
                }
                state.remove_player(&player.uuid);
            }
            ExternalEvent::Command { player, command } => {
                state.ensure_player(&player);
                if state.permissions_config.enable {
                    let allowed = state
                        .players
                        .get(&player.uuid)
                        .is_some_and(|record| record.permissions.allows(&command));
                    if !allowed {
                        let template = state.permissions_config.denied_message.clone();
                        let ctx = state.context(Some(&player), Some(command.trim()), None);
                        actions.push(ExternalAction::SystemMessage(ctx.render(&template)));
                    }
                }
            }
            ExternalEvent::Chat { player, message } => {
                state.ensure_player(&player);
                if state.chat_config.enable {
                    let now_ms = state.now_ms;
                    let config = state.chat_config.clone();
                    let mut record = state
                        .players
                        .remove(&player.uuid)
                        .expect("player ensured above");
                    let outcome = {
                        let ctx = state.context(Some(&player), None, None);
                        chat::handle_chat(
                            &config,
                            &ctx,
                            &mut record.chat_window,
                            now_ms,
                            &message,
                        )
                    };
                    state.players.insert(player.uuid.clone(), record);
                    actions.extend(outcome);
                }
            }
            other => {
                if let Some(player) = event_player(&other) {
                    state.ensure_player(player);
                }
            }
        }
    }
    ActionBatch { actions }
}

fn event_player(event: &ExternalEvent) -> Option<&ExternalPlayer> {
    match event {
        ExternalEvent::PlayerJoin { player }
        | ExternalEvent::PlayerLeave { player }
        | ExternalEvent::PlayerTick { player, .. }
        | ExternalEvent::PlayerMove { player, .. }
        | ExternalEvent::Chat { player, .. }
        | ExternalEvent::Command { player, .. }
        | ExternalEvent::BlockBreak { player, .. }
        | ExternalEvent::BlockPlace { player, .. }
        | ExternalEvent::ContainerClick { player, .. }
        | ExternalEvent::ContainerClose { player, .. }
        | ExternalEvent::PlayerDeath { player, .. }
        | ExternalEvent::PlayerAttack { player, .. }
        | ExternalEvent::BlockStep { player, .. }
        | ExternalEvent::UseItemOn { player, .. }
        | ExternalEvent::NpcInteract { player, .. }
        | ExternalEvent::MiningSpeed { player, .. }
        | ExternalEvent::PluginMessage { player, .. }
        | ExternalEvent::BlockDrops { player, .. } => Some(player),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{ChatConfig, PermissionsConfig};

    fn player(uuid: &str, username: &str) -> ExternalPlayer {
        ExternalPlayer {
            uuid: uuid.into(),
            username: username.into(),
            entity_id: 1,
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

    fn state() -> AclState {
        let mut state = AclState::default();
        let perms = PermissionsConfig::from_core_json(
            r#"
            {
              "default_group": "default",
              "denied_message": "DENIED %command% [%player_group%] %acl_tag%",
              "placeholders": { "extra_tokens": { "acl_tag": "ACL" } },
              "groups": {
                "default": {
                  "permissions": ["help", "lobby"],
                  "denied": ["gamemode", "give", "tp", "clear"]
                },
                "vip": {
                  "permissions": ["lobby.*", "group.default"],
                  "denied": ["lobby.refresh"]
                }
              },
              "users": { "u-vip": { "group": "vip" } }
            }
            "#,
        )
        .expect("valid");
        let chat = ChatConfig::from_core_json(
            r#"
            {
              "format": "<%player_name%> [%chat_tag%] %message%",
              "join": "JOIN %player_name%",
              "leave": "LEAVE %player_name%",
              "join_enable": true,
              "leave_enable": true,
              "rate_limit": { "max_messages": 2, "window_ms": 1000 },
              "placeholders": { "extra_tokens": { "chat_tag": "CHAT" } }
            }
            "#,
        )
        .expect("valid");
        state.apply_configs(perms, vec![], chat, vec![]);
        state
    }

    #[test]
    fn join_initializes_group_and_command_gate_short_circuits() {
        let mut state = state();
        let p = player("u-vip", "Bob");
        let actions = dispatch_batch(
            &mut state,
            EventBatch {
                events: vec![ExternalEvent::PlayerJoin { player: p.clone() }],
            },
        )
        .actions;
        assert_eq!(actions, vec![ExternalAction::SystemMessage("JOIN Bob".into())]);
        assert_eq!(state.players["u-vip"].permissions.primary_group, "vip");

        let actions = dispatch_batch(
            &mut state,
            EventBatch {
                events: vec![ExternalEvent::Command {
                    player: p.clone(),
                    command: "/lobby status".into(),
                }],
            },
        )
        .actions;
        assert!(actions.is_empty(), "allowed command must pass through");

        let actions = dispatch_batch(
            &mut state,
            EventBatch {
                events: vec![ExternalEvent::Command {
                    player: p.clone(),
                    command: "/lobby refresh".into(),
                }],
            },
        )
        .actions;
        assert_eq!(
            actions,
            vec![ExternalAction::SystemMessage("DENIED /lobby refresh [vip] ACL".into())]
        );

        let noop = player("u-default", "Alice");
        let actions = dispatch_batch(
            &mut state,
            EventBatch {
                events: vec![ExternalEvent::Command {
                    player: noop,
                    command: "/gamemode creative".into(),
                }],
            },
        )
        .actions;
        assert_eq!(
            actions,
            vec![ExternalAction::SystemMessage("DENIED /gamemode creative [default] ACL".into())]
        );
    }

    #[test]
    fn chat_format_rate_limit_and_leave_cleanup() {
        let mut state = state();
        let p = player("u-vip", "Bob");
        state.initialize_join(&p);
        let events = |msgs: &[&str]| {
            msgs.iter()
                .map(|m| ExternalEvent::Chat {
                    player: p.clone(),
                    message: (*m).to_string(),
                })
                .collect()
        };
        let actions = dispatch_batch(&mut state, EventBatch { events: events(&["one", "two", "three"]) }).actions;
        assert_eq!(
            actions,
            vec![
                ExternalAction::SystemMessage("<Bob> [CHAT] one".into()),
                ExternalAction::SystemMessage("<Bob> [CHAT] two".into()),
                ExternalAction::SystemMessage(String::new()),
            ]
        );

        state.now_ms = 1001;
        let actions = dispatch_batch(&mut state, EventBatch { events: events(&["four"]) }).actions;
        assert_eq!(actions, vec![ExternalAction::SystemMessage("<Bob> [CHAT] four".into())]);

        let actions = dispatch_batch(
            &mut state,
            EventBatch {
                events: vec![ExternalEvent::PlayerLeave { player: p.clone() }],
            },
        )
        .actions;
        assert_eq!(actions, vec![ExternalAction::SystemMessage("LEAVE Bob".into())]);
        assert!(!state.players.contains_key("u-vip"));
    }
}
