//! Velocity / BungeeCord 插件消息进程内集成测试（全程无 TCP，虚拟玩家身份）。
//!
//! 以自造 `VarInt(id) + channel(String) + payload` 帧驱动
//! [`PlayWorld::handle_inbound_for`]，验证 `bungeecord:main` 的 `IP`/`Forward`/
//! `Connect`/`GetServers`/`ServerName`、`minecraft:brand`、`velocity:player_info`
//! 边界、未知通道与弱网畸形包健壮性，以及 `send_plugin_message` 出站 API。

use std::sync::Arc;

use bytes::BytesMut;
use qexed_play_world::codec::{
    BUNGEECORD_CHANNEL_MODERN, PACKET_CUSTOM_PAYLOAD, SERVERBOUND_CUSTOM_PAYLOAD,
    parse_custom_payload, write_string, write_varint,
};
use qexed_play_world::world::PlayWorld;
use uuid::Uuid;

const BRAND_CHANNEL: &str = "minecraft:brand";
const VELOCITY_CHANNEL: &str = "velocity:player_info";
const REGISTER_CHANNEL: &str = "minecraft:register";
const UNREGISTER_CHANNEL: &str = "minecraft:unregister";

/// 构造 779 入站 `custom_payload` 帧：`VarInt(id) + channel(String) + payload`。
fn inbound_frame(channel: &str, data: &[u8]) -> BytesMut {
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_CUSTOM_PAYLOAD);
    write_string(&mut frame, channel);
    frame.extend_from_slice(data);
    BytesMut::from(&frame[..])
}

/// Java `DataOutput.writeUTF`（2 字节大端长度 + Modified UTF-8，ASCII 子集）。
fn write_java_utf(out: &mut Vec<u8>, text: &str) {
    let bytes = text.as_bytes();
    assert!(bytes.len() <= u16::MAX as usize);
    out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(bytes);
}

/// 解析 `bungeecord:main` 响应的所有 `writeUTF` 段及末尾 i32（若有）。
fn java_utf_parts(data: &[u8]) -> (Vec<String>, Option<i32>) {
    let mut pos = 0;
    let mut parts = Vec::new();
    while pos < data.len() {
        // `IP` 响应尾部为 4 字节大端 int 端口，而非 writeUTF 段。
        if data.len() - pos == 4 {
            return (
                parts,
                Some(i32::from_be_bytes([
                    data[pos],
                    data[pos + 1],
                    data[pos + 2],
                    data[pos + 3],
                ])),
            );
        }
        if pos + 2 > data.len() {
            break;
        }
        let len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2;
        if pos + len > data.len() {
            break;
        }
        let Ok(text) = std::str::from_utf8(&data[pos..pos + len]) else {
            break;
        };
        parts.push(text.to_string());
        pos += len;
    }
    (parts, None)
}

fn bungee_frames(frames: &[(String, Vec<u8>)]) -> Vec<(Vec<String>, Option<i32>)> {
    frames
        .iter()
        .filter(|(channel, _)| channel == BUNGEECORD_CHANNEL_MODERN)
        .map(|(_, data)| java_utf_parts(data))
        .collect()
}

fn virtual_world(uuid: Uuid) -> Arc<PlayWorld> {
    let world = PlayWorld::with_view_radius(qexed_sdk_core::CoreSdk::default(), 0);
    world.reset_plugin_message_state();
    world.spawn_frames_for(&uuid, "VirtualPlayer");
    world
}

#[test]
fn ip_returns_forwarded_real_host_and_port() {
    let uuid = Uuid::from_u128(0x7701);
    let world = virtual_world(uuid);
    assert!(world.set_player_forwarded_address(&uuid, "203.0.113.42:61234"));

    let mut body = Vec::new();
    write_java_utf(&mut body, "IP");
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(BUNGEECORD_CHANNEL_MODERN, &body));
    let responses = PlayWorld::plugin_message_frames(&frames);
    let expected_ip = b"\x00\x02IP\x00\x0c203.0.113.42\x00\x00\xef\x32";
    assert_eq!(responses[0].1, expected_ip);
    PlayWorld::assert_plugin_message_frame(&frames, BUNGEECORD_CHANNEL_MODERN, expected_ip);
    assert_eq!(bungee_frames(&responses), vec![(vec!["IP".to_string(), "203.0.113.42".to_string()], Some(61234))]);
}

#[test]
fn forward_delivers_raw_bytes_for_local_and_all_targets() {
    let uuid = Uuid::from_u128(0x7702);
    let world = virtual_world(uuid);

    let raw = b"\x00\xff\x01hello\x7f";
    let mut body = Vec::new();
    write_java_utf(&mut body, "Forward");
    write_java_utf(&mut body, "ALL");
    write_java_utf(&mut body, "demo:forward");
    body.extend_from_slice(&(raw.len() as u16).to_be_bytes());
    body.extend_from_slice(raw);
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(BUNGEECORD_CHANNEL_MODERN, &body));
    PlayWorld::assert_plugin_message_frame(&frames, "demo:forward", raw);

    // 目标为本服名时同样投递原始字节；其他服务器目标无跨服通道，安全忽略。
    let mut local = Vec::new();
    write_java_utf(&mut local, "Forward");
    write_java_utf(&mut local, "qexed");
    write_java_utf(&mut local, "demo:local");
    local.extend_from_slice(&3_u16.to_be_bytes());
    local.extend_from_slice(b"abc");
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(BUNGEECORD_CHANNEL_MODERN, &local));
    PlayWorld::assert_plugin_message_frame(&frames, "demo:local", b"abc");

    let mut remote = Vec::new();
    write_java_utf(&mut remote, "Forward");
    write_java_utf(&mut remote, "other-server");
    write_java_utf(&mut remote, "demo:remote");
    remote.extend_from_slice(&3_u16.to_be_bytes());
    remote.extend_from_slice(b"xyz");
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(BUNGEECORD_CHANNEL_MODERN, &remote));
    assert!(frames.is_empty());
}

