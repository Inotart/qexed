//! Velocity / BungeeCord `bungeecord:main` 语义与 `ProxyConnect` 预检。
//!
//! `bungeecord:main` 子通道使用 Java `DataOutput.writeUTF`（2 字节大端长度 +
//! Modified UTF-8）；不做任何 TCP 连接（`Capabilities.net = false`）。

use qexed_plugin_api::{ExternalAction, ExternalPlayer};

use crate::config::ServerStatus;
use crate::placeholders::PlaceholderContext;
use crate::state::LobbyState;

/// 写 Java `DataOutput.writeUTF` 字符串（Modified UTF-8，长度前缀 u16 BE）。
pub fn write_java_utf(out: &mut Vec<u8>, text: &str) {
    let mut encoded: Vec<u8> = Vec::with_capacity(text.len());
    for unit in text.encode_utf16() {
        match unit {
            0x0001..=0x007F => encoded.push(unit as u8),
            0x0000 | 0x0080..=0x07FF => {
                encoded.push(0xC0 | ((unit >> 6) as u8 & 0x1F));
                encoded.push(0x80 | (unit as u8 & 0x3F));
            }
            _ => {
                encoded.push(0xE0 | ((unit >> 12) as u8 & 0x0F));
                encoded.push(0x80 | ((unit >> 6) as u8 & 0x3F));
                encoded.push(0x80 | (unit as u8 & 0x3F));
            }
        }
        if encoded.len() > u16::MAX as usize {
            encoded.truncate(u16::MAX as usize);
            break;
        }
    }
    let len = encoded.len() as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&encoded);
}

/// 解析 Java `DataInput.readUTF`（非法长度/UTF-8 返回 `None`）。
#[must_use]
pub fn read_java_utf(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let len_bytes: [u8; 2] = bytes.get(*pos..*pos + 2)?.try_into().ok()?;
    let len = u16::from_be_bytes(len_bytes) as usize;
    *pos += 2;
    let raw = bytes.get(*pos..*pos + len)?;
    *pos += len;
    let mut units = Vec::with_capacity(len);
    let mut i = 0;
    while i < raw.len() {
        let b = raw[i];
        if b < 0x80 {
            units.push(u16::from(b));
            i += 1;
        } else if b & 0xE0 == 0xC0 {
            let b2 = *raw.get(i + 1)?;
            if b2 & 0xC0 != 0x80 {
                return None;
            }
            units.push((((b & 0x1F) as u16) << 6) | ((b2 & 0x3F) as u16));
            i += 2;
        } else if b & 0xF0 == 0xE0 {
            let b2 = *raw.get(i + 1)?;
            let b3 = *raw.get(i + 2)?;
            if b2 & 0xC0 != 0x80 || b3 & 0xC0 != 0x80 {
                return None;
            }
            units.push(
                (((b & 0x0F) as u16) << 12)
                    | (((b2 & 0x3F) as u16) << 6)
                    | ((b3 & 0x3F) as u16),
            );
            i += 3;
        } else {
            return None;
        }
    }
    Some(String::from_utf16_lossy(&units))
}

/// `bungeecord:main` `GetServers` 响应：`writeUTF("GetServers") + writeUTF(server)*`。
#[must_use]
pub fn get_servers_response_payload(servers: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    write_java_utf(&mut out, "GetServers");
    for server in servers {
        write_java_utf(&mut out, server);
    }
    out
}

/// `bungeecord:main` `ServerName` 响应：`writeUTF("ServerName") + writeUTF(name)`。
#[must_use]
pub fn server_name_response_payload(server_name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_java_utf(&mut out, "ServerName");
    write_java_utf(&mut out, server_name);
    out
}

/// `bungeecord:main` `Connect` 请求（仅用于协议自检测试；实际下发走 `ProxyConnect` 动作）。
#[cfg(test)]
#[must_use]
pub fn connect_payload(server: &str) -> Vec<u8> {
    let mut out = Vec::new();
    write_java_utf(&mut out, "Connect");
    write_java_utf(&mut out, server);
    out
}

/// 解析 `bungeecord:main` 入站载荷为 `(子通道, 后续 UTF 字符串列表)`。
#[must_use]
pub fn parse_bungeecord_subchannel(data: &[u8]) -> Option<(String, Vec<String>)> {
    let mut pos = 0;
    let subchannel = read_java_utf(data, &mut pos)?;
    let mut args = Vec::new();
    while pos < data.len() {
        args.push(read_java_utf(data, &mut pos)?);
    }
    Some((subchannel, args))
}

/// 服务器名合法性校验（对齐宿主 `commands::validate_server_name`）。
pub fn validate_server_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("服务器名无效");
    }
    if name.len() > 128 {
        return Err("服务器名过长");
    }
    Ok(())
}

/// 当前服务器状态（配置基线 + 运行期覆盖）。
#[must_use]
pub fn status_of(state: &LobbyState, target: &str) -> ServerStatus {
    if let Some(entry) = state.config.server_by_id(target) {
        state
            .status_overrides
            .get(&entry.id)
            .copied()
            .unwrap_or(entry.status)
    } else {
        state.status_overrides.get(target).copied().unwrap_or_default()
    }
}

