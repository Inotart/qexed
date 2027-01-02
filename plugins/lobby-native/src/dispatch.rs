//! `EventBatch -> ActionBatch` 大厅事件路由，全部使用现有 T1 Native ABI v1 能力。
//!
//! 不复制任何 GPL v4 源码；命令、状态、菜单、预检、NPC、保护与 HUD 均按 MIT 自研语义实现。
//! 宿主 ABI 不足项（E1–E11）见 `README.md`，此处只输出当前 ABI 可表达的动作。

use qexed_plugin_api::{ExternalAction, ExternalEvent, ExternalPlayer};

use crate::config::{LobbyConfig, NpcActionKind, NpcEntity, NpcInteraction, GuardRegion, ServerStatus};
use crate::hud;
use crate::placeholders::PlaceholderContext;
use crate::proxy;
use crate::state::LobbyState;

/// 保护区域 → `RegisterEditRegion`（全局生效，与事件玩家无关）。
#[must_use]
pub fn guard_region_action(region: &GuardRegion) -> ExternalAction {
    ExternalAction::RegisterEditRegion {
        id: region.id.clone(),
        dimension: region.dimension.clone(),
        min_x: region.min_x,
        max_x: region.max_x,
        min_y: region.min_y,
        max_y: region.max_y,
        min_z: region.min_z,
        max_z: region.max_z,
        allow_player_break: region.allow_player_break,
        allow_player_place: region.allow_player_place,
        allow_plugin_write: region.allow_plugin_write,
        runtime_only: region.runtime_only,
    }
}

/// NPC 定义 → `EntityUpsert`（全局受管实体表，重连/重启由 `PlayerJoin` 重建）。
#[must_use]
pub fn npc_entity_action(entity: &NpcEntity) -> ExternalAction {
    ExternalAction::EntityUpsert {
        key: entity.key.clone(),
        dimension: entity.dimension.clone(),
        entity_type: entity.entity_type.clone(),
        x: entity.x,
        y: entity.y,
        z: entity.z,
        yaw: entity.yaw,
        pitch: entity.pitch,
        display_name: entity.display_name.clone(),
        main_hand_event: entity.main_hand_event.clone(),
        off_hand_event: entity.off_hand_event.clone(),
        attack_event: entity.attack_event.clone(),
    }
}

/// 构造面向事件玩家的默认占位符上下文。
#[must_use]
pub fn context<'a>(
    state: &'a LobbyState,
    player: Option<&'a ExternalPlayer>,
    server: Option<&'a str>,
    status: Option<&'a str>,
) -> PlaceholderContext<'a> {
    PlaceholderContext {
        server,
        status,
        online_servers: state.snapshot.online_servers,
        total_servers: state.snapshot.total_servers,
        summary: &state.snapshot.summary,
        ..PlaceholderContext::from_player(player)
    }
}

/// 处理一个事件批次，返回该批次对应的动作批次。
#[must_use]
pub fn dispatch_batch(state: &mut LobbyState, batch: qexed_plugin_api::EventBatch) -> qexed_plugin_api::ActionBatch {
    if !state.enabled {
        return qexed_plugin_api::ActionBatch::default();
    }
    let mut actions = state.take_broadcast_pending();
    for event in batch.events {
        match event {
            ExternalEvent::PlayerJoin { player } => {
                let mut event_actions = handle_join(state, &player);
                flush_player(state, &player.uuid, &mut actions, &mut event_actions);
            }
            ExternalEvent::PlayerLeave { player } => {
                state.remove_player(&player.uuid);
            }
            ExternalEvent::PlayerMove { player, .. } => {
                let was_inside = state.players.get(&player.uuid).is_some_and(|snap| {
                    in_guard_regions(&state.config, &snap.dimension, snap.x, snap.y, snap.z)
                });
                state.upsert_player(&player);
                let mut event_actions = Vec::new();
                let now_inside = in_guard_regions(
                    &state.config,
                    &player.dimension,
                    player.x,
                    player.y,
                    player.z,
                );
                if state.config.guard.enable
                    && state.config.guard.warn_on_exit
                    && was_inside
                    && !now_inside
                {
                    let ctx = context(state, Some(&player), None, None);
                    event_actions.push(ExternalAction::SystemMessage(
                        ctx.render(&state.config.guard.warning_message),
                    ));
                }
                flush_player(state, &player.uuid, &mut actions, &mut event_actions);
            }
            ExternalEvent::Command { player, command } => {
                state.upsert_player(&player);
                let mut event_actions = handle_command(state, &player, &command);
                flush_player(state, &player.uuid, &mut actions, &mut event_actions);
            }
            ExternalEvent::PluginMessage {
                player,
                channel,
                data,
            } => {
                state.upsert_player(&player);
                let mut event_actions = handle_plugin_message(state, &player, &channel, &data);
                flush_player(state, &player.uuid, &mut actions, &mut event_actions);
            }
            ExternalEvent::NpcInteract {
                player,
                key,
                action,
                configured_event,
                ..
            } => {
                state.upsert_player(&player);
                let mut event_actions =
                    handle_npc_interact(state, &player, &key, &action, &configured_event);
                flush_player(state, &player.uuid, &mut actions, &mut event_actions);
            }
            other => {
                if let Some(player) = event_player(&other) {
                    state.upsert_player(player);
                    let mut pending = state.take_player_pending(&player.uuid);
                    actions.append(&mut pending);
                }
            }
        }
    }
    qexed_plugin_api::ActionBatch { actions }
}

