//! BossBar / ActionBar / Title 周期公告与状态 HUD 近似刷新。
//!
//! 边界说明（现有 ABI v1）：
//! - `ExternalAction::BossBar` 经宿主 `boss_event_add_payload` 每次发 ADD 包（`flags=0`），
//!   无 `UPDATE_NAME/UPDATE_PROGRESS/UPDATE_STYLE` 增量、无 `darken_screen/play_music/create_world_fog`
//!   flags、无每玩家可见性状态表；本插件采用「重发式」刷新（需 E8 才能无闪烁/增量）。
//! - `SetActionBar` / `SetTitleFull` 已由宿主真实落地为 779 Title/ActionBar 帧；
//!   全服 `SystemChat` 广播不在现有 ABI 能力内（需 E11）。

use qexed_plugin_api::{ExternalAction, ExternalPlayer};

use crate::placeholders::PlaceholderContext;
use crate::state::LobbyState;

/// 为单个玩家构造 BossBar 重发动作。
#[must_use]
pub fn boss_bar_action(state: &LobbyState, player: &ExternalPlayer) -> Option<ExternalAction> {
    let cfg = &state.config.boss_bar;
    if !cfg.enable {
        return None;
    }
    let ctx = PlaceholderContext {
        player: Some(player),
        online_servers: state.snapshot.online_servers,
        total_servers: state.snapshot.total_servers,
        summary: &state.snapshot.summary,
        ..PlaceholderContext::default()
    };
    let progress = if state.snapshot.total_servers == 0 {
        1.0
    } else {
        (state.snapshot.online_servers as f32 / state.snapshot.total_servers as f32).clamp(0.0, 1.0)
    };
    Some(ExternalAction::BossBar {
        id: cfg.id.clone(),
        title: ctx.render(&cfg.title),
        progress,
        color: cfg.color.clone(),
        overlay: cfg.overlay.clone(),
    })
}

/// 为单个玩家构造周期公告动作（ActionBar + 轮播 Title）。
#[must_use]
pub fn announcement_actions(state: &LobbyState, player: &ExternalPlayer) -> Vec<ExternalAction> {
    let cfg = &state.config.announcement;
    if !cfg.enable {
        return Vec::new();
    }
    let ctx = PlaceholderContext {
        player: Some(player),
        online_servers: state.snapshot.online_servers,
        total_servers: state.snapshot.total_servers,
        summary: &state.snapshot.summary,
        ..PlaceholderContext::default()
    };
    let mut out = Vec::new();
    if !cfg.action_bar.trim().is_empty() {
        out.push(ExternalAction::SetActionBar {
            text: ctx.render(&cfg.action_bar),
        });
    }
    if let Some(entry) = cfg.titles.get(state.announcement_cursor % cfg.titles.len().max(1))
        && (!entry.title.trim().is_empty() || !entry.subtitle.trim().is_empty())
    {
        out.push(ExternalAction::SetTitleFull {
            title: ctx.render(&entry.title),
            subtitle: ctx.render(&entry.subtitle),
            fade_in: entry.fade_in,
            stay: entry.stay,
            fade_out: entry.fade_out,
            clear: false,
        });
    }
    out
}

/// 入服/刷新时的 HUD 初始动作。
#[must_use]
pub fn refresh_player(state: &LobbyState, player: &ExternalPlayer) -> Vec<ExternalAction> {
    let mut out = Vec::new();
    if let Some(action) = boss_bar_action(state, player) {
        out.push(action);
    }
    out.extend(announcement_actions(state, player));
    out
}

/// 将 tick 队列中的 BossBar 动作去重（若事件本身已下发同 id BossBar）。
pub fn dedupe_bossbar(event_actions: &[ExternalAction], pending: &mut Vec<ExternalAction>) {
    let ids: Vec<&str> = event_actions
        .iter()
        .filter_map(|action| match action {
            ExternalAction::BossBar { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    if ids.is_empty() {
        return;
    }
    pending.retain(|action| match action {
        ExternalAction::BossBar { id, .. } => !ids.contains(&id.as_str()),
        _ => true,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AnnouncementConfig, BossBarConfig, TitleEntry};

    fn player() -> ExternalPlayer {
        ExternalPlayer {
            uuid: "u".into(),
            username: "Alice".into(),
            entity_id: 1,
            dimension: "minecraft:overworld".into(),
            language: "zh-CN".into(),
            game_mode: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: true,
        }
    }

    #[test]
    fn boss_bar_renders_progress_and_placeholders() {
        let mut state = LobbyState {
            config: crate::config::LobbyConfig {
                boss_bar: BossBarConfig {
                    enable: true,
                    title: "大厅 · {online_servers}/{total_servers} · {player}".into(),
                    ..BossBarConfig::default()
                },
                ..crate::config::LobbyConfig::default()
            },
            ..LobbyState::default()
        };
        state.snapshot.online_servers = 1;
        state.snapshot.total_servers = 4;
        let action = boss_bar_action(&state, &player()).unwrap();
        assert!(matches!(
            action,
            ExternalAction::BossBar { title, progress, .. }
                if title == "大厅 · 1/4 · Alice" && (progress - 0.25).abs() < 1e-6
        ));
    }

    #[test]
    fn announcements_cycle_titles() {
        let mut state = LobbyState {
            config: crate::config::LobbyConfig {
                announcement: AnnouncementConfig {
                    enable: true,
                    action_bar: "欢迎 {player}".into(),
                    titles: vec![TitleEntry {
                        title: "A".into(),
                        subtitle: "sub".into(),
                        ..TitleEntry::default()
                    }],
                    ..AnnouncementConfig::default()
                },
                ..crate::config::LobbyConfig::default()
            },
            ..LobbyState::default()
        };
        let actions = announcement_actions(&state, &player());
        assert_eq!(actions.len(), 2);
        assert!(matches!(&actions[0], ExternalAction::SetActionBar { text } if text == "欢迎 Alice"));
        state.announcement_cursor = 1;
        assert_eq!(announcement_actions(&state, &player()).len(), 2);
    }

    #[test]
    fn dedupe_removes_pending_bossbar_with_same_id() {
        let event = vec![ExternalAction::BossBar {
            id: "lobby".into(),
            title: "fresh".into(),
            progress: 1.0,
            color: "blue".into(),
            overlay: "notched_6".into(),
        }];
        let mut pending = vec![
            ExternalAction::BossBar {
                id: "lobby".into(),
                title: "stale".into(),
                progress: 0.5,
                color: "blue".into(),
                overlay: "notched_6".into(),
            },
            ExternalAction::SetActionBar { text: "hi".into() },
        ];
        dedupe_bossbar(&event, &mut pending);
        assert_eq!(pending.len(), 1);
        assert!(matches!(pending[0], ExternalAction::SetActionBar { .. }));
    }
}