/// 预检并生成 `ProxyConnect` 动作（失败时只返回 `SystemMessage` 反馈）。
#[must_use]
pub fn proxy_connect(
    state: &LobbyState,
    player: &ExternalPlayer,
    raw_target: &str,
) -> Vec<ExternalAction> {
    let target = raw_target.trim();
    let ctx = PlaceholderContext {
        player: Some(player),
        server: Some(target),
        status: Some(status_of(state, target).label()),
        online_servers: state.snapshot.online_servers,
        total_servers: state.snapshot.total_servers,
        summary: &state.snapshot.summary,
        ..PlaceholderContext::default()
    };
    let mut out = Vec::new();
    let preflight = &state.config.preflight;
    if !preflight.enable {
        out.push(ExternalAction::ProxyConnect {
            server: target.to_string(),
            message: ctx.render(&state.config.messages.connecting),
        });
        return out;
    }
    if preflight.require_proxy && state.config.proxy_server_id.trim().is_empty() {
        out.push(ExternalAction::SystemMessage(ctx.render(
            &state.config.messages.proxy_disabled,
        )));
        return out;
    }
    if validate_server_name(target).is_err() {
        out.push(ExternalAction::SystemMessage(
            state.config.messages.invalid_server_name.clone(),
        ));
        return out;
    }
    if preflight.block_same_server
        && !state.config.proxy_server_id.is_empty()
        && state.config.proxy_server_id.eq_ignore_ascii_case(target)
    {
        out.push(ExternalAction::SystemMessage(ctx.render(
            &state.config.messages.already_there,
        )));
        return out;
    }
    if let Some(entry) = state.config.resolve_server(target) {
        if !entry.allowed {
            out.push(ExternalAction::SystemMessage(ctx.render(
                &state.config.messages.server_unavailable,
            )));
            return out;
        }
        let status = status_of(state, &entry.id);
        if preflight.block_unavailable && !status.is_joinable() {
            let ctx = PlaceholderContext {
                status: Some(status.label()),
                ..ctx
            };
            out.push(ExternalAction::SystemMessage(ctx.render(
                &state.config.messages.server_unavailable,
            )));
            return out;
        }
        let canonical = entry.id.clone();
        let rendered = {
            let canonical_ctx = PlaceholderContext {
                server: Some(&canonical),
                status: Some(status.label()),
                ..ctx
            };
            canonical_ctx.render(&state.config.messages.connecting)
        };
        out.push(ExternalAction::ProxyConnect {
            server: canonical,
            message: rendered,
        });
        return out;
    }
    if preflight.strict_known_servers && !state.config.server_entries().is_empty() {
        out.push(ExternalAction::SystemMessage(ctx.render(
            &state.config.messages.server_unknown,
        )));
        return out;
    }
    out.push(ExternalAction::ProxyConnect {
        server: target.to_string(),
        message: ctx.render(&state.config.messages.connecting),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{LobbyConfig, ServerEntry};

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
    fn java_utf_round_trip_handles_unicode_and_nul() {
        let text = "GetServers\u{0000}生存§中文😀";
        let mut bytes = Vec::new();
        write_java_utf(&mut bytes, text);
        assert_eq!(bytes[0..2], (bytes.len() as u16 - 2).to_be_bytes());
        let mut pos = 0;
        assert_eq!(read_java_utf(&bytes, &mut pos).as_deref(), Some(text));
        assert_eq!(pos, bytes.len());
        assert_eq!(read_java_utf(&[0, 3, 0xFF], &mut 0), None);
    }

    #[test]
    fn bungeecord_payloads_match_java_write_utf_layout() {
        let payload = get_servers_response_payload(&["lobby".into(), "survival".into()]);
        let mut pos = 0;
        assert_eq!(read_java_utf(&payload, &mut pos).as_deref(), Some("GetServers"));
        assert_eq!(read_java_utf(&payload, &mut pos).as_deref(), Some("lobby"));
        assert_eq!(read_java_utf(&payload, &mut pos).as_deref(), Some("survival"));
        assert_eq!(pos, payload.len());
        assert_eq!(parse_bungeecord_subchannel(&payload).unwrap().0, "GetServers");
        let name = server_name_response_payload("lobby");
        assert_eq!(parse_bungeecord_subchannel(&name).unwrap().1, vec!["lobby"]);
        let connect = connect_payload("survival");
        assert_eq!(
            parse_bungeecord_subchannel(&connect).unwrap(),
            ("Connect".to_string(), vec!["survival".to_string()])
        );
    }

    #[test]
    fn preflight_blocks_offline_and_resolves_display_name() {
        let mut config = LobbyConfig::default();
        config.servers.list.push(ServerEntry {
            id: "survival".into(),
            display_name: "生存服".into(),
            status: ServerStatus::Offline,
            aliases: vec!["smp".into()],
            allowed: true,
        });
        config.servers.list.push(ServerEntry {
            id: "lobby".into(),
            display_name: "大厅".into(),
            status: ServerStatus::Online,
            aliases: vec![],
            allowed: true,
        });
        let mut state = LobbyState {
            config,
            ..LobbyState::default()
        };
        let p = player();
        let blocked = proxy_connect(&state, &p, "生存服");
        assert_eq!(blocked.len(), 1);
        assert!(matches!(blocked[0], ExternalAction::SystemMessage(_)));
        // 运行期在线覆盖后，按别名解析到规范 id。
        state
            .status_overrides
            .insert("survival".into(), ServerStatus::Online);
        let ok = proxy_connect(&state, &p, "smp");
        assert_eq!(ok.len(), 1);
        assert!(matches!(&ok[0], ExternalAction::ProxyConnect { server, .. } if server == "survival"));
        let bad = proxy_connect(&state, &p, "bad name");
        assert!(matches!(bad[0], ExternalAction::SystemMessage(_)));
    }
}