/// 追加 tick 待发动作并接上事件动作，去重同 id 的 BossBar。
fn flush_player(
    state: &mut LobbyState,
    uuid: &str,
    out: &mut Vec<ExternalAction>,
    event_actions: &mut Vec<ExternalAction>,
) {
    let mut pending = state.take_player_pending(uuid);
    hud::dedupe_bossbar(event_actions, &mut pending);
    out.extend(pending);
    out.append(event_actions);
}

/// 从既有事件中提取玩家快照（`PlayerLeave` 已在上方单独处理）。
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

fn in_guard_regions(config: &LobbyConfig, dimension: &str, x: f64, y: f64, z: f64) -> bool {
    config
        .guard
        .regions
        .iter()
        .any(|region| region.contains(dimension, x, y, z))
}

/// `PlayerJoin`：注册保护区域与 NPC、兜底大厅路由、刷新 HUD。
fn handle_join(state: &mut LobbyState, player: &ExternalPlayer) -> Vec<ExternalAction> {
    state.upsert_player(player);
    let mut out = Vec::new();
    let cfg = state.config.clone();
    if cfg.guard.enable {
        for region in &cfg.guard.regions {
            if region.is_valid() {
                out.push(guard_region_action(region));
            }
        }
    }
    if cfg.npc.upsert_on_join {
        for entity in &cfg.npc.entities {
            out.push(npc_entity_action(entity));
        }
    }
    let fallback = &cfg.fallback;
    if fallback.enable && !cfg.default_lobby.trim().is_empty() {
        let in_lobby = fallback
            .lobby_dimensions
            .iter()
            .any(|dim| dim == &player.dimension);
        if !in_lobby {
            let ctx = context(state, Some(player), Some(&cfg.default_lobby), None);
            let mut connect = proxy::proxy_connect(state, player, &cfg.default_lobby);
            if !fallback.message.trim().is_empty()
                && let Some(ExternalAction::SystemMessage(msg)) = connect.first_mut()
            {
                *msg = ctx.render(&fallback.message);
            }
            out.extend(connect);
        }
    }
    out.extend(hud::refresh_player(state, player));
    out
}