#[test]
fn connect_get_servers_and_server_name_have_explicit_responses() {
    let uuid = Uuid::from_u128(0x7703);
    let world = virtual_world(uuid);
    let mut config = world.plugin_message_config();
    config.servers = vec!["qexed".to_string(), "lobby".to_string()];
    config.connect_policy = PlayWorld::PLUGIN_CONNECT_UNSUPPORTED;
    world.set_plugin_message_config(config);

    let mut connect = Vec::new();
    write_java_utf(&mut connect, "Connect");
    write_java_utf(&mut connect, "lobby");
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(BUNGEECORD_CHANNEL_MODERN, &connect));
    assert_eq!(
        bungee_frames(&PlayWorld::plugin_message_frames(&frames)),
        vec![(vec!["Connect".to_string(), "UNSUPPORTED".to_string(), "lobby".to_string()], None)]
    );

    let mut get_servers = Vec::new();
    write_java_utf(&mut get_servers, "GetServers");
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(BUNGEECORD_CHANNEL_MODERN, &get_servers));
    assert_eq!(
        bungee_frames(&PlayWorld::plugin_message_frames(&frames)),
        vec![(vec!["GetServers".to_string(), "qexed".to_string(), "lobby".to_string()], None)]
    );

    let mut server_name = Vec::new();
    write_java_utf(&mut server_name, "ServerName");
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(BUNGEECORD_CHANNEL_MODERN, &server_name));
    assert_eq!(
        bungee_frames(&PlayWorld::plugin_message_frames(&frames)),
        vec![(vec!["ServerName".to_string(), "qexed".to_string()], None)]
    );
}

#[test]
fn brand_record_and_optional_echo_and_velocity_noop() {
    let uuid = Uuid::from_u128(0x7704);
    let world = virtual_world(uuid);
    let mut config = world.plugin_message_config();
    config.echo_brand = true;
    config.server_brand = "QexedTest".to_string();
    world.set_plugin_message_config(config);

    let mut brand = Vec::new();
    write_string(&mut brand, "Fabric");
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(BRAND_CHANNEL, &brand));
    assert_eq!(world.player_brand(&uuid).as_deref(), Some("Fabric"));
    let mut expected = Vec::new();
    write_string(&mut expected, "QexedTest");
    PlayWorld::assert_plugin_message_frame(&frames, BRAND_CHANNEL, &expected);

    // 登录期 Velocity modern forwarding 已由 qexed_login::velocity 验签；Play 期不重复处理。
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(VELOCITY_CHANNEL, &[1]));
    assert!(frames.is_empty());
    PlayWorld::assert_plugin_message_absent(&frames, VELOCITY_CHANNEL);
}

#[test]
fn unknown_channel_registration_and_outbound_helper() {
    let uuid = Uuid::from_u128(0x7705);
    let world = virtual_world(uuid);

    // 未知通道安全忽略（无外部桥接 sink 时返回空帧）。
    let frames = world.handle_inbound_for(&uuid, &inbound_frame("unknown:plugin", b"\x01\x02"));
    assert!(frames.is_empty());

    // minecraft:register / unregister 可配置注册白名单。
    assert!(world.register_plugin_message_channel("demo:custom"));
    let frames = world.handle_inbound_for(
        &uuid,
        &inbound_frame(REGISTER_CHANNEL, b"demo:custom\0other:channel\0"),
    );
    assert!(frames.is_empty());
    let frames = world.handle_inbound_for(&uuid, &inbound_frame(UNREGISTER_CHANNEL, b"other:channel\0"));
    assert!(frames.is_empty());

    // 出站 API 与帧断言助手。
    let outbound = world.send_plugin_message("demo:custom", b"pong");
    PlayWorld::assert_plugin_message_frame(&outbound, "demo:custom", b"pong");
    assert_eq!(outbound.len(), 1);
    assert_eq!(outbound[0].0, PACKET_CUSTOM_PAYLOAD);
    assert_eq!(
        parse_custom_payload(&outbound[0].1),
        Some(("demo:custom".to_string(), &b"pong"[..]))
    );
    let routed = world.send_plugin_message_to(&uuid, &uuid, "demo:custom", b"direct");
    PlayWorld::assert_plugin_message_frame(&routed, "demo:custom", b"direct");
}

#[test]
fn malformed_frames_never_panic() {
    let uuid = Uuid::from_u128(0x7706);
    let world = virtual_world(uuid);

    // 超长通道名（>256）、空 payload、截断子通道、截断 Forward 长度/字节、非法 VarInt 帧。
    let long_channel = "a".repeat(300);
    let cases = vec![
        inbound_frame(&long_channel, b"x"),
        inbound_frame(BUNGEECORD_CHANNEL_MODERN, b""),
        inbound_frame(BUNGEECORD_CHANNEL_MODERN, &[0x00, 0x04, b'I', b'P']),
        inbound_frame(BUNGEECORD_CHANNEL_MODERN, b"\x00\x07Forward\x00\x05ALL\x00\x0bdemo:bad\x7f\xffab"),
        BytesMut::from(&[0x80, 0x80, 0x80, 0x80][..]),
    ];
    for frame in cases {
        let _ = world.handle_inbound_for(&uuid, &frame);
    }
    assert!(world.plugin_message_inbound_log(&uuid).len() <= 64);
    assert_eq!(world.player_brand(&uuid), None);
}