/// `/lobby` 与 `/server` 执行语义。
fn handle_command(state: &mut LobbyState, player: &ExternalPlayer, raw: &str) -> Vec<ExternalAction> {
    let trimmed = raw.trim().trim_start_matches('/');
    let mut parts = trimmed.split_whitespace();
    let Some(name) = parts.next() else {
        return Vec::new();
    };
    let args: Vec<&str> = parts.collect();
    let ctx = context(state, Some(player), None, None);
    let messages = state.config.messages.clone();
    match name.to_ascii_lowercase().as_str() {
        "lobby" => {
            let sub = args.first().map(|arg| arg.to_ascii_lowercase());
            match sub.as_deref() {
                None | Some("default") => {
                    let menu = &state.config.status_menu;
                    if menu.enable_status_menu && !menu.menu_id.trim().is_empty() {
                        vec![ExternalAction::OpenMenu(menu.menu_id.clone())]
                    } else {
                        let mut out = status_lines(state, &ctx, &messages);
                        out.push(ExternalAction::SystemMessage(
                            ctx.render(&messages.lobby_usage),
                        ));
                        out
                    }
                }
                Some("status") => status_lines(state, &ctx, &messages),
                Some("refresh") => {
                    state.refresh_snapshot();
                    let refreshed = context(state, Some(player), None, None);
                    let mut out = vec![ExternalAction::SystemMessage(
                        refreshed.render(&messages.status_refreshed),
                    )];
                    out.extend(hud::refresh_player(state, player));
                    out
                }
                _ => vec![ExternalAction::SystemMessage(
                    ctx.render(&messages.lobby_usage),
                )],
            }
        }
        "server" => match args.first() {
            None => status_lines(state, &ctx, &messages),
            Some(query) => {
                let target = state
                    .config
                    .resolve_server(query)
                    .map_or_else(|| (*query).to_string(), |entry| entry.id.clone());
                let status = proxy::status_of(state, &target);
                let target_ctx = context(
                    state,
                    Some(player),
                    Some(&target),
                    Some(status.label()),
                );
                let mut out = proxy::proxy_connect(state, player, &target);
                // 未知服务器按配置文案反馈（仅当预检未产生阻断消息时）。
                if state.config.resolve_server(query).is_none()
                    && state.config.preflight.strict_known_servers
                    && !state.config.server_entries().is_empty()
                    && out.iter().all(|a| !matches!(a, ExternalAction::SystemMessage(_)))
                {
                    out.push(ExternalAction::SystemMessage(
                        target_ctx.render(&messages.server_unknown),
                    ));
                }
                out
            }
        },
        _ => Vec::new(),
    }
}

/// 服务器列表/状态文案。
fn status_lines(
    state: &LobbyState,
    ctx: &PlaceholderContext<'_>,
    messages: &crate::config::MessageConfig,
) -> Vec<ExternalAction> {
    if state.snapshot.labels.is_empty() {
        return vec![ExternalAction::SystemMessage(
            ctx.render(&messages.server_list_empty),
        )];
    }
    let mut out = vec![ExternalAction::SystemMessage(
        ctx.render(&messages.server_list_header),
    )];
    for label in &state.snapshot.labels {
        out.push(ExternalAction::SystemMessage(label.clone()));
    }
    out
}

/// 自定义状态通道与 `bungeecord:main` 子通道语义。
fn handle_plugin_message(
    state: &mut LobbyState,
    player: &ExternalPlayer,
    channel: &str,
    data: &[u8],
) -> Vec<ExternalAction> {
    let mut out = Vec::new();
    let status_channel = state.config.status_channel.clone();
    let menu = state.config.status_menu.clone();

    if !status_channel.is_empty() && channel == status_channel {
        if let Ok(text) = std::str::from_utf8(data) {
            let changed = apply_status_text(state, text);
            if changed {
                state.refresh_snapshot();
                out.extend(hud::refresh_player(state, player));
            }
        }
        return out;
    }

    if channel == menu.bungeecord_channel
        && let Some((subchannel, args)) = proxy::parse_bungeecord_subchannel(data)
    {
        match subchannel.as_str() {
            "GetServers" => {
                if args.is_empty() {
                    if menu.send_get_servers_response {
                        let mut servers: Vec<String> = state
                            .config
                            .server_entries()
                            .iter()
                            .map(|entry| entry.id.clone())
                            .collect();
                        if servers.is_empty() && !state.config.default_lobby.trim().is_empty() {
                            servers.push(state.config.default_lobby.clone());
                        }
                        out.push(ExternalAction::SendPluginMessage {
                            channel: channel.to_string(),
                            data: proxy::get_servers_response_payload(&servers),
                            viewer: Some(player.uuid.clone()),
                        });
                    }
                } else {
                    // E5 落地后的代理 `GetServers` 响应：配置服务器在线集合同步。
                    for entry in state.config.server_entries() {
                        let online = args.iter().any(|arg| arg == &entry.id);
                        state.status_overrides.insert(
                            entry.id.clone(),
                            if online { ServerStatus::Online } else { ServerStatus::Offline },
                        );
                    }
                    state.refresh_snapshot();
                    out.extend(hud::refresh_player(state, player));
                }
            }
            "ServerName" if menu.send_server_name_response => {
                out.push(ExternalAction::SendPluginMessage {
                    channel: channel.to_string(),
                    data: proxy::server_name_response_payload(&state.config.proxy_server_id),
                    viewer: Some(player.uuid.clone()),
                });
            }
            _ => {}
        }
    }
    out
}

/// 解析自定义状态通道文本（`server=online` 或 JSON 键值/对象）。
fn apply_status_text(state: &mut LobbyState, text: &str) -> bool {
    let mut changed = false;
    let trimmed = text.trim();
    if trimmed.starts_with('{') {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let pairs: Vec<(String, String)> = match value {
                serde_json::Value::Object(map) => {
                    if let Some(servers) = map.get("servers").and_then(serde_json::Value::as_object) {
                        servers
                            .iter()
                            .filter_map(|(id, status)| {
                                status.as_str().map(|s| (id.clone(), s.to_string()))
                            })
                            .collect()
                    } else if map.len() == 2
                        && map.get("id").and_then(serde_json::Value::as_str).is_some()
                        && map.get("status").and_then(serde_json::Value::as_str).is_some()
                    {
                        vec![(
                            map["id"].as_str().unwrap_or_default().to_string(),
                            map["status"].as_str().unwrap_or_default().to_string(),
                        )]
                    } else {
                        map.iter()
                            .filter_map(|(id, status)| {
                                status.as_str().map(|s| (id.clone(), s.to_string()))
                            })
                            .collect()
                    }
                }
                _ => Vec::new(),
            };
            for (id, raw_status) in pairs {
                if !id.trim().is_empty() {
                    state
                        .status_overrides
                        .insert(id.trim().to_string(), ServerStatus::parse(&raw_status));
                    changed = true;
                }
            }
        }
    } else {
        for line in trimmed.lines() {
            if let Some((id, raw_status)) = line.trim().split_once('=') {
                let id = id.trim();
                if !id.is_empty() {
                    state
                        .status_overrides
                        .insert(id.to_string(), ServerStatus::parse(raw_status));
                    changed = true;
                }
            }
        }
    }
    changed
}

/// `NpcInteract` 按 key + action 路由至消息/跨服/传送/菜单。
fn handle_npc_interact(
    state: &LobbyState,
    player: &ExternalPlayer,
    key: &str,
    action: &str,
    configured_event: &str,
) -> Vec<ExternalAction> {
    let ctx = context(state, Some(player), None, None);
    let Some(interaction) = find_interaction(&state.config.npc.interactions, key, action, configured_event) else {
        if state.config.npc.unknown_interaction_message {
            return vec![ExternalAction::SystemMessage(
                ctx.render(&state.config.messages.npc_unknown),
            )];
        }
        return Vec::new();
    };
    let message = ctx.render(&interaction.message);
    let mut out = Vec::new();
    match interaction.kind {
        NpcActionKind::Message => {
            if !message.trim().is_empty() {
                out.push(ExternalAction::SystemMessage(message));
            }
        }
        NpcActionKind::ProxyConnect => {
            let target = ctx.render(&interaction.target);
            if target.trim().is_empty() {
                if !message.trim().is_empty() {
                    out.push(ExternalAction::SystemMessage(message));
                }
            } else {
                out.extend(proxy::proxy_connect(state, player, &target));
            }
        }
        NpcActionKind::Teleport => {
            if !message.trim().is_empty() {
                out.push(ExternalAction::SystemMessage(message));
            }
            out.push(ExternalAction::Teleport {
                dimension: interaction.dimension.clone(),
                x: interaction.x,
                y: interaction.y,
                z: interaction.z,
                yaw: interaction.yaw,
                pitch: interaction.pitch,
            });
        }
        NpcActionKind::Menu => {
            if !message.trim().is_empty() {
                out.push(ExternalAction::SystemMessage(message));
            }
            let menu = ctx.render(&interaction.target);
            if !menu.trim().is_empty() {
                out.push(ExternalAction::OpenMenu(menu));
            }
        }
    }
    out
}

fn find_interaction<'a>(
    interactions: &'a [NpcInteraction],
    key: &str,
    action: &str,
    configured_event: &str,
) -> Option<&'a NpcInteraction> {
    interactions.iter().find(|entry| {
        if entry.key != key {
            return false;
        }
        (!action.is_empty() && entry.action == action)
            || (!configured_event.is_empty() && entry.action == configured_event)
    })
}
